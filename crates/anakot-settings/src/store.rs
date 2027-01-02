//! Versioned JSON persistence for preferences.
//!
//! On-disk format (schema v2):
//!
//! ```json
//! {
//!   "schema_version": 2,
//!   "saved_at": "2026-12-31T13:00:00+00:00",
//!   "key_values": { "show_guides": true, "caption_font_size": 48 },
//!   "trusted_sources": []
//! }
//! ```
//!
//! Only explicitly-set preferences are written to `key_values`, so future
//! default changes reach users who never touched a setting. Unknown keys and
//! unknown top-level fields are preserved verbatim across saves. Legacy flat
//! v1 `AppSettings` files migrate transparently on load. Corrupt files are
//! backed up to `settings.json.bak` and replaced by defaults with a
//! non-fatal [`SettingsWarning`].

use crate::registry::{PreferenceId, PreferenceValue, ValidationError, REGISTRY};
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Current on-disk schema version.
pub const SCHEMA_VERSION: u64 = 2;
/// File name inside the Anakot config directory.
pub const SETTINGS_FILE_NAME: &str = "settings.json";
/// Full override of the settings file path.
pub const SETTINGS_PATH_ENV: &str = "ANAKOT_SETTINGS_PATH";
/// Override of the Anakot config directory (shared with other config files).
pub const CONFIG_DIR_ENV: &str = "ANAKOT_CONFIG_DIR";

const KEY_SCHEMA_VERSION: &str = "schema_version";
const KEY_SAVED_AT: &str = "saved_at";
const KEY_VALUES: &str = "key_values";
const KEY_TRUSTED_SOURCES: &str = "trusted_sources";

// ---------------------------------------------------------------------------
// Path resolution
// ---------------------------------------------------------------------------

/// `ANAKOT_SETTINGS_PATH` → `ANAKOT_CONFIG_DIR/settings.json` →
/// `<config_dir>/anakot/settings.json`.
pub fn resolve_settings_path() -> PathBuf {
    resolve_settings_path_with(|key| std::env::var_os(key))
}

/// Same as [`resolve_settings_path`] with an injectable environment lookup,
/// so tests never mutate process-global state.
pub fn resolve_settings_path_with(lookup: impl Fn(&str) -> Option<OsString>) -> PathBuf {
    if let Some(path) = lookup(SETTINGS_PATH_ENV).and_then(non_blank_path) {
        return path;
    }
    if let Some(dir) = lookup(CONFIG_DIR_ENV).and_then(non_blank_path) {
        return dir.join(SETTINGS_FILE_NAME);
    }
    default_config_dir().join(SETTINGS_FILE_NAME)
}

/// Platform config directory for Anakot (`~/.config/anakot` on Linux).
pub fn default_config_dir() -> PathBuf {
    dirs::config_dir()
        .map(|d| d.join("anakot"))
        .or_else(|| dirs::home_dir().map(|h| h.join(".config").join("anakot")))
        .unwrap_or_else(|| PathBuf::from(".config").join("anakot"))
}

fn non_blank_path(value: OsString) -> Option<PathBuf> {
    match value.to_str() {
        Some(s) => {
            let trimmed = s.trim();
            (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
        }
        None => (!value.is_empty()).then(|| PathBuf::from(value)),
    }
}

// ---------------------------------------------------------------------------
// Errors & warnings
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("could not read settings from {location}: {source}")]
    Read { location: String, source: io::Error },
    #[error("could not write settings to {location}: {source}")]
    Write { location: String, source: io::Error },
    #[error("could not encode settings: {0}")]
    Encode(#[from] serde_json::Error),
    #[error(transparent)]
    Validation(#[from] ValidationError),
}

/// Non-fatal problems found while loading. Surface them as toasts/logs;
/// the store always falls back to safe values.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingsWarning {
    /// File was unreadable as settings JSON; defaults are in use.
    CorruptFile {
        location: String,
        reason: String,
        backup: Option<PathBuf>,
        backup_error: Option<String>,
    },
    /// File exists but could not be read (e.g. permissions).
    ReadFailed { location: String, reason: String },
    /// A legacy flat file was migrated to the current schema.
    MigratedLegacy { from_version: u64 },
    /// File was written by a newer Anakot; known keys were loaded best-effort.
    NewerSchema { found: u64 },
    /// A known key had an unusable value; its default is used and the raw
    /// value is preserved until the preference is changed.
    InvalidValue { key: String, reason: String },
    /// A known key was out of bounds and was clamped.
    ClampedValue { key: String, from: Value, to: Value },
}

