//! A window whose content is an off-screen, transparent CEF browser over a Windows backdrop.
//! Used for the main UI and for popups, so popups can blur the web page behind them.
use cef::{
    Browser, BrowserHost, ImplBrowser, ImplBrowserHost, ImplFrame, KeyEvent, KeyEventType, MouseButtonType, MouseEvent,
};
use std::{
    cell::{Cell, OnceCell, RefCell},
    rc::Rc,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            DirectComposition::*,
            Dxgi::{Common::*, *},
            Gdi::*,
        },
        UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{Interface, Result},
};

/// Copies CEF's shared textures into a swap chain that DirectComposition blends with alpha.
struct Gpu {
    device: ID3D11Device1,
    context: ID3D11DeviceContext,
    swapchain: IDXGISwapChain1,
    size: (u32, u32),
    _composition: (IDCompositionDevice, IDCompositionTarget, IDCompositionVisual),
}

impl Gpu {
    // shortcut: uses the default adapter. On PCs with two GPUs CEF may render on the other one; match LUIDs then.
    fn new(hwnd: HWND) -> Result<Self> {
        unsafe {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device: ID3D11Device1 = device.expect("device on success").cast()?;
            let dxgi: IDXGIDevice = device.cast()?;
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let swapchain = factory.CreateSwapChainForComposition(
                &device,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: 1,
                    Height: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                    ..Default::default()
                },
                None,
            )?;
            let composition: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            // Not topmost: web pages are child windows and must stay above the UI layer.
            let target = composition.CreateTargetForHwnd(hwnd, false)?;
            let visual = composition.CreateVisual()?;
            visual.SetContent(&swapchain)?;
            target.SetRoot(&visual)?;
            composition.Commit()?;
            Ok(Self {
                device,
                context: context.expect("context on success"),
                swapchain,
                size: (1, 1),
                _composition: (composition, target, visual),
            })
        }
    }

    fn present(&mut self, shared: HANDLE) -> Result<()> {
        unsafe {
            let frame: ID3D11Texture2D = self.device.OpenSharedResource1(shared)?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            frame.GetDesc(&mut desc);
            if self.size != (desc.Width, desc.Height) {
                self.swapchain.ResizeBuffers(
                    0,
                    desc.Width,
                    desc.Height,
                    DXGI_FORMAT_UNKNOWN,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )?;
                self.size = (desc.Width, desc.Height);
            }
            let back: ID3D11Texture2D = self.swapchain.GetBuffer(0)?;
            self.context.CopyResource(&back, &frame);
            self.swapchain.Present(0, DXGI_PRESENT(0)).ok()
        }
    }
}

pub struct Surface {
    pub hwnd: HWND,
    gpu: RefCell<Gpu>,
    browser: OnceCell<Browser>,
    scale: Cell<f32>,
    /// Areas that move the window, in UI pixels: (area, draggable).
    pub regions: RefCell<Vec<(RECT, bool)>>,
    tracking: Cell<bool>,
    last_click: Cell<(u32, i32, i32, i32)>, // time, x, y, count
}

impl Surface {
    pub fn new(hwnd: HWND, scale: f32) -> Result<Rc<Self>> {
        Ok(Rc::new(Self {
            hwnd,
            gpu: RefCell::new(Gpu::new(hwnd)?),
            browser: OnceCell::new(),
            scale: Cell::new(scale),
            regions: RefCell::default(),
            tracking: Cell::new(false),
            last_click: Cell::default(),
        }))
    }

    pub fn attach(&self, browser: Browser) {
        assert!(self.browser.set(browser).is_ok(), "a surface has one browser");
    }

    pub fn host(&self) -> Option<BrowserHost> {
        self.browser.get()?.host()
    }

    pub fn scale(&self) -> f32 {
        self.scale.get()
    }

