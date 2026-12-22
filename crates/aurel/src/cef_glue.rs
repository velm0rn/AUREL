//! CEF handlers. They translate callbacks into events and hold no browser state.
use crate::{
    app,
    event::{Command, Event, post, shortcut},
    surface::{Surface, key_down},
    window,
};
use cef::*;
use std::rc::Rc;
use windows::Win32::{
    Foundation::{HANDLE, POINT, RECT},
    Graphics::Gdi::ClientToScreen,
    UI::{
        Input::KeyboardAndMouse::{VK_CONTROL, VK_MENU, VK_SHIFT},
        WindowsAndMessaging::{HCURSOR, SetCursor},
    },
};

fn text(s: Option<&CefString>) -> String {
    s.map(CefString::to_string).unwrap_or_default()
}

wrap_app! {
    pub struct AurelApp;

    impl App {
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(ProcessHandler::new())
        }
    }
}

wrap_browser_process_handler! {
    struct ProcessHandler;

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            if let Err(e) = app::start() {
                window::fatal(&format!("AUREL could not start.\n\n{e}"));
                quit_message_loop();
            }
        }

        fn on_already_running_app_relaunch(&self, _cmd: Option<&mut CommandLine>, _dir: Option<&CefString>) -> i32 {
            post(Event::Command(Command::NewTab));
            1
        }
    }
}

// ---- Web pages ----

wrap_client! {
    pub struct PageClient {
        tab: u32,
    }

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(PageDisplay::new(self.tab))
        }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(PageLife::new(self.tab))
        }
        fn load_handler(&self) -> Option<LoadHandler> {
            Some(PageLoad::new(self.tab))
        }
        fn keyboard_handler(&self) -> Option<KeyboardHandler> {
            Some(PageKeys::new())
        }
        fn focus_handler(&self) -> Option<FocusHandler> {
            Some(PageFocus::new())
        }
    }
}

wrap_display_handler! {
    struct PageDisplay {
        tab: u32,
    }

    impl DisplayHandler {
        fn on_address_change(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            if frame.is_some_and(|f| f.is_main() != 0) {
                post(Event::Address { tab: self.tab, url: text(url) });
            }
        }

        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            post(Event::Title { tab: self.tab, title: text(title) });
        }

        fn on_favicon_urlchange(&self, _browser: Option<&mut Browser>, icons: Option<&mut CefStringList>) {
            // Taken, not cloned: a cloned CefStringList reads as empty.
            let first = icons.and_then(|list| std::mem::take(list).into_iter().next());
            post(Event::Icon { tab: self.tab, url: first.unwrap_or_default() });
        }

        fn on_fullscreen_mode_change(&self, _browser: Option<&mut Browser>, fullscreen: i32) {
            post(Event::Fullscreen(fullscreen != 0));
        }
    }
}

wrap_life_span_handler! {
    struct PageLife {
        tab: u32,
    }

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: i32,
            target_url: Option<&CefString>,
            _name: Option<&CefString>,
            disposition: WindowOpenDisposition,
            user_gesture: i32,
            _features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra: Option<&mut Option<DictionaryValue>>,
            _no_js: Option<&mut i32>,
        ) -> i32 {
            if user_gesture == 0 {
                return 1; // popup blocker
            }
            if disposition == WindowOpenDisposition::NEW_POPUP {
                // Sign-in windows talk to the page that opened them, so they stay real windows.
                if let Some(client) = client {
                    *client = Some(PopupWindowClient::new());
                }
                return 0;
            }
            post(Event::Open {
                url: text(target_url),
                background: disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB,
            });
            1
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            post(Event::Closed { tab: Some(self.tab) });
        }
    }
}

wrap_client! {
    struct PopupWindowClient;

    impl Client {}
}

wrap_load_handler! {
    struct PageLoad {
        tab: u32,
    }

    impl LoadHandler {
        fn on_loading_state_change(&self, _browser: Option<&mut Browser>, loading: i32, back: i32, forward: i32) {
            post(Event::Loading { tab: self.tab, loading: loading != 0, back: back != 0, forward: forward != 0 });
        }
    }
}

wrap_keyboard_handler! {
    struct PageKeys;

    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            _browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut sys::MSG>,
            _is_shortcut: Option<&mut i32>,
        ) -> i32 {
            let Some(event) = event.filter(|e| e.type_ == KeyEventType::RAWKEYDOWN) else { return 0 };
            let (ctrl, shift, alt) = (key_down(VK_CONTROL), key_down(VK_SHIFT), key_down(VK_MENU));
            match shortcut(event.windows_key_code as u32, ctrl, shift, alt) {
                Some(command) => {
                    post(Event::Command(command));
                    1
                }
                None => 0,
            }
        }
    }
}

