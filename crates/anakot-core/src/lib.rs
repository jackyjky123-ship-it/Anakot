//! Pure-Rust core domain models, rational timebase, JSON Motion Scene Graph,
//! timeline editing/snapping engine, undo/redo history, and instant demo project.

pub mod agent;
pub mod demo;
pub mod history;
pub mod modifiers;
pub mod motion_scene;
pub mod project;
pub mod shape;
pub mod time;
pub mod timeline_edit;
pub mod timeline_snap;
pub mod tts;

pub use agent::{
    AgentChatEvent, AgentChatEventKind, AgentHistoryEntry, AgentHistoryRole, AgentHistoryStatus,
    AgentPromptRequest, AgentQuestion, AgentQuestionOption, AiModelInfo, AiProviderId,
    AiProviderInfo, AiThinkingLevelInfo, ChatImageAttachment, ClipboardImagePayload,
    LearnedSkillEntry, LearnedSkillKind, LearnedSkillProposal, ProjectPreferences, PtyExitEvent,
    PtyOutputEvent, SelectedObjectRef, VideoFormat, VoiceoverMode, CHAT_IMAGE_MAX_COUNT,
};
pub use demo::{create_demo_project, DemoProjectBundle};
pub use history::HistoryStack;
pub use modifiers::{
    add_audio_modifier, add_visual_modifier, audio_modifier_catalog, copy_modifiers,
    evaluate_clip_property_at, evaluate_visual_modifiers_at, has_keyframe_at, modifier_catalog,
    move_audio_modifier, move_visual_modifier, paste_modifiers, remove_audio_modifier,
    remove_visual_modifier, replace_clip_properties, reset_audio_modifier, reset_visual_modifier,
    set_clip_transitions, toggle_audio_modifier, toggle_property_keyframe, toggle_visual_modifier,
    update_audio_modifier, update_audio_modifier_param, update_visual_modifier,
    update_visual_modifier_param, visual_modifier_catalog, AudioFilterKind, AudioModifier,
    AudioModifierEffect, ClipTransitions, ModifierCatalogEntry, ModifierCategory,
    ModifierClipboard, ModifierParamKind, ModifierParamSpec, ModifierParamValue, ShapeMaskKind,
    TransitionPreset, VisualModifier, VisualModifierEffect,
};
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
pub use shape::{
    build_shape_motion_scene, shape_to_motion_scene, ShapeKind, ShapeStripData, ShapeStroke,
    DEFAULT_SHAPE_CORNER_RADIUS, DEFAULT_SHAPE_FILL, DEFAULT_SHAPE_HEIGHT,
    DEFAULT_SHAPE_STROKE_COLOR, DEFAULT_SHAPE_STROKE_WIDTH, DEFAULT_SHAPE_WIDTH,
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
