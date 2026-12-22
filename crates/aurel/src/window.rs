//! Win32 windows: the main window, the popup, and one host window per web page.
use crate::{
    app,
    event::{self, Event, WM_EVENT, post, shortcut},
    surface::{Surface, key_down},
};
use cef::ImplBrowserHost;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::GetModuleHandleW, Registry::*},
        UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{BOOL, HSTRING, PCWSTR, Result, w},
};

const MAIN: PCWSTR = w!("AurelWindow");
const POPUP: PCWSTR = w!("AurelPopup");
/// Without WS_SYSMENU, Windows does not draw its own buttons behind AUREL's.
const FRAME: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPEDWINDOW.0 & !WS_SYSMENU.0);
const PAGE: PCWSTR = w!("AurelPage");
/// The maximize button, in UI pixels: distance of its sides from the right edge, then its top and bottom.
/// Must match `.window-button` in app.css.
const MAXIMIZE: (f32, f32, f32, f32) = (46.0, 92.0, 0.0, 48.0);
/// Corner radius of web pages, in UI pixels. Matches `#sheet` in app.css.
const PAGE_RADIUS: f32 = 10.0;
const SLIDE_TIMER: usize = 1;

thread_local! {
    static SURFACES: RefCell<HashMap<isize, Rc<Surface>>> = RefCell::default();
    static CURSOR: Cell<HCURSOR> = const { Cell::new(HCURSOR(std::ptr::null_mut())) };
}

pub fn fatal(message: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(message), w!("AUREL"), MB_ICONERROR) };
}

pub fn set_ui_cursor(cursor: HCURSOR) {
    CURSOR.set(cursor);
}

pub fn register_classes() -> Result<()> {
    unsafe {
        let module = GetModuleHandleW(w!("aurel.dll"))?;
        let arrow = LoadCursorW(None, IDC_ARROW)?;
        CURSOR.set(arrow);
        for (name, proc) in [(MAIN, main_proc as _), (POPUP, popup_proc as _), (PAGE, page_proc as _)] {
            let proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT = proc;
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(proc),
                hInstance: module.into(),
                hCursor: arrow,
                lpszClassName: name,
                ..Default::default()
            };
            if RegisterClassExW(&class) == 0 {
                return Err(windows::core::Error::from_thread());
            }
        }
    }
    Ok(())
}

fn create(class: PCWSTR, ex: WINDOW_EX_STYLE, style: WINDOW_STYLE, size: (i32, i32), parent: Option<HWND>) -> Result<HWND> {
    unsafe {
        let module = GetModuleHandleW(w!("aurel.dll"))?;
        let at = if parent.is_some() { 0 } else { CW_USEDEFAULT };
        CreateWindowExW(ex, class, w!("AUREL"), style, at, at, size.0, size.1, parent, None, Some(module.into()), None)
    }
}

/// Creates the main window, hidden.
pub fn create_main() -> Result<Rc<Surface>> {
    let hwnd = create(MAIN, WS_EX_NOREDIRECTIONBITMAP, FRAME | WS_CLIPCHILDREN, (1280, 820), None)?;
    unsafe {
        // Default size is in real pixels, so grow it on scaled displays.
        let (scale, mut r) = (scale_of(hwnd), RECT::default());
        GetWindowRect(hwnd, &mut r)?;
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
        let work = mi.rcWork;
        let width = ((1280.0 * scale) as i32).min(work.right - work.left);
        let height = ((820.0 * scale) as i32).min(work.bottom - work.top);
        let x = work.left + (work.right - work.left - width) / 2;
        let y = work.top + (work.bottom - work.top - height) / 2;
        SetWindowPos(hwnd, None, x, y, width, height, SWP_NOZORDER | SWP_FRAMECHANGED)?;
        set_icon(hwnd);
    }
    event::set_target(hwnd);
    surface(hwnd, DWMSBT_TRANSIENTWINDOW)
}

/// Creates the popup window, hidden. It never takes focus from the main window.
pub fn create_popup(owner: HWND) -> Result<Rc<Surface>> {
    let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
    let hwnd = create(POPUP, ex, WS_POPUP, (1, 1), Some(owner))?;
    unsafe {
        let round = DWMWCP_ROUND;
        DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &raw const round as _, 4)?;
    }
    surface(hwnd, DWMSBT_TRANSIENTWINDOW)
}

/// Creates the child window that holds one web page.
pub fn create_page(parent: HWND) -> Result<HWND> {
    create(PAGE, WS_EX_NOPARENTNOTIFY, WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, (1, 1), Some(parent))
}

fn surface(hwnd: HWND, backdrop: DWM_SYSTEMBACKDROP_TYPE) -> Result<Rc<Surface>> {
    unsafe {
        DwmExtendFrameIntoClientArea(
            hwnd,
            &MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 },
        )?;
        DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &raw const backdrop as _, 4)?;
    }
    let s = Surface::new(hwnd, scale_of(hwnd))?;
    SURFACES.with_borrow_mut(|all| all.insert(hwnd.0 as isize, s.clone()));
    Ok(s)
}

