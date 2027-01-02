//! Project workspace persistence, atomic `project.json` + `motion/*.motion.json`
//! I/O, live filesystem watcher with partial-JSON retry, and [`SceneDiff`].

pub mod catalog;
pub mod diff;
pub mod watcher;
pub mod workspace;

pub use catalog::{
    allocate_unique_project_folder, default_projects_root, format_relative_last_opened,
    sanitize_project_folder_name, ProjectCatalog, ProjectCatalogEntry, MAX_CATALOG_ENTRIES,
};
pub use diff::{diff_manifests, SceneDiff};
pub use watcher::{
    content_hash, suppress_manifest, ProjectWatchEvent, ProjectWatcher, SuppressionCache,
    WatcherError, DEFAULT_SUPPRESSION_TTL, EVENT_DEBOUNCE_WINDOW, PARTIAL_JSON_RETRIES,
    PARTIAL_JSON_RETRY_DELAY,
};
pub use workspace::{
    append_agent_history, atomic_write, atomic_write_bytes, cleanup_export_overlay_dir,
    create_export_overlay_dir, create_project, create_project_with_settings, default_tracks,
    list_learned_skill_proposals, open_project, project_file, read_active_learned_skills,
    read_agent_history, read_motion_files, read_motion_scenes, read_project_preferences,
    resolve_ai_editor_path, resolve_motion_path, resolve_project_workspace, save_chat_attachment,
    save_project, save_project_as, scrub_sensitive_text, scrub_sensitive_text_with,
    serialize_manifest,
    validate_overlay_dir_path, write_motion_file, write_motion_scene, write_project_file,
    write_project_preferences, WorkspaceError, AI_EDITOR_DIR_NAME, MOTION_DIR_NAME,
    PROJECT_FILE_NAME,
};
