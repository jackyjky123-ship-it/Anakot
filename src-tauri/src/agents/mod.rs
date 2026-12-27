//! Desktop AI coding agent bridge and interactive PTY session manager (Task 4).
//!
//! Tauri commands:
//! - `detect_ai_providers`, `list_ai_models`, `agent_provider_login`
//! - `pty_spawn`, `pty_write`, `pty_resize`, `pty_kill`
//! - `agent_send_prompt`, `agent_stop`
//! - `read_agent_history`, `append_agent_history`, `save_chat_attachment`
//! - `read_project_preferences`, `write_project_preferences`
//! - `list_learned_skill_proposals`, `resolve_learned_skill_proposal`
//!
//! Tauri events:
//! - `agent:pty-output` (`PtyOutputEvent`)
//! - `agent:pty-exit` (`PtyExitEvent`)
//! - `agent:chat-event` (`AgentChatEvent`)

pub mod clipboard;
pub mod context_builder;
pub mod dispatcher;
pub mod providers;
pub mod pty_manager;
pub mod skill;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};

use crate::models::agent::{
    AgentHistoryEntry, AgentPromptRequest, AiModelInfo, AiProviderId, AiProviderInfo,
    ChatImageAttachment, ClipboardImagePayload, LearnedSkillEntry, LearnedSkillProposal,
    ProjectPreferences,
};
use crate::project::{workspace as project_workspace, ProjectWatcherState};
use std::path::Path;
use dispatcher::RunRegistry;
use pty_manager::{PtyManager, PtySpawnRequest};

pub const EVENT_AGENT_PTY_OUTPUT: &str = "agent:pty-output";
pub const EVENT_AGENT_PTY_EXIT: &str = "agent:pty-exit";
pub const EVENT_AGENT_CHAT_EVENT: &str = "agent:chat-event";

/// Managed state holding live PTY sessions and active agent runs.
pub struct AgentState {
    pub pty: PtyManager,
    pub runs: Arc<RunRegistry>,
}

impl Default for AgentState {
    fn default() -> Self {
        Self {
            pty: PtyManager::new(),
            runs: Arc::new(RunRegistry::new()),
        }
    }
}

impl AgentState {
    pub fn new() -> Self {
        Self::default()
    }
}

fn default_shell_program() -> String {
    #[cfg(windows)]
    {
        std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".to_string())
    }
    #[cfg(not(windows))]
    {
        if let Ok(shell) = std::env::var("SHELL") {
            let trimmed = shell.trim();
            if !trimmed.is_empty() && std::path::Path::new(trimmed).is_file() {
                return trimmed.to_string();
            }
        }
        "/bin/sh".to_string()
    }
}

#[tauri::command]
pub async fn detect_ai_providers(
    custom_paths: Option<HashMap<String, String>>,
) -> Result<Vec<AiProviderInfo>, String> {
    tokio::task::spawn_blocking(move || {
        Ok(providers::detect_providers(custom_paths.as_ref()))
    })
    .await
    .map_err(|err| err.to_string())?
}

/// Models offered by a provider account. Queries the live CLI catalog when the
/// provider supports it and falls back to the curated catalog otherwise.
#[tauri::command]
pub async fn list_ai_models(
    provider_id: AiProviderId,
    custom_binary_path: Option<String>,
    force_refresh: Option<bool>,
) -> Result<Vec<AiModelInfo>, String> {
    tokio::task::spawn_blocking(move || {
        Ok(providers::list_models_with_refresh(
            provider_id,
            custom_binary_path.as_deref(),
            force_refresh.unwrap_or(false),
        ))
    })
    .await
    .map_err(|err| err.to_string())?
}

/// Start the provider's guided account sign-in inside a hidden PTY. The UI
/// streams the output through the existing PTY events and renders a clean
/// sign-in flow instead of exposing the terminal.
#[tauri::command]
pub fn agent_provider_login(
    app: AppHandle,
    state: State<'_, AgentState>,
    session_id: String,
    provider_id: AiProviderId,
    custom_binary_path: Option<String>,
    target: Option<String>,
) -> Result<(), String> {
    let binary = providers::resolve_binary(provider_id, custom_binary_path.as_deref())?;
    let args = providers::build_login_args(provider_id, target.as_deref());
    let cwd = std::env::current_dir()
        .ok()
        .filter(|path| path.is_dir())
        .or_else(|| dirs::home_dir().filter(|path| path.is_dir()))
        .or_else(|| std::env::temp_dir().canonicalize().ok())
        .ok_or_else(|| "Could not resolve a working directory for sign-in".to_string())?;

    let output_app = app.clone();
    let exit_app = app;
    state.pty.spawn(
        PtySpawnRequest {
            session_id,
            cwd,
            program: binary.to_string_lossy().into_owned(),
            args,
            cols: 120,
            rows: 32,
        },
        move |event| {
            let _ = output_app.emit(EVENT_AGENT_PTY_OUTPUT, event);
        },
        move |event| {
            providers::clear_model_cache();
            let _ = exit_app.emit(EVENT_AGENT_PTY_EXIT, event);
        },
    )
}

