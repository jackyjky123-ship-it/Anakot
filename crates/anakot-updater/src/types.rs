//! Core data structures, configuration, progress events, and error types for `anakot-updater`.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use thiserror::Error;

/// Default GitHub repository owner for Anakot Native releases.
pub const DEFAULT_REPO_OWNER: &str = "jackyjky123-ship-it";
/// Default GitHub repository name for Anakot Native releases.
pub const DEFAULT_REPO_NAME: &str = "swichy_studio";
/// Environment variable overriding the release manifest URL.
pub const UPDATE_URL_ENV: &str = "ANAKOT_UPDATE_URL";

/// Configuration for the Linux self-updater.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateConfig {
    /// Currently running application SemVer (e.g. `env!("CARGO_PKG_VERSION")`).
    pub current_version: String,
    /// GitHub repository owner (default: `"jackyjky123-ship-it"`).
    pub repo_owner: String,
    /// GitHub repository name (default: `"swichy_studio"`).
    pub repo_name: String,
    /// Optional explicit manifest URL override (defaults to `ANAKOT_UPDATE_URL` env var).
    pub manifest_url_override: Option<String>,
    /// Path to persisted updater state (`~/.config/anakot/updater.json`).
    pub state_path: PathBuf,
    /// Optional override for the target executable path (defaults to `std::env::current_exe()`).
    pub target_exe_override: Option<PathBuf>,
    /// Suggested user-writable install directory used in read-only error guidance (`~/.local/bin`).
    pub fallback_install_dir: Option<PathBuf>,
}

impl UpdateConfig {
    /// Construct a default configuration for `current_version`, reading
    /// `ANAKOT_UPDATE_URL` if set and pointing state to `~/.config/anakot/updater.json`.
    pub fn new(current_version: impl Into<String>) -> Self {
        let manifest_url_override = std::env::var(UPDATE_URL_ENV)
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());

        Self {
            current_version: current_version.into(),
            repo_owner: DEFAULT_REPO_OWNER.to_string(),
            repo_name: DEFAULT_REPO_NAME.to_string(),
            manifest_url_override,
            state_path: default_state_path(),
            target_exe_override: None,
            fallback_install_dir: default_fallback_install_dir(),
        }
    }

    /// Resolve the active release check URL (either `manifest_url_override` or
    /// the latest GitHub Release's direct `latest.json` asset). The direct
    /// release asset endpoint redirects to the newest published non-prerelease
    /// manifest and is not subject to the unauthenticated GitHub REST API rate
    /// limit that otherwise makes startup checks fail silently.
    pub fn resolved_check_url(&self) -> String {
        if let Some(url) = self
            .manifest_url_override
            .as_deref()
            .map(str::trim)
            .filter(|u| !u.is_empty())
        {
            return url.to_string();
        }
        format!(
            "https://github.com/{}/{}/releases/latest/download/latest.json",
            self.repo_owner, self.repo_name
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_check_url_uses_direct_latest_manifest_not_rate_limited_api() {
        let mut cfg = UpdateConfig::new("0.4.0");
        cfg.manifest_url_override = None;
        let url = cfg.resolved_check_url();
        assert_eq!(
            url,
            "https://github.com/jackyjky123-ship-it/swichy_studio/releases/latest/download/latest.json"
        );
        assert!(!url.contains("api.github.com"));
    }

    #[test]
    fn manifest_override_wins_when_non_empty() {
        let mut cfg = UpdateConfig::new("0.4.0");
        cfg.manifest_url_override = Some("  http://localhost:1234/latest.json  ".to_string());
        assert_eq!(cfg.resolved_check_url(), "http://localhost:1234/latest.json");
        cfg.manifest_url_override = Some("   ".to_string());
        assert!(cfg.resolved_check_url().contains("releases/latest/download/latest.json"));
    }
}

pub fn default_state_path() -> PathBuf {
    if let Ok(override_dir) = std::env::var("ANAKOT_CONFIG_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("updater.json");
        }
    }
    dirs::config_dir()
        .map(|d| d.join("anakot").join("updater.json"))
        .or_else(|| dirs::home_dir().map(|h| h.join(".config").join("anakot").join("updater.json")))
        .unwrap_or_else(|| PathBuf::from("updater.json"))
}

pub fn default_fallback_install_dir() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".local").join("bin"))
}

/// Verified metadata for a downloadable Linux release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseInfo {
    /// Normalized SemVer without leading `v` (e.g. `"0.2.0"`).
    pub version: String,
    /// Git tag name (e.g. `"v0.2.0"`).
    pub tag_name: String,
    /// Release notes / changelog markdown.
    pub notes: String,
    /// Asset filename (e.g. `"anakot-linux-x86_64"` or `"anakot-v0.2.0-linux-x86_64.tar.gz"`).
    pub asset_name: String,
    /// Direct HTTP(S) download URL for the asset.
    pub download_url: String,
    /// Expected lowercase 64-character SHA-256 hex digest.
    pub sha256: String,
    /// Expected asset byte size (0 if unknown before download).
    pub size_bytes: u64,
    /// Optional RFC3339 publication timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_at: Option<String>,
}

/// Outcome of an update check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckResult {
    UpToDate { current: String },
    UpdateAvailable(ReleaseInfo),
    /// A newer release exists, but the user previously clicked "Skip This Version"
    /// and `include_skipped` was `false`.
    Skipped(ReleaseInfo),
}

/// Streaming progress and terminal states for download + verify + install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateProgress {
    Downloading {
        downloaded_bytes: u64,
        total_bytes: u64,
    },
    Verifying,
    Installing,
    ReadyToRestart {
        exe_path: PathBuf,
        version: String,
    },
    Cancelled,
    Failed(String),
}

/// Unified non-blocking event delivered on [`crate::UpdaterHandle`]'s channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateEvent {
    CheckFinished {
        manual: bool,
        result: Result<UpdateCheckResult, String>,
    },
    Progress(UpdateProgress),
}

/// Structured errors returned by `anakot-updater`.
#[derive(Debug, Error)]
pub enum UpdateError {
    #[error("invalid semantic version `{0}`")]
    InvalidVersion(String),
    #[error("invalid update manifest: {0}")]
    InvalidManifest(String),
    #[error("no compatible Linux x86_64 release asset found: {0}")]
    MissingAsset(String),
    #[error("release is missing a valid SHA-256 checksum: {0}")]
    MissingChecksum(String),
    #[error("SHA-256 checksum mismatch (expected {expected}, got {actual}); original binary kept intact")]
    ChecksumMismatch { expected: String, actual: String },
    #[error("download cancelled by user")]
    Cancelled,
    #[error(
        "install directory `{target_dir}` is read-only ({detail}). Install a user-writable copy at `{suggested_path}` (e.g. via install-linux.sh) to enable in-app self-updates."
    )]
    ReadOnlyInstallDir {
        target_dir: PathBuf,
        suggested_path: PathBuf,
        detail: String,
    },
    #[error("invalid release archive: {0}")]
    ArchiveError(String),
    #[error("network error: {0}")]
    Network(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to restart into updated binary: {0}")]
    RestartFailed(String),
}
