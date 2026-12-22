//! The browser's state and everything that changes it.
use crate::{
    cef_glue::{CacheCleared, CookiesCleared, PageClient, UiClient},
    data_dir,
    event::{self, Command, Event, PopupKind, SheetName},
    surface::Surface,
    ui_server::{ORIGIN, UiFactory},
    window,
};
use aurel_core::{
    omnibox,
    store::{Page, Store},
    tabs::Tabs,
};
use cef::*;
use serde_json::json;
use std::{
    cell::RefCell,
    error::Error,
    rc::Rc,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::ClientToScreen,
    UI::{Input::KeyboardAndMouse::SetFocus, WindowsAndMessaging::*},
};

/// Web pages use Chrome style: it brings Chromium's own error pages, PDF viewer and permission prompts.
const PAGE_STYLE: RuntimeStyle = RuntimeStyle::CHROME;
/// How long a popup takes to slide into place, and how far it slides, in UI pixels.
const SLIDE: (Duration, f32) = (Duration::from_millis(200), 6.0);

struct Tab {
    page: Page,
    /// `None` until the tab is first shown, so a restored session loads only what is used.
    view: Option<View>,
    icon: String,
    loading: bool,
    back: bool,
    forward: bool,
}

struct View {
    browser: Browser,
    hwnd: HWND,
    /// The page has something to show. Until then the UI stays visible, so there is no blank flash.
    ready: bool,
}

impl Tab {
    fn new(page: Page) -> Self {
        Self { page, view: None, icon: String::new(), loading: false, back: false, forward: false }
    }
}

struct App {
    ui: Rc<Surface>,
    popup: Rc<Surface>,
    popup_at: Option<(PopupKind, i32, i32, i32)>,
    /// Set while the popup slides in: start time and final position.
    slide: Option<(Instant, POINT)>,
    sheet: Option<SheetName>,
    store: Store,
    tabs: Tabs<Tab>,
    reopen: Vec<Page>,
    layout: [i32; 4], // top, left, right, bottom
    fullscreen: bool,
    restore: WINDOWPLACEMENT,
    ui_loaded: u8,
    /// Browsers CEF has not released yet, including the two UI ones.
    alive: usize,
    closing: bool,
    /// `WM_CLOSE` messages still expected from pages that have closed.
    close_echoes: u32,
    /// Clearing jobs Chromium is still working on.
    clearing: u32,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

type Fallible<T> = std::result::Result<T, Box<dyn Error>>;

/// Opens the browser window. Called once, when CEF is ready.
pub fn start() -> Fallible<()> {
    window::register_classes()?;
    let mut store = Store::open(&data_dir().join("Default").join("aurel.db"))?;
    let session = store.session()?;
    let ui = window::create_main()?;
    let popup = window::create_popup(ui.hwnd)?;

    // An in-memory context of its own keeps the UI and its command endpoint away from web pages.
    let mut context = request_context_create_context(Some(&RequestContextSettings::default()), None)
        .ok_or("no UI request context")?;
    let mut factory = UiFactory::new();
    let host = ORIGIN.trim_start_matches("https://");
    if context.register_scheme_handler_factory(Some(&"https".into()), Some(&host.into()), Some(&mut factory)) != 1 {
        return Err("the UI could not be registered".into());
    }
    for (surface, path) in [(&ui, "/"), (&popup, "/popup")] {
        let info = WindowInfo { shared_texture_enabled: 1, ..Default::default() }
            .set_as_windowless(sys::HWND(surface.hwnd.0 as _));
        let settings = BrowserSettings { windowless_frame_rate: refresh_rate(), ..Default::default() };
        let browser = browser_host_create_browser_sync(
            Some(&info),
            Some(&mut UiClient::new(surface.clone())),
            Some(&format!("{ORIGIN}{path}").as_str().into()),
            Some(&settings),
            None,
            Some(&mut context),
        )
        .ok_or("the UI could not be created")?;
        surface.attach(browser);
    }

    let mut tabs = Tabs::default();
    for (page, active) in session {
        let id = tabs.add(Tab::new(page), true);
        if active {
            tabs.activate(id);
        }
    }
    if tabs.active().is_none() {
        tabs.add(Tab::new(Page { url: String::new(), title: String::new() }), true);
    }
    store.save_session(tabs.iter().map(|(id, t): (_, &Tab)| (&t.page, id == tabs.active_id())))?;

    let mut app = App {
        ui,
        popup,
        popup_at: None,
        slide: None,
        sheet: None,
        store,
        tabs,
        reopen: Vec::new(),
        layout: [48, 220, 8, 8],
        fullscreen: false,
        restore: WINDOWPLACEMENT::default(),
        ui_loaded: 0,
        alive: 2,
        closing: false,
        close_echoes: 0,
        clearing: 0,
    };
    app.apply_theme();
    APP.set(Some(app));
    Ok(())
}

/// Handles queued events. If one is already being handled, it will pick up the rest.
pub fn handle_events() {
    APP.with(|cell| {
        while let Ok(mut guard) = cell.try_borrow_mut() {
            let (Some(app), Some(event)) = (guard.as_mut(), event::next()) else { break };
            if let Err(e) = app.handle(event) {
                crate::log(&e.to_string());
            }
        }
    });
}

/// Releases every CEF and GPU object. Must run before `cef::shutdown`.
pub fn drop_app() {
    APP.set(None);
    window::drop_surfaces();
}

/// The scheme and host of a URL.
fn site(url: &str) -> Vec<&str> {
    url.splitn(4, '/').take(3).collect()
}

fn refresh_rate() -> i32 {
    use windows::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    let ok = unsafe { EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut mode) }.as_bool();
    if ok { (mode.dmDisplayFrequency as i32).clamp(60, 240) } else { 60 }
}

