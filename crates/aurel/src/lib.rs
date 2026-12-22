//! AUREL: window, compositor and CEF integration. Browser logic is in `aurel-core`.
mod app;
mod cef_glue;
mod event;
mod surface;
mod ui_server;
mod window;

use cef::{args::Args, *};
use std::path::{Path, PathBuf};

/// Profile folder: `%LOCALAPPDATA%\AUREL`, or `AUREL_DATA` for a separate test profile.
fn data_dir() -> PathBuf {
    std::env::var_os("AUREL_DATA").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA is always set on Windows")).join("AUREL")
    })
}

/// Adds a line to `aurel.log` in the data folder. CEF's launcher has no console to print to.
fn log(message: &str) {
    use std::io::Write;
    static FILE: std::sync::LazyLock<Option<std::fs::File>> =
        std::sync::LazyLock::new(|| std::fs::File::create(data_dir().join("aurel.log")).ok());
    if let Some(mut file) = FILE.as_ref() {
        let _ = writeln!(file, "{message}"); // nowhere left to report a failure
    }
}

/// Called by CEF's `bootstrap.exe` (shipped as `aurel.exe`), in every process.
#[unsafe(no_mangle)]
unsafe extern "C" fn RunWinMain(
    instance: sys::HINSTANCE,
    _command_line: *const u8,
    _command_show: i32,
    sandbox_info: *mut u8,
) -> i32 {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let args = Args::from(MainArgs { instance });
    let code = execute_process(Some(args.as_main_args()), None, sandbox_info);
    if code >= 0 {
        return code; // renderer, GPU or utility process
    }

    let root = data_dir();
    let profile = root.join("Default");
    if let Err(e) = std::fs::create_dir_all(&profile) {
        window::fatal(&format!("AUREL cannot create its data folder {}.\n\n{e}", profile.display()));
        return 1;
    }
    let path = |p: &Path| CefString::from(p.to_string_lossy().as_ref());
    let settings = Settings {
        windowless_rendering_enabled: 1,
        root_cache_path: path(&root),
        cache_path: path(&profile),
        log_file: path(&root.join("cef.log")),
        log_severity: LogSeverity::WARNING,
        ..Default::default()
    };
    let mut app = cef_glue::AurelApp::new();
    if initialize(Some(args.as_main_args()), Some(&settings), Some(&mut app), sandbox_info) != 1 {
        return get_exit_code(); // also the normal path when AUREL is already running
    }
    run_message_loop();
    app::drop_app();
    shutdown();
    0
}
