//! Persisted updater preferences (`~/.config/anakot/updater.json`).

use crate::semver::normalize_version;
use crate::types::UpdateError;
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdaterState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_checked_at: Option<String>,
}

impl UpdaterState {
    pub fn is_version_skipped(&self, version: &str) -> bool {
        let Some(skipped) = self.skipped_version.as_deref() else {
            return false;
        };
        normalize_version(skipped) == normalize_version(version)
    }

    pub fn set_skipped_version(&mut self, version: &str) {
        let norm = normalize_version(version);
        self.skipped_version = if norm.is_empty() { None } else { Some(norm) };
    }

    pub fn touch_checked_now(&mut self) {
        self.last_checked_at = Some(Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true));
    }
}

/// Load persisted updater state. Missing or corrupt files recover cleanly as default state.
pub fn load_updater_state(path: &Path) -> UpdaterState {
    let Ok(raw) = fs::read_to_string(path) else {
        return UpdaterState::default();
    };
    serde_json::from_str::<UpdaterState>(&raw).unwrap_or_default()
}

/// Atomically persist updater state to `path` (temp sibling + `sync_all` + `rename`).
pub fn save_updater_state(path: &Path, state: &UpdaterState) -> Result<(), UpdateError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let mut json = serde_json::to_string_pretty(state)
        .map_err(|err| UpdateError::InvalidManifest(err.to_string()))?;
    json.push('\n');

    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("updater.json");
    let tmp_path = path.with_file_name(format!(".{file_name}.{}.{seq}.tmp", std::process::id()));

    let write_res = (|| -> std::io::Result<()> {
        let mut f = fs::File::create(&tmp_path)?;
        f.write_all(json.as_bytes())?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.into());
    }
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updater_state_persists_skipped_version_across_reloads() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("updater.json");

        assert_eq!(load_updater_state(&path), UpdaterState::default());

        let mut st = UpdaterState::default();
        st.set_skipped_version("v0.2.0");
        st.touch_checked_now();
        save_updater_state(&path, &st).unwrap();

        let reloaded = load_updater_state(&path);
        assert_eq!(reloaded.skipped_version.as_deref(), Some("0.2.0"));
        assert!(reloaded.is_version_skipped("0.2.0"));
        assert!(reloaded.is_version_skipped("v0.2.0"));
        assert!(!reloaded.is_version_skipped("0.2.1"));
    }
}
