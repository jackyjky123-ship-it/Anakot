//! Tauri-free multi-provider AI coding agent runtime, live NDJSON stream parser
//! (thinking + tools + live code/diff previews), non-blocking [`HybridChatController`],
//! PTY manager, context builder, and bundled scene-by-scene editing skill.

pub mod context_builder;
pub mod dispatcher;
pub mod hybrid_chat;
pub mod providers;
pub mod pty_manager;
pub mod skill;

pub use anakot_core::{
    AgentChatEvent, AgentChatEventKind, AgentHistoryEntry, AgentHistoryRole, AgentHistoryStatus,
    AgentPromptRequest, AgentQuestion, AgentQuestionOption, AiModelInfo, AiProviderId,
    AiProviderInfo, AiThinkingLevelInfo, PtyExitEvent, PtyOutputEvent,
};
pub use dispatcher::{spawn_agent_run, NdjsonParser, RunControl, RunRegistry, RUN_ID_ENV};
pub use hybrid_chat::{
    classify_is_status_query, HybridChatController, LiveRunSnapshot, MidRunAction, QueuedPrompt,
    SteerCommand,
};
pub use providers::{
    build_interactive_args, build_login_args, build_logout_args, build_prompt_args,
    build_prompt_args_with_model, build_prompt_args_with_options, cached_or_static_models,
    clear_model_cache, detect_providers, display_name, list_models, list_models_with_refresh,
    resolve_binary, run_provider_login, run_provider_logout, thinking_levels_for, PROVIDER_ORDER,
};
pub use pty_manager::{PtyManager, PtySpawnRequest};
pub use skill::{
    build_agent_prompt, build_agent_prompt_for_request, ensure_project_skill_files, SKILL_FILES,
};
