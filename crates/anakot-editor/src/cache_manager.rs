//! Async cache measurement and safe cleanup for Anakot-owned cache buckets.
//!
//! Only explicitly registered Anakot cache directories are ever scanned or
//! cleared, and every deletion passes [`validate_cache_target_within`] so path
//! traversal, root escapes, and symlinked directories can never touch user or
//! project files.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

/// Anakot-owned cache buckets managed from Settings → Cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CacheBucketKind {
    Workspaces,
    ProjectTts,
    GlobalTts,
}

impl CacheBucketKind {
    pub const ALL: [Self; 3] = [Self::Workspaces, Self::ProjectTts, Self::GlobalTts];

    pub fn key(self) -> &'static str {
        match self {
            Self::Workspaces => "workspaces",
            Self::ProjectTts => "project_tts",
            Self::GlobalTts => "global_tts",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Workspaces => "Workspace Cache",
            Self::ProjectTts => "Project TTS Cache",
            Self::GlobalTts => "Global TTS Cache",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Workspaces => "Scratch workspaces for unsaved and demo sessions.",
            Self::ProjectTts => "Synthesized Gemini voiceover audio cached inside the active project.",
            Self::GlobalTts => "Shared TTS cache stored in Anakot's user cache directory.",
        }
    }
}

/// Target of an inline two-step cache clear confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheConfirmTarget {
    Bucket(CacheBucketKind),
    All,
}

/// Declarative specification for one Anakot-owned cache bucket.
#[derive(Debug, Clone)]
pub struct CacheBucketSpec {
    pub kind: CacheBucketKind,
    pub path: Option<PathBuf>,
    pub allowed_root: Option<PathBuf>,
}

/// Measured disk usage for one cache bucket.
#[derive(Debug, Clone)]
pub struct CacheBucketReport {
    pub kind: CacheBucketKind,
    pub path: Option<PathBuf>,
    pub bytes: u64,
    pub file_count: usize,
    pub exists: bool,
    pub error: Option<String>,
}

/// Aggregate result of scanning all cache buckets.
#[derive(Debug, Clone, Default)]
pub struct CacheScanReport {
    pub buckets: Vec<CacheBucketReport>,
    pub total_bytes: u64,
    pub total_files: usize,
}

/// Result of a background cache clear operation.
#[derive(Debug, Clone)]
pub struct CacheClearOutcome {
    pub target: Option<CacheBucketKind>,
    pub freed_bytes: u64,
    pub removed_files: usize,
    pub error: Option<String>,
    pub updated_report: CacheScanReport,
}

/// Resolve Anakot's base user cache directory (`dirs::cache_dir()/anakot`).
pub fn anakot_cache_root() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("anakot")
}

/// Build the canonical list of Anakot-owned cache buckets for the active project.
pub fn default_bucket_specs(project_root: Option<&Path>) -> Vec<CacheBucketSpec> {
    let base = anakot_cache_root();
    let workspaces = base.join("workspaces");
    let global_tts = base.join("tts");
    let project_tts = project_root.map(|root| root.join(".cache").join("tts"));
    vec![
        CacheBucketSpec {
            kind: CacheBucketKind::Workspaces,
            path: Some(workspaces.clone()),
            allowed_root: Some(workspaces),
        },
        CacheBucketSpec {
            kind: CacheBucketKind::ProjectTts,
            path: project_tts.clone(),
            allowed_root: project_tts,
        },
        CacheBucketSpec {
            kind: CacheBucketKind::GlobalTts,
            path: Some(global_tts.clone()),
            allowed_root: Some(global_tts),
        },
    ]
}

/// Validate that `target` is a non-root, traversal-free, non-symlink path
/// whose canonical location lies inside canonical `allowed_root`.
pub fn validate_cache_target_within(target: &Path, allowed_root: &Path) -> Result<PathBuf, String> {
    if target.as_os_str().is_empty() || allowed_root.as_os_str().is_empty() {
        return Err("Cache path cannot be empty".to_string());
    }
    if target.parent().is_none() {
        return Err(format!("Refusing to operate on filesystem root: {}", target.display()));
    }
    if target
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(format!("Refusing path traversal in cache path: {}", target.display()));
    }
    let meta = fs::symlink_metadata(target)
        .map_err(|err| format!("Failed to inspect {}: {err}", target.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!(
            "Refusing to traverse symlinked cache path: {}",
            target.display()
        ));
    }
    let canon_root = fs::canonicalize(allowed_root)
        .map_err(|err| format!("Failed to resolve cache root {}: {err}", allowed_root.display()))?;
    let canon_target = fs::canonicalize(target)
        .map_err(|err| format!("Failed to resolve cache target {}: {err}", target.display()))?;
    if !canon_target.starts_with(&canon_root) {
        return Err(format!(
            "Cache path {} escapes allowed root {}",
            canon_target.display(),
            canon_root.display()
        ));
    }
    Ok(canon_target)
}