    /// Size in UI pixels. CEF rejects empty views.
    pub fn view_size(&self) -> (i32, i32) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        let dip = |v: i32| ((v as f32 / self.scale()).ceil() as i32).max(1);
        (dip(r.right), dip(r.bottom))
    }

    pub fn resized(&self, scale: f32) {
        let Some(host) = self.host() else { return };
        if self.scale.replace(scale) != scale {
            host.notify_screen_info_changed();
        }
        host.was_resized();
    }

    pub fn paint(&self, shared: HANDLE) {
        if let Err(e) = self.gpu.borrow_mut().present(shared) {
            crate::log(&format!("UI frame not shown: {e}"));
        }
    }

    /// Passes data to the page's `aurel()` function.
    pub fn send(&self, data: &serde_json::Value) {
        if let Some(frame) = self.browser.get().and_then(|b| b.main_frame()) {
            frame.execute_java_script(Some(&format!("window.aurel?.({data})").as_str().into()), None, 0);
        }
    }

    /// Whether a point in client pixels should drag the window.
    pub fn is_drag_area(&self, x: i32, y: i32) -> bool {
        let p = POINT { x: (x as f32 / self.scale()) as i32, y: (y as f32 / self.scale()) as i32 };
        let regions = self.regions.borrow();
        let mut hits = regions.iter().filter(|(r, _)| unsafe { PtInRect(r, p) }.as_bool()).peekable();
        hits.peek().is_some() && hits.all(|(_, draggable)| *draggable)
    }

    fn mouse_event(&self, x: i32, y: i32, buttons: usize) -> MouseEvent {
        let mut modifiers = key_modifiers();
        for (mk, flag) in [(0x1, 1 << 4), (0x10, 1 << 5), (0x2, 1 << 6)] {
            if buttons & mk != 0 {
                modifiers |= flag;
            }
        }
        MouseEvent { x: (x as f32 / self.scale()) as i32, y: (y as f32 / self.scale()) as i32, modifiers }
    }

    pub fn hover(&self, x: i32, y: i32) {
        if let Some(host) = self.host() {
            host.send_mouse_move_event(Some(&self.mouse_event(x, y, 0)), 0);
        }
    }

    /// Forwards an input message to the UI. Returns false if it was not one.
    pub fn input(&self, msg: u32, w: WPARAM, l: LPARAM) -> bool {
        let Some(host) = self.host() else { return false };
        let (x, y) = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
        match msg {
            WM_MOUSEMOVE => {
                if !self.tracking.replace(true) {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: self.hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = unsafe { TrackMouseEvent(&mut track) };
                }
                host.send_mouse_move_event(Some(&self.mouse_event(x, y, w.0)), 0);
            }
            WM_MOUSELEAVE => {
                self.tracking.set(false);
                host.send_mouse_move_event(Some(&self.mouse_event(-1, -1, 0)), 1);
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                let (time, (last, lx, ly, n)) = (unsafe { GetMessageTime() } as u32, self.last_click.get());
                let near = (x - lx).abs() < 4 && (y - ly).abs() < 4;
                let again = near && time.wrapping_sub(last) < unsafe { GetDoubleClickTime() };
                let count = if again { n % 3 + 1 } else { 1 };
                self.last_click.set((time, x, y, count));
                unsafe { SetCapture(self.hwnd) };
                host.send_mouse_click_event(Some(&self.mouse_event(x, y, w.0)), button(msg), 0, count);
            }
            WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
                let _ = unsafe { ReleaseCapture() };
                let count = self.last_click.get().3;
                host.send_mouse_click_event(Some(&self.mouse_event(x, y, w.0)), button(msg), 1, count);
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let mut p = POINT { x, y };
                let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
                let delta = (w.0 >> 16) as i16 as i32;
                let (dx, dy) = if msg == WM_MOUSEWHEEL { (0, delta) } else { (-delta, 0) };
                host.send_mouse_wheel_event(Some(&self.mouse_event(p.x, p.y, w.0 & 0xFFFF)), dx, dy);
            }
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP | WM_CHAR | WM_SYSCHAR => {
                let mut modifiers = key_modifiers();
                // AltGr reports Ctrl+Alt. Without this, characters such as @ and # are dropped on many layouts.
                if matches!(msg, WM_CHAR | WM_SYSCHAR) && key_down(VK_RMENU) {
                    modifiers &= !(1 << 2 | 1 << 3);
                }
                host.send_key_event(Some(&KeyEvent {
                    type_: match msg {
                        WM_KEYDOWN | WM_SYSKEYDOWN => KeyEventType::RAWKEYDOWN,
                        WM_KEYUP | WM_SYSKEYUP => KeyEventType::KEYUP,
                        _ => KeyEventType::CHAR,
                    },
                    modifiers,
                    windows_key_code: w.0 as i32,
                    native_key_code: l.0 as i32,
                    is_system_key: matches!(msg, WM_SYSKEYDOWN | WM_SYSKEYUP | WM_SYSCHAR) as i32,
                    ..Default::default()
                }));
            }
            _ => return false,
        }
        true
    }
}

fn button(msg: u32) -> MouseButtonType {
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONUP => MouseButtonType::LEFT,
        WM_RBUTTONDOWN | WM_RBUTTONUP => MouseButtonType::RIGHT,
        _ => MouseButtonType::MIDDLE,
    }
}

pub fn key_down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0 as i32) < 0 }
}

/// CEF event flags for Shift, Ctrl and Alt.
fn key_modifiers() -> u32 {
    [(VK_SHIFT, 1 << 1), (VK_CONTROL, 1 << 2), (VK_MENU, 1 << 3)]
        .into_iter()
        .filter(|(key, _)| key_down(*key))
        .fold(0, |all, (_, flag)| all | flag)
}
