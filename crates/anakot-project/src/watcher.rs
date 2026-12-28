//! Live project filesystem watcher with SHA-256 self-write suppression,
//! content-hash-aware duplicate event deduplication, delayed retry on transient
//! partial JSON writes (3 retries × 40ms), and accurate live [`SceneDiff`].

use crate::diff::{diff_manifests, SceneDiff};
use crate::workspace::{self, MOTION_DIR_NAME, PROJECT_FILE_NAME};
use anakot_core::{normalize_manifest, MotionFileEntry, MotionScene, ProjectManifest};
use chrono::{DateTime, SecondsFormat, Utc};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use thiserror::Error;

/// How long a studio self-write hash stays suppressed.
pub const DEFAULT_SUPPRESSION_TTL: Duration = Duration::from_secs(2);
/// Duplicate OS events for the same `(path, content_hash)` inside this window are coalesced.
pub const EVENT_DEBOUNCE_WINDOW: Duration = Duration::from_millis(80);
/// Number of delayed retries when a non-atomic external JSON write is observed mid-flush.
pub const PARTIAL_JSON_RETRIES: usize = 3;
/// Delay between partial-JSON retry attempts.
pub const PARTIAL_JSON_RETRY_DELAY: Duration = Duration::from_millis(40);

/// Live change observed on disk inside a watched project folder.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum ProjectWatchEvent {
    ProjectUpdated {
        manifest: ProjectManifest,
        diff: Option<SceneDiff>,
    },
    MotionSceneChanged {
        relative_path: String,
        scene: MotionScene,
        raw_json: String,
    },
    MotionFileChanged(MotionFileEntry),
}

#[derive(Debug, Error)]
pub enum WatcherError {
    #[error("failed to start project watcher: {0}")]
    Notify(#[from] notify::Error),
    #[error("failed to read project change: {0}")]
    Io(#[from] std::io::Error),
    #[error("project root does not exist: {0}")]
    MissingRoot(String),
}

/// SHA-256 of file content, hex encoded.
pub fn content_hash(content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn normalize_path(path: &Path) -> PathBuf {
    if let Ok(canonical) = path.canonicalize() {
        return canonical;
    }
    if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
        if let Ok(canonical_parent) = parent.canonicalize() {
            return canonical_parent.join(name);
        }
    }
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    }
}

#[derive(Debug, Default)]
struct SuppressionInner {
    entries: HashMap<PathBuf, Vec<(String, Instant)>>,
}

/// TTL cache of self-written content hashes, keyed by canonical path.
#[derive(Debug)]
pub struct SuppressionCache {
    ttl: Duration,
    inner: Mutex<SuppressionInner>,
}

impl Default for SuppressionCache {
    fn default() -> Self {
        Self::new(DEFAULT_SUPPRESSION_TTL)
    }
}

impl SuppressionCache {
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            inner: Mutex::new(SuppressionInner::default()),
        }
    }

    pub fn suppress(&self, path: impl AsRef<Path>, content: &str) {
        self.suppress_hash(path.as_ref(), content_hash(content));
    }

    pub fn suppress_hash(&self, path: &Path, hash: String) {
        let key = normalize_path(path);
        let mut inner = lock(&self.inner);
        inner
            .entries
            .entry(key)
            .or_default()
            .push((hash, Instant::now()));
    }

    pub fn is_suppressed(&self, path: impl AsRef<Path>, content: &str) -> bool {
        let key = normalize_path(path.as_ref());
        let hash = content_hash(content);
        let mut inner = lock(&self.inner);
        prune_expired(&mut inner, self.ttl);

        inner
            .entries
            .get(&key)
            .map(|hashes| hashes.iter().any(|(cached, _)| cached == &hash))
            .unwrap_or(false)
    }

    pub fn prune(&self) {
        prune_expired(&mut lock(&self.inner), self.ttl);
    }

    pub fn clear(&self) {
        lock(&self.inner).entries.clear();
    }

    pub fn ttl(&self) -> Duration {
        self.ttl
    }
}