#[tauri::command]
pub fn pty_spawn(
    app: AppHandle,
    state: State<'_, AgentState>,
    session_id: String,
    cwd: String,
    provider_id: Option<AiProviderId>,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let cwd_path = PathBuf::from(cwd.trim());
    if !cwd_path.is_dir() {
        return Err(format!(
            "PTY working directory does not exist: {}",
            cwd_path.display()
        ));
    }

    let (program, args) = match provider_id {
        Some(id) => {
            let binary = providers::resolve_binary(id, None)?;
            (
                binary.to_string_lossy().into_owned(),
                providers::build_interactive_args(id),
            )
        }
        None => (default_shell_program(), Vec::new()),
    };

    let output_app = app.clone();
    let exit_app = app;
    state.pty.spawn(
        PtySpawnRequest {
            session_id,
            cwd: cwd_path,
            program,
            args,
            cols,
            rows,
        },
        move |event| {
            let _ = output_app.emit(EVENT_AGENT_PTY_OUTPUT, event);
        },
        move |event| {
            let _ = exit_app.emit(EVENT_AGENT_PTY_EXIT, event);
        },
    )
}

#[tauri::command]
pub fn pty_write(state: State<'_, AgentState>, session_id: String, data: String) -> Result<(), String> {
    state.pty.write(&session_id, &data)
}

#[tauri::command]
pub fn pty_resize(
    state: State<'_, AgentState>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    state.pty.resize(&session_id, cols, rows)
}

#[tauri::command]
pub fn pty_kill(state: State<'_, AgentState>, session_id: String) -> Result<(), String> {
    state.pty.kill(&session_id)
}

#[tauri::command]
pub fn agent_send_prompt(
    app: AppHandle,
    state: State<'_, AgentState>,
    watcher: State<'_, ProjectWatcherState>,
    request: AgentPromptRequest,
) -> Result<String, String> {
    let resolved_root = dispatcher::resolve_project_workspace(&request.project_root);
    let is_relative_workspace = !Path::new(request.project_root.trim()).is_absolute();
    let project_file = project_workspace::project_file(&resolved_root);

    // Ensure the live workspace (including the starter demo project) has an
    // up-to-date project.json on disk and an active file watcher so AI edits
    // stream straight back into the timeline & preview.
    if is_relative_workspace || !project_file.is_file() {
        let _ = std::fs::create_dir_all(&resolved_root);
        let _ = std::fs::create_dir_all(resolved_root.join(project_workspace::MOTION_DIR_NAME));
        if let Ok(content) = project_workspace::serialize_manifest(&request.manifest) {
            watcher.suppression().suppress(&project_file, &content);
            let _ = project_workspace::write_project_file(&resolved_root, &content);
        }
    }
    if !watcher.is_watching() {
        let _ = watcher.watch(app.clone(), &resolved_root);
    }

    let chat_app = app;
    dispatcher::spawn_agent_run(request, &state.runs, move |event| {
        let _ = chat_app.emit(EVENT_AGENT_CHAT_EVENT, event);
    })
}

#[tauri::command]
pub fn agent_stop(state: State<'_, AgentState>, run_id: String) -> Result<(), String> {
    state.runs.stop(&run_id);
    Ok(())
}

fn resolve_command_root(root_dir: &str) -> Result<PathBuf, String> {
    let trimmed = root_dir.trim();
    if trimmed.is_empty() {
        return Err("project root cannot be empty".to_string());
    }
    Ok(dispatcher::resolve_project_workspace(trimmed))
}

#[tauri::command]
pub fn read_agent_history(root_dir: String) -> Result<Vec<AgentHistoryEntry>, String> {
    let root = resolve_command_root(&root_dir)?;
    project_workspace::read_agent_history(&root).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn append_agent_history(
    root_dir: String,
    entry: AgentHistoryEntry,
) -> Result<AgentHistoryEntry, String> {
    let root = resolve_command_root(&root_dir)?;
    project_workspace::append_agent_history(&root, entry).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn save_chat_attachment(
    root_dir: String,
    file_name: String,
    data_base64: String,
) -> Result<ChatImageAttachment, String> {
    let root = resolve_command_root(&root_dir)?;
    project_workspace::save_chat_attachment(&root, &file_name, &data_base64)
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn read_clipboard_images(app: AppHandle) -> Result<Vec<ClipboardImagePayload>, String> {
    tokio::task::spawn_blocking(move || clipboard::read_clipboard_images(&app))
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub fn read_project_preferences(root_dir: String) -> Result<ProjectPreferences, String> {
    let root = resolve_command_root(&root_dir)?;
    project_workspace::read_project_preferences(&root).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn write_project_preferences(
    root_dir: String,
    preferences: ProjectPreferences,
) -> Result<ProjectPreferences, String> {
    let root = resolve_command_root(&root_dir)?;
    project_workspace::write_project_preferences(&root, preferences)
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn list_learned_skill_proposals(
    root_dir: String,
) -> Result<Vec<LearnedSkillProposal>, String> {
    let root = resolve_command_root(&root_dir)?;
    project_workspace::list_learned_skill_proposals(&root).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn resolve_learned_skill_proposal(
    root_dir: String,
    proposal_id: String,
    accept: bool,
) -> Result<Option<LearnedSkillEntry>, String> {
    let root = resolve_command_root(&root_dir)?;
    project_workspace::resolve_learned_skill_proposal(&root, &proposal_id, accept)
        .map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_state_default_is_empty() {
        let state = AgentState::default();
        assert_eq!(state.pty.session_count(), 0);
        assert_eq!(state.runs.active_count(), 0);
    }

    #[test]
    fn default_shell_program_is_non_empty() {
        assert!(!default_shell_program().is_empty());
    }
}
