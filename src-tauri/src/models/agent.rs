use serde::{Deserialize, Serialize};

use super::project::{ProjectManifest, ReferenceVideoInfo, StripType, TemplateMeta};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentChatEventKind {
    Started,
    Delta,
    ToolUse,
    FileChanged,
    Question,
    Completed,
    Error,
    Stopped,
}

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
    fn ai_provider_id_serializes_lowercase() {
        assert_eq!(
            serde_json::to_string(&AiProviderId::Claude).unwrap(),
            "\"claude\""
        );
        assert_eq!(
            serde_json::to_string(&AiProviderId::Codex).unwrap(),
            "\"codex\""
        );
        assert_eq!(
            serde_json::to_string(&AiProviderId::Agy).unwrap(),
            "\"agy\""
        );
        assert_eq!(
            serde_json::to_string(&AiProviderId::OpenCode).unwrap(),
            "\"opencode\""
        );
    }

    #[test]
    fn agent_events_round_trip() {
        let chat_event = AgentChatEvent {
            run_id: "run-1".to_string(),
            provider_id: AiProviderId::OpenCode,
            kind: AgentChatEventKind::FileChanged,
            text: Some("Updated lower third".to_string()),
            tool_name: Some("write_file".to_string()),
            file_path: Some("motion/lower_third.ts".to_string()),
            questions: None,
            timestamp: "2026-12-14T00:00:00Z".to_string(),
        };

        let val = serde_json::to_value(&chat_event).unwrap();
        assert_eq!(val["runId"], "run-1");
        assert_eq!(val["providerId"], "opencode");
        assert_eq!(val["kind"], "file_changed");
        assert_eq!(val["filePath"], "motion/lower_third.ts");

        let parsed: AgentChatEvent = serde_json::from_value(val).unwrap();
        assert_eq!(chat_event, parsed);

        let question_event = AgentChatEvent {
            run_id: "run-2".to_string(),
            provider_id: AiProviderId::Claude,
            kind: AgentChatEventKind::Question,
            text: Some("Which style should I use?".to_string()),
            tool_name: None,
            file_path: None,
            questions: Some(vec![AgentQuestion {
                id: "q-1".to_string(),
                header: Some("Style".to_string()),
                question: "Which style should I use?".to_string(),
                multi_select: false,
                options: vec![
                    AgentQuestionOption {
                        label: "Cinematic".to_string(),
                        description: Some("Moody, slow pacing".to_string()),
                        recommended: true,
                    },
                    AgentQuestionOption {
                        label: "Playful".to_string(),
                        description: None,
                        recommended: false,
                    },
                ],
            }]),
            timestamp: "2026-12-14T00:00:01Z".to_string(),
        };
        let question_val = serde_json::to_value(&question_event).unwrap();
        assert_eq!(question_val["kind"], "question");
        assert_eq!(question_val["questions"][0]["multiSelect"], false);
        assert_eq!(question_val["questions"][0]["options"][0]["recommended"], true);
        let parsed_question: AgentChatEvent = serde_json::from_value(question_val).unwrap();
        assert_eq!(question_event, parsed_question);

        let model = AiModelInfo {
            id: "sonnet".to_string(),
            label: "Claude Sonnet".to_string(),
            hint: Some("Balanced speed and quality".to_string()),
            recommended: true,
        };
        let model_val = serde_json::to_value(&model).unwrap();
        assert_eq!(model_val["id"], "sonnet");
        assert_eq!(model_val["recommended"], true);
        assert_eq!(
            serde_json::from_value::<AiModelInfo>(model_val).unwrap(),
            model
        );

        let pty_out = PtyOutputEvent {
            session_id: "pty-1".to_string(),
            data: "\x1b[32mready\x1b[0m\n".to_string(),
        };
        let pty_json = serde_json::to_string(&pty_out).unwrap();
        assert_eq!(
            serde_json::from_str::<PtyOutputEvent>(&pty_json).unwrap(),
            pty_out
        );
    }

    #[test]
    fn phase2_agent_contracts_round_trip_camelcase_and_defaults() {
        let prefs = ProjectPreferences {
            video_format: Some(VideoFormat::Portrait9x16),
            voiceover_mode: Some(VoiceoverMode::Tts),
            onboarding_completed: true,
            updated_at: Some("2026-12-27T00:00:00Z".to_string()),
        };
        let prefs_val = serde_json::to_value(&prefs).unwrap();
        assert_eq!(prefs_val["videoFormat"], "9:16");
        assert_eq!(prefs_val["voiceoverMode"], "tts");
        assert_eq!(prefs_val["onboardingCompleted"], true);
        assert_eq!(
            serde_json::from_value::<ProjectPreferences>(prefs_val).unwrap(),
            prefs
        );

        let empty_prefs: ProjectPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(empty_prefs.video_format, None);
        assert_eq!(empty_prefs.voiceover_mode, None);
        assert!(!empty_prefs.onboarding_completed);

        let selected = SelectedObjectRef {
            clip_id: "clip-title".to_string(),
            name: "Title Reveal".to_string(),
            strip_type: StripType::Motion,
            track_id: "track-motion".to_string(),
            track_name: Some("Motion GFX".to_string()),
            motion_module: Some("motion/title-reveal.ts".to_string()),
        };
        let sel_val = serde_json::to_value(&selected).unwrap();
        assert_eq!(sel_val["clipId"], "clip-title");
        assert_eq!(sel_val["stripType"], "motion");
        assert_eq!(sel_val["trackId"], "track-motion");
        assert_eq!(sel_val["motionModule"], "motion/title-reveal.ts");
        assert_eq!(
            serde_json::from_value::<SelectedObjectRef>(sel_val).unwrap(),
            selected
        );

        let image = ChatImageAttachment {
            id: "att-1".to_string(),
            file_name: "mockup.png".to_string(),
            relative_path: ".ai-editor/attachments/att-1.png".to_string(),
            absolute_path: "/tmp/proj/.ai-editor/attachments/att-1.png".to_string(),
            mime_type: "image/png".to_string(),
            size_bytes: 2048,
            created_at: "2026-12-27T00:00:00Z".to_string(),
        };
        let history = AgentHistoryEntry {
            id: "msg-1".to_string(),
            run_id: Some("run-1".to_string()),
            role: AgentHistoryRole::User,
            content: "Match this style".to_string(),
            provider_id: Some(AiProviderId::OpenCode),
            model: Some("anthropic/claude-sonnet-4-5".to_string()),
            status: Some(AgentHistoryStatus::Completed),
            error: None,
            images: Some(vec![image]),
            selected_object: Some(selected),
            reference_video_name: None,
            timestamp: "2026-12-27T00:00:00Z".to_string(),
        };
        let hist_val = serde_json::to_value(&history).unwrap();
        assert_eq!(hist_val["role"], "user");
        assert_eq!(hist_val["providerId"], "opencode");
        assert_eq!(hist_val["images"][0]["fileName"], "mockup.png");
        assert_eq!(hist_val["selectedObject"]["clipId"], "clip-title");
        assert_eq!(
            serde_json::from_value::<AgentHistoryEntry>(hist_val).unwrap(),
            history
        );

        let proposal = LearnedSkillProposal {
            id: "prop-1".to_string(),
            run_id: Some("run-1".to_string()),
            slug: Some("kinetic-hook".to_string()),
            title: "Kinetic 3s Hook".to_string(),
            summary: "Fast vertical hook with bold caption pop.".to_string(),
            kind: LearnedSkillKind::Both,
            category: Some("Hooks".to_string()),
            tags: Some(vec!["hook".to_string(), "shorts".to_string()]),
            aspect_ratios: Some(vec!["9:16".to_string()]),
            default_duration: Some(3.0),
            workflow_markdown: Some("## Steps\n1. Cut to 3s.".to_string()),
            template_meta: None,
            motion_module_source: Some("export function render() {}".to_string()),
            created_at: Some("2026-12-27T00:00:00Z".to_string()),
            proposal_path: Some(".ai-editor/skills/learned/pending/run-1-kinetic-hook.json".to_string()),
        };
        let prop_val = serde_json::to_value(&proposal).unwrap();
        assert_eq!(prop_val["kind"], "both");
        assert_eq!(prop_val["aspectRatios"][0], "9:16");
        assert_eq!(prop_val["defaultDuration"], 3.0);
        assert_eq!(
            serde_json::from_value::<LearnedSkillProposal>(prop_val).unwrap(),
            proposal
        );

        let entry = LearnedSkillEntry {
            id: "prop-1".to_string(),
            slug: "kinetic-hook".to_string(),
            title: "Kinetic 3s Hook".to_string(),
            summary: "Fast vertical hook with bold caption pop.".to_string(),
            kind: LearnedSkillKind::Both,
            category: Some("Hooks".to_string()),
            tags: Some(vec!["hook".to_string()]),
            aspect_ratios: Some(vec!["9:16".to_string()]),
            default_duration: Some(3.0),
            skill_path: ".ai-editor/skills/learned/kinetic-hook.md".to_string(),
            template_meta_path: Some(".ai-editor/skills/learned/templates/kinetic-hook.template.json".to_string()),
            motion_module_path: Some(".ai-editor/skills/learned/templates/kinetic-hook.ts".to_string()),
            created_at: "2026-12-27T00:00:00Z".to_string(),
        };
        let entry_val = serde_json::to_value(&entry).unwrap();
        assert_eq!(entry_val["skillPath"], ".ai-editor/skills/learned/kinetic-hook.md");
        assert_eq!(
            serde_json::from_value::<LearnedSkillEntry>(entry_val).unwrap(),
            entry
        );
    }
}
