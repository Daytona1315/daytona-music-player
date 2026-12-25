use core_types::{AppError, AppResult};
use tauri::{AppHandle, Manager};

/// Reveals and focuses the main window once the frontend has rendered its first frame,
/// avoiding any WebView2 white flash on startup.
#[tauri::command]
pub fn show_main_window(app: AppHandle) -> AppResult<()> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| AppError::Window {
            message: "Main window not found".to_owned(),
        })?;

    window.show().map_err(|err| AppError::Window {
        message: format!("Failed to show main window: {err}"),
    })?;

    let _ = window.set_focus();
    Ok(())
}
