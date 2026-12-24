//! System tray integration (Section 41, `crates/tetramesh-desktop/src/tray.rs`).
//!
//! The architecture (Section 25.5 "Desktop Feature Parity") lists a tray icon as
//! a desktop feature on both Windows and Linux, with a menu for common actions.
//! This module defines the tray menu model in pure Rust so it can be unit-tested
//! and reused by the Tauri shell (`main.rs`) and other front-ends.
//!
//! The model is optional: front-ends that cannot create an OS tray (for example
//! the browser-based local launcher) can ignore it without changing behaviour.
//! It does not create or touch any other application's tray icon.

use serde::{Deserialize, Serialize};

/// Live status shown by the optional TetraMesh tray indicator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrayStatus {
    /// Whether Auto-Boost & Share is enabled (false = Pause Sharing active).
    pub sharing_enabled: bool,
    /// Number of currently connected trusted workers.
    pub connected_workers: u32,
    /// Number of active distributed (remote) jobs.
    pub active_remote_jobs: u32,
    /// Human-readable connection status (e.g. `"Connected"` / `"No workers"`).
    pub connection_status: String,
}

impl Default for TrayStatus {
    fn default() -> Self {
        Self {
            sharing_enabled: true,
            connected_workers: 0,
            active_remote_jobs: 0,
            connection_status: "No workers connected".into(),
        }
    }
}

/// A tray menu item and its handler id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrayMenuItem {
    /// Stable id dispatched to the frontend when the item is clicked.
    pub id: String,
    /// User-facing label.
    pub label: String,
    /// Whether the item expands into a submenu (informational for the shell).
    pub has_submenu: bool,
    /// Whether the item is currently actionable.
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_enabled() -> bool {
    true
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
        Self::from_status(&TrayStatus::default())
    }
}

impl TrayMenu {
    /// Build the optional tray indicator for the current sharing/worker state.
    /// Displays sharing state, connected worker count, active remote jobs, and
    /// connection status, with quick actions for Open TetraMesh, Pause Sharing,
    /// and Resume Sharing.
    pub fn from_status(status: &TrayStatus) -> Self {
        let sharing_label = if status.sharing_enabled {
            "Sharing: ON"
        } else {
            "Sharing: PAUSED"
        };
        let items = vec![
            TrayMenuItem {
                id: "tray.status_sharing".into(),
                label: sharing_label.into(),
                has_submenu: false,
                enabled: false,
            },
            TrayMenuItem {
                id: "tray.status_workers".into(),
                label: format!("Connected workers: {}", status.connected_workers),
                has_submenu: false,
                enabled: false,
            },
            TrayMenuItem {
                id: "tray.status_jobs".into(),
                label: format!("Active remote jobs: {}", status.active_remote_jobs),
                has_submenu: false,
                enabled: false,
            },
            TrayMenuItem {
                id: "tray.status_connection".into(),
                label: format!("Connection: {}", status.connection_status),
                has_submenu: false,
                enabled: false,
            },
            TrayMenuItem {
                id: "tray.open_dashboard".into(),
                label: "Open TetraMesh".into(),
                has_submenu: false,
                enabled: true,
            },
            TrayMenuItem {
                id: "tray.pause_sharing".into(),
                label: "Pause Sharing".into(),
                has_submenu: false,
                enabled: status.sharing_enabled,
            },
            TrayMenuItem {
                id: "tray.resume_sharing".into(),
                label: "Resume Sharing".into(),
                has_submenu: false,
                enabled: !status.sharing_enabled,
            },
            TrayMenuItem {
                id: "tray.new_job".into(),
                label: "New Job".into(),
                has_submenu: false,
                enabled: true,
            },
            TrayMenuItem {
                id: "tray.disconnect_all".into(),
                label: "Disconnect All".into(),
                has_submenu: false,
                enabled: status.connected_workers > 0,
            },
            TrayMenuItem {
                id: "tray.toggle_worker".into(),
                label: "Toggle Worker Mode".into(),
                has_submenu: false,
                enabled: true,
            },
            TrayMenuItem {
                id: "tray.settings".into(),
                label: "Settings".into(),
                has_submenu: false,
                enabled: true,
            },
            TrayMenuItem {
                id: "tray.quit".into(),
                label: "Quit TetraMesh".into(),
                has_submenu: false,
                enabled: true,
            },
        ];
        let tooltip = format!(
            "TetraMesh \u{2014} {} \u{00b7} {} worker{} \u{00b7} {} remote job{} \u{00b7} {}",
            sharing_label,
            status.connected_workers,
            if status.connected_workers == 1 { "" } else { "s" },
            status.active_remote_jobs,
            if status.active_remote_jobs == 1 { "" } else { "s" },
            status.connection_status,
        );
        Self { items, tooltip }
    }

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
        assert!(menu.get("tray.pause_sharing").is_some());
        assert!(menu.get("tray.resume_sharing").is_some());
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

    #[test]
    fn tray_status_displays_sharing_workers_jobs_and_connection() {
        let status = TrayStatus {
            sharing_enabled: false,
            connected_workers: 2,
            active_remote_jobs: 1,
            connection_status: "Connected".into(),
        };
        let menu = TrayMenu::from_status(&status);
        assert!(menu.tooltip.contains("PAUSED"));
        assert!(menu.tooltip.contains("2 workers"));
        assert!(menu.tooltip.contains("1 remote job"));
        assert!(menu.tooltip.contains("Connected"));
        assert_eq!(menu.get("tray.status_sharing").unwrap().label, "Sharing: PAUSED");
        assert_eq!(menu.get("tray.status_workers").unwrap().label, "Connected workers: 2");
        assert_eq!(menu.get("tray.status_jobs").unwrap().label, "Active remote jobs: 1");
        assert!(!menu.get("tray.pause_sharing").unwrap().enabled);
        assert!(menu.get("tray.resume_sharing").unwrap().enabled);
        assert!(menu.get("tray.disconnect_all").unwrap().enabled);
    }

    #[test]
    fn enabled_sharing_offers_pause_action() {
        let status = TrayStatus::default();
        let menu = TrayMenu::from_status(&status);
        assert!(menu.get("tray.pause_sharing").unwrap().enabled);
        assert!(!menu.get("tray.resume_sharing").unwrap().enabled);
        assert!(!menu.get("tray.disconnect_all").unwrap().enabled);
        assert!(menu.tooltip.contains("Sharing: ON"));
    }
}
