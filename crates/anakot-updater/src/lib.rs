//! Safe, non-blocking pure-Rust self-updater for Anakot Native on Linux.
//!
//! Features:
//! - Strict SemVer 2.0.0 parsing and precedence comparison (`0.1.0 < 0.1.1 < 0.2.0`, prereleases).
//! - Dual-format release discovery: direct `latest.json` manifest (e.g. `ANAKOT_UPDATE_URL`)
//!   AND GitHub Releases API JSON + `SHA256SUMS.txt`.
//! - Streaming HTTP download with live progress reporting and instant `AtomicBool` cancellation
//!   that removes `.tmp` without touching the installed binary.
//! - Mandatory SHA-256 digest verification before touching the target executable.
//! - Pure-Rust `.tar.gz` extraction (no external `tar` dependency) and raw ELF binary support.
//! - Atomic executable swap (`stage -> 0o755 -> backup .bak -> atomic rename` with automatic
//!   rollback on error) and clean read-only install directory detection.
//! - Persisted skipped-version state at `~/.config/anakot/updater.json`.
//! - Clean relaunch preserving `--project` arguments via Unix `execv`.

pub mod archive;
pub mod handle;
pub mod installer;
pub mod manifest;
pub mod restart;
pub mod semver;
pub mod state;
pub mod types;

pub use archive::extract_binary_from_tar_gz;
pub use handle::UpdaterHandle;
pub use installer::{
    atomic_install_binary, ensure_install_dir_writable, resolve_executable_target,
    verify_sha256_file,
};
pub use manifest::{
    is_loopback_url, parse_release_payload, parse_sha256sums, validate_download_url,
};
pub use restart::{preserve_restart_args, restart_into_updated_binary};
pub use semver::{is_newer_version, normalize_version, parse_semver, PreIdent, SemVer};
pub use state::{load_updater_state, save_updater_state, UpdaterState};
pub use types::{
    ReleaseInfo, UpdateCheckResult, UpdateConfig, UpdateError, UpdateEvent, UpdateProgress,
    DEFAULT_REPO_NAME, DEFAULT_REPO_OWNER, UPDATE_URL_ENV,
};
