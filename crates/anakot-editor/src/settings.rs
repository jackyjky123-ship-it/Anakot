//! Persisted application preferences (`~/.config/anakot/settings.json`).
//!
//! Settings are loaded when an [`EditorState`](crate::state::EditorState) is
//! constructed and saved atomically whenever the Settings modal changes a
//! preference. Missing/invalid files fall back to safe defaults.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// User-configurable preferences for Anakot Native Studio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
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
        Self {
            auto_check_updates: true,
            show_guides: false,
            show_ruler: false,
            magnet_snap: true,
            follow_ai: true,
            mcp_enabled: true,
        }
    }
}

impl AppSettings {
    pub fn load() -> Self {
        Self::load_from(&settings_path())
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(bytes) = fs::read(path) else {
            return Self::default();
        };
        serde_json::from_slice(&bytes).unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, &json).map_err(|e| e.to_string())?;
        fs::rename(&tmp, path).map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// Resolve the persisted settings path, honoring `ANAKOT_CONFIG_DIR` via
/// [`crate::welcome::config_dir`] so tests and portable setups stay isolated.
pub fn settings_path() -> PathBuf {
    crate::welcome::config_dir().join("settings.json")
}

#[cfg(test)]
mod tests {
    use super::*;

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

        // Partial JSON fills missing fields from defaults.
        let partial = tmp.path().join("partial.json");
        fs::write(&partial, br#"{"show_guides": true}"#).unwrap();
        let loaded = AppSettings::load_from(&partial);
        assert!(loaded.show_guides);
        assert!(loaded.auto_check_updates);
        assert!(loaded.magnet_snap);
    }
}