fn prune_expired(inner: &mut SuppressionInner, ttl: Duration) {
    inner.entries.retain(|_, hashes| {
        hashes.retain(|(_, inserted)| inserted.elapsed() < ttl);
        !hashes.is_empty()
    });
}

/// Read and parse JSON from `path` with delayed retries for transient partial
/// writes (3 retries × 40ms by default).
pub fn read_json_with_retry<T>(
    path: &Path,
    retries: usize,
    delay: Duration,
) -> Option<(String, T)>
where
    T: serde::de::DeserializeOwned,
{
    for attempt in 0..=retries {
        if let Ok(content) = std::fs::read_to_string(path) {
            if let Ok(parsed) = serde_json::from_str::<T>(&content) {
                return Some((content, parsed));
            }
        }
        if attempt < retries {
            std::thread::sleep(delay);
        }
    }
    None
}

type DebounceMap = HashMap<PathBuf, (String, Instant)>;

/// Running recursive filesystem watcher over a project root.
pub struct ProjectWatcher {
    _watcher: RecommendedWatcher,
    suppression: Arc<SuppressionCache>,
    last_manifest: Arc<Mutex<Option<ProjectManifest>>>,
    root: PathBuf,
}

impl ProjectWatcher {
    /// Start watching `root`, delivering external updates to `handler`.
    pub fn start<F>(
        root: impl AsRef<Path>,
        suppression: Arc<SuppressionCache>,
        mut handler: F,
    ) -> Result<Self, WatcherError>
    where
        F: FnMut(ProjectWatchEvent) + Send + 'static,
    {
        let root = normalize_path(root.as_ref());
        if !root.is_dir() {
            return Err(WatcherError::MissingRoot(root.display().to_string()));
        }

        let initial_manifest = workspace::open_project(&root).ok();
        let last_manifest: Arc<Mutex<Option<ProjectManifest>>> =
            Arc::new(Mutex::new(initial_manifest));

        let watch_root = root.clone();
        let watch_suppression = Arc::clone(&suppression);
        let watch_last_manifest = Arc::clone(&last_manifest);
        let debounce: Arc<Mutex<DebounceMap>> = Arc::new(Mutex::new(HashMap::new()));

        let mut watcher = notify::recommended_watcher(move |result: notify::Result<Event>| {
            let Ok(event) = result else {
                return;
            };
            if matches!(event.kind, EventKind::Access(_)) {
                return;
            }

            for path in event.paths {
                if let Some(payload) = process_path(
                    &watch_root,
                    &watch_suppression,
                    &watch_last_manifest,
                    &debounce,
                    &path,
                ) {
                    handler(payload);
                }
            }
        })?;

        watcher.watch(&root, RecursiveMode::Recursive)?;

        Ok(Self {
            _watcher: watcher,
            suppression,
            last_manifest,
            root,
        })
    }

    /// Convenience helper returning an `mpsc::Receiver<ProjectWatchEvent>`
    /// ready to poll with `try_recv()` on every UI frame.
    pub fn start_channel(
        root: impl AsRef<Path>,
        suppression: Arc<SuppressionCache>,
    ) -> Result<(Self, Receiver<ProjectWatchEvent>), WatcherError> {
        let (tx, rx) = mpsc::channel();
        let watcher = Self::start(root, suppression, move |event| {
            let _ = tx.send(event);
        })?;
        Ok((watcher, rx))
    }