unsafe fn set_icon(hwnd: HWND) {
    const ICO: &[u8] = include_bytes!("../../../assets/branding/aurel.ico");
    for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
        unsafe {
            let size = GetSystemMetricsForDpi(metric, GetDpiForWindow(hwnd));
            let offset = LookupIconIdFromDirectoryEx(ICO.as_ptr(), true, size, size, LR_DEFAULTCOLOR);
            if let Ok(icon) = CreateIconFromResourceEx(&ICO[offset as usize..], true, 0x30000, size, size, LR_DEFAULTCOLOR) {
                SendMessageW(hwnd, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(icon.0 as isize)));
            }
        }
    }
}

pub fn set_dark(hwnd: HWND, dark: bool) {
    let value = BOOL::from(dark);
    let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &raw const value as _, 4) };
}

pub fn system_is_dark() -> bool {
    let (mut light, mut size) = (1u32, 4u32);
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let value = w!("AppsUseLightTheme");
    let _ = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, value, RRF_RT_REG_DWORD, None, Some(&raw mut light as _), Some(&mut size))
    };
    light == 0
}

/// Whether the keyboard is in the browser UI, not in a web page.
pub fn ui_has_focus() -> bool {
    find_surface(unsafe { GetFocus() }).is_some()
}

pub fn scale_of(hwnd: HWND) -> f32 {
    unsafe { GetDpiForWindow(hwnd) as f32 / 96.0 }
}

pub fn is_maximized(hwnd: HWND) -> bool {
    unsafe { IsZoomed(hwnd) }.as_bool()
}

pub fn toggle_maximized(hwnd: HWND) {
    let _ = unsafe { ShowWindow(hwnd, if is_maximized(hwnd) { SW_RESTORE } else { SW_MAXIMIZE }) };
}

/// Starts or stops `Event::Tick`.
pub fn set_ticking(hwnd: HWND, on: bool) {
    unsafe {
        if on {
            SetTimer(Some(hwnd), SLIDE_TIMER, 8, None);
        } else {
            let _ = KillTimer(Some(hwnd), SLIDE_TIMER);
        }
    }
}

/// Rounds the corners of a page window, or squares them for full screen.
// shortcut: window regions are not anti-aliased; draw corner masks above the page if the edges look rough.
pub fn round_corners(hwnd: HWND, (width, height): (i32, i32), scale: f32, on: bool) {
    let d = (PAGE_RADIUS * 2.0 * scale) as i32;
    unsafe {
        // Windows owns the region once it is set.
        let region = on.then(|| CreateRoundRectRgn(0, 0, width + 1, height + 1, d, d));
        SetWindowRgn(hwnd, region, true);
    }
}

/// Covers the whole monitor, or returns to the placement saved in `restore`.
pub fn set_fullscreen(hwnd: HWND, on: bool, restore: &mut WINDOWPLACEMENT) {
    unsafe {
        let style = WINDOW_STYLE(GetWindowLongW(hwnd, GWL_STYLE) as u32);
        let frame = SWP_FRAMECHANGED | SWP_NOOWNERZORDER | SWP_NOZORDER;
        if on {
            restore.length = size_of::<WINDOWPLACEMENT>() as u32;
            let _ = GetWindowPlacement(hwnd, restore);
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
            let r = mi.rcMonitor;
            SetWindowLongW(hwnd, GWL_STYLE, (style & !FRAME).0 as i32);
            let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, frame);
        } else {
            SetWindowLongW(hwnd, GWL_STYLE, (style | FRAME).0 as i32);
            let _ = SetWindowPlacement(hwnd, restore);
            let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, frame | SWP_NOMOVE | SWP_NOSIZE);
        }
    }
}

fn find_surface(hwnd: HWND) -> Option<Rc<Surface>> {
    SURFACES.with_borrow(|all| all.get(&(hwnd.0 as isize)).cloned())
}

/// Releases GPU objects and browser references before CEF shuts down.
pub fn drop_surfaces() {
    SURFACES.take();
}

