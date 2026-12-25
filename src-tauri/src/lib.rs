//! Daytona Music Player Tauri application entry point and IPC wiring.

mod commands;
mod events;
mod state;
mod window_effects;

use std::path::PathBuf;

use specta_typescript::Typescript;
use tauri::Manager;
use tauri_specta::{Builder, ErrorHandlingMode, collect_commands, collect_events};

use crate::commands::settings::{get_app_bootstrap, update_settings};
use crate::commands::window::show_main_window;
use crate::events::SettingsChangedEvent;
use crate::state::AppState;
use crate::window_effects::apply_window_appearance;

const BINDINGS_OUTPUT_PATH: &str = "../src/lib/bindings.ts";

/// Builds the typed IPC registry shared between runtime startup and binding-export tests.
fn create_specta_builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .error_handling(ErrorHandlingMode::Result)
        .commands(collect_commands![
            get_app_bootstrap,
            update_settings,
            show_main_window,
        ])
        .events(collect_events![SettingsChangedEvent])
}

/// Runs the Daytona Music Player desktop application.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = create_specta_builder();

    #[cfg(debug_assertions)]
    {
        if let Err(err) = builder.export(Typescript::default(), BINDINGS_OUTPUT_PATH) {
            eprintln!("Warning: failed to export TypeScript bindings: {err}");
        }
    }

    let app_result = tauri::Builder::default()
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app)?;

            let config_dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| PathBuf::from("."));
            let app_state = AppState::load_or_init(config_dir);

            if let (Some(window), Ok(settings)) =
                (app.get_webview_window("main"), app_state.settings())
            {
                let _ = apply_window_appearance(
                    &window,
                    &settings.palette,
                    settings.corner_style,
                    app_state.capabilities(),
                );
            }

            app.manage(app_state);
            Ok(())
        })
        .run(tauri::generate_context!());

    if let Err(err) = app_result {
        eprintln!("Error while running Daytona Music Player: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_typescript_bindings_successfully() {
        let builder = create_specta_builder();
        let output_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(BINDINGS_OUTPUT_PATH);
        let export_result = builder.export(Typescript::default(), &output_path);
        assert!(
            export_result.is_ok(),
            "Failed to export TypeScript bindings: {:?}",
            export_result.err()
        );
    }
}
