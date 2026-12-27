//! Pure-Rust core domain models, rational timebase, JSON Motion Scene Graph,
//! timeline editing/snapping engine, undo/redo history, and instant demo project.

pub mod agent;
pub mod demo;
pub mod history;
pub mod motion_scene;
pub mod project;
pub mod time;
pub mod timeline_edit;
pub mod timeline_snap;
pub mod tts;

pub use agent::{
    AgentChatEvent, AgentChatEventKind, AgentHistoryEntry, AgentHistoryRole, AgentHistoryStatus,
    AgentPromptRequest, AgentQuestion, AgentQuestionOption, AiModelInfo, AiProviderId,
    AiProviderInfo, ChatImageAttachment, ClipboardImagePayload, LearnedSkillEntry,
    LearnedSkillKind, LearnedSkillProposal, ProjectPreferences, PtyExitEvent, PtyOutputEvent,
    SelectedObjectRef, VideoFormat, VoiceoverMode, CHAT_IMAGE_MAX_COUNT,
};
pub use demo::{create_demo_project, DemoProjectBundle};
pub use history::HistoryStack;
pub use motion_scene::{
    evaluate_scene, ColorRgba, EvaluatedFrame, EvaluatedPrimitive, EvaluatedPrimitiveKind,
    LayerGradient, LayerKind, LayerStroke, LayerText, MotionLayer, MotionScene, ShaderQuadParams,
};
pub use project::{
    channel_of_track, eval_easing, infer_strip_type, normalize_manifest, normalized_manifest,
    BlendMode, Clip, ClipTransform, ColorManagementSettings, ColorViewTransform, EasingType,
    EffectStripType, ExportProgress, ExportRequest, ExportStatus, Keyframe, Marker, MediaMetadata,
    Modifier, MotionFileEntry, PreviewRange, ProjectManifest, PropFieldType, PropSchemaField,
    PropValue, ReferenceVideoInfo, StripColorTag, StripCrop, StripEffect, StripFilter,
    StripModifier, StripModifierType, StripType, TemplateMeta, TextAlign, TextOutline, TextShadow,
    TextStripData, TextValign, ToolMode, Track, TrackKind, Transition, TransitionKind,
    TransitionPlacement, WipeTransition,
};
pub use time::RationalTime;
pub use timeline_edit::{
    box_select_clips, delete_clips, duplicate_clips, move_clips, ripple_delete,
    ripple_trim_to_playhead, set_intro_outro_transition, split_at_playhead, trim_clip,
    CollisionMode, RippleTrimSide, TimelineEditError, TimelineTool, TrimEdge,
};
pub use timeline_snap::{compute_snap, SnapQuery, SnapResult, SnapTargetKind};
pub use tts::{
    TtsApiKeyStatus, TtsKeySource, TtsModelId, TtsQuotaStatus, TtsSynthesizeRequest,
    TtsSynthesizeResponse, TtsVoiceName,
};
