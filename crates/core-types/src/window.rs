use serde::{Deserialize, Serialize};
use specta::Type;

use crate::settings::AppSettings;

/// Concrete light/dark polarity resolved from the active palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ResolvedTheme {
    Dark,
    Light,
}

/// Host platform runtime metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PlatformCapabilities {
    pub os_name: String,
    pub os_build: Option<u32>,
    pub supports_rounded_corners: bool,
}

/// Initial state payload fetched once on UI startup to prevent IPC waterfalls.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct AppBootstrap {
    pub settings: AppSettings,
    pub capabilities: PlatformCapabilities,
    pub app_version: String,
}
