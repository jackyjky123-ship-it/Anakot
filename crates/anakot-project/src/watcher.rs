//! Live project filesystem watcher with SHA-256 self-write suppression,
//! delayed retry on transient partial JSON writes (3 retries × 40ms),
//! and live [`SceneDiff`] reporting.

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
/// Duplicate OS events for the same path inside this window are coalesced.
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

/// Running recursive filesystem watcher over a project root.
pub struct ProjectWatcher {
    _watcher: RecommendedWatcher,
    suppression: Arc<SuppressionCache>,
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
        let debounce: Arc<Mutex<HashMap<PathBuf, Instant>>> = Arc::new(Mutex::new(HashMap::new()));

        let mut watcher = notify::recommended_watcher(move |result: notify::Result<Event>| {
            let Ok(event) = result else {
                return;
            };
            if matches!(event.kind, EventKind::Access(_)) {
                return;
            }

            for path in event.paths {
                let Some(payload) =
                    process_path(&watch_root, &watch_suppression, &last_manifest, &path)
                else {
                    continue;
                };

                let key = normalize_path(&path);
                let now = Instant::now();
                {
                    let mut seen = lock(&debounce);
                    seen.retain(|_, at| now.duration_since(*at) < Duration::from_secs(5));
                    if let Some(last) = seen.get(&key) {
                        if now.duration_since(*last) < EVENT_DEBOUNCE_WINDOW {
                            continue;
                        }
                    }
                    seen.insert(key, now);
                }

                handler(payload);
            }
        })?;

        watcher.watch(&root, RecursiveMode::Recursive)?;

        Ok(Self {
            _watcher: watcher,
            suppression,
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

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn suppression(&self) -> &Arc<SuppressionCache> {
        &self.suppression
    }
}

fn process_path(
    root: &Path,
    suppression: &SuppressionCache,
    last_manifest: &Arc<Mutex<Option<ProjectManifest>>>,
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
        if suppression.is_suppressed(&normalized, &content) {
            return None;
        }
        normalize_manifest(&mut manifest);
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
        // Write truncated JSON initially.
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
        let (_watcher, rx) = ProjectWatcher::start_channel(tmp.path(), Arc::clone(&suppression))
            .unwrap();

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
