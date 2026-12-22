# Architecture

Status: the first version runs (2026-12-20). See ROADMAP.md for what works.

## Decisions

| Question | Choice | Why |
| --- | --- | --- |
| CEF binding | [`cef`](https://crates.io/crates/cef) (tauri-apps/cef-rs), pinned exactly | 158.1.1 was published 2026-12-12 and tracks CEF stable. It has a `sandbox` feature, on by default. |
| Kurogane | Not used | 0.0.6-beta.1 with 60 downloads. Built for apps with an HTML frontend, and pinned to bindings versioned 154 while CEF stable is at 156/158. An extra layer that could delay security updates. Its packaging code is worth reading for the installer. |
| GPUI shell | Not used | The existing CEF adapter needs patched GPUI forks, defaults to `no_sandbox=1`, and says it is not production-ready. |
| Web pages | One windowed CEF browser per tab, in a child HWND | Native input, accessibility, video and GPU path. |
| Browser UI | One off-screen CEF browser (HTML/CSS) with transparent painting | See "Blur". |
| Window | Win32 through the `windows` crate | Full control of the title bar, snap layouts, DPI and DWM backdrop. |
| Storage | SQLite (`rusqlite`) | Bookmarks, history, sessions, settings. Chromium keeps its own cookies and cache. |

## Blur

CEF's header is explicit: a transparent background works only for **windowless** browsers. A windowed browser is forced
opaque. So a UI in a normal CEF window can never show a Windows backdrop through it. The layers are:

    Web page            child HWND, opaque
    Browser UI          off-screen CEF -> D3D11 shared texture -> DirectComposition, premultiplied alpha
    Backdrop            DWM Mica or Acrylic (DWMWA_SYSTEMBACKDROP_TYPE)

- Windows does the blur, so AUREL runs no full-screen blur of its own.
- CSS `backdrop-filter` cannot blur a web page, because the page is in another window. Menus and suggestions that overlap
  a page therefore get their own small borderless window with an Acrylic backdrop, which blurs whatever is behind it.
- `OnAcceleratedPaint` textures go back to a pool after the callback, so each frame must be copied before returning.

**Not finished:** screen readers cannot read the browser UI, because off-screen CEF hands accessibility to the host and AUREL
does not do that yet. IME text is accepted, but the candidate window is not placed at the caret. Web pages are not affected.

## Chrome style or Alloy style

The UI is Alloy style, as off-screen browsers always are. Pages use Chrome style in a child window, for Chromium's own error
pages, PDF viewer and permission prompts. Two behaviours to know, both found by testing:

- `DoClose` is not called for these pages. When one closes, CEF calls `OnBeforeClose` and posts `WM_CLOSE` to the *main* window.
  AUREL counts those and ignores them. Alt+F4 and the taskbar arrive as `SC_CLOSE` and do close the window.
- A page asks for keyboard focus when it finishes loading. AUREL refuses while the UI has the keyboard.

Extensions: CEF exposes only part of what Chrome does. Extension support is **not** promised until real extensions are
tested. Chrome Web Store install, Google sync and Widevine are outside the plan.

## Sheets and popups

The UI layer is below web pages. Small things that must cover a page (menu, suggestions, engine picker) are popup windows. Large ones
(history, bookmarks, clear data, settings) are sheets in the UI, and the page is hidden while one is open.

## Adding a search engine

Add it to `ENGINES` in `aurel-core/src/omnibox.rs`, put its logo in `ui/engines`, and serve the logo in `ui_server.rs`. A test fails if
the logo is missing.

## Security rules

- The Chromium sandbox stays on. On Windows this means building AUREL as a DLL started by CEF's `bootstrap.exe`,
  as the cef-rs `cefsimple` example does.
- The UI is served from `https://aurel.internal`, which exists only in the UI's own request context. Pages use another context, so they
  cannot reach it or send commands.
- Commands from the UI are a fixed enum, checked in Rust. URLs are parsed in Rust, never trusted from the UI.
- Update within days of a CEF stable release: an old engine is the biggest risk a browser like this carries.

## Crates

Start with two and split when a second consumer or a slow build gives a reason:

- `aurel-core`: tabs, workspaces, omnibox parsing, storage. No CEF or Win32, so it is tested without a browser.
- `aurel`: window, compositor, CEF handlers, UI bridge. CEF and Win32 callbacks never change state. They queue an `Event`, and `App`
  handles events one at a time, so a callback in the middle of an operation cannot corrupt it.

The fourteen crates in the brief become modules inside these two, with the same boundaries.