impl App {
    fn handle(&mut self, event: Event) -> Fallible<()> {
        match event {
            Event::Command(command) => return self.command(command),
            Event::Address { tab, url } => {
                if let Some(t) = self.tabs.get_mut(tab)
                    && t.page.url != url
                {
                    // Pages often change their address without loading anew, and keep their icon then.
                    if site(&t.page.url) != site(&url) {
                        t.icon.clear();
                    }
                    t.page.url = url;
                }
                if let Some(t) = self.tabs.get(tab)
                    && t.page.url.starts_with("http")
                {
                    self.store.visit(&t.page.url)?;
                }
                self.save_session()?;
                self.reveal(tab);
                self.push();
            }
            Event::Title { tab, title } => {
                if let Some(t) = self.tabs.get_mut(tab) {
                    t.page.title = title;
                    self.store.set_title(&t.page.url, &t.page.title)?;
                    self.push();
                }
            }
            Event::Icon { tab, url } => {
                if let Some(t) = self.tabs.get_mut(tab) {
                    t.icon = url;
                    self.push();
                }
            }
            Event::Loading { tab, loading, back, forward } => {
                if let Some(t) = self.tabs.get_mut(tab) {
                    (t.loading, t.back, t.forward) = (loading, back, forward);
                    if !loading {
                        self.reveal(tab);
                    }
                    self.push();
                }
            }
            Event::Closed { tab } => {
                self.alive -= 1;
                if let Some(tab) = tab.filter(|_| !self.closing) {
                    self.close_echoes += 1;
                    self.remove_tab(tab)?;
                }
                self.quit_when_done();
            }
            Event::Open { url, background } => {
                let id = self.tabs.add(Tab::new(Page { title: url.clone(), url }), false);
                if background {
                    self.load(id)?;
                    self.push();
                } else {
                    self.select(id)?;
                }
                self.save_session()?;
            }
            Event::PageFocused | Event::Deactivated => self.close_popup(),
            Event::Fullscreen(on) => {
                if self.fullscreen != on {
                    self.fullscreen = on;
                    window::set_fullscreen(self.ui.hwnd, on, &mut self.restore);
                    self.place_page();
                }
            }
            Event::UiLoaded => {
                self.ui_loaded += 1;
                if self.ui_loaded == 2 {
                    self.select(self.tabs.active_id())?;
                    let _ = unsafe { ShowWindow(self.ui.hwnd, SW_SHOWNORMAL) };
                    self.popup.host().inspect(|h| h.was_hidden(1));
                }
            }
            Event::Resized => {
                self.close_popup();
                self.place_page();
                self.push();
            }
            Event::Cleared => {
                self.clearing = self.clearing.saturating_sub(1);
                self.report_cleared();
            }
            Event::Tick => self.slide_popup(),
            Event::ThemeChanged => {
                self.apply_theme();
                self.push();
            }
            Event::CloseWindow => self.close_window()?,
            // CEF sends one to the main window for every page that closes. Those are not for AUREL.
            Event::CloseMessage if self.close_echoes > 0 => self.close_echoes -= 1,
            Event::CloseMessage => self.close_window()?,
        }
        Ok(())
    }

