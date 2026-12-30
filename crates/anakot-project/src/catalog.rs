//! Local project catalog (`~/.config/anakot/catalog.json`) with atomic writes,
//! corruption fallback, canonical-path deduplication, display-name renaming,
//! search, and missing-folder detection.

use crate::workspace::{atomic_write, project_file, WorkspaceError};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Maximum number of catalog entries retained by default.
pub const MAX_CATALOG_ENTRIES: usize = 200;

/// One local project tracked in the Anakot Projects hub catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectCatalogEntry {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub last_opened_at: String,
}

impl ProjectCatalogEntry {
    /// Returns `true` when the project folder or its `project.json` no longer exists on disk.
    pub fn is_missing(&self) -> bool {
        !project_file(&self.path).is_file()
    }

    /// Human-readable status line for the Projects hub row.
    pub fn status_label(&self, now: DateTime<Utc>) -> String {
        if self.is_missing() {
            return "Missing folder".to_string();
        }
        format_relative_last_opened(&self.last_opened_at, now)
    }
}

/// Format an RFC3339 timestamp as a compact `"Last opened …"` string.
pub fn format_relative_last_opened(rfc3339: &str, now: DateTime<Utc>) -> String {
    let Ok(parsed) = DateTime::parse_from_rfc3339(rfc3339) else {
        return "Last opened recently".to_string();
    };
    let delta = now.signed_duration_since(parsed.with_timezone(&Utc));
    let secs = delta.num_seconds();
    if secs < 60 {
        "Last opened just now".to_string()
    } else if secs < 3600 {
        format!("Last opened {}m ago", secs / 60)
    } else if secs < 86_400 {
        format!("Last opened {}h ago", secs / 3600)
    } else if secs < 86_400 * 30 {
        format!("Last opened {}d ago", secs / 86_400)
    } else {
        format!("Last opened {}", parsed.format("%Y-%m-%d"))
    }
}

/// Persisted collection of local projects shown in the Projects hub.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectCatalog {
    pub entries: Vec<ProjectCatalogEntry>,
}

/// Legacy `recent_projects.json` entry shape imported seamlessly on first load.
#[derive(Debug, Clone, Deserialize)]
struct LegacyRecentEntry {
    name: String,
    path: PathBuf,
    #[serde(default)]
    last_opened: String,
}

impl ProjectCatalog {
    /// Load a catalog from `path`. Missing or corrupt files safely fall back to
    /// an empty catalog.
    pub fn load_from(path: &Path) -> Self {
        let Ok(bytes) = fs::read(path) else {
            return Self::default();
        };
        let mut catalog: Self = serde_json::from_slice(&bytes).unwrap_or_default();
        catalog.normalize();
        catalog
    }

    /// Load `catalog_path`, migrating entries from `legacy_recent_path` if
    /// `catalog_path` does not yet exist.
    pub fn load_or_migrate(catalog_path: &Path, legacy_recent_path: &Path) -> Self {
        if catalog_path.is_file() {
            return Self::load_from(catalog_path);
        }
        let Ok(bytes) = fs::read(legacy_recent_path) else {
            return Self::default();
        };
        let legacy: Vec<LegacyRecentEntry> = serde_json::from_slice(&bytes).unwrap_or_default();
        let mut catalog = Self::default();
        for item in legacy {
            if item.path.as_os_str().is_empty() {
                continue;
            }
            let ts = if item.last_opened.trim().is_empty() {
                now_rfc3339()
            } else {
                item.last_opened
            };
            let name = derive_display_name(&item.path, &item.name);
            catalog.entries.push(ProjectCatalogEntry {
                id: new_entry_id(),
                name,
                path: item.path,
                created_at: ts.clone(),
                last_opened_at: ts,
            });
        }
        catalog.normalize();
        catalog
    }

    /// Persist atomically to `path` (temp file + rename).
    pub fn save_to(&self, path: &Path) -> Result<(), WorkspaceError> {
        let mut clean = self.clone();
        clean.normalize();
        let json = serde_json::to_string_pretty(&clean)?;
        atomic_write(path, &json)
    }

