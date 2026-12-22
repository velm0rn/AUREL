//! Callbacks from CEF and Win32 arrive at any moment, including inside a call AUREL is making.
//! They only queue an `Event`; `App` handles events one at a time from the message loop.
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    sync::{
        Mutex,
        atomic::{AtomicIsize, Ordering},
    },
};
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

pub const WM_EVENT: u32 = WM_APP + 1;

pub enum Event {
    Command(Command),
    Address { tab: u32, url: String },
    Title { tab: u32, title: String },
    Icon { tab: u32, url: String },
    Loading { tab: u32, loading: bool, back: bool, forward: bool },
    /// CEF has released the browser, after the page agreed to close.
    Closed { tab: Option<u32> },
    Open { url: String, background: bool },
    PageFocused,
    Fullscreen(bool),
    UiLoaded,
    /// Chromium has finished clearing cookies or cache.
    Cleared,
    Resized,
    /// The popup is sliding in.
    Tick,
    ThemeChanged,
    Deactivated,
    CloseWindow,
    /// A bare `WM_CLOSE`: from CEF after a page closes, or from another program asking AUREL to quit.
    CloseMessage,
}

/// Requests from the browser UI and from keyboard shortcuts.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
pub enum Command {
    NewTab,
    CloseTab { id: Option<u32> },
    SelectTab { id: u32 },
    SelectNth { n: usize },
    StepTab { by: isize },
    MoveTab { id: u32, to: usize },
    ReopenTab,
    Navigate { input: String },
    Back,
    Forward,
    Reload,
    Stop,
    Bookmark,
    Zoom { step: i32 },
    Print,
    DevTools,
    FocusAddress,
    /// Opens a popup at a position in UI pixels.
    Popup {
        kind: PopupKind,
        x: i32,
        y: i32,
        w: i32,
        #[serde(default)]
        query: String,
    },
    /// The popup page has measured its content.
    PopupHeight { h: i32 },
    PopupSelect { index: i32 },
    PopupClose,
    /// Space the UI needs around the page, in UI pixels.
    Layout { top: i32, left: i32, right: i32, bottom: i32 },
    /// Opens a full panel in place of the page, or closes it.
    Sheet { name: Option<SheetName> },
    Engine { id: String },
    RemoveVisit { url: String },
    RemoveBookmark { url: String },
    Theme { value: String },
    ClearData { history: bool, cookies: bool, cache: bool },
    Minimize,
    Maximize,
    CloseWindow,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PopupKind {
    Suggest,
    Menu,
    Engine,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SheetName {
    History,
    Bookmarks,
    Clear,
    Settings,
}

static QUEUE: Mutex<VecDeque<Event>> = Mutex::new(VecDeque::new());
static TARGET: AtomicIsize = AtomicIsize::new(0);

/// Sets the window that is told about new events.
pub fn set_target(hwnd: HWND) {
    TARGET.store(hwnd.0 as isize, Ordering::Release);
}

/// Queues an event. Safe from any thread.
pub fn post(event: Event) {
    QUEUE.lock().unwrap().push_back(event);
    let hwnd = HWND(TARGET.load(Ordering::Acquire) as _);
    if !hwnd.is_invalid() {
        // Fails only while the window is being destroyed, when events no longer matter.
        let _ = unsafe { PostMessageW(Some(hwnd), WM_EVENT, WPARAM(0), LPARAM(0)) };
    }
}

pub fn next() -> Option<Event> {
    QUEUE.lock().unwrap().pop_front()
}

/// Maps a key press to a command. Shared by the UI and web pages so both behave the same.
pub fn shortcut(vk: u32, ctrl: bool, shift: bool, alt: bool) -> Option<Command> {
    use Command::*;
    let key = char::from_u32(vk).unwrap_or('\0');
    Some(match (ctrl, shift, alt, key, vk) {
        (true, false, false, 'T', _) => NewTab,
        (true, true, false, 'T', _) => ReopenTab,
        (true, false, false, 'W', _) => CloseTab { id: None },
        (true, false, false, 'L', _) | (false, false, true, 'D', _) => FocusAddress,
        (true, _, false, 'R', _) | (false, false, false, _, 0x74) => Reload, // F5
        (true, false, false, 'D', _) => Bookmark,
        (true, false, false, 'P', _) => Print,
        (true, true, false, 'I', _) | (false, false, false, _, 0x7B) => DevTools, // F12
        (true, _, false, _, 0x09) => StepTab { by: if shift { -1 } else { 1 } },
        (true, false, false, '1'..='8', _) => SelectNth { n: (vk - 0x31) as usize },
        (true, false, false, '9', _) => SelectNth { n: usize::MAX },
        (true, _, false, _, 0xBB | 0x6B) => Zoom { step: 1 },
        (true, _, false, _, 0xBD | 0x6D) => Zoom { step: -1 },
        (true, false, false, '0', _) | (true, false, false, _, 0x60) => Zoom { step: 0 },
        (false, false, true, _, 0x25) => Back,
        (false, false, true, _, 0x27) => Forward,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_do_not_swallow_typing() {
        assert_eq!(shortcut('T' as u32, true, false, false), Some(Command::NewTab));
        assert_eq!(shortcut('T' as u32, true, true, false), Some(Command::ReopenTab));
        assert_eq!(shortcut('T' as u32, false, false, false), None);
        // AltGr arrives as Ctrl+Alt and types characters on many layouts.
        for vk in 0..=255 {
            assert_eq!(shortcut(vk, true, false, true), None, "AltGr + {vk:#x}");
        }
    }

    #[test]
    fn ui_commands_parse() {
        let parse = |s: &str| serde_json::from_str::<Command>(s);
        assert_eq!(parse(r#"{"cmd":"selectTab","id":3}"#).unwrap(), Command::SelectTab { id: 3 });
        assert!(parse(r#"{"cmd":"popup","kind":"menu","x":1,"y":2,"w":3}"#).is_ok());
        assert!(parse(r#"{"cmd":"runProgram"}"#).is_err());
    }
}