    fn command(&mut self, command: Command) -> Fallible<()> {
        // Any command but the popup's own dismisses it.
        if !matches!(
            command,
            Command::Popup { .. } | Command::PopupHeight { .. } | Command::PopupSelect { .. } | Command::Layout { .. }
        ) {
            self.close_popup();
        }
        // Going anywhere else closes an open sheet.
        if matches!(
            command,
            Command::NewTab
                | Command::SelectTab { .. }
                | Command::SelectNth { .. }
                | Command::StepTab { .. }
                | Command::ReopenTab
                | Command::Navigate { .. }
        ) {
            self.set_sheet(None)?;
        }
        let active = self.tabs.active_id();
        let browser = self.tabs.active().and_then(|t| t.view.as_ref()).map(|v| v.browser.clone());
        let host = browser.as_ref().and_then(|b| b.host());
        match command {
            Command::NewTab => {
                let id = self.tabs.add(Tab::new(Page { url: String::new(), title: String::new() }), true);
                self.select(id)?;
                self.save_session()?;
                self.focus_address();
            }
            Command::CloseTab { id } => {
                let id = id.unwrap_or(active);
                match self.tabs.get(id).map(|t| t.view.as_ref().and_then(|v| v.browser.host())) {
                    // The page may ask "Leave site?" first; `Closed` follows if it agrees.
                    Some(Some(host)) => host.close_browser(0),
                    Some(None) => self.remove_tab(id)?,
                    None => {}
                }
            }
            Command::SelectTab { id } => self.select(id)?,
            Command::SelectNth { n } => {
                let id = self.tabs.iter().nth(n.min(self.tabs.iter().len() - 1)).map(|t| t.0);
                if let Some(id) = id {
                    self.select(id)?;
                }
            }
            Command::StepTab { by } => {
                if let Some(id) = self.tabs.neighbour(by) {
                    self.select(id)?;
                }
            }
            Command::MoveTab { id, to } => {
                self.tabs.reorder(id, to);
                self.save_session()?;
                self.push();
            }
            Command::ReopenTab => {
                if let Some(page) = self.reopen.pop() {
                    let id = self.tabs.add(Tab::new(page), true);
                    self.select(id)?;
                    self.save_session()?;
                }
            }
            Command::Navigate { input } => {
                if let Some(url) = omnibox::resolve(&input, self.engine()) {
                    self.navigate(active, url)?;
                }
            }
            Command::Back => browser.iter().for_each(|b| b.go_back()),
            Command::Forward => browser.iter().for_each(|b| b.go_forward()),
            Command::Reload => browser.iter().for_each(|b| b.reload()),
            Command::Stop => browser.iter().for_each(|b| b.stop_load()),
            Command::Bookmark => {
                if let Some(t) = self.tabs.active().filter(|t| !t.page.url.is_empty()) {
                    self.store.toggle_bookmark(&t.page)?;
                    self.push();
                }
            }
            Command::Zoom { step } => {
                let zoom = match step {
                    1.. => ZoomCommand::IN,
                    0 => ZoomCommand::RESET,
                    _ => ZoomCommand::OUT,
                };
                host.iter().for_each(|h| h.zoom(zoom));
            }
            Command::Print => host.iter().for_each(|h| h.print()),
            Command::DevTools => host.iter().for_each(|h| h.show_dev_tools(None, None, None, None)),
            Command::FocusAddress => self.focus_address(),
            Command::Popup { kind, x, y, w, query } => {
                let data = match kind {
                    PopupKind::Suggest => {
                        let items = self.store.suggest(&query, 7)?;
                        self.ui.send(&json!({ "suggest": items }));
                        if items.is_empty() {
                            self.close_popup();
                            return Ok(());
                        }
                        json!({ "kind": "suggest", "items": items })
                    }
                    PopupKind::Menu => json!({
                        "kind": "menu",
                        "reopen": !self.reopen.is_empty(),
                        "page": host.is_some(),
                    }),
                    PopupKind::Engine => json!({
                        "kind": "engine",
                        "engines": omnibox::ENGINES,
                        "engine": self.engine().id,
                    }),
                };
                self.popup_at = Some((kind, x, y, w));
                self.popup.host().inspect(|h| h.was_hidden(0));
                self.popup.send(&data);
            }
            Command::PopupHeight { h } => self.show_popup(h),
            Command::PopupSelect { index } => self.popup.send(&json!({ "select": index })),
            Command::PopupClose => {} // closed above
            Command::Layout { top, left, right, bottom } => {
                self.layout = [top, left, right, bottom].map(|v| v.max(0));
                self.place_page();
            }
            Command::Sheet { name } => self.set_sheet(name)?,
            Command::Engine { id } => {
                self.store.set_setting("engine", omnibox::engine(&id).id)?;
                self.push();
            }
            Command::RemoveVisit { url } => {
                self.store.remove_visit(&url)?;
                self.send_library()?;
            }
            Command::RemoveBookmark { url } => {
                if self.store.is_bookmarked(&url)? {
                    self.store.toggle_bookmark(&Page { url, title: String::new() })?;
                }
                self.send_library()?;
                self.push();
            }
            Command::Theme { value } => {
                if matches!(value.as_str(), "system" | "dark" | "light") {
                    self.store.set_setting("theme", &value)?;
                    self.apply_theme();
                    self.push();
                }
            }
            Command::ClearData { history, cookies, cache } => self.clear_data(history, cookies, cache)?,
            Command::Minimize => drop(unsafe { ShowWindow(self.ui.hwnd, SW_MINIMIZE) }),
            Command::Maximize => window::toggle_maximized(self.ui.hwnd),
            Command::CloseWindow => self.close_window()?,
        }
        Ok(())
    }

