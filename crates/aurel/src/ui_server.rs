//! Serves the browser UI and receives its commands.
//!
//! Registered only on the UI's private request context. Web pages use another context, where
//! `https://aurel.internal` does not resolve, so they cannot reach commands.
use crate::event::{Command, Event, post};
use cef::*;
use std::cell::Cell;

pub const ORIGIN: &str = "https://aurel.internal";
const CSP: &str = "default-src 'self'; img-src 'self' https: http: data:; style-src 'self' 'unsafe-inline'; frame-src 'none'; base-uri 'none'";

fn asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    macro_rules! file {
        ($mime:literal, $path:literal) => {
            Some(($mime, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/", $path)).as_slice()))
        };
    }
    match path {
        "/" => file!("text/html", "ui/index.html"),
        "/popup" => file!("text/html", "ui/popup.html"),
        "/app.css" => file!("text/css", "ui/app.css"),
        "/app.js" => file!("text/javascript", "ui/app.js"),
        "/popup.js" => file!("text/javascript", "ui/popup.js"),
        "/sheets.js" => file!("text/javascript", "ui/sheets.js"),
        "/shared.js" => file!("text/javascript", "ui/shared.js"),
        "/tokens.css" => file!("text/css", "../../assets/themes/tokens.css"),
        "/logo.svg" => file!("image/svg+xml", "../../assets/logo.svg"),
        "/engines/google" => file!("image/svg+xml", "ui/engines/google.svg"),
        "/engines/bing" => file!("image/png", "ui/engines/bing.png"),
        "/engines/duckduckgo" => file!("image/png", "ui/engines/duckduckgo.png"),
        "/engines/brave" => file!("image/svg+xml", "ui/engines/brave.svg"),
        "/engines/ecosia" => file!("image/png", "ui/engines/ecosia.png"),
        _ => None,
    }
}

#[cfg(test)]
#[test]
fn every_engine_has_a_logo() {
    for e in aurel_core::omnibox::ENGINES {
        assert!(asset(&format!("/engines/{}", e.id)).is_some(), "{}", e.id);
    }
}

fn body(request: &Request) -> Vec<u8> {
    let Some(post) = request.post_data() else { return Vec::new() };
    let mut parts = vec![None; post.element_count()];
    post.elements(Some(&mut parts));
    let mut all = Vec::new();
    for part in parts.into_iter().flatten() {
        let mut bytes = vec![0; part.bytes_count()];
        let n = part.bytes(bytes.len(), bytes.as_mut_ptr());
        all.extend_from_slice(&bytes[..n]);
    }
    all
}

wrap_scheme_handler_factory! {
    pub struct UiFactory;

    impl SchemeHandlerFactory {
        fn create(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _scheme: Option<&CefString>,
            request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            let request = request?;
            let url = CefString::from(&request.url()).to_string();
            let path = url.strip_prefix(ORIGIN).unwrap_or_default();
            let method = CefString::from(&request.method()).to_string();
            let (status, mime, data): (_, _, &'static [u8]) = if path == "/cmd" && method == "POST" {
                match serde_json::from_slice::<Command>(&body(request)) {
                    Ok(command) => {
                        post(Event::Command(command));
                        (200, "text/plain", b"")
                    }
                    Err(e) => {
                        crate::log(&format!("rejected UI command: {e}"));
                        (400, "text/plain", b"")
                    }
                }
            } else if let Some((mime, data)) = asset(path) {
                (200, mime, data)
            } else {
                (404, "text/plain", b"")
            };
            Some(UiResource::new(status, mime, data, Cell::new(0)))
        }
    }
}

wrap_resource_handler! {
    struct UiResource {
        status: i32,
        mime: &'static str,
        data: &'static [u8],
        offset: Cell<usize>,
    }

    impl ResourceHandler {
        fn open(
            &self,
            _request: Option<&mut Request>,
            handle: Option<&mut i32>,
            _callback: Option<&mut Callback>,
        ) -> i32 {
            if let Some(handle) = handle {
                *handle = 1;
            }
            1
        }

        fn response_headers(
            &self,
            response: Option<&mut Response>,
            length: Option<&mut i64>,
            _redirect: Option<&mut CefString>,
        ) {
            if let Some(r) = response {
                r.set_status(self.status);
                r.set_mime_type(Some(&self.mime.into()));
                r.set_charset(Some(&"utf-8".into()));
                r.set_header_by_name(Some(&"Content-Security-Policy".into()), Some(&CSP.into()), 1);
                r.set_header_by_name(Some(&"Cache-Control".into()), Some(&"no-store".into()), 1);
            }
            if let Some(length) = length {
                *length = self.data.len() as i64;
            }
        }

        fn read(
            &self,
            out: *mut u8,
            capacity: i32,
            read: Option<&mut i32>,
            _callback: Option<&mut ResourceReadCallback>,
        ) -> i32 {
            let rest = &self.data[self.offset.get()..];
            let n = rest.len().min(capacity as usize);
            // SAFETY: CEF provides `capacity` writable bytes at `out`.
            unsafe { std::ptr::copy_nonoverlapping(rest.as_ptr(), out, n) };
            self.offset.set(self.offset.get() + n);
            if let Some(read) = read {
                *read = n as i32;
            }
            (n > 0) as i32
        }
    }
}
