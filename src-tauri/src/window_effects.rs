use core_types::{
    AppError, AppResult, CornerStyle, PaletteSetting, PlatformCapabilities, ResolvedTheme,
};
use tauri::{Theme, WebviewWindow};

/// Synchronizes native window polarity and Windows 11 frameless corner preference
/// (`Rounded` vs `Sharp`) without any DWM transparency/glass backdrop.
pub fn apply_window_appearance(
    window: &WebviewWindow,
    palette: &PaletteSetting,
    corner_style: CornerStyle,
    capabilities: &PlatformCapabilities,
) -> AppResult<()> {
    let is_dark = palette.is_dark();
    let tauri_theme = if is_dark { Theme::Dark } else { Theme::Light };
    let resolved_theme = if is_dark {
        ResolvedTheme::Dark
    } else {
        ResolvedTheme::Light
    };

    window
        .set_theme(Some(tauri_theme))
        .map_err(|err| AppError::Window {
            message: format!("Failed to update window theme: {err}"),
        })?;

    let _ = window.set_effects(None);

    #[cfg(target_os = "windows")]
    {
        if let Ok(hwnd) = window.hwnd() {
            let _ = os_integration::apply_window_chrome_attributes(
                hwnd.0 as isize,
                capabilities,
                Some(resolved_theme),
                corner_style,
            );
        }
    }

    #[cfg(not(target_os = "windows"))]
    let _ = (capabilities, resolved_theme, corner_style);

    Ok(())
}