fn measure_dir_no_follow(dir: &Path) -> Result<(u64, usize), String> {
    let mut bytes = 0u64;
    let mut files = 0usize;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let entries = fs::read_dir(&current)
            .map_err(|err| format!("Failed to read {}: {err}", current.display()))?;
        for entry in entries {
            let entry = entry
                .map_err(|err| format!("Failed to read entry in {}: {err}", current.display()))?;
            let path = entry.path();
            let meta = fs::symlink_metadata(&path)
                .map_err(|err| format!("Failed to inspect {}: {err}", path.display()))?;
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                stack.push(path);
            } else if meta.is_file() {
                bytes = bytes.saturating_add(meta.len());
                files = files.saturating_add(1);
            }
        }
    }
    Ok((bytes, files))
}

fn clear_dir_recursive(dir: &Path, canon_root: &Path) -> Result<(u64, usize), String> {
    let mut freed_bytes = 0u64;
    let mut removed_files = 0usize;
    let entries = fs::read_dir(dir)
        .map_err(|err| format!("Failed to read {}: {err}", dir.display()))?;
    for entry in entries {
        let entry =
            entry.map_err(|err| format!("Failed to read entry in {}: {err}", dir.display()))?;
        let child = entry.path();
        let meta = fs::symlink_metadata(&child)
            .map_err(|err| format!("Failed to inspect {}: {err}", child.display()))?;
        if meta.file_type().is_symlink() {
            // Unlink the symlink itself without ever entering its target.
            fs::remove_file(&child)
                .map_err(|err| format!("Failed to remove symlink {}: {err}", child.display()))?;
            removed_files = removed_files.saturating_add(1);
        } else if meta.is_dir() {
            let canon_child = validate_cache_target_within(&child, canon_root)?;
            let (sub_bytes, sub_files) = clear_dir_recursive(&canon_child, canon_root)?;
            freed_bytes = freed_bytes.saturating_add(sub_bytes);
            removed_files = removed_files.saturating_add(sub_files);
            fs::remove_dir(&canon_child)
                .map_err(|err| format!("Failed to remove directory {}: {err}", canon_child.display()))?;
        } else if meta.is_file() {
            let len = meta.len();
            fs::remove_file(&child)
                .map_err(|err| format!("Failed to remove file {}: {err}", child.display()))?;
            freed_bytes = freed_bytes.saturating_add(len);
            removed_files = removed_files.saturating_add(1);
        }
    }
    Ok((freed_bytes, removed_files))
}

/// Safely clear all entries inside `dir` while leaving `dir` itself intact.
/// Refuses traversal, symlinks, roots, and any path escaping `allowed_root`.
pub fn clear_directory_contents_safely(
    dir: &Path,
    allowed_root: &Path,
) -> Result<(u64, usize), String> {
    if !dir.exists() && fs::symlink_metadata(dir).is_err() {
        return Ok((0, 0));
    }
    let canon_dir = validate_cache_target_within(dir, allowed_root)?;
    let meta = fs::symlink_metadata(&canon_dir)
        .map_err(|err| format!("Failed to inspect {}: {err}", canon_dir.display()))?;
    if !meta.is_dir() {
        return Err(format!("Cache target is not a directory: {}", canon_dir.display()));
    }
    let canon_root = fs::canonicalize(allowed_root)
        .map_err(|err| format!("Failed to resolve cache root {}: {err}", allowed_root.display()))?;
    clear_dir_recursive(&canon_dir, &canon_root)
}

/// Scan every configured bucket without following symlinks.
pub fn scan_buckets(specs: &[CacheBucketSpec]) -> CacheScanReport {
    let mut buckets = Vec::with_capacity(specs.len());
    let mut total_bytes = 0u64;
    let mut total_files = 0usize;

    for spec in specs {
        let report = match (&spec.path, &spec.allowed_root) {
            (Some(path), Some(root)) => {
                if !path.exists() && fs::symlink_metadata(path).is_err() {
                    CacheBucketReport {
                        kind: spec.kind,
                        path: Some(path.clone()),
                        bytes: 0,
                        file_count: 0,
                        exists: false,
                        error: None,
                    }
                } else {
                    match validate_cache_target_within(path, root)
                        .and_then(|canon| measure_dir_no_follow(&canon))
                    {
                        Ok((bytes, file_count)) => {
                            total_bytes = total_bytes.saturating_add(bytes);
                            total_files = total_files.saturating_add(file_count);
                            CacheBucketReport {
                                kind: spec.kind,
                                path: Some(path.clone()),
                                bytes,
                                file_count,
                                exists: true,
                                error: None,
                            }
                        }
                        Err(err) => CacheBucketReport {
                            kind: spec.kind,
                            path: Some(path.clone()),
                            bytes: 0,
                            file_count: 0,
                            exists: true,
                            error: Some(err),
                        },
                    }
                }
            }
            _ => CacheBucketReport {
                kind: spec.kind,
                path: None,
                bytes: 0,
                file_count: 0,
                exists: false,
                error: None,
            },
        };
        buckets.push(report);
    }

    CacheScanReport {
        buckets,
        total_bytes,
        total_files,
    }
}

