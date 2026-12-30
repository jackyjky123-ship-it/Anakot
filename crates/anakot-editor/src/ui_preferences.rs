//! Persisted workspace UI layout preferences (`~/.config/anakot/ui.json`).
//!
//! Stores the active workspace preset (`Edit`, `Effects`, `AI`, `Preview`) and
//! per-preset pane visibility and sizes. Per-project editor state (playhead,
//! timeline zoom/scroll, selection) is intentionally excluded from this file.

use anakot_ui::WorkspacePreferences;
use std::fs;
use std::path::{Path, PathBuf};

/// Resolve the persisted UI layout path, honoring `ANAKOT_CONFIG_DIR` via
/// [`crate::welcome::config_dir`] so tests and portable setups stay isolated.
pub fn ui_preferences_path() -> PathBuf {
    crate::welcome::config_dir().join("ui.json")
}

pub fn load_workspace_preferences_from(path: &Path) -> WorkspacePreferences {
    let Ok(bytes) = fs::read(path) else {
        return WorkspacePreferences::default();
    };
    serde_json::from_slice::<WorkspacePreferences>(&bytes)
        .unwrap_or_default()
        .sanitized()
}

pub fn save_workspace_preferences_to(
    path: &Path,
    prefs: &WorkspacePreferences,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let clean = prefs.clone().sanitized();
    let json = serde_json::to_vec_pretty(&clean).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, &json).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use anakot_ui::{WorkspacePreset, MAX_INSPECTOR_WIDTH, MIN_AI_WIDTH};

    #[test]
    fn default_ui_preferences_start_in_edit_with_ai_hidden() {
        let prefs = WorkspacePreferences::default();
        assert_eq!(prefs.active_preset, WorkspacePreset::Edit);
        assert!(!prefs.active_layout().show_ai_panel);
        assert!(prefs.active_layout().show_inspector);
        assert!(prefs.active_layout().show_timeline);
    }

    #[test]
    fn roundtrip_saves_and_loads_customized_presets() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("nested").join("ui.json");

        let mut prefs = WorkspacePreferences::default();
        prefs.edit.inspector_width = 412.0;
        prefs.edit.timeline_height = 330.0;
        prefs.select_preset(WorkspacePreset::Ai);
        prefs.ai.ai_panel_width = 420.0;

        save_workspace_preferences_to(&path, &prefs).unwrap();
        let loaded = load_workspace_preferences_from(&path);
        assert_eq!(loaded, prefs);
        assert_eq!(loaded.active_preset, WorkspacePreset::Ai);
        assert_eq!(loaded.edit.inspector_width, 412.0);
        assert_eq!(loaded.ai.ai_panel_width, 420.0);
    }

    #[test]
    fn missing_corrupt_and_out_of_range_files_recover_safely() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(
            load_workspace_preferences_from(&tmp.path().join("missing.json")),
            WorkspacePreferences::default()
        );

        let corrupt = tmp.path().join("corrupt.json");
        fs::write(&corrupt, b"{ broken json !!!").unwrap();
        assert_eq!(
            load_workspace_preferences_from(&corrupt),
            WorkspacePreferences::default()
        );

        let extreme = tmp.path().join("extreme.json");
        fs::write(
            &extreme,
            br#"{"active_preset":"edit","edit":{"inspector_width":99999.0,"ai_panel_width":5.0,"timeline_height":10.0}}"#,
        )
        .unwrap();
        let loaded = load_workspace_preferences_from(&extreme);
        assert_eq!(loaded.edit.inspector_width, MAX_INSPECTOR_WIDTH);
        assert_eq!(loaded.edit.ai_panel_width, MIN_AI_WIDTH);
        assert_eq!(loaded.edit.timeline_height, anakot_ui::MIN_TIMELINE_HEIGHT);
    }
}
