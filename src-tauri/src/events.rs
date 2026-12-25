use core_types::AppSettings;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

/// Broadcast to all windows whenever persisted application settings change.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct SettingsChangedEvent {
    pub settings: AppSettings,
}