impl fmt::Display for SettingsWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CorruptFile {
                location,
                reason,
                backup,
                backup_error,
            } => {
                write!(
                    f,
                    "Settings file {location} is corrupt ({reason}); using defaults"
                )?;
                if let Some(path) = backup {
                    write!(f, ", backup saved to {}", path.display())?;
                }
                if let Some(err) = backup_error {
                    write!(f, ", backup failed: {err}")?;
                }
                Ok(())
            }
            Self::ReadFailed { location, reason } => {
                write!(
                    f,
                    "Could not read settings {location} ({reason}); using defaults"
                )
            }
            Self::MigratedLegacy { from_version } => {
                write!(
                    f,
                    "Migrated settings from schema v{from_version} to v{SCHEMA_VERSION}"
                )
            }
            Self::NewerSchema { found } => write!(
                f,
                "Settings were saved by a newer Anakot (schema v{found}); unknown fields are kept"
            ),
            Self::InvalidValue { key, reason } => {
                write!(f, "Ignored invalid setting `{key}`: {reason}")
            }
            Self::ClampedValue { key, from, to } => {
                write!(f, "Setting `{key}` = {from} was out of range; using {to}")
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Backends
// ---------------------------------------------------------------------------

/// Storage abstraction for the serialized settings document.
pub trait SettingsBackend: Send + fmt::Debug {
    /// Human-readable location for messages.
    fn location(&self) -> String;
    /// Filesystem path, if file-backed.
    fn path(&self) -> Option<&Path> {
        None
    }
    /// Read the raw document. `Ok(None)` when nothing is stored yet.
    fn read(&self) -> Result<Option<Vec<u8>>, SettingsError>;
    /// Replace the stored document atomically.
    fn write(&self, bytes: &[u8]) -> Result<(), SettingsError>;
    /// Keep a copy of an unparseable document; returns where it went.
    fn backup_corrupt(&self, bytes: &[u8]) -> Result<Option<PathBuf>, SettingsError>;
}

/// JSON file backend with atomic replace and private config directories.
#[derive(Debug, Clone)]
pub struct JsonFileBackend {
    path: PathBuf,
}

impl JsonFileBackend {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// `settings.json` → `settings.json.bak`.
    pub fn backup_path(&self) -> PathBuf {
        let mut name = self
            .path
            .file_name()
            .map(|n| n.to_os_string())
            .unwrap_or_else(|| OsString::from(SETTINGS_FILE_NAME));
        name.push(".bak");
        self.path.with_file_name(name)
    }
}

impl SettingsBackend for JsonFileBackend {
    fn location(&self) -> String {
        self.path.display().to_string()
    }

    fn path(&self) -> Option<&Path> {
        Some(&self.path)
    }

    fn read(&self) -> Result<Option<Vec<u8>>, SettingsError> {
        match fs::read(&self.path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(SettingsError::Read {
                location: self.location(),
                source,
            }),
        }
    }

    fn write(&self, bytes: &[u8]) -> Result<(), SettingsError> {
        write_atomic(&self.path, bytes).map_err(|source| SettingsError::Write {
            location: self.location(),
            source,
        })
    }

    fn backup_corrupt(&self, bytes: &[u8]) -> Result<Option<PathBuf>, SettingsError> {
        let backup = self.backup_path();
        write_atomic(&backup, bytes).map_err(|source| SettingsError::Write {
            location: backup.display().to_string(),
            source,
        })?;
        Ok(Some(backup))
    }
}

/// In-memory backend for tests and headless demos. Clones share storage.
#[derive(Debug, Clone, Default)]
pub struct MemoryBackend {
    contents: Arc<Mutex<Option<Vec<u8>>>>,
    backup: Arc<Mutex<Option<Vec<u8>>>>,
}

impl MemoryBackend {
    pub fn new(initial: Option<Vec<u8>>) -> Self {
        Self {
            contents: Arc::new(Mutex::new(initial)),
            backup: Arc::default(),
        }
    }

    pub fn contents(&self) -> Option<Vec<u8>> {
        lock(&self.contents).clone()
    }

    pub fn backup(&self) -> Option<Vec<u8>> {
        lock(&self.backup).clone()
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl SettingsBackend for MemoryBackend {
    fn location(&self) -> String {
        "<memory>".to_string()
    }

    fn read(&self) -> Result<Option<Vec<u8>>, SettingsError> {
        Ok(self.contents())
    }

    fn write(&self, bytes: &[u8]) -> Result<(), SettingsError> {
        *lock(&self.contents) = Some(bytes.to_vec());
        Ok(())
    }

    fn backup_corrupt(&self, bytes: &[u8]) -> Result<Option<PathBuf>, SettingsError> {
        *lock(&self.backup) = Some(bytes.to_vec());
        Ok(None)
    }
}

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Write `bytes` to a unique sibling temp file, fsync, then rename over
/// `path`. Creates missing parent directories with mode `0o700` on Unix.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    ensure_private_dir(parent)?;
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| SETTINGS_FILE_NAME.to_string());
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".{file_name}.{}.{seq}.tmp", std::process::id()));

    let result = (|| -> io::Result<()> {
        let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        // Keep the existing file's permissions (e.g. a user-tightened 0600).
        if let Ok(existing) = fs::metadata(path) {
            let _ = fs::set_permissions(&tmp, existing.permissions());
        }
        fs::rename(&tmp, path)?;
        sync_dir(parent);
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    if let Ok(handle) = fs::File::open(dir) {
        let _ = handle.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

// ---------------------------------------------------------------------------
// Read access shared by store and snapshot
// ---------------------------------------------------------------------------

/// Typed getters over resolved preference values.
pub trait PreferenceSource {
    fn value(&self, id: PreferenceId) -> &PreferenceValue;

    fn bool(&self, id: PreferenceId) -> bool {
        self.value(id)
            .as_bool()
            .or_else(|| id.meta().default_value().as_bool())
            .unwrap_or(false)
    }

    fn int(&self, id: PreferenceId) -> i64 {
        self.value(id)
            .as_int()
            .or_else(|| id.meta().default_value().as_int())
            .unwrap_or(0)
    }

    fn float(&self, id: PreferenceId) -> f64 {
        self.value(id)
            .as_float()
            .or_else(|| id.meta().default_value().as_float())
            .unwrap_or(0.0)
    }

    fn text(&self, id: PreferenceId) -> &str {
        self.value(id).as_text().unwrap_or_default()
    }

    /// Typed choice; falls back to the enum default for unexpected keys.
    fn choice<T: crate::registry::ChoicePreference>(&self, id: PreferenceId) -> T {
        T::from_key(self.text(id)).unwrap_or_default()
    }

    /// RGBA bytes for a color preference.
    fn color_rgba(&self, id: PreferenceId) -> [u8; 4] {
        crate::registry::parse_hex_color(self.text(id))
            .or_else(|| {
                id.meta()
                    .default_value()
                    .as_text()
                    .and_then(crate::registry::parse_hex_color)
            })
            .unwrap_or([0, 0, 0, 255])
    }
}

/// Immutable copy of every resolved preference value.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsSnapshot {
    values: Vec<PreferenceValue>,
}

impl SettingsSnapshot {
    /// All registry defaults.
    pub fn defaults() -> Self {
        Self {
            values: REGISTRY.iter().map(|m| m.default_value()).collect(),
        }
    }
}

impl Default for SettingsSnapshot {
    fn default() -> Self {
        Self::defaults()
    }
}

impl PreferenceSource for SettingsSnapshot {
    fn value(&self, id: PreferenceId) -> &PreferenceValue {
        &self.values[id.index()]
    }
}

// ---------------------------------------------------------------------------
// Store
// ---------------------------------------------------------------------------

/// Outcome of a successful [`SettingsStore::set`].
#[derive(Debug, Clone, PartialEq)]
pub struct SetOutcome {
    /// The normalized value now stored.
    pub value: PreferenceValue,
    /// Input was clamped/truncated.
    pub clamped: bool,
    /// Resolved value differs from before.
    pub changed: bool,
}

/// A user-trusted project folder persisted in `settings.json`'s `trusted_sources`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TrustedSource {
    pub path: String,
    pub label: String,
    pub added_at: String,
}

fn normalize_trust_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn parse_trusted_source(val: &Value) -> Option<TrustedSource> {
    let obj = val.as_object()?;
    let path = obj.get("path")?.as_str()?.trim();
    if path.is_empty() {
        return None;
    }
    let default_label = Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(path);
    let label = obj
        .get("label")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_label)
        .to_string();
    let added_at = obj
        .get("added_at")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Some(TrustedSource {
        path: path.to_string(),
        label,
        added_at,
    })
}

