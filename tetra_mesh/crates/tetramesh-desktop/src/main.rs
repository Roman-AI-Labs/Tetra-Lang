//! TetraMesh desktop entrypoint (Sections 24.1, 24.3).
//!
//! This binary is only built when the `tauri-app` feature is enabled, because
//! the Tauri shell requires platform WebView system libraries (WebView2 on
//! Windows, webkit2gtk on Linux). The dashboard backend it drives is pure Rust
//! and lives in the library crate, so all backend logic is testable without the
//! GUI toolchain.
//!
//! Build: `cargo build -p tetramesh-desktop --features tauri-app --bin tetramesh-desktop`
//! Bundle: `cd desktop && cargo tauri build` (per Section 40.4).

#![cfg(feature = "tauri-app")]

use tetramesh_desktop::tauri_commands::{commands, telemetry_poll_loop, DesktopState};

fn main() {
    let state = DesktopState::new();
    let poll_state = state.clone();
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .manage(state)
        .setup(move |_app| {
            tauri::async_runtime::spawn(telemetry_poll_loop(poll_state));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::initialize_tetramesh,
            commands::submit_job,
            commands::get_dashboard_state,
            commands::cancel_job,
        ])
        .run(tauri::generate_context!())
        .expect("error while running TetraMesh desktop application");
}
