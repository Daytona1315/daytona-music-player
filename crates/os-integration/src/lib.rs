//! Platform integration layer for Daytona Music Player.
//!
//! Isolates Windows 10/11 DWM specifics behind cross-platform APIs so macOS and
//! Linux ports can plug in their own implementations without touching app logic.

use core_types::{AppResult, CornerStyle, Language, PlatformCapabilities, ResolvedTheme};

#[cfg(target_os = "windows")]
mod windows_platform;

/// Detects the default UI language from the active OS locale (`ru` or `en`).
#[must_use]
pub fn detect_system_language() -> Language {
    sys_locale::get_locale()
        .as_deref()
        .map(Language::from_locale_tag)
        .unwrap_or(Language::En)
}

/// Inspects the current OS and reports runtime window chrome capabilities.
#[must_use]
pub fn detect_platform_capabilities() -> PlatformCapabilities {
    #[cfg(target_os = "windows")]
    {
        windows_platform::detect_capabilities()
    }

    #[cfg(not(target_os = "windows"))]
    {
        PlatformCapabilities {
            os_name: std::env::consts::OS.to_owned(),
            os_build: None,
            supports_rounded_corners: false,
        }
    }
}

/// Applies native OS window chrome attributes (Windows 11 rounded/sharp corners and
/// immersive dark mode synchronization).
pub fn apply_window_chrome_attributes(
    raw_hwnd: isize,
    capabilities: &PlatformCapabilities,
    resolved_theme: Option<ResolvedTheme>,
    corner_style: CornerStyle,
) -> AppResult<()> {
    #[cfg(target_os = "windows")]
    {
        windows_platform::apply_dwm_attributes(raw_hwnd, capabilities, resolved_theme, corner_style)
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (raw_hwnd, capabilities, resolved_theme, corner_style);
        Ok(())
    }
}

/// Helper to build Windows capabilities from a build number (unit-testable on any host).
#[must_use]
pub fn capabilities_for_windows_build(build: u32) -> PlatformCapabilities {
    const WIN11_MIN_BUILD: u32 = 22_000;

    PlatformCapabilities {
        os_name: "windows".to_owned(),
        os_build: Some(build),
        supports_rounded_corners: build >= WIN11_MIN_BUILD,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_windows_builds_to_expected_capabilities() {
        let win10 = capabilities_for_windows_build(19_045);
        assert!(!win10.supports_rounded_corners);

        let win11 = capabilities_for_windows_build(26_300);
        assert!(win11.supports_rounded_corners);
    }
}