    /// Register or update a project folder and touch its `last_opened_at` timestamp,
    /// deduplicating by canonical path and moving it to the top of the catalog.
    pub fn register_and_touch(&mut self, project_root: &Path, name: &str) -> ProjectCatalogEntry {
        let canonical = canonical_or_raw(project_root);
        let now = now_rfc3339();
        let display_name = derive_display_name(&canonical, name);

        let mut preserved_id = None;
        let mut preserved_created = None;
        self.entries.retain(|entry| {
            if canonical_or_raw(&entry.path) == canonical {
                if preserved_id.is_none() {
                    preserved_id = Some(entry.id.clone());
                }
                if preserved_created.is_none() && !entry.created_at.is_empty() {
                    preserved_created = Some(entry.created_at.clone());
                }
                false
            } else {
                true
            }
        });

        let entry = ProjectCatalogEntry {
            id: preserved_id.unwrap_or_else(new_entry_id),
            name: display_name,
            path: canonical,
            created_at: preserved_created.unwrap_or_else(|| now.clone()),
            last_opened_at: now,
        };
        self.entries.insert(0, entry.clone());
        self.normalize();
        entry
    }

    /// Remove a project entry from the catalog by `id`. Never deletes project files on disk.
    pub fn remove_by_id(&mut self, id: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.id != id);
        self.entries.len() != before
    }

    /// Update only the catalog display name for `id` (does not move or rename folders on disk).
    pub fn rename_display_name(&mut self, id: &str, new_name: &str) -> Result<(), String> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return Err("Project name cannot be empty".to_string());
        }
        let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) else {
            return Err("Project entry not found".to_string());
        };
        entry.name = trimmed.chars().take(120).collect();
        Ok(())
    }

    /// Return entries matching `query` (case-insensitive substring match against
    /// display name or path), ordered by most recently opened first.
    pub fn search<'a>(&'a self, query: &str) -> Vec<&'a ProjectCatalogEntry> {
        let needle = query.trim().to_ascii_lowercase();
        let mut results: Vec<&ProjectCatalogEntry> = self
            .entries
            .iter()
            .filter(|entry| {
                if needle.is_empty() {
                    return true;
                }
                entry.name.to_ascii_lowercase().contains(&needle)
                    || entry
                        .path
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .contains(&needle)
            })
            .collect();
        results.sort_by(|a, b| {
            b.last_opened_at
                .cmp(&a.last_opened_at)
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        });
        results
    }

    pub fn find_by_id(&self, id: &str) -> Option<&ProjectCatalogEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    fn normalize(&mut self) {
        let mut seen: Vec<PathBuf> = Vec::with_capacity(self.entries.len());
        let mut deduped = Vec::with_capacity(self.entries.len());
        for mut entry in self.entries.drain(..) {
            if entry.path.as_os_str().is_empty() {
                continue;
            }
            if entry.id.trim().is_empty() {
                entry.id = new_entry_id();
            }
            entry.name = derive_display_name(&entry.path, &entry.name);
            let canon = canonical_or_raw(&entry.path);
            if seen.iter().any(|p| p == &canon) {
                continue;
            }
            seen.push(canon);
            deduped.push(entry);
        }
        deduped.sort_by(|a, b| b.last_opened_at.cmp(&a.last_opened_at));
        deduped.truncate(MAX_CATALOG_ENTRIES);
        self.entries = deduped;
    }
}

/// Default parent directory for newly created local projects.
pub fn default_projects_root() -> PathBuf {
    if let Ok(dir) = std::env::var("ANAKOT_PROJECTS_DIR") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    dirs::video_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(std::env::temp_dir)
        .join("Anakot Projects")
}

/// Sanitize a user-provided project display name into a safe single-segment folder name.
pub fn sanitize_project_folder_name(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    if trimmed.is_empty() {
        "Untitled Project".to_string()
    } else {
        trimmed.chars().take(80).collect()
    }
}