    /// Explicitly update the watcher's baseline manifest (e.g. immediately after
    /// an in-app studio save) so subsequent external diffs reflect only external edits.
    pub fn sync_baseline(&self, mut manifest: ProjectManifest) {
        normalize_manifest(&mut manifest);
        *lock(&self.last_manifest) = Some(manifest);
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn suppression(&self) -> &Arc<SuppressionCache> {
        &self.suppression
    }
}

/// Returns `true` when `(key, hash)` was already processed inside
/// `EVENT_DEBOUNCE_WINDOW`. Distinct content hashes on the same path are NEVER
/// dropped, so rapid consecutive scene commits always deliver every new state.
fn is_duplicate_event(debounce: &Mutex<DebounceMap>, key: &Path, hash: &str) -> bool {
    let now = Instant::now();
    let mut seen = lock(debounce);
    seen.retain(|_, (_, at)| now.duration_since(*at) < Duration::from_secs(5));
    if let Some((prev_hash, last_at)) = seen.get(key) {
        if prev_hash == hash && now.duration_since(*last_at) < EVENT_DEBOUNCE_WINDOW {
            return true;
        }
    }
    seen.insert(key.to_path_buf(), (hash.to_string(), now));
    false
}

fn process_path(
    root: &Path,
    suppression: &SuppressionCache,
    last_manifest: &Arc<Mutex<Option<ProjectManifest>>>,
    debounce: &Mutex<DebounceMap>,
    path: &Path,
) -> Option<ProjectWatchEvent> {
    let normalized = normalize_path(path);
    if !normalized.starts_with(root) {
        return None;
    }
    let relative = normalized.strip_prefix(root).ok()?;

    if relative == Path::new(PROJECT_FILE_NAME) {
        let (content, mut manifest) = read_json_with_retry::<ProjectManifest>(
            &normalized,
            PARTIAL_JSON_RETRIES,
            PARTIAL_JSON_RETRY_DELAY,
        )?;
        normalize_manifest(&mut manifest);
        let hash = content_hash(&content);

        // Even when suppressed as a studio self-write, advance `last_manifest`
        // so the next external AI write computes an accurate delta against the
        // studio's saved state rather than a stale baseline.
        if suppression.is_suppressed(&normalized, &content) {
            *lock(last_manifest) = Some(manifest);
            return None;
        }

        if is_duplicate_event(debounce, &normalized, &hash) {
            return None;
        }

        let diff = {
            let mut prev_guard = lock(last_manifest);
            let computed = prev_guard.as_ref().map(|prev| diff_manifests(prev, &manifest));
            *prev_guard = Some(manifest.clone());
            computed
        };
        return Some(ProjectWatchEvent::ProjectUpdated { manifest, diff });
    }

    let is_motion = relative
        .components()
        .next()
        .is_some_and(|component| component.as_os_str() == MOTION_DIR_NAME);
    if is_motion && is_motion_json(relative) {
        let (content, scene) = read_json_with_retry::<MotionScene>(
            &normalized,
            PARTIAL_JSON_RETRIES,
            PARTIAL_JSON_RETRY_DELAY,
        )?;
        if suppression.is_suppressed(&normalized, &content) {
            return None;
        }
        let hash = content_hash(&content);
        if is_duplicate_event(debounce, &normalized, &hash) {
            return None;
        }
        return Some(ProjectWatchEvent::MotionSceneChanged {
            relative_path: to_slash(relative),
            scene,
            raw_json: content,
        });
    }

    if is_motion && is_motion_source(relative) {
        let content = std::fs::read_to_string(&normalized).ok()?;
        if suppression.is_suppressed(&normalized, &content) {
            return None;
        }
        let hash = content_hash(&content);
        if is_duplicate_event(debounce, &normalized, &hash) {
            return None;
        }
        let updated_at = std::fs::metadata(&normalized)
            .ok()
            .and_then(|meta| meta.modified().ok())
            .map(to_rfc3339);
        return Some(ProjectWatchEvent::MotionFileChanged(MotionFileEntry {
            relative_path: to_slash(relative),
            content,
            updated_at,
        }));
    }

    None
}

fn is_motion_json(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| {
            let lower = name.to_ascii_lowercase();
            lower.ends_with(".motion.json") || lower.ends_with(".json")
        })
}

fn is_motion_source(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("ts") || ext.eq_ignore_ascii_case("tsx"))
}