    // ---- Tabs ----

    /// Shows a tab, loading it if this is the first time.
    fn select(&mut self, id: u32) -> Fallible<()> {
        if !self.tabs.activate(id) {
            return Ok(());
        }
        self.load(id)?;
        self.show_active();
        self.save_session()?;
        Ok(())
    }

    fn show_active(&mut self) {
        self.place_page();
        for (id, tab) in self.tabs.iter() {
            if let Some(view) = &tab.view {
                let show = id == self.tabs.active_id() && view.ready && self.sheet.is_none();
                let _ = unsafe { ShowWindow(view.hwnd, if show { SW_SHOWNA } else { SW_HIDE }) };
            }
        }
        self.push();
    }

    /// Shows a page for the first time, once it has loaded enough to have content.
    fn reveal(&mut self, id: u32) {
        let Some(view) = self.tabs.get_mut(id).and_then(|t| t.view.as_mut()).filter(|v| !v.ready) else { return };
        view.ready = true;
        let host = view.browser.host();
        self.show_active();
        if id == self.tabs.active_id() && self.sheet.is_none() {
            host.inspect(|h| h.set_focus(1));
        }
    }

    // ---- Sheets ----

    /// Sheets are part of the UI layer, which is below web pages, so the page is hidden meanwhile.
    fn set_sheet(&mut self, name: Option<SheetName>) -> Fallible<()> {
        if self.sheet == name {
            return Ok(());
        }
        self.sheet = name;
        if name.is_some() {
            self.send_library()?;
            let _ = unsafe { SetFocus(Some(self.ui.hwnd)) };
        }
        self.ui.send(&json!({ "sheet": name }));
        self.show_active();
        Ok(())
    }

    fn send_library(&self) -> Fallible<()> {
        self.ui.send(&json!({ "library": { "history": self.store.recent(300)?, "bookmarks": self.store.bookmarks()? } }));
        Ok(())
    }

    fn clear_data(&mut self, history: bool, cookies: bool, cache: bool) -> Fallible<()> {
        if history {
            self.store.clear_history()?;
            self.reopen.clear();
        }
        if cookies && let Some(jar) = cookie_manager_get_global_manager(None) {
            self.clearing += 1;
            jar.delete_cookies(None, None, Some(&mut CookiesCleared::new()));
        }
        if cache && let Some(pages) = request_context_get_global_context() {
            self.clearing += 1;
            // CEF 158 crashes here without a callback.
            pages.clear_http_cache(Some(&mut CacheCleared::new()));
        }
        self.send_library()?;
        self.push();
        self.report_cleared();
        Ok(())
    }

    /// Tells the UI once Chromium has finished everything it was asked to clear.
    fn report_cleared(&self) {
        if self.clearing == 0 {
            self.ui.send(&json!({ "cleared": true }));
        }
    }

