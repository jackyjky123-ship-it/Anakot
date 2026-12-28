//! Multi-track FFmpeg video export (Task 3).
//!
//! Tauri command: `export_video`
//! Tauri event: `export:progress` (`ExportProgress`)

pub mod ffmpeg;
pub(crate) mod filter_graph;

use crate::media::MediaError;
use crate::models::project::{ExportProgress, ExportRequest};
use tauri::{AppHandle, Emitter};
use thiserror::Error;

/// Event name emitted with [`ExportProgress`] payloads during export.
pub const EVENT_EXPORT_PROGRESS: &str = "export:progress";

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("required binary not found on PATH: {0}")]
    ToolMissing(&'static str),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid export request: {0}")]
    InvalidRequest(String),
    #[error("ffmpeg export failed: {0}")]
    Ffmpeg(String),
    #[error("media error: {0}")]
    Media(#[from] MediaError),
}

/// Tauri command `export_video`.
///
/// Builds the FFmpeg multi-track export command, runs it, and emits
/// `export:progress` events to the frontend. Returns the output `.mp4` path.
#[tauri::command]
pub async fn export_video(app: AppHandle, request: ExportRequest) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let emitter = app.clone();
        ffmpeg::export_video_blocking(&request, move |progress: ExportProgress| {
            let _ = emitter.emit(EVENT_EXPORT_PROGRESS, progress);
        })
        .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_event_name_matches_ipc_contract() {
        assert_eq!(EVENT_EXPORT_PROGRESS, "export:progress");
    }

    #[test]
    fn tauri_fs_config_allows_dot_ai_editor_export_overlays() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../../tauri.conf.json"))
                .expect("valid tauri.conf.json");
        assert_eq!(
            conf.pointer("/plugins/fs/requireLiteralLeadingDot")
                .and_then(|v| v.as_bool()),
            Some(false),
            "plugins.fs.requireLiteralLeadingDot must be false so tauri-plugin-fs allows .ai-editor/export_overlays on Unix"
        );

        let cap: serde_json::Value =
            serde_json::from_str(include_str!("../../capabilities/default.json"))
                .expect("valid capabilities/default.json");
        let perms = cap
            .get("permissions")
            .and_then(|v| v.as_array())
            .expect("permissions array in capabilities/default.json");

        for required in ["fs:allow-mkdir", "fs:allow-write-file", "fs:allow-remove"] {
            assert!(
                perms.iter().any(|p| p.as_str() == Some(required)),
                "capabilities/default.json must grant {required}"
            );
        }

        let scope_allows: Vec<&str> = perms
            .iter()
            .filter(|p| p.get("identifier").and_then(|v| v.as_str()) == Some("fs:scope"))
            .filter_map(|p| p.get("allow").and_then(|v| v.as_array()))
            .flatten()
            .filter_map(|entry| entry.get("path").and_then(|v| v.as_str()))
            .collect();

        assert!(
            scope_allows.contains(&"**"),
            "fs:scope must allow '**' for project-scoped overlay paths"
        );
        assert!(
            scope_allows.contains(&"**/.ai-editor/**"),
            "fs:scope must explicitly allow '**/.ai-editor/**' for export overlays"
        );
    }
}
