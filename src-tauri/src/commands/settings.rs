use core_types::{AppBootstrap, AppError, AppResult, AppSettingsPatch};
use tauri::{AppHandle, Manager, State};
use tauri_specta::Event;

use crate::events::SettingsChangedEvent;
use crate::state::AppState;
use crate::window_effects::apply_window_appearance;

/// Returns the complete initial application state in a single round-trip.
#[tauri::command]
pub fn get_app_bootstrap(state: State<'_, AppState>) -> AppResult<AppBootstrap> {
    let settings = state.settings()?;
    let capabilities = state.capabilities().clone();

    Ok(AppBootstrap {
        settings,
        capabilities,
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
    })
}

/// Applies a partial settings update, persists it atomically, updates native window
/// appearance, and broadcasts `SettingsChangedEvent` to all windows.
#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: AppSettingsPatch,
) -> AppResult<SettingsChangedEvent> {
    let updated = state.update_settings(patch)?;
    let capabilities = state.capabilities();

    if let Some(window) = app.get_webview_window("main") {
        apply_window_appearance(&window, &updated.palette, updated.corner_style, capabilities)?;
    }

    let event = SettingsChangedEvent { settings: updated };

    event.emit(&app).map_err(|err| AppError::Internal {
        message: format!("Failed to emit settings changed event: {err}"),
    })?;

    Ok(event)
}
