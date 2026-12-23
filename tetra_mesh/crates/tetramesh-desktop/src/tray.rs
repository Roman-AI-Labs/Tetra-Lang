//! System tray integration (Section 41, `crates/tetramesh-desktop/src/tray.rs`).
//!
//! The architecture (Section 25.5 "Desktop Feature Parity") lists a tray icon as
//! a desktop feature on both Windows and Linux, with a menu for common actions.
//! This module defines the tray menu model in pure Rust so it can be unit-tested
//! and reused by the Tauri shell (`main.rs`) and, potentially, other front-ends.
//!
//! The actual OS tray is created by Tauri when the `tauri-app` feature is on;
//! the data structures here describe *what* the menu contains, keeping the
//! behaviour testable without a GUI.

use serde::{Deserialize, Serialize};

/// A tray menu item and its handler id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrayMenuItem {
    /// Stable id dispatched to the frontend when the item is clicked.
    pub id: String,
    /// User-facing label.
    pub label: String,
    /// Whether the item expands into a submenu (informational for the shell).
    pub has_submenu: bool,
}

/// The tray menu model (Section 25.5 tray icon).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrayMenu {
    pub items: Vec<TrayMenuItem>,
    /// Tooltip shown on hover, e.g. "TetraMesh — Idle".
    pub tooltip: String,
}

impl Default for TrayMenu {
    fn default() -> Self {
        Self {
            items: vec![
                TrayMenuItem {
                    id: "tray.open_dashboard".into(),
                    label: "Open PhaseLink Dashboard".into(),
                    has_submenu: false,
                },
                TrayMenuItem {
                    id: "tray.new_job".into(),
                    label: "New Job".into(),
                    has_submenu: false,
                },
                TrayMenuItem {
                    id: "tray.disconnect_all".into(),
                    label: "Disconnect All".into(),
                    has_submenu: false,
                },
                TrayMenuItem {
                    id: "tray.toggle_worker".into(),
                    label: "Toggle Worker Mode".into(),
                    has_submenu: false,
                },
                TrayMenuItem {
                    id: "tray.settings".into(),
                    label: "Settings".into(),
                    has_submenu: false,
                },
                TrayMenuItem {
                    id: "tray.quit".into(),
                    label: "Quit TetraMesh".into(),
                    has_submenu: false,
                },
            ],
            tooltip: "TetraMesh \u{2014} Idle".into(),
        }
    }
}

impl TrayMenu {
    /// Update the tooltip to reflect the current phase name (Section 28.4 header
    /// parity) and job activity.
    pub fn with_status(&self, phase_name: &str) -> Self {
        Self {
            items: self.items.clone(),
            tooltip: format!("TetraMesh \u{2014} {phase_name}"),
        }
    }

    /// Find a menu item by id.
    pub fn get(&self, id: &str) -> Option<&TrayMenuItem> {
        self.items.iter().find(|i| i.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_menu_has_core_actions() {
        let menu = TrayMenu::default();
        assert!(menu.get("tray.open_dashboard").is_some());
        assert!(menu.get("tray.quit").is_some());
        assert!(menu.get("tray.disconnect_all").is_some());
    }

    #[test]
    fn with_status_updates_tooltip() {
        let menu = TrayMenu::default().with_status("REMOTE_EXECUTION");
        assert!(menu.tooltip.contains("REMOTE_EXECUTION"));
    }

    #[test]
    fn menu_item_ids_are_unique() {
        let menu = TrayMenu::default();
        let mut ids: Vec<&str> = menu.items.iter().map(|i| i.id.as_str()).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), before);
    }
}