/// Loaded, validated preferences plus everything needed to write them back
/// without losing data.
#[derive(Debug)]
pub struct SettingsStore {
    backend: Box<dyn SettingsBackend>,
    values: Vec<PreferenceValue>,
    explicit: BTreeSet<PreferenceId>,
    /// Known keys whose stored value failed validation, kept verbatim.
    preserved_raw: Map<String, Value>,
    unknown_keys: Map<String, Value>,
    extra_fields: Map<String, Value>,
    trusted_sources: Value,
    dirty: BTreeSet<PreferenceId>,
    unsaved: bool,
    warnings: Vec<SettingsWarning>,
}

impl SettingsStore {
    /// Open the store at the resolved default path.
    pub fn open_default() -> Self {
        Self::open(resolve_settings_path())
    }

    /// Open a JSON file store. Never fails: problems become warnings.
    pub fn open(path: impl Into<PathBuf>) -> Self {
        Self::with_backend(Box::new(JsonFileBackend::new(path)))
    }

    /// Open with any backend.
    pub fn with_backend(backend: Box<dyn SettingsBackend>) -> Self {
        let mut store = Self {
            backend,
            values: SettingsSnapshot::defaults().values,
            explicit: BTreeSet::new(),
            preserved_raw: Map::new(),
            unknown_keys: Map::new(),
            extra_fields: Map::new(),
            trusted_sources: Value::Array(Vec::new()),
            dirty: BTreeSet::new(),
            unsaved: false,
            warnings: Vec::new(),
        };
        store.load_from_backend();
        store
    }