/// Clear one bucket (`Some(kind)`) or all buckets (`None`), then rescan.
pub fn clear_buckets(
    specs: &[CacheBucketSpec],
    target: Option<CacheBucketKind>,
) -> CacheClearOutcome {
    let mut freed_bytes = 0u64;
    let mut removed_files = 0usize;
    let mut first_error: Option<String> = None;

    for spec in specs {
        if target.is_some_and(|t| t != spec.kind) {
            continue;
        }
        let (Some(path), Some(root)) = (&spec.path, &spec.allowed_root) else {
            continue;
        };
        match clear_directory_contents_safely(path, root) {
            Ok((bytes, files)) => {
                freed_bytes = freed_bytes.saturating_add(bytes);
                removed_files = removed_files.saturating_add(files);
            }
            Err(err) => {
                if first_error.is_none() {
                    first_error = Some(err);
                }
            }
        }
    }

    let updated_report = scan_buckets(specs);
    CacheClearOutcome {
        target,
        freed_bytes,
        removed_files,
        error: first_error,
        updated_report,
    }
}

/// Human-readable binary byte size formatter.
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{:.2} GB", b / GB)
    }
}

/// Non-blocking async cache scanner/cleaner state owned by Settings.
#[derive(Debug, Default)]
pub struct CacheManagerState {
    pub scanning: bool,
    pub clearing: bool,
    pub report: Option<CacheScanReport>,
    pub pending_confirm: Option<CacheConfirmTarget>,
    /// Last operation summary `(message, is_error)`.
    pub last_message: Option<(String, bool)>,
    scan_rx: Option<Receiver<(u64, CacheScanReport)>>,
    clear_rx: Option<Receiver<CacheClearOutcome>>,
    scan_gen: u64,
}

impl Clone for CacheManagerState {
    fn clone(&self) -> Self {
        Self {
            scanning: false,
            clearing: false,
            report: self.report.clone(),
            pending_confirm: self.pending_confirm,
            last_message: self.last_message.clone(),
            scan_rx: None,
            clear_rx: None,
            scan_gen: self.scan_gen,
        }
    }
}

impl CacheManagerState {
    /// Start an off-thread scan of Anakot-owned cache buckets.
    pub fn start_scan(&mut self, project_root: Option<&Path>) {
        if self.clearing {
            return;
        }
        let specs = default_bucket_specs(project_root);
        self.scan_gen = self.scan_gen.wrapping_add(1);
        let generation = self.scan_gen;
        let (tx, rx) = mpsc::channel();
        self.scanning = true;
        self.scan_rx = Some(rx);
        std::thread::spawn(move || {
            let report = scan_buckets(&specs);
            let _ = tx.send((generation, report));
        });
    }

    /// Start an off-thread clear for one bucket or all buckets.
    pub fn start_clear(&mut self, project_root: Option<&Path>, target: Option<CacheBucketKind>) {
        if self.clearing {
            return;
        }
        let specs = default_bucket_specs(project_root);
        self.pending_confirm = None;
        self.last_message = None;
        self.clearing = true;
        let (tx, rx) = mpsc::channel();
        self.clear_rx = Some(rx);
        std::thread::spawn(move || {
            let outcome = clear_buckets(&specs, target);
            let _ = tx.send(outcome);
        });
    }

    /// Non-blockingly poll background scan/clear threads. Returns `true` if state changed.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;