wrap_focus_handler! {
    struct PageFocus;

    impl FocusHandler {
        fn on_set_focus(&self, _browser: Option<&mut Browser>, source: FocusSource) -> i32 {
            // A page that finishes loading must not take the keyboard from someone typing an address.
            (source == FocusSource::NAVIGATION && window::ui_has_focus()) as i32
        }

        fn on_got_focus(&self, _browser: Option<&mut Browser>) {
            post(Event::PageFocused);
        }
    }
}

wrap_completion_callback! {
    pub struct CacheCleared;

    impl CompletionCallback {
        fn on_complete(&self) {
            post(Event::Cleared);
        }
    }
}

wrap_delete_cookies_callback! {
    pub struct CookiesCleared;

    impl DeleteCookiesCallback {
        fn on_complete(&self, _deleted: i32) {
            post(Event::Cleared);
        }
    }
}

// ---- Browser UI ----

wrap_client! {
    pub struct UiClient {
        surface: Rc<Surface>,
    }

    impl Client {
        fn render_handler(&self) -> Option<RenderHandler> {
            Some(UiRender::new(self.surface.clone()))
        }
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(UiDisplay::new())
        }
        fn drag_handler(&self) -> Option<DragHandler> {
            Some(UiDrag::new(self.surface.clone()))
        }
        fn load_handler(&self) -> Option<LoadHandler> {
            Some(UiLoad::new())
        }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(UiLife::new())
        }
    }
}

wrap_render_handler! {
    struct UiRender {
        surface: Rc<Surface>,
    }

    impl RenderHandler {
        fn view_rect(&self, _browser: Option<&mut Browser>, rect: Option<&mut Rect>) {
            if let Some(rect) = rect {
                let (width, height) = self.surface.view_size();
                *rect = Rect { x: 0, y: 0, width, height };
            }
        }

        fn screen_info(&self, _browser: Option<&mut Browser>, info: Option<&mut ScreenInfo>) -> i32 {
            let Some(info) = info else { return 0 };
            let (width, height) = self.surface.view_size();
            info.device_scale_factor = self.surface.scale();
            info.rect = Rect { x: 0, y: 0, width, height };
            info.available_rect = info.rect.clone();
            1
        }

        fn screen_point(
            &self,
            _browser: Option<&mut Browser>,
            x: i32,
            y: i32,
            screen_x: Option<&mut i32>,
            screen_y: Option<&mut i32>,
        ) -> i32 {
            let scale = self.surface.scale();
            let mut p = POINT { x: (x as f32 * scale) as i32, y: (y as f32 * scale) as i32 };
            let ok = unsafe { ClientToScreen(self.surface.hwnd, &mut p) }.as_bool();
            if let (Some(sx), Some(sy)) = (screen_x, screen_y) {
                (*sx, *sy) = (p.x, p.y);
            }
            ok as i32
        }

        fn on_accelerated_paint(
            &self,
            _browser: Option<&mut Browser>,
            kind: PaintElementType,
            _dirty: Option<&[Rect]>,
            info: Option<&AcceleratedPaintInfo>,
        ) {
            // The UI has no <select>, the only thing that paints as a separate popup element.
            if let Some(info) = info.filter(|_| kind == PaintElementType::VIEW) {
                self.surface.paint(HANDLE(info.shared_texture_handle as _));
            }
        }
    }
}

wrap_display_handler! {
    struct UiDisplay;

    impl DisplayHandler {
        fn on_cursor_change(
            &self,
            _browser: Option<&mut Browser>,
            cursor: sys::HCURSOR,
            _kind: CursorType,
            _custom: Option<&CursorInfo>,
        ) -> i32 {
            let cursor = HCURSOR(cursor as _);
            window::set_ui_cursor(cursor);
            unsafe { SetCursor(Some(cursor)) };
            1
        }

        fn on_console_message(
            &self,
            _browser: Option<&mut Browser>,
            _level: LogSeverity,
            message: Option<&CefString>,
            source: Option<&CefString>,
            line: i32,
        ) -> i32 {
            crate::log(&format!("UI: {} ({}:{line})", text(message), text(source)));
            0
        }
    }
}

wrap_drag_handler! {
    struct UiDrag {
        surface: Rc<Surface>,
    }

    impl DragHandler {
        fn on_draggable_regions_changed(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            regions: Option<&[DraggableRegion]>,
        ) {
            *self.surface.regions.borrow_mut() = regions
                .unwrap_or_default()
                .iter()
                .map(|r| {
                    let b = &r.bounds;
                    (RECT { left: b.x, top: b.y, right: b.x + b.width, bottom: b.y + b.height }, r.draggable != 0)
                })
                .collect();
        }
    }
}

wrap_load_handler! {
    struct UiLoad;

    impl LoadHandler {
        fn on_load_end(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _status: i32) {
            post(Event::UiLoaded);
        }
    }
}

wrap_life_span_handler! {
    struct UiLife;

    impl LifeSpanHandler {
        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            post(Event::Closed { tab: None });
        }
    }
}
