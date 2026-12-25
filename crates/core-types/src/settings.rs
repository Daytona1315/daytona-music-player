use serde::{Deserialize, Serialize};
use specta::Type;

use crate::error::{AppError, AppResult};

/// Supported UI languages from day one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Ru,
    #[default]
    En,
}

impl Language {
    /// Detects the initial language from an OS locale tag such as `ru-RU` or `en_US`.
    #[must_use]
    pub fn from_locale_tag(locale: &str) -> Self {
        let lower = locale.trim().to_ascii_lowercase();
        if lower == "ru" || lower.starts_with("ru-") || lower.starts_with("ru_") {
            Self::Ru
        } else {
            Self::En
        }
    }
}

/// Curated offline UI font families with full Cyrillic and Latin support.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum FontPreset {
    #[default]
    System,
    Inter,
    Manrope,
    Rubik,
    Lora,
    #[serde(rename = "jetbrains_mono")]
    JetBrainsMono,
}

/// Global UI and window corner geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CornerStyle {
    #[default]
    Rounded,
    Sharp,
}

/// Curated full color palettes (background + surfaces + accent + typography).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PalettePreset {
    /// Dark Void (#151419) + Liquid Lava (#F56E0F) + Gluon/Slate Grey + Snow (#FBFBFB).
    #[default]
    LiquidLava,
    /// Deep Forest (#051F20 / #0B2B26 / #163B32 / #235347 / #8EB69B / #DAF1DE).
    DeepForest,
    /// Thorn Crown (#2D1036 / #6B0733 / #6850AD / #D97352).
    ThornCrown,
    /// Deep Ocean (#0D2B45 / #1E5A6E / #6BA7A0 / #DCC8AA / #B7D4E6).
    DeepOcean,
    /// Espresso (#211B1A / #382A28 / #60433D / #916B60 / #C1A094 / #E8D8CE).
    Espresso,
    /// Fairy (#242E42 / #A163F7 / #6F88FC / #45E3FF / #FFFDF2).
    Fairy,
    /// Cove — light coastal palette (#FFFBF4 / #FFE3B3 / #FFC872 / #30A0E0 / #006BBB).
    Cove,
}

/// Complete palette configuration: curated preset, custom 3-color tuple, or future cover-derived palette.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PaletteSetting {
    Preset {
        preset: PalettePreset,
    },
    Custom {
        background: String,
        accent: String,
        text: String,
    },
    /// Reserved for Stage 2 dynamic cover-art extraction; falls back to Liquid Lava in Stage 0.
    DynamicFromCover,
}

impl Default for PaletteSetting {
    fn default() -> Self {
        Self::Preset {
            preset: PalettePreset::LiquidLava,
        }
    }
}

impl PaletteSetting {
    /// Validates and normalizes all color channels in the palette.
    pub fn validated(self) -> AppResult<Self> {
        match self {
            Self::Custom {
                background,
                accent,
                text,
            } => Ok(Self::Custom {
                background: normalize_hex_color(&background)?,
                accent: normalize_hex_color(&accent)?,
                text: normalize_hex_color(&text)?,
            }),
            other => Ok(other),
        }
    }

    /// Returns whether the palette uses dark polarity (`true`) or light polarity (`false`).
    #[must_use]
    pub fn is_dark(&self) -> bool {
        match self {
            Self::Preset {
                preset: PalettePreset::Cove,
            } => false,
            Self::Preset { .. } | Self::DynamicFromCover => true,
            Self::Custom { background, .. } => hex_is_dark(background).unwrap_or(true),
        }
    }
}

/// Validates a `#RRGGBB` (or `RRGGBB`) hex color string and returns canonical uppercase `#RRGGBB`.
pub fn normalize_hex_color(input: &str) -> AppResult<String> {
    let trimmed = input.trim();
    let digits = trimmed.strip_prefix('#').unwrap_or(trimmed);

    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(AppError::InvalidColor {
            value: input.to_owned(),
        });
    }

    Ok(format!("#{}", digits.to_ascii_uppercase()))
}