        let scan_done = self.scan_rx.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(res) => Some(Some(res)),
            Err(mpsc::TryRecvError::Disconnected) => Some(None),
            Err(mpsc::TryRecvError::Empty) => None,
        });
        if let Some(res) = scan_done {
            self.scan_rx = None;
            self.scanning = false;
            if let Some((generation, report)) = res {
                if generation == self.scan_gen {
                    self.report = Some(report);
                    changed = true;
                }
            }
        }

        let clear_done = self.clear_rx.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(res) => Some(Some(res)),
            Err(mpsc::TryRecvError::Disconnected) => Some(None),
            Err(mpsc::TryRecvError::Empty) => None,
        });
        if let Some(res) = clear_done {
            self.clear_rx = None;
            self.clearing = false;
            if let Some(outcome) = res {
                self.report = Some(outcome.updated_report);
                if let Some(err) = outcome.error {
                    self.last_message = Some((format!("Clear failed: {err}"), true));
                } else {
                    let target_label = outcome
                        .target
                        .map(|k| k.label())
                        .unwrap_or("All caches");
                    self.last_message = Some((
                        format!(
                            "{target_label} cleared ({}, {} {})",
                            format_bytes(outcome.freed_bytes),
                            outcome.removed_files,
                            if outcome.removed_files == 1 {
                                "file"
                            } else {
                                "files"
                            }
                        ),
                        false,
                    ));
                }
                changed = true;
            }
        }

        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_spec(kind: CacheBucketKind, dir: &Path) -> CacheBucketSpec {
        CacheBucketSpec {
            kind,
            path: Some(dir.to_path_buf()),
            allowed_root: Some(dir.to_path_buf()),
        }
    }

    #[test]
    fn cache_format_bytes_human_readable() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_bytes(2 * 1024 * 1024 * 1024), "2.00 GB");
    }

    #[test]
    fn cache_scan_and_clear_per_bucket_and_all() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("workspaces");
        let ptts = tmp.path().join("proj").join(".cache").join("tts");
        let gtts = tmp.path().join("tts");
        let project_json = tmp.path().join("proj").join("project.json");

        fs::create_dir_all(ws.join("demo")).unwrap();
        fs::create_dir_all(&ptts).unwrap();
        fs::create_dir_all(&gtts).unwrap();
        fs::write(ws.join("demo").join("a.bin"), vec![1u8; 100]).unwrap();
        fs::write(ptts.join("vo.wav"), vec![2u8; 250]).unwrap();
        fs::write(gtts.join("shared.wav"), vec![3u8; 150]).unwrap();
        fs::write(&project_json, r#"{"name":"keep"}"#).unwrap();

        let specs = vec![
            test_spec(CacheBucketKind::Workspaces, &ws),
            test_spec(CacheBucketKind::ProjectTts, &ptts),
            test_spec(CacheBucketKind::GlobalTts, &gtts),
        ];

        let scan = scan_buckets(&specs);
        assert_eq!(scan.total_bytes, 500);
        assert_eq!(scan.total_files, 3);

        // Clear only ProjectTts; other buckets and project.json remain untouched.
        let one = clear_buckets(&specs, Some(CacheBucketKind::ProjectTts));
        assert!(one.error.is_none());
        assert_eq!(one.freed_bytes, 250);
        assert_eq!(one.removed_files, 1);
        assert_eq!(one.updated_report.total_bytes, 250);
        assert!(ptts.is_dir(), "bucket root directory stays intact");
        assert!(project_json.is_file(), "project.json must never be deleted");

        // Clear all remaining buckets.
        let all = clear_buckets(&specs, None);
        assert!(all.error.is_none());
        assert_eq!(all.freed_bytes, 250);
        assert_eq!(all.updated_report.total_bytes, 0);
        assert_eq!(all.updated_report.total_files, 0);
    }

    #[test]
    fn cache_path_safety_rejects_traversal_escape_and_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let allowed = tmp.path().join("allowed");
        let outside = tmp.path().join("outside");
        fs::create_dir_all(&allowed).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let secret_file = outside.join("user-footage.mp4");
        fs::write(&secret_file, b"important user media").unwrap();

        // Reject traversal (`..`) and root escape.
        let traversal = allowed.join("..").join("outside");
        assert!(validate_cache_target_within(&traversal, &allowed).is_err());
        assert!(validate_cache_target_within(&outside, &allowed).is_err());
        assert!(validate_cache_target_within(Path::new("/"), &allowed).is_err());

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            // Symlink as bucket root must be refused.
            let link_root = tmp.path().join("symlink-cache");
            symlink(&outside, &link_root).unwrap();
            assert!(clear_directory_contents_safely(&link_root, &link_root).is_err());
            assert!(secret_file.is_file(), "outside file must remain untouched");

            // Symlink inside valid bucket must be unlinked without entering target.
            let inner_link = allowed.join("escape-link");
            symlink(&outside, &inner_link).unwrap();
            let scan = scan_buckets(&[test_spec(CacheBucketKind::GlobalTts, &allowed)]);
            assert_eq!(scan.total_bytes, 0, "scan must not follow symlinks");

            let (_, removed) = clear_directory_contents_safely(&allowed, &allowed).unwrap();
            assert_eq!(removed, 1, "only the symlink itself is unlinked");
            assert!(fs::symlink_metadata(&inner_link).is_err());
            assert!(secret_file.is_file(), "target of inner symlink must survive");
        }
    }
}
