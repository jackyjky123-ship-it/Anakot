//! Local SHA-256 audio cache and persisted daily quota counters.

use anakot_core::TtsQuotaStatus;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

pub const CACHE_DIR_REL: &str = ".cache/tts";
pub const DEFAULT_ESTIMATED_LIMIT: u32 = 100;
pub const QUOTA_FILE_NAME: &str = "quota.json";

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);
static QUOTA_LOCK: Mutex<()> = Mutex::new(());

fn lock_quota() -> std::sync::MutexGuard<'static, ()> {
    QUOTA_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn today_utc() -> String {
    Utc::now().format("%Y-%m-%d").to_string()
}

pub fn cache_dir(project_root: &Path) -> PathBuf {
    project_root.join(".cache").join("tts")
}

pub fn relative_audio_path(key: &str) -> String {
    format!("{CACHE_DIR_REL}/{key}.wav")
}

pub fn cache_key(model: &str, voice: &str, style_prompt: Option<&str>, text: &str) -> String {
    let payload = serde_json::json!([model, voice, style_prompt, text]);
    let serialized = serde_json::to_string(&payload).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(serialized.as_bytes());
    hex::encode(hasher.finalize())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheMetadata {
    #[serde(default = "default_metadata_version")]
    pub version: u32,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub voice: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_prompt: Option<String>,
    #[serde(default)]
    pub duration_sec: f64,
    #[serde(default)]
    pub chunks_count: usize,
    #[serde(default)]
    pub created_at: String,
}

fn default_metadata_version() -> u32 {
    1
}

impl CacheMetadata {
    pub fn new(
        key: impl Into<String>,
        model: impl Into<String>,
        voice: impl Into<String>,
        style_prompt: Option<String>,
        duration_sec: f64,
        chunks_count: usize,
    ) -> Self {
        Self {
            version: default_metadata_version(),
            key: key.into(),
            model: model.into(),
            voice: voice.into(),
            style_prompt,
            duration_sec,
            chunks_count,
            created_at: Utc::now().to_rfc3339(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CachedAudio {
    pub wav_path: PathBuf,
    pub wav_bytes: Vec<u8>,
    pub metadata: Option<CacheMetadata>,
}

pub fn cache_wav_path(project_root: &Path, key: &str) -> PathBuf {
    cache_dir(project_root).join(format!("{key}.wav"))
}

pub fn cache_metadata_path(project_root: &Path, key: &str) -> PathBuf {
    cache_dir(project_root).join(format!("{key}.json"))
}

pub fn lookup_cache(project_root: &Path, key: &str) -> Option<CachedAudio> {
    let wav_path = cache_wav_path(project_root, key);
    let wav_bytes = fs::read(&wav_path).ok()?;
    if wav_bytes.is_empty() {
        return None;
    }
    let metadata = fs::read_to_string(cache_metadata_path(project_root, key))
        .ok()
        .and_then(|raw| serde_json::from_str::<CacheMetadata>(&raw).ok());
    Some(CachedAudio {
        wav_path,
        wav_bytes,
        metadata,
    })
}

pub fn store_cache(
    project_root: &Path,
    key: &str,
    wav_bytes: &[u8],
    metadata: &CacheMetadata,
) -> Result<PathBuf, String> {
    fs::create_dir_all(cache_dir(project_root)).map_err(|err| err.to_string())?;
    let wav_path = cache_wav_path(project_root, key);
    atomic_write_bytes(&wav_path, wav_bytes)?;
    let mut meta_json = serde_json::to_string_pretty(metadata).map_err(|err| err.to_string())?;
    meta_json.push('\n');
    atomic_write_bytes(&cache_metadata_path(project_root, key), meta_json.as_bytes())?;
    Ok(wav_path)
}

pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("invalid path: {}", path.display()))?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("invalid file name: {}", path.display()))?;
    fs::create_dir_all(parent).map_err(|err| err.to_string())?;

    let sequence = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        sequence
    ));

    let write_result = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.to_string());
    }

    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.to_string());
    }
    Ok(())
}