    /// Re-read the backend (e.g. after an external edit). Keys whose
    /// resolved value changed are marked dirty.
    pub fn reload(&mut self) {
        let before = std::mem::take(&mut self.values);
        self.load_from_backend();
        for id in PreferenceId::all() {
            if before[id.index()] != self.values[id.index()] {
                self.dirty.insert(id);
            }
        }
    }

    fn reset_state(&mut self) {
        self.values = SettingsSnapshot::defaults().values;
        self.explicit.clear();
        self.preserved_raw.clear();
        self.unknown_keys.clear();
        self.extra_fields.clear();
        self.trusted_sources = Value::Array(Vec::new());
        self.unsaved = false;
    }

    fn load_from_backend(&mut self) {
        self.reset_state();
        let bytes = match self.backend.read() {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return,
            Err(err) => {
                let reason = match &err {
                    SettingsError::Read { source, .. } => source.to_string(),
                    other => other.to_string(),
                };
                self.warnings.push(SettingsWarning::ReadFailed {
                    location: self.backend.location(),
                    reason,
                });
                return;
            }
        };

        if bytes.iter().all(u8::is_ascii_whitespace) {
            self.warnings.push(SettingsWarning::CorruptFile {
                location: self.backend.location(),
                reason: "file is empty".to_string(),
                backup: None,
                backup_error: None,
            });
            return;
        }

        match serde_json::from_slice::<Value>(&bytes) {
            Ok(Value::Object(root)) => {
                if let Err(reason) = self.ingest_document(root) {
                    self.reset_state();
                    self.recover_corrupt(&bytes, reason);
                }
            }
            Ok(_) => self.recover_corrupt(&bytes, "top level is not a JSON object".to_string()),
            Err(err) => self.recover_corrupt(&bytes, err.to_string()),
        }
    }