fn to_slash(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn to_rfc3339(time: std::time::SystemTime) -> String {
    DateTime::<Utc>::from(time).to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Suppress the serialized manifest hash before writing it from the studio.
pub fn suppress_manifest(
    suppression: &SuppressionCache,
    manifest: &ProjectManifest,
) -> Result<String, workspace::WorkspaceError> {
    let content = workspace::serialize_manifest(manifest)?;
    suppression.suppress(
        Path::new(manifest.root_dir.trim()).join(PROJECT_FILE_NAME),
        &content,
    );
    Ok(content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use anakot_core::{create_demo_project, Clip, TrackKind};
    use std::sync::mpsc::RecvTimeoutError;

    #[test]
    fn partial_json_retry_recovers_after_transient_truncation() {
        let tmp = tempfile::tempdir().unwrap();
        let file_path = tmp.path().join("scene.motion.json");
        std::fs::write(&file_path, "{ \"version\": \"1.0\", \"duration\":").unwrap();

        let writer_path = file_path.clone();
        let demo_scene = create_demo_project()
            .motion_scenes
            .into_values()
            .next()
            .unwrap();
        let full_json = serde_json::to_string_pretty(&demo_scene).unwrap();

        let writer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(55));
            std::fs::write(&writer_path, full_json).unwrap();
        });

        let recovered = read_json_with_retry::<MotionScene>(
            &file_path,
            PARTIAL_JSON_RETRIES,
            PARTIAL_JSON_RETRY_DELAY,
        );
        writer.join().unwrap();

        let (_, parsed) = recovered.expect("watcher retry should recover once full JSON lands");
        assert_eq!(parsed.id, demo_scene.id);
    }

    #[test]
    fn watcher_emits_project_update_with_scene_diff_and_suppresses_self_writes() {
        let tmp = tempfile::tempdir().unwrap();
        let mut manifest = workspace::create_project(tmp.path(), "Live AI").unwrap();
        let suppression = Arc::new(SuppressionCache::default());
        let (_watcher, rx) =
            ProjectWatcher::start_channel(tmp.path(), Arc::clone(&suppression)).unwrap();

        // Self-write is suppressed.
        let self_content = suppress_manifest(&suppression, &manifest).unwrap();
        workspace::write_project_file(tmp.path(), &self_content).unwrap();
        assert!(matches!(
            rx.recv_timeout(Duration::from_millis(450)),
            Err(RecvTimeoutError::Timeout)
        ));

        // External AI scene commit emits ProjectUpdated + SceneDiff.
        manifest.clips.push(Clip::new(
            "scene-1",
            "track-v2",
            TrackKind::Video,
            "Scene 1 · Hook",
            0.0,
            4.0,
        ));
        workspace::save_project(&manifest).unwrap();

        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            ProjectWatchEvent::ProjectUpdated { manifest: m, diff } => {
                assert_eq!(m.clips.len(), 1);
                let d = diff.expect("expected SceneDiff");
                assert_eq!(d.added_clip_ids, vec!["scene-1"]);
                assert_eq!(d.latest_scene_time, Some(0.0));
                assert_eq!(d.latest_scene_label.as_deref(), Some("Scene 1 · Hook"));
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn review1_high2_rapid_consecutive_commits_never_dropped() {
        let tmp = tempfile::tempdir().unwrap();
        let mut manifest = workspace::create_project(tmp.path(), "Rapid AI").unwrap();
        manifest.clips.push(Clip::new(
            "seed-1",
            "track-v2",
            TrackKind::Video,
            "Seed 1",
            0.0,
            2.0,
        ));
        manifest.clips.push(Clip::new(
            "seed-2",
            "track-v2",
            TrackKind::Video,
            "Seed 2",
            2.0,
            2.0,
        ));
        workspace::save_project(&manifest).unwrap();

        let (_watcher, rx) =
            ProjectWatcher::start_channel(tmp.path(), Arc::new(SuppressionCache::default()))
                .unwrap();

        // Commit Scene 2 (3 clips total), wait 25ms (< 80ms debounce), commit Scene 3 (4 clips total).
        manifest.clips.push(Clip::new(
            "ai-scene-2",
            "track-v2",
            TrackKind::Video,
            "AI Scene 2",
            4.0,
            3.0,
        ));
        workspace::save_project(&manifest).unwrap();

        std::thread::sleep(Duration::from_millis(25));

        manifest.clips.push(Clip::new(
            "ai-scene-3",
            "track-v2",
            TrackKind::Video,
            "AI Scene 3",
            7.0,
            3.0,
        ));
        workspace::save_project(&manifest).unwrap();

        let mut received = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(ProjectWatchEvent::ProjectUpdated { manifest: m, diff }) => {
                    let count = m.clips.len();
                    received.push((count, diff));
                    if count == 4 {
                        break;
                    }
                }
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => {
                    if received.last().is_some_and(|(c, _)| *c == 4) {
                        break;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }

        let last = received.last().expect("expected at least one update");
        assert_eq!(last.0, 4, "latest 4-clip manifest must never be dropped");
        let last_diff = last.1.as_ref().expect("expected SceneDiff");
        assert!(
            last_diff.added_clip_ids.iter().any(|id| id == "ai-scene-3"),
            "expected ai-scene-3 in SceneDiff, got {:?}",
            last_diff.added_clip_ids
        );
    }

    #[test]
    fn review1_high2_suppressed_self_write_advances_baseline_for_subsequent_ai_diff() {
        let tmp = tempfile::tempdir().unwrap();
        let mut manifest = workspace::create_project(tmp.path(), "Self Baseline").unwrap();
        let suppression = Arc::new(SuppressionCache::default());
        let (_watcher, rx) =
            ProjectWatcher::start_channel(tmp.path(), Arc::clone(&suppression)).unwrap();

        // Suppressed studio self-write adds "user-clip".
        manifest.clips.push(Clip::new(
            "user-clip",
            "track-v1",
            TrackKind::Video,
            "User Edit",
            0.0,
            3.0,
        ));
        let self_content = suppress_manifest(&suppression, &manifest).unwrap();
        workspace::write_project_file(tmp.path(), &self_content).unwrap();

        assert!(matches!(
            rx.recv_timeout(Duration::from_millis(350)),
            Err(RecvTimeoutError::Timeout)
        ));

        // External AI write adds "ai-scene-1".
        manifest.clips.push(Clip::new(
            "ai-scene-1",
            "track-v2",
            TrackKind::Video,
            "AI Scene 1",
            3.0,
            4.0,
        ));
        workspace::save_project(&manifest).unwrap();

        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            ProjectWatchEvent::ProjectUpdated { manifest: m, diff } => {
                assert_eq!(m.clips.len(), 2);
                let d = diff.expect("expected SceneDiff");
                assert_eq!(
                    d.added_clip_ids,
                    vec!["ai-scene-1"],
                    "self-written user-clip must not bleed into AI SceneDiff"
                );
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn watcher_emits_motion_scene_changed_for_json_scenes() {
        let tmp = tempfile::tempdir().unwrap();
        workspace::create_project(tmp.path(), "Motion Watch").unwrap();
        let (_watcher, rx) =
            ProjectWatcher::start_channel(tmp.path(), Arc::new(SuppressionCache::default()))
                .unwrap();

        let demo_scene = create_demo_project()
            .motion_scenes
            .into_values()
            .next()
            .unwrap();
        workspace::write_motion_scene(tmp.path(), "motion/scene-1.motion.json", &demo_scene)
            .unwrap();

        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            ProjectWatchEvent::MotionSceneChanged {
                relative_path,
                scene,
                ..
            } => {
                assert_eq!(relative_path, "motion/scene-1.motion.json");
                assert_eq!(scene.id, demo_scene.id);
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }
}