/// Estimates whether a `#RRGGBB` color is dark using Rec. 709 luma.
#[must_use]
pub fn hex_is_dark(hex: &str) -> Option<bool> {
    let digits = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
    if digits.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&digits[0..2], 16).ok()?;
    let g = u8::from_str_radix(&digits[2..4], 16).ok()?;
    let b = u8::from_str_radix(&digits[4..6], 16).ok()?;
    let luma = 0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b);
    Some(luma < 140.0)
}

/// Application settings owned by the Rust backend (Single Source of Truth).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct AppSettings {
    pub language: Language,
    pub palette: PaletteSetting,
    pub font: FontPreset,
    pub corner_style: CornerStyle,
}

impl AppSettings {
    /// Applies a partial settings patch with validation.
    pub fn apply_patch(&mut self, patch: AppSettingsPatch) -> AppResult<()> {
        if let Some(palette) = patch.palette {
            self.palette = palette.validated()?;
        }
        if let Some(language) = patch.language {
            self.language = language;
        }
        if let Some(font) = patch.font {
            self.font = font;
        }
        if let Some(corner_style) = patch.corner_style {
            self.corner_style = corner_style;
        }
        Ok(())
    }
}

/// Partial update payload for settings mutations from the frontend.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
pub struct AppSettingsPatch {
    pub language: Option<Language>,
    pub palette: Option<PaletteSetting>,
    pub font: Option<FontPreset>,
    pub corner_style: Option<CornerStyle>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_russian_and_english_locales() {
        assert_eq!(Language::from_locale_tag("ru-RU"), Language::Ru);
        assert_eq!(Language::from_locale_tag("ru_RU.UTF-8"), Language::Ru);
        assert_eq!(Language::from_locale_tag("RU"), Language::Ru);
        assert_eq!(Language::from_locale_tag("en-US"), Language::En);
        assert_eq!(Language::from_locale_tag("de-DE"), Language::En);
        assert_eq!(Language::from_locale_tag(""), Language::En);
    }

    #[test]
    fn normalizes_valid_hex_colors() {
        assert_eq!(normalize_hex_color("#a1b2c3").ok().as_deref(), Some("#A1B2C3"));
        assert_eq!(normalize_hex_color(" f56e0f ").ok().as_deref(), Some("#F56E0F"));
    }

    #[test]
    fn rejects_invalid_hex_colors() {
        assert!(normalize_hex_color("#fff").is_err());
        assert!(normalize_hex_color("#GGGGGG").is_err());
        assert!(normalize_hex_color("").is_err());
    }

    #[test]
    fn computes_palette_polarity_accurately() {
        assert_eq!(hex_is_dark("#151419"), Some(true));
        assert_eq!(hex_is_dark("#051F20"), Some(true));
        assert_eq!(hex_is_dark("#2D1036"), Some(true));
        assert_eq!(hex_is_dark("#0D2B45"), Some(true));
        assert_eq!(hex_is_dark("#F6F4EF"), Some(false));
        assert!(PaletteSetting::default().is_dark());
        assert!(
            !PaletteSetting::Preset {
                preset: PalettePreset::Cove,
            }
            .is_dark()
        );
        assert!(
            !PaletteSetting::Custom {
                background: "#F6F4EF".to_owned(),
                accent: "#D95D24".to_owned(),
                text: "#1F1D1A".to_owned(),
            }
            .is_dark()
        );
    }

    #[test]
    fn applies_patch_atomically_on_validation_error() {
        let mut settings = AppSettings::default();
        let patch = AppSettingsPatch {
            language: Some(Language::Ru),
            palette: Some(PaletteSetting::Custom {
                background: "#151419".to_owned(),
                accent: "bad".to_owned(),
                text: "#FBFBFB".to_owned(),
            }),
            font: Some(FontPreset::Lora),
            corner_style: Some(CornerStyle::Sharp),
        };

        assert!(settings.apply_patch(patch).is_err());
        assert_eq!(settings.language, Language::En);
        assert_eq!(settings.font, FontPreset::System);
        assert_eq!(settings.corner_style, CornerStyle::Rounded);
    }
}