    /// Creates the tab's page if it has an address and no page yet.
    fn load(&mut self, id: u32) -> Fallible<()> {
        let parent = self.ui.hwnd;
        let area = self.page_area();
        let Some(tab) = self.tabs.get_mut(id).filter(|t| t.view.is_none() && !t.page.url.is_empty()) else {
            return Ok(());
        };
        let hwnd = window::create_page(parent)?;
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        unsafe { SetWindowPos(hwnd, None, area.left, area.top, width, height, SWP_NOZORDER | SWP_NOACTIVATE)? };
        let info = WindowInfo { runtime_style: PAGE_STYLE, ..Default::default() }
            .set_as_child(sys::HWND(hwnd.0 as _), &Rect { x: 0, y: 0, width, height });
        let browser = browser_host_create_browser_sync(
            Some(&info),
            Some(&mut PageClient::new(id)),
            Some(&tab.page.url.as_str().into()),
            Some(&BrowserSettings::default()),
            None,
            None,
        );
        let Some(browser) = browser else {
            unsafe { DestroyWindow(hwnd)? };
            return Err("the page could not be created".into());
        };
        tab.view = Some(View { browser, hwnd, ready: false });
        self.alive += 1;
        Ok(())
    }

    fn navigate(&mut self, id: u32, url: String) -> Fallible<()> {
        let Some(tab) = self.tabs.get_mut(id) else { return Ok(()) };
        if let Some(view) = &tab.view {
            if let Some(frame) = view.browser.main_frame() {
                frame.load_url(Some(&url.as_str().into()));
            }
        } else {
            tab.page = Page { title: url.clone(), url };
            self.select(id)?;
        }
        if let Some(host) = self.tabs.get(id).and_then(|t| t.view.as_ref()).and_then(|v| v.browser.host()) {
            host.set_focus(1);
        }
        Ok(())
    }

    fn remove_tab(&mut self, id: u32) -> Fallible<()> {
        let Some(tab) = self.tabs.remove(id) else { return Ok(()) };
        if let Some(view) = tab.view {
            let _ = unsafe { DestroyWindow(view.hwnd) };
        }
        if self.closing {
            return Ok(());
        }
        if !tab.page.url.is_empty() {
            self.reopen.push(tab.page);
        }
        if self.tabs.active().is_none() {
            return self.close_window();
        }
        self.select(self.tabs.active_id())
    }

    fn save_session(&mut self) -> Fallible<()> {
        if !self.closing {
            let active = self.tabs.active_id();
            self.store.save_session(self.tabs.iter().map(|(id, t)| (&t.page, id == active)))?;
        }
        Ok(())
    }

    // ---- Window ----

    /// Where the web page goes, in window pixels.
    fn page_area(&self) -> RECT {
        let mut area = RECT::default();
        let _ = unsafe { GetClientRect(self.ui.hwnd, &mut area) };
        if !self.fullscreen {
            let scale = self.ui.scale();
            let [top, left, right, bottom] = self.layout.map(|v| (v as f32 * scale).round() as i32);
            area = RECT { left, top, right: area.right - right, bottom: area.bottom - bottom };
        }
        area.right = area.right.max(area.left + 1);
        area.bottom = area.bottom.max(area.top + 1);
        area
    }

    /// Fits the active page to the window. Hidden pages are fitted when they are shown.
    fn place_page(&self) {
        let Some(view) = self.tabs.active().and_then(|t| t.view.as_ref()) else { return };
        let a = self.page_area();
        let (width, height) = (a.right - a.left, a.bottom - a.top);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        unsafe {
            let _ = SetWindowPos(view.hwnd, None, a.left, a.top, width, height, flags);
            window::round_corners(view.hwnd, (width, height), self.ui.scale(), !self.fullscreen);
            if let Some(host) = view.browser.host() {
                let child = HWND(host.window_handle().0 as _);
                let _ = SetWindowPos(child, None, 0, 0, width, height, flags);
            }
        }
    }

    fn focus_address(&mut self) {
        let _ = unsafe { SetFocus(Some(self.ui.hwnd)) };
        self.ui.send(&json!({ "focusAddress": true }));
    }

    fn show_popup(&mut self, height: i32) {
        let Some((kind, x, y, w)) = self.popup_at else { return };
        let scale = self.ui.scale();
        let px = |v: i32| (v as f32 * scale).round() as i32;
        let mut client = RECT::default();
        let mut origin = POINT { x: px(x), y: px(y) };
        unsafe {
            let _ = GetClientRect(self.ui.hwnd, &mut client);
            let height = px(height).min(client.bottom - origin.y - px(8)).max(1);
            let _ = ClientToScreen(self.ui.hwnd, &mut origin);
            let opening = !IsWindowVisible(self.popup.hwnd).as_bool();
            if opening {
                self.slide = Some((Instant::now(), origin));
                window::set_ticking(self.ui.hwnd, true);
            }
            let y = origin.y - if opening { (SLIDE.1 * scale) as i32 } else { 0 };
            let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
            let _ = SetWindowPos(self.popup.hwnd, Some(HWND_TOP), origin.x, y, px(w), height, flags);
        }
        self.ui.send(&json!({ "popup": kind == PopupKind::Menu }));
    }