    fn recover_corrupt(&mut self, bytes: &[u8], reason: String) {
        let (backup, backup_error) = match self.backend.backup_corrupt(bytes) {
            Ok(path) => (path, None),
            Err(err) => (None, Some(err.to_string())),
        };
        self.warnings.push(SettingsWarning::CorruptFile {
            location: self.backend.location(),
            reason,
            backup,
            backup_error,
        });
    }

    fn ingest_document(&mut self, mut root: Map<String, Value>) -> Result<(), String> {
        let key_values = match root.remove(KEY_SCHEMA_VERSION) {
            // Legacy v1: flat `AppSettings` object.
            None => {
                self.warnings
                    .push(SettingsWarning::MigratedLegacy { from_version: 1 });
                self.unsaved = true;
                root
            }
            Some(version) => {
                let version = version
                    .as_u64()
                    .ok_or_else(|| format!("invalid {KEY_SCHEMA_VERSION}: {version}"))?;
                if version < SCHEMA_VERSION {
                    self.warnings.push(SettingsWarning::MigratedLegacy {
                        from_version: version,
                    });
                    self.unsaved = true;
                }
                if version <= 1 {
                    root
                } else {
                    if version > SCHEMA_VERSION {
                        self.warnings
                            .push(SettingsWarning::NewerSchema { found: version });
                    }
                    let key_values = match root.remove(KEY_VALUES) {
                        None => Map::new(),
                        Some(Value::Object(map)) => map,
                        Some(_) => return Err(format!("`{KEY_VALUES}` is not an object")),
                    };
                    if let Some(trusted) = root.remove(KEY_TRUSTED_SOURCES) {
                        self.trusted_sources = trusted;
                    }
                    root.remove(KEY_SAVED_AT);
                    self.extra_fields = root;
                    key_values
                }
            }
        };

        for (key, raw) in key_values {
            let Some(id) = PreferenceId::from_key(&key) else {
                self.unknown_keys.insert(key, raw);
                continue;
            };
            match id.meta().validate_json(&raw) {
                Ok(normalized) => {
                    if normalized.clamped {
                        self.warnings.push(SettingsWarning::ClampedValue {
                            key: key.clone(),
                            from: raw.clone(),
                            to: normalized.value.to_json(),
                        });
                    }
                    self.values[id.index()] = normalized.value;
                    self.explicit.insert(id);
                }
                Err(err) => {
                    self.warnings.push(SettingsWarning::InvalidValue {
                        key: key.clone(),
                        reason: err.to_string(),
                    });
                    self.preserved_raw.insert(key, raw);
                }
            }
        }
        Ok(())
    }

