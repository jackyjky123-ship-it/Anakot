//! Welcome screen persistence helpers: recent-projects list stored under the
//! user config directory (`~/.config/anakot/recent_projects.json`) and unique
//! new-project location creation.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[cfg(test)]
pub const MAX_RECENT_PROJECTS: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentProject {
    pub name: String,
    pub path: PathBuf,
    #[serde(default)]
    pub last_opened: String,
}

/// Resolve the Anakot config directory (honors `ANAKOT_CONFIG_DIR` for tests).
pub fn config_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("ANAKOT_CONFIG_DIR") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    dirs::config_dir()
        .map(|d| d.join("anakot"))
        .or_else(|| dirs::home_dir().map(|h| h.join(".config").join("anakot")))
        .unwrap_or_else(|| PathBuf::from(".config").join("anakot"))
}

pub fn recent_projects_path() -> PathBuf {
    config_dir().join("recent_projects.json")
}

pub fn catalog_path() -> PathBuf {
    config_dir().join("catalog.json")
}

/// Default parent directory for brand-new projects created from the Projects hub.
pub fn default_projects_root() -> PathBuf {
    anakot_project::default_projects_root()
}

/// Open a project folder in the OS file manager without blocking the UI thread.
pub fn reveal_in_file_manager(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err("Project folder no longer exists on disk".to_string());
    }
    #[cfg(target_os = "linux")]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(path);
        c
    };
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("explorer");
        c.arg(path);
        c
    };
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not open file manager: {e}"))
}

#[cfg(test)]
pub fn load_recent_projects_from(path: &Path) -> Vec<RecentProject> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    let mut items: Vec<RecentProject> = serde_json::from_slice(&bytes).unwrap_or_default();
    items.retain(|item| !item.path.as_os_str().is_empty());
    items.truncate(MAX_RECENT_PROJECTS);
    items
}

pub fn save_recent_projects_from(path: &Path, items: &[RecentProject]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_vec_pretty(items).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, &json).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

/// Record a project as most-recent, deduplicating by canonical path and
/// returning the updated list (also persisted to disk on a best-effort basis).
#[cfg(test)]
pub fn record_recent_project_at(
    config_file: &Path,
    project_root: &Path,
    name: &str,
) -> Vec<RecentProject> {
    let canonical = fs::canonicalize(project_root).unwrap_or_else(|_| project_root.to_path_buf());
    let mut items = load_recent_projects_from(config_file);
    items.retain(|item| {
        let item_canon = fs::canonicalize(&item.path).unwrap_or_else(|_| item.path.clone());
        item_canon != canonical
    });
    items.insert(
        0,
        RecentProject {
            name: if name.trim().is_empty() {
                canonical
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Untitled Project".to_string())
            } else {
                name.trim().to_string()
            },
            path: canonical,
            last_opened: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        },
    );
    items.truncate(MAX_RECENT_PROJECTS);
    let _ = save_recent_projects_from(config_file, &items);
    items
}

fn sanitize_project_dir_name(name: &str) -> String {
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

/// Create a brand-new project folder under `parent` with a unique name and the
/// standard Anakot scaffold (`project.json`, `motion/`, `assets/`, `.ai-editor/`).
#[cfg(test)]
pub fn create_welcome_project(parent: &Path, name: &str) -> Result<PathBuf, String> {
    create_project_with_options(parent, name, 1920, 1080, 30.0)
}

/// Create a new project folder under `parent` with custom canvas dimensions and FPS.
pub fn create_project_with_options(
    parent: &Path,
    name: &str,
    width: u32,
    height: u32,
    fps: f64,
) -> Result<PathBuf, String> {
    let base = sanitize_project_dir_name(name);
    let candidate = anakot_project::allocate_unique_project_folder(parent, &base)
        .map_err(|e| format!("Could not prepare projects folder: {e}"))?;
    anakot_project::create_project_with_settings(&candidate, &base, width, height, fps)
        .map_err(|e| format!("Could not create project: {e}"))?;
    Ok(fs::canonicalize(&candidate).unwrap_or(candidate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_projects_roundtrip_dedupes_and_prefers_latest() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = tmp.path().join("config").join("recent_projects.json");
        let proj_a = tmp.path().join("Project A");
        let proj_b = tmp.path().join("Project B");
        fs::create_dir_all(&proj_a).unwrap();
        fs::create_dir_all(&proj_b).unwrap();

        assert!(load_recent_projects_from(&cfg).is_empty());
        let items = record_recent_project_at(&cfg, &proj_a, "Project A");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "Project A");
        assert_eq!(items[0].path, fs::canonicalize(&proj_a).unwrap());
        assert!(!items[0].last_opened.is_empty());

        let items = record_recent_project_at(&cfg, &proj_b, "");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "Project B");

        // Re-opening Project A moves it back to the top without duplicating.
        let items = record_recent_project_at(&cfg, &proj_a, "Project A Renamed");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "Project A Renamed");
        assert_eq!(items[1].name, "Project B");
        assert_eq!(load_recent_projects_from(&cfg), items);
    }

    #[test]
    fn create_welcome_project_scaffolds_unique_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let first = create_welcome_project(tmp.path(), "My Edit").unwrap();
        assert!(first.join("project.json").is_file());
        assert!(first.join("motion").is_dir());
        assert!(first.join("assets").is_dir());
        assert!(first.join(".ai-editor").is_dir());

        let second = create_welcome_project(tmp.path(), "My Edit").unwrap();
        assert_ne!(first, second);
        assert_eq!(second.file_name().unwrap().to_string_lossy(), "My Edit 2");
        assert!(second.join("project.json").is_file());

        let sanitized = create_welcome_project(tmp.path(), "  Bad/Name:*?  ").unwrap();
        assert!(sanitized.join("project.json").is_file());
        assert!(!sanitized
            .file_name()
            .unwrap()
            .to_string_lossy()
            .contains('/'));
    }
}