/// Pick the first non-existent folder path under `parent` for `name` (appending ` 2`, ` 3`, …).
pub fn allocate_unique_project_folder(parent: &Path, name: &str) -> Result<PathBuf, WorkspaceError> {
    let base = sanitize_project_folder_name(name);
    fs::create_dir_all(parent)?;
    for idx in 1..=9999 {
        let folder_name = if idx == 1 {
            base.clone()
        } else {
            format!("{base} {idx}")
        };
        let candidate = parent.join(folder_name);
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(WorkspaceError::InvalidPath(
        "could not allocate a unique project folder name".to_string(),
    ))
}

fn canonical_or_raw(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn derive_display_name(path: &Path, preferred: &str) -> String {
    let trimmed = preferred.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Untitled Project".to_string())
}

fn new_entry_id() -> String {
    format!("cat_{}", uuid::Uuid::new_v4().simple())
}

fn now_rfc3339() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::create_project;

    #[test]
    fn catalog_atomic_save_load_and_corrupt_recovery() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("cfg").join("catalog.json");

        assert!(ProjectCatalog::load_from(&path).entries.is_empty());

        let proj = tmp.path().join("My Video");
        create_project(&proj, "My Video").unwrap();

        let mut cat = ProjectCatalog::default();
        let entry = cat.register_and_touch(&proj, "My Video");
        assert!(!entry.is_missing());
        cat.save_to(&path).unwrap();

        let loaded = ProjectCatalog::load_from(&path);
        assert_eq!(loaded.entries.len(), 1);
        assert_eq!(loaded.entries[0].id, entry.id);
        assert_eq!(loaded.entries[0].name, "My Video");

        // Corrupt JSON recovers cleanly to an empty catalog instead of panicking.
        fs::write(&path, b"{ invalid json ]]]").unwrap();
        assert!(ProjectCatalog::load_from(&path).entries.is_empty());
    }

    #[test]
    fn catalog_deduplicates_paths_orders_by_last_opened_and_searches() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_a = tmp.path().join("Alpha Film");
        let proj_b = tmp.path().join("Beta Reel");
        create_project(&proj_a, "Alpha Film").unwrap();
        create_project(&proj_b, "Beta Reel").unwrap();

        let mut cat = ProjectCatalog::default();
        let a = cat.register_and_touch(&proj_a, "Alpha Film");
        let b = cat.register_and_touch(&proj_b, "Beta Reel");
        // Set explicit timestamps so ordering is deterministic regardless of wall-clock granularity.
        cat.entries
            .iter_mut()
            .find(|e| e.id == a.id)
            .unwrap()
            .last_opened_at = "2025-12-29T10:00:00Z".into();
        cat.entries
            .iter_mut()
            .find(|e| e.id == b.id)
            .unwrap()
            .last_opened_at = "2025-12-30T10:00:00Z".into();

        // Registering Alpha again via an uncanonicalized path deduplicates and preserves its id.
        let non_canon_a = proj_a.join(".").join("..").join("Alpha Film");
        let a_again = cat.register_and_touch(&non_canon_a, "Alpha Film");
        assert_eq!(a_again.id, a.id);
        assert_eq!(cat.entries.len(), 2);

        // Search matches both name and path case-insensitively.
        assert_eq!(cat.search("alpha").len(), 1);
        assert_eq!(cat.search("BETA REEL").len(), 1);
        assert_eq!(cat.search("reel").len(), 1);
        assert!(cat.search("nonexistent").is_empty());

        // Ordering persists across save/reload.
        let file = tmp.path().join("catalog.json");
        cat.save_to(&file).unwrap();
        let reloaded = ProjectCatalog::load_from(&file);
        assert_eq!(reloaded.entries[0].id, a.id);
        assert_eq!(reloaded.entries[1].id, b.id);
    }

    #[test]
    fn catalog_remove_never_deletes_files_and_detects_missing_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("Keep My Files");
        create_project(&proj, "Keep My Files").unwrap();

        let mut cat = ProjectCatalog::default();
        let entry = cat.register_and_touch(&proj, "Keep My Files");
        assert!(!entry.is_missing());

        // Rename updates only catalog display name; folder stays untouched.
        cat.rename_display_name(&entry.id, "Renamed Display").unwrap();
        assert_eq!(cat.find_by_id(&entry.id).unwrap().name, "Renamed Display");
        assert!(proj.join("project.json").is_file());

        // Removing from catalog must NEVER delete files on disk.
        assert!(cat.remove_by_id(&entry.id));
        assert!(cat.entries.is_empty());
        assert!(proj.join("project.json").is_file());

        // Missing folder detection when a tracked folder is deleted externally.
        let gone = tmp.path().join("Deleted Later");
        create_project(&gone, "Deleted Later").unwrap();
        let gone_entry = cat.register_and_touch(&gone, "Deleted Later");
        fs::remove_dir_all(&gone).unwrap();
        assert!(cat.find_by_id(&gone_entry.id).unwrap().is_missing());
        assert_eq!(
            cat.find_by_id(&gone_entry.id)
                .unwrap()
                .status_label(Utc::now()),
            "Missing folder"
        );
    }

    #[test]
    fn catalog_migrates_legacy_recent_projects_file() {
        let tmp = tempfile::tempdir().unwrap();
        let legacy = tmp.path().join("recent_projects.json");
        let catalog_path = tmp.path().join("catalog.json");
        let proj = tmp.path().join("Old Project");
        create_project(&proj, "Old Project").unwrap();
        fs::write(
            &legacy,
            serde_json::to_string(&serde_json::json!([
                {
                    "name": "Old Project",
                    "path": proj,
                    "last_opened": "2026-12-28T12:00:00Z"
                }
            ]))
            .unwrap(),
        )
        .unwrap();

        let migrated = ProjectCatalog::load_or_migrate(&catalog_path, &legacy);
        assert_eq!(migrated.entries.len(), 1);
        assert_eq!(migrated.entries[0].name, "Old Project");
    }
}
