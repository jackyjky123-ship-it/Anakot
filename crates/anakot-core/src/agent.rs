//! AI agent session, streaming telemetry, history, preferences, and PTY contracts.

use serde::{Deserialize, Serialize};

use crate::project::{ProjectManifest, ReferenceVideoInfo, StripType, TemplateMeta};

/// Maximum number of image attachments accepted per chat prompt.
pub const CHAT_IMAGE_MAX_COUNT: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VideoFormat {
    #[serde(rename = "16:9")]
    Landscape16x9,
    #[serde(rename = "9:16")]
    Portrait9x16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceoverMode {
    Tts,
    User,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectPreferences {
    #[serde(default)]
    pub video_format: Option<VideoFormat>,
    #[serde(default)]
    pub voiceover_mode: Option<VoiceoverMode>,
    #[serde(default)]
    pub onboarding_completed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

fn default_selected_strip_type() -> StripType {
    StripType::Motion
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectedObjectRef {
    pub clip_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_selected_strip_type")]
    pub strip_type: StripType,
    #[serde(default)]
    pub track_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_module: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatImageAttachment {
    pub id: String,
    pub file_name: String,
    pub relative_path: String,
    #[serde(default)]
    pub absolute_path: String,
    pub mime_type: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentHistoryRole {
    User,
    Assistant,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentHistoryStatus {
    Completed,
    Error,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentHistoryEntry {
    #[serde(default)]
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    pub role: AgentHistoryRole,
    #[serde(default)]
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<AiProviderId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<AgentHistoryStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub images: Option<Vec<ChatImageAttachment>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_object: Option<SelectedObjectRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_video_name: Option<String>,
    #[serde(default)]
    pub timestamp: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LearnedSkillKind {
    #[default]
    Workflow,
    Template,
    Both,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LearnedSkillProposal {
    #[serde(default)]
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub kind: LearnedSkillKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aspect_ratios: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow_markdown: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_meta: Option<TemplateMeta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_module_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposal_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LearnedSkillEntry {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub kind: LearnedSkillKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aspect_ratios: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_duration: Option<f64>,
    pub skill_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_meta_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_module_path: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiProviderId {
    Claude,
    Codex,
    Agy,
    OpenCode,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderInfo {
    pub id: AiProviderId,
    pub display_name: String,
    pub binary_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_path: Option<String>,
    pub available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authenticated: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentPromptRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    pub provider_id: AiProviderId,
    pub project_root: String,
    pub prompt: String,
    pub manifest: ProjectManifest,
    pub playhead_time: f64,
    #[serde(default)]
    pub selected_clip_ids: Vec<String>,
    pub include_playhead_context: bool,
    pub include_selected_clip_context: bool,
    pub include_templates_context: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_video: Option<ReferenceVideoInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_binary_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking_level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pty_session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub images: Option<Vec<ChatImageAttachment>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_object: Option<SelectedObjectRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardImagePayload {
    pub file_name: String,
    pub mime_type: String,
    pub data_base64: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiModelInfo {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(default)]
    pub recommended: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiThinkingLevelInfo {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(default)]
    pub recommended: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentQuestionOption {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub recommended: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentQuestion {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    pub question: String,
    #[serde(default)]
    pub multi_select: bool,
    pub options: Vec<AgentQuestionOption>,
}

/// Real-time AI assistant event kinds including streaming reasoning (`Thinking`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentChatEventKind {
    Started,
    Thinking,
    Delta,
    ToolUse,
    FileChanged,
    Question,
    Completed,
    Error,
    Stopped,
}

/// Streaming telemetry event emitted by `anakot-agents` during active runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentChatEvent {
    pub run_id: String,
    pub provider_id: AiProviderId,
    pub kind: AgentChatEventKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_path: Option<String>,
    /// Live code/JSON/diff snippet extracted from file-write/edit tool calls.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_preview: Option<String>,
    /// Human-readable active phase label (e.g. `"Editing motion/scene-1.motion.json"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub questions: Option<Vec<AgentQuestion>>,
    pub timestamp: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PtyOutputEvent {
    pub session_id: String,
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PtyExitEvent {
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signal: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgraded_agent_chat_event_supports_thinking_code_preview_and_phase() {
        let evt = AgentChatEvent {
            run_id: "run-1".to_string(),
            provider_id: AiProviderId::Claude,
            kind: AgentChatEventKind::Thinking,
            text: Some("Planning Scene 1 intro hook".to_string()),
            tool_name: None,
            file_path: Some("motion/scene-1.motion.json".to_string()),
            code_preview: Some("{ \"layers\": [] }".to_string()),
            phase: Some("Planning Scene 1".to_string()),
            questions: None,
            timestamp: "2026-12-27T00:00:00Z".to_string(),
        };
        let val = serde_json::to_value(&evt).unwrap();
        assert_eq!(val["kind"], "thinking");
        assert_eq!(val["codePreview"], "{ \"layers\": [] }");
        assert_eq!(val["phase"], "Planning Scene 1");
        let parsed: AgentChatEvent = serde_json::from_value(val).unwrap();
        assert_eq!(parsed, evt);
    }
}