    /// Serialize the full document that [`save`](Self::save) would write.
    pub fn to_document(&self) -> Value {
        let mut key_values = self.unknown_keys.clone();
        for (key, raw) in &self.preserved_raw {
            key_values.insert(key.clone(), raw.clone());
        }
        for id in &self.explicit {
            key_values.insert(id.key().to_string(), self.values[id.index()].to_json());
        }
        let mut root = self.extra_fields.clone();
        root.insert(KEY_SCHEMA_VERSION.to_string(), Value::from(SCHEMA_VERSION));
        root.insert(
            KEY_SAVED_AT.to_string(),
            Value::String(chrono::Utc::now().to_rfc3339()),
        );
        root.insert(KEY_VALUES.to_string(), Value::Object(key_values));
        root.insert(
            KEY_TRUSTED_SOURCES.to_string(),
            self.trusted_sources.clone(),
        );
        Value::Object(root)
    }

    /// Persist atomically through the backend.
    pub fn save(&mut self) -> Result<(), SettingsError> {
        let mut bytes = serde_json::to_vec_pretty(&self.to_document())?;
        bytes.push(b'\n');
        self.backend.write(&bytes)?;
        self.unsaved = false;
        Ok(())
    }

    /// Save only if something changed since the last load/save.
    pub fn save_if_needed(&mut self) -> Result<bool, SettingsError> {
        if !self.unsaved {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    /// Validate, normalize, and store a value.
    pub fn set(
        &mut self,
        id: PreferenceId,
        value: impl Into<PreferenceValue>,
    ) -> Result<SetOutcome, ValidationError> {
        let normalized = id.meta().validate(&value.into())?;
        Ok(self.apply(id, normalized.value, normalized.clamped))
    }

    /// Validate and store a raw JSON value.
    pub fn set_json(
        &mut self,
        id: PreferenceId,
        value: &Value,
    ) -> Result<SetOutcome, ValidationError> {
        let normalized = id.meta().validate_json(value)?;
        Ok(self.apply(id, normalized.value, normalized.clamped))
    }

    /// Parse free-form control input (e.g. `"24px"`, `"#FFF"`) and store it.
    /// On error nothing changes, so the UI can revert its text field.
    pub fn set_input(
        &mut self,
        id: PreferenceId,
        input: &str,
    ) -> Result<SetOutcome, ValidationError> {
        let normalized = id.meta().parse_input(input)?;
        Ok(self.apply(id, normalized.value, normalized.clamped))
    }

    fn apply(&mut self, id: PreferenceId, value: PreferenceValue, clamped: bool) -> SetOutcome {
        let changed = self.values[id.index()] != value;
        let newly_explicit = self.explicit.insert(id);
        let dropped_raw = self.preserved_raw.remove(id.key()).is_some();
        if changed {
            self.values[id.index()] = value.clone();
            self.dirty.insert(id);
        }
        if changed || newly_explicit || dropped_raw {
            self.unsaved = true;
        }
        SetOutcome {
            value,
            clamped,
            changed,
        }
    }

    /// Return a preference to its default. Returns `true` if the resolved
    /// value changed.
    pub fn reset(&mut self, id: PreferenceId) -> bool {
        let default = id.meta().default_value();
        let changed = self.values[id.index()] != default;
        let was_explicit = self.explicit.remove(&id);
        let dropped_raw = self.preserved_raw.remove(id.key()).is_some();
        if changed {
            self.values[id.index()] = default;
            self.dirty.insert(id);
        }
        if changed || was_explicit || dropped_raw {
            self.unsaved = true;
        }
        changed
    }

    /// Reset every known preference. Unknown keys are left untouched.
    pub fn reset_all(&mut self) {
        for id in PreferenceId::all() {
            self.reset(id);
        }
    }

    pub fn is_default(&self, id: PreferenceId) -> bool {
        self.values[id.index()] == id.meta().default_value()
    }

    pub fn is_explicit(&self, id: PreferenceId) -> bool {
        self.explicit.contains(&id)
    }

    pub fn snapshot(&self) -> SettingsSnapshot {
        SettingsSnapshot {
            values: self.values.clone(),
        }
    }

    /// Keys whose resolved value changed since the previous call, in
    /// registry order. Drives live runtime updates.
    pub fn take_dirty_keys(&mut self) -> Vec<PreferenceId> {
        std::mem::take(&mut self.dirty).into_iter().collect()
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.unsaved
    }

    pub fn warnings(&self) -> &[SettingsWarning] {
        &self.warnings
    }

    pub fn take_warnings(&mut self) -> Vec<SettingsWarning> {
        std::mem::take(&mut self.warnings)
    }

    /// Unknown `key_values` entries preserved for forward compatibility.
    pub fn unknown_keys(&self) -> &Map<String, Value> {
        &self.unknown_keys
    }

    /// Raw `trusted_sources` JSON value (includes legacy/unknown elements preserved verbatim).
    pub fn trusted_sources(&self) -> &Value {
        &self.trusted_sources
    }

    /// Typed view of trusted folder entries, ignoring legacy/unknown array elements.
    pub fn trusted_source_entries(&self) -> Vec<TrustedSource> {
        let Some(arr) = self.trusted_sources.as_array() else {
            return Vec::new();
        };
        arr.iter().filter_map(parse_trusted_source).collect()
    }

    /// Returns `true` if `path` matches or is contained within a trusted folder.
    pub fn is_path_trusted(&self, path: &Path) -> bool {
        let target = normalize_trust_path(path);
        self.trusted_source_entries()
            .into_iter()
            .any(|entry| target.starts_with(normalize_trust_path(Path::new(&entry.path))))
    }

    /// Add `path` to `trusted_sources` if not already present (by canonical path).
    /// Non-path legacy elements in `trusted_sources` are preserved verbatim.
    pub fn trust_path(&mut self, path: &Path, label: Option<&str>) -> bool {
        let normalized = normalize_trust_path(path);
        if self
            .trusted_source_entries()
            .into_iter()
            .any(|entry| normalize_trust_path(Path::new(&entry.path)) == normalized)
        {
            return false;
        }
        let path_str = normalized.to_string_lossy().into_owned();
        let entry_label = label
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                normalized
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&path_str)
                    .to_string()
            });
        let entry = TrustedSource {
            path: path_str,
            label: entry_label,
            added_at: chrono::Utc::now().to_rfc3339(),
        };
        let encoded = match serde_json::to_value(entry) {
            Ok(v) => v,
            Err(_) => return false,
        };
        if !self.trusted_sources.is_array() {
            self.trusted_sources = Value::Array(Vec::new());
        }
        if let Some(arr) = self.trusted_sources.as_array_mut() {
            arr.push(encoded);
            self.unsaved = true;
            return true;
        }
        false
    }

    /// Remove any trusted folder entry matching `stored_path` verbatim or canonically.
    /// Non-path legacy elements in `trusted_sources` are preserved verbatim.
    pub fn untrust_path(&mut self, stored_path: &str) -> bool {
        let target_norm = normalize_trust_path(Path::new(stored_path));
        let Some(arr) = self.trusted_sources.as_array_mut() else {
            return false;
        };
        let before = arr.len();
        arr.retain(|item| {
            let Some(entry) = parse_trusted_source(item) else {
                return true;
            };
            entry.path != stored_path && normalize_trust_path(Path::new(&entry.path)) != target_norm
        });
        let changed = arr.len() != before;
        if changed {
            self.unsaved = true;
        }
        changed
    }

    /// Remove all typed trusted folder entries while preserving non-path legacy elements.
    pub fn clear_trusted_sources(&mut self) -> bool {
        let Some(arr) = self.trusted_sources.as_array_mut() else {
            return false;
        };
        let before = arr.len();
        arr.retain(|item| parse_trusted_source(item).is_none());
        let changed = arr.len() != before;
        if changed {
            self.unsaved = true;
        }
        changed
    }

    pub fn path(&self) -> Option<&Path> {
        self.backend.path()
    }

    pub fn location(&self) -> String {
        self.backend.location()
    }
}

impl PreferenceSource for SettingsStore {
    fn value(&self, id: PreferenceId) -> &PreferenceValue {
        &self.values[id.index()]
    }
}
