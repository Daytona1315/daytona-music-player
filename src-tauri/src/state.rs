use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use core_types::{AppError, AppResult, AppSettings, AppSettingsPatch, PlatformCapabilities};
use os_integration::{detect_platform_capabilities, detect_system_language};

const SETTINGS_FILE_NAME: &str = "settings.json";
const SETTINGS_TEMP_FILE_NAME: &str = "settings.json.tmp";

/// Single Source of Truth for application state owned by the Rust backend.
pub struct AppState {
    settings: RwLock<AppSettings>,
    capabilities: PlatformCapabilities,
    config_dir: PathBuf,
}

impl AppState {
    /// Initializes backend state, loading persisted settings if present or seeding
    /// smart OS-detected defaults on first launch.
    pub fn load_or_init(config_dir: PathBuf) -> Self {
        let capabilities = detect_platform_capabilities();
        let defaults = AppSettings {
            language: detect_system_language(),
            ..AppSettings::default()
        };

        let settings = load_settings_file(&config_dir).unwrap_or(defaults);

        Self {
            settings: RwLock::new(settings),
            capabilities,
            config_dir,
        }
    }

    /// Returns a snapshot of the current settings.
    pub fn settings(&self) -> AppResult<AppSettings> {
        self.settings
            .read()
            .map(|guard| guard.clone())
            .map_err(|_| AppError::Internal {
                message: "Settings lock poisoned".to_owned(),
            })
    }

    /// Returns immutable runtime capabilities of the host platform.
    #[must_use]
    pub fn capabilities(&self) -> &PlatformCapabilities {
        &self.capabilities
    }

    /// Validates, applies, and atomically persists a partial settings patch.
    pub fn update_settings(&self, patch: AppSettingsPatch) -> AppResult<AppSettings> {
        let mut guard = self.settings.write().map_err(|_| AppError::Internal {
            message: "Settings lock poisoned".to_owned(),
        })?;

        let mut candidate = guard.clone();
        candidate.apply_patch(patch)?;
        persist_settings_atomically(&self.config_dir, &candidate)?;
        *guard = candidate.clone();

        Ok(candidate)
    }
}

fn load_settings_file(config_dir: &Path) -> Option<AppSettings> {
    let path = config_dir.join(SETTINGS_FILE_NAME);
    let raw = fs::read_to_string(path).ok()?;
    let mut parsed: AppSettings = serde_json::from_str(&raw).ok()?;
    // Re-validate persisted custom colors so tampered files fall back cleanly.
    if parsed.palette.clone().validated().is_err() {
        parsed.palette = core_types::PaletteSetting::default();
    }
    Some(parsed)
}

fn persist_settings_atomically(config_dir: &Path, settings: &AppSettings) -> AppResult<()> {
    fs::create_dir_all(config_dir).map_err(|err| AppError::SettingsIo {
        message: format!("Failed to create config directory: {err}"),
    })?;

    let payload = serde_json::to_string_pretty(settings).map_err(|err| AppError::SettingsIo {
        message: format!("Failed to serialize settings: {err}"),
    })?;

    let temp_path = config_dir.join(SETTINGS_TEMP_FILE_NAME);
    let final_path = config_dir.join(SETTINGS_FILE_NAME);

    fs::write(&temp_path, payload).map_err(|err| AppError::SettingsIo {
        message: format!("Failed to write temporary settings file: {err}"),
    })?;

    // On Windows, `fs::rename` fails if the destination already exists, so remove it
    // only after the temp file is safely flushed on disk.
    if final_path.exists() {
        fs::remove_file(&final_path).map_err(|err| AppError::SettingsIo {
            message: format!("Failed to replace existing settings file: {err}"),
        })?;
    }

    fs::rename(&temp_path, &final_path).map_err(|err| AppError::SettingsIo {
        message: format!("Failed to finalize settings file: {err}"),
    })?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_types::{CornerStyle, FontPreset, Language, PaletteSetting};

    #[test]
    fn persists_and_reloads_settings_atomically() {
        let dir = std::env::temp_dir().join(format!(
            "daytona-settings-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);

        let state = AppState::load_or_init(dir.clone());
        let updated = state.update_settings(AppSettingsPatch {
            language: Some(Language::Ru),
            palette: Some(PaletteSetting::Custom {
                background: "#151419".to_owned(),
                accent: "#f56e0f".to_owned(),
                text: "#fbfbfb".to_owned(),
            }),
            font: Some(FontPreset::Manrope),
            corner_style: Some(CornerStyle::Sharp),
        });
        assert!(updated.is_ok());

        let reloaded = AppState::load_or_init(dir.clone());
        let loaded_settings = reloaded.settings().ok();
        assert_eq!(
            loaded_settings.as_ref().map(|s| s.language),
            Some(Language::Ru)
        );
        assert_eq!(
            loaded_settings.as_ref().map(|s| s.font),
            Some(FontPreset::Manrope)
        );
        assert_eq!(
            loaded_settings.as_ref().map(|s| s.corner_style),
            Some(CornerStyle::Sharp)
        );
        assert_eq!(
            loaded_settings.as_ref().map(|s| s.palette.clone()),
            Some(PaletteSetting::Custom {
                background: "#151419".to_owned(),
                accent: "#F56E0F".to_owned(),
                text: "#FBFBFB".to_owned(),
            })
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