pub fn quota_path(project_root: Option<&Path>) -> Result<PathBuf, String> {
    match project_root {
        Some(root) => Ok(cache_dir(root).join(QUOTA_FILE_NAME)),
        None => Ok(crate::gemini_client::config_dir()?.join(QUOTA_FILE_NAME)),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct QuotaDisk {
    #[serde(default)]
    date: String,
    #[serde(default)]
    requests_today: u32,
    #[serde(default)]
    cache_hits_today: u32,
    #[serde(default = "default_estimated_limit")]
    estimated_limit: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rate_limit_retry_after_sec: Option<u64>,
}

fn default_estimated_limit() -> u32 {
    DEFAULT_ESTIMATED_LIMIT
}

impl QuotaDisk {
    fn fresh(date: &str) -> Self {
        Self {
            date: date.to_string(),
            requests_today: 0,
            cache_hits_today: 0,
            estimated_limit: DEFAULT_ESTIMATED_LIMIT,
            last_error: None,
            rate_limit_retry_after_sec: None,
        }
    }

    fn to_status(&self) -> TtsQuotaStatus {
        TtsQuotaStatus {
            date: self.date.clone(),
            requests_today: self.requests_today,
            cache_hits_today: self.cache_hits_today,
            estimated_limit: self.estimated_limit,
            last_error: self.last_error.clone(),
            rate_limit_retry_after_sec: self.rate_limit_retry_after_sec,
        }
    }
}

fn status_to_disk(status: &TtsQuotaStatus) -> QuotaDisk {
    QuotaDisk {
        date: status.date.clone(),
        requests_today: status.requests_today,
        cache_hits_today: status.cache_hits_today,
        estimated_limit: if status.estimated_limit == 0 {
            DEFAULT_ESTIMATED_LIMIT
        } else {
            status.estimated_limit
        },
        last_error: status.last_error.clone(),
        rate_limit_retry_after_sec: status.rate_limit_retry_after_sec,
    }
}

fn read_disk(path: &Path) -> Option<QuotaDisk> {
    let raw = fs::read_to_string(path).ok()?;
    let mut disk: QuotaDisk = serde_json::from_str(&raw).ok()?;
    if disk.estimated_limit == 0 {
        disk.estimated_limit = DEFAULT_ESTIMATED_LIMIT;
    }
    if disk.date.trim().is_empty() {
        return None;
    }
    Some(disk)
}

fn write_disk(path: &Path, disk: &QuotaDisk) -> Result<(), String> {
    let mut json = serde_json::to_string_pretty(disk).map_err(|err| err.to_string())?;
    json.push('\n');
    atomic_write_bytes(path, json.as_bytes())
}

fn normalize_for_date(mut disk: QuotaDisk, today: &str) -> (QuotaDisk, bool) {
    let mut changed = false;
    if disk.estimated_limit == 0 {
        disk.estimated_limit = DEFAULT_ESTIMATED_LIMIT;
        changed = true;
    }
    if disk.date != today {
        disk.date = today.to_string();
        disk.requests_today = 0;
        disk.cache_hits_today = 0;
        disk.last_error = None;
        disk.rate_limit_retry_after_sec = None;
        changed = true;
    }
    (disk, changed)
}

pub fn load_quota_for_date(project_root: Option<&Path>, today: &str) -> TtsQuotaStatus {
    let path = match quota_path(project_root) {
        Ok(path) => path,
        Err(_) => return QuotaDisk::fresh(today).to_status(),
    };

    let guard = lock_quota();
    let (disk, changed) = match read_disk(&path) {
        Some(disk) => normalize_for_date(disk, today),
        None => (QuotaDisk::fresh(today), true),
    };
    if changed {
        let _ = write_disk(&path, &disk);
    }
    drop(guard);
    disk.to_status()
}

pub fn load_quota(project_root: Option<&Path>) -> TtsQuotaStatus {
    load_quota_for_date(project_root, &today_utc())
}

pub fn save_quota(project_root: Option<&Path>, status: &TtsQuotaStatus) -> Result<(), String> {
    let path = quota_path(project_root)?;
    let disk = status_to_disk(status);
    let _guard = lock_quota();
    write_disk(&path, &disk)
}

fn update_quota<F>(
    project_root: Option<&Path>,
    today: &str,
    mutate: F,
) -> Result<TtsQuotaStatus, String>
where
    F: FnOnce(&mut QuotaDisk),
{
    let path = quota_path(project_root)?;
    let _guard = lock_quota();
    let disk = read_disk(&path).unwrap_or_else(|| QuotaDisk::fresh(today));
    let (mut disk, _changed) = normalize_for_date(disk, today);
    mutate(&mut disk);
    write_disk(&path, &disk)?;
    Ok(disk.to_status())
}

pub fn record_request(project_root: Option<&Path>, today: &str) -> Result<TtsQuotaStatus, String> {
    update_quota(project_root, today, |disk| {
        disk.requests_today = disk.requests_today.saturating_add(1);
        disk.last_error = None;
        disk.rate_limit_retry_after_sec = None;
    })
}

pub fn record_cache_hit(project_root: Option<&Path>, today: &str) -> Result<TtsQuotaStatus, String> {
    update_quota(project_root, today, |disk| {
        disk.cache_hits_today = disk.cache_hits_today.saturating_add(1);
    })
}

pub fn record_error(
    project_root: Option<&Path>,
    today: &str,
    error: &str,
    retry_after_sec: Option<u64>,
) -> Result<TtsQuotaStatus, String> {
    update_quota(project_root, today, |disk| {
        disk.last_error = Some(error.to_string());
        disk.rate_limit_retry_after_sec = retry_after_sec;
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quota_persists_and_resets_across_dates() {
        let tmp = tempfile::tempdir().unwrap();
        let root = Some(tmp.path());
        record_request(root, "2026-12-26").unwrap();
        record_cache_hit(root, "2026-12-26").unwrap();
        let day1 = load_quota_for_date(root, "2026-12-26");
        assert_eq!(day1.requests_today, 1);
        assert_eq!(day1.cache_hits_today, 1);

        let day2 = load_quota_for_date(root, "2026-12-27");
        assert_eq!(day2.requests_today, 0);
        assert_eq!(day2.cache_hits_today, 0);
    }
}