    fn slide_popup(&mut self) {
        let Some((start, to)) = self.slide else { return };
        let t = (start.elapsed().as_secs_f32() / SLIDE.0.as_secs_f32()).min(1.0);
        let left = (1.0 - t).powi(4) * SLIDE.1 * self.ui.scale();
        let flags = SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER;
        let _ = unsafe { SetWindowPos(self.popup.hwnd, None, to.x, to.y - left.round() as i32, 0, 0, flags) };
        if t >= 1.0 {
            self.stop_slide();
        }
    }

    fn stop_slide(&mut self) {
        self.slide = None;
        window::set_ticking(self.ui.hwnd, false);
    }

    fn close_popup(&mut self) {
        if self.popup_at.take().is_some() {
            self.stop_slide();
            let _ = unsafe { ShowWindow(self.popup.hwnd, SW_HIDE) };
            self.popup.host().inspect(|h| h.was_hidden(1));
            self.ui.send(&json!({ "popup": null }));
            self.popup.send(&json!({ "closed": true }));
        }
    }

    fn close_window(&mut self) -> Fallible<()> {
        if self.closing {
            return Ok(());
        }
        self.save_session()?;
        self.closing = true;
        let _ = unsafe { ShowWindow(self.ui.hwnd, SW_HIDE) };
        // shortcut: pages are closed without "Leave site?" when the window closes; ask each page once there is a dialog for it.
        for (_, tab) in self.tabs.iter() {
            tab.view.iter().filter_map(|v| v.browser.host()).for_each(|h| h.close_browser(1));
        }
        for surface in [&self.ui, &self.popup] {
            surface.host().inspect(|h| h.close_browser(1));
        }
        Ok(())
    }

    fn quit_when_done(&mut self) {
        if self.closing && self.alive == 0 {
            quit_message_loop();
        }
    }

    // ---- Theme and UI state ----

    fn engine(&self) -> omnibox::Engine {
        omnibox::engine(&self.store.setting("engine").ok().flatten().unwrap_or_default())
    }

    fn theme(&self) -> String {
        self.store.setting("theme").ok().flatten().unwrap_or_else(|| "system".into())
    }

    fn is_dark(&self) -> bool {
        match self.theme().as_str() {
            "dark" => true,
            "light" => false,
            _ => window::system_is_dark(),
        }
    }

    fn apply_theme(&mut self) {
        let dark = self.is_dark();
        window::set_dark(self.ui.hwnd, dark);
        window::set_dark(self.popup.hwnd, dark);
        if let Some(pages) = request_context_get_global_context() {
            pages.set_chrome_color_scheme(if dark { ColorVariant::DARK } else { ColorVariant::LIGHT }, 0);
        }
        self.popup.send(&json!({ "dark": dark }));
    }

    /// Sends the whole visible state to the UI, which draws only what changed.
    fn push(&self) {
        let active = self.tabs.active();
        let url = active.map_or("", |t| t.page.url.as_str());
        let tabs: Vec<_> = self
            .tabs
            .iter()
            .map(|(id, t)| json!({ "id": id, "title": t.page.title, "url": t.page.url, "icon": t.icon, "loading": t.loading }))
            .collect();
        self.ui.send(&json!({
            "state": {
                "tabs": tabs,
                "active": self.tabs.active_id(),
                "url": url,
                "loading": active.is_some_and(|t| t.loading),
                "back": active.is_some_and(|t| t.back),
                "forward": active.is_some_and(|t| t.forward),
                "bookmarked": self.store.is_bookmarked(url).unwrap_or(false),
                // Whether a web page covers the content area.
                "showing": self.sheet.is_none() && active.and_then(|t| t.view.as_ref()).is_some_and(|v| v.ready),
                "engine": self.engine(),
                "engines": omnibox::ENGINES,
                "theme": self.theme(),
                "dark": self.is_dark(),
                "maximized": window::is_maximized(self.ui.hwnd),
            }
        }));
        self.popup.send(&json!({ "dark": self.is_dark() }));
    }
}
