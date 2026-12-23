// Tauri shell entry point for the TetraMesh desktop app (Sections 24, 41).
//
// This is a thin launcher: all dashboard logic lives in the `tetramesh-desktop`
// crate (lib), which this binary drives. Keeping the shell minimal means the
// backend remains independently testable without a WebView toolchain.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tetramesh_desktop::tauri_commands::{commands, DesktopState};
use tetramesh_desktop::tray::TrayMenu;

fn main() {
    // The tray menu model is defined in pure Rust (Section 25.5); log the
    // intended items at startup. Creating the OS-level tray is done by the
    // Tauri shell below when the platform supports it.
    let tray = TrayMenu::default();
    let _tray_item_ids: Vec<&str> = tray.items.iter().map(|i| i.id.as_str()).collect();

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .manage(DesktopState::new())
        .invoke_handler(tauri::generate_handler![
            commands::initialize_tetramesh,
            commands::submit_job,
            commands::get_dashboard_state,
            commands::cancel_job,
            commands::get_pairing_payload,
            commands::pair_device,
            commands::connect_worker,
            commands::revoke_device,
        ])
        .run(tauri::generate_context!())
        .expect("error while running the TetraMesh desktop application");
}