fn point(l: LPARAM) -> POINT {
    POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 }
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let default = || unsafe { DefWindowProcW(hwnd, msg, w, l) };
    let surface = find_surface(hwnd);
    match msg {
        WM_EVENT => {
            app::handle_events();
            return LRESULT(0);
        }
        WM_NCCALCSIZE if w.0 != 0 => {
            let full = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32 & WS_CAPTION.0 == 0;
            if full {
                return LRESULT(0);
            }
            // Keep Windows' invisible side and bottom borders; drop only the caption.
            let params = unsafe { &mut *(l.0 as *mut NCCALCSIZE_PARAMS) };
            let top = params.rgrc[0].top;
            let result = default();
            let params = unsafe { &mut *(l.0 as *mut NCCALCSIZE_PARAMS) };
            params.rgrc[0].top = top + if is_maximized(hwnd) { frame_height(hwnd) } else { 0 };
            return result;
        }
        WM_NCHITTEST => {
            let hit = default();
            if hit.0 != HTCLIENT as isize {
                return hit;
            }
            let mut p = point(l);
            let _ = unsafe { ScreenToClient(hwnd, &mut p) };
            return LRESULT(hit_test(hwnd, surface.as_deref(), p) as isize);
        }
        // HTMAXBUTTON gives the Windows 11 snap menu, but then Windows owns the mouse there.
        // Pass hover on to the UI and handle the click here.
        WM_NCMOUSEMOVE if w.0 == HTMAXBUTTON as usize => {
            if let Some(s) = &surface {
                let mut p = point(l);
                let _ = unsafe { ScreenToClient(hwnd, &mut p) };
                s.hover(p.x, p.y);
            }
            return default();
        }
        WM_NCMOUSELEAVE => {
            if let Some(s) = &surface {
                s.hover(-1, -1);
            }
            return default();
        }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if w.0 == HTMAXBUTTON as usize => return LRESULT(0),
        WM_NCLBUTTONUP if w.0 == HTMAXBUTTON as usize => {
            toggle_maximized(hwnd);
            return LRESULT(0);
        }
        WM_NCLBUTTONDOWN => {
            post(Event::Deactivated); // pressing the title bar dismisses popups
            return default();
        }
        WM_SIZE => {
            if let Some(s) = &surface {
                s.resized(scale_of(hwnd));
            }
            post(Event::Resized);
            return LRESULT(0);
        }
        WM_DPICHANGED => {
            let r = unsafe { &*(l.0 as *const RECT) };
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            let _ = unsafe { SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, flags) };
            return LRESULT(0);
        }
        WM_GETMINMAXINFO => {
            let info = unsafe { &mut *(l.0 as *mut MINMAXINFO) };
            let scale = scale_of(hwnd);
            info.ptMinTrackSize = POINT { x: (880.0 * scale) as i32, y: (520.0 * scale) as i32 };
            return LRESULT(0);
        }
        WM_TIMER if w.0 == SLIDE_TIMER => {
            post(Event::Tick);
            return LRESULT(0);
        }
        WM_SETTINGCHANGE => post(Event::ThemeChanged),
        WM_ACTIVATE if w.0 & 0xFFFF == WA_INACTIVE as usize => post(Event::Deactivated),
        WM_SETFOCUS | WM_KILLFOCUS => {
            if let Some(host) = surface.as_ref().and_then(|s| s.host()) {
                host.set_focus((msg == WM_SETFOCUS) as i32);
            }
            return LRESULT(0);
        }
        WM_SETCURSOR if l.0 as u16 as u32 == HTCLIENT && HWND(w.0 as _) == hwnd => {
            unsafe { SetCursor(Some(CURSOR.get())) };
            return LRESULT(1);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_CLOSE => {
            post(Event::CloseMessage);
            return LRESULT(0);
        }
        // Alt+F4 and the taskbar. The low four bits are reserved by Windows.
        WM_SYSCOMMAND if w.0 & 0xFFF0 == SC_CLOSE as usize => {
            post(Event::CloseWindow);
            return LRESULT(0);
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            let _ = unsafe { SetFocus(Some(hwnd)) };
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if let Some(command) =
                shortcut(w.0 as u32, key_down(VK_CONTROL), key_down(VK_SHIFT), key_down(VK_MENU))
            {
                post(Event::Command(command));
                return LRESULT(0);
            }
            if msg == WM_SYSKEYDOWN {
                return default(); // keeps Alt+F4 and Alt+Space
            }
        }
        WM_SYSCHAR => return default(),
        _ => {}
    }
    if surface.is_some_and(|s| s.input(msg, w, l)) { LRESULT(0) } else { default() }
}

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => return LRESULT(1),
        WM_SIZE => {
            if let Some(s) = find_surface(hwnd) {
                s.resized(scale_of(hwnd));
            }
            return LRESULT(0);
        }
        WM_SETCURSOR => {
            unsafe { SetCursor(Some(CURSOR.get())) };
            return LRESULT(1);
        }
        _ => {}
    }
    if find_surface(hwnd).is_some_and(|s| s.input(msg, w, l)) {
        LRESULT(0)
    } else {
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }
}

unsafe extern "system" fn page_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

fn frame_height(hwnd: HWND) -> i32 {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}

fn hit_test(hwnd: HWND, surface: Option<&Surface>, p: POINT) -> u32 {
    let (scale, zoomed) = (scale_of(hwnd), is_maximized(hwnd));
    let mut r = RECT::default();
    let _ = unsafe { GetClientRect(hwnd, &mut r) };
    let captioned = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32 & WS_CAPTION.0 != 0;
    if !captioned {
        return HTCLIENT;
    }
    if !zoomed && p.y < (6.0 * scale) as i32 {
        let corner = (12.0 * scale) as i32;
        return match p.x {
            x if x < corner => HTTOPLEFT,
            x if x >= r.right - corner => HTTOPRIGHT,
            _ => HTTOP,
        };
    }
    let (from_right, y) = ((r.right - p.x) as f32 / scale, p.y as f32 / scale);
    let (near, far, top, bottom) = MAXIMIZE;
    if from_right > near && from_right <= far && y >= top && y < bottom {
        return HTMAXBUTTON;
    }
    if surface.is_some_and(|s| s.is_drag_area(p.x, p.y)) { HTCAPTION } else { HTCLIENT }
}
