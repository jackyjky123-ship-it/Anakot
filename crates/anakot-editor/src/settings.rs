//! Persisted application preferences (`~/.config/anakot/settings.json`).
//!
//! Storage, schema migration, validation, and atomic writes live in the
//! `anakot-settings` crate. [`AppSettings`] is the editor's typed view over
//! the legacy studio toggles; saving it rewrites only those keys and keeps
//! every other preference (and unknown keys) in the file intact.

use anakot_settings::{PreferenceId, PreferenceSource, SettingsSnapshot, SettingsStore};
use std::path::{Path, PathBuf};

/// User-configurable preferences for Anakot Native Studio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSettings {
    /// Run a quiet update check when the app launches.
    pub auto_check_updates: bool,
    /// Show title-safe / action-safe guides on the preview stage.
    pub show_guides: bool,
    /// Show the preview Ruler measurement overlay.
    pub show_ruler: bool,
    /// Enable magnetic timeline snapping.
    pub magnet_snap: bool,
    /// Follow the AI co-editor playhead while it builds scenes.
    pub follow_ai: bool,
    /// Enable the loopback MCP Live Bridge so external AI apps can connect.
    pub mcp_enabled: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self::from_source(&SettingsSnapshot::defaults())
    }
}

impl AppSettings {
    /// Read the studio toggles from any resolved preference source.
    pub fn from_source(src: &impl PreferenceSource) -> Self {
        Self {
            auto_check_updates: src.bool(PreferenceId::AutoCheckUpdates),
            show_guides: src.bool(PreferenceId::ShowGuides),
            show_ruler: src.bool(PreferenceId::ShowRuler),
            magnet_snap: src.bool(PreferenceId::MagnetSnap),
            follow_ai: src.bool(PreferenceId::FollowAi),
            mcp_enabled: src.bool(PreferenceId::McpEnabled),
        }
    }

    /// Write the studio toggles into a store (other keys untouched).
    pub fn write_to(&self, store: &mut SettingsStore) {
        for (id, value) in [
            (PreferenceId::AutoCheckUpdates, self.auto_check_updates),
            (PreferenceId::ShowGuides, self.show_guides),
            (PreferenceId::ShowRuler, self.show_ruler),
            (PreferenceId::MagnetSnap, self.magnet_snap),
            (PreferenceId::FollowAi, self.follow_ai),
            (PreferenceId::McpEnabled, self.mcp_enabled),
        ] {
            let result = store.set(id, value);
            debug_assert!(result.is_ok(), "toggle `{id}` must accept bools");
        }
    }

    #[allow(dead_code)]
    pub fn load() -> Self {
        Self::load_from(&settings_path())
    }

    /// Load from `path`; missing/corrupt files fall back to defaults
    /// (corrupt files are backed up to `settings.json.bak`).
    pub fn load_from(path: &Path) -> Self {
        Self::from_source(&SettingsStore::open(path))
    }

    /// Atomically persist, preserving all non-studio keys already on disk.
    #[cfg(test)]
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let mut store = SettingsStore::open(path);
        self.write_to(&mut store);
        store.save().map_err(|e| e.to_string())
    }
}

/// Resolve the persisted settings path: `ANAKOT_SETTINGS_PATH`, then
/// `ANAKOT_CONFIG_DIR/settings.json`, then `~/.config/anakot/settings.json`.
pub fn settings_path() -> PathBuf {
    anakot_settings::resolve_settings_path()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn defaults_are_safe_and_enable_updates() {
        let d = AppSettings::default();
        assert!(d.auto_check_updates);
        assert!(d.magnet_snap);
        assert!(d.follow_ai);
        assert!(d.mcp_enabled);
        assert!(!d.show_guides);
        assert!(!d.show_ruler);
    }

    #[test]
    fn roundtrip_saves_and_loads_all_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("nested").join("settings.json");
        let expected = AppSettings {
            auto_check_updates: false,
            show_guides: true,
            show_ruler: true,
            magnet_snap: false,
            follow_ai: false,
            mcp_enabled: false,
        };
        expected.save_to(&path).unwrap();
        assert_eq!(AppSettings::load_from(&path), expected);
    }

    #[test]
    fn missing_or_invalid_file_falls_back_to_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(
            AppSettings::load_from(&tmp.path().join("missing.json")),
            AppSettings::default()
        );
        let bad = tmp.path().join("bad.json");
        fs::write(&bad, b"{ not valid json").unwrap();
        assert_eq!(AppSettings::load_from(&bad), AppSettings::default());
        assert!(tmp.path().join("bad.json.bak").exists(), "corrupt file is backed up");

        // Partial legacy JSON fills missing fields from defaults.
        let partial = tmp.path().join("partial.json");
        fs::write(&partial, br#"{"show_guides": true}"#).unwrap();
        let loaded = AppSettings::load_from(&partial);
        assert!(loaded.show_guides);
        assert!(loaded.auto_check_updates);
        assert!(loaded.magnet_snap);
    }

    #[test]
    fn save_preserves_other_preferences_and_writes_schema_v2() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        let mut store = SettingsStore::open(&path);
        store.set(PreferenceId::CaptionFontSize, 72).unwrap();
        store.save().unwrap();

        let prefs = AppSettings {
            show_ruler: true,
            ..AppSettings::default()
        };
        prefs.save_to(&path).unwrap();

        let reopened = SettingsStore::open(&path);
        assert_eq!(reopened.int(PreferenceId::CaptionFontSize), 72);
        assert!(reopened.bool(PreferenceId::ShowRuler));
        let doc: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(doc["schema_version"], serde_json::json!(2));
    }
}
