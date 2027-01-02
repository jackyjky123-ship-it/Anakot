//! Anakot Studio preferences: a static registry of every setting plus a
//! versioned, validated, atomically persisted JSON store.
//!
//! UI and runtime code read preferences through [`SettingsStore`] /
//! [`SettingsSnapshot`] and the typed [`PreferenceSource`] getters; nothing
//! outside this crate should parse `settings.json` directly.
//!
//! Secrets (e.g. the Gemini API key) are intentionally **not** handled here;
//! they live in `anakot-tts`'s `secrets.json`.

pub mod registry;
pub mod store;

pub use registry::{
    matches_words, parse_hex_color, search, visible_in_category, ChoiceOption, ChoicePreference,
    CodeTheme, ColorScheme, ControlKind, GpuPowerPreference, Normalized, PlayheadFollowMode,
    PreferenceCategory, PreferenceDefault, PreferenceGroup, PreferenceId, PreferenceMeta,
    PreferenceValue, ValidationError, WindowStyle, DEFAULT_THEME_COLOR, LEGACY_V1_KEYS, REGISTRY,
};
pub use store::{
    default_config_dir, resolve_settings_path, resolve_settings_path_with, JsonFileBackend,
    MemoryBackend, PreferenceSource, SetOutcome, SettingsBackend, SettingsError, SettingsSnapshot,
    SettingsStore, SettingsWarning, TrustedSource, CONFIG_DIR_ENV, SCHEMA_VERSION,
    SETTINGS_FILE_NAME, SETTINGS_PATH_ENV,
};

#[cfg(test)]
mod tests;
