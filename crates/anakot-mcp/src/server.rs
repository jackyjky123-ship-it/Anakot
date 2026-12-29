//! Core MCP request router implementing initialize, tools, resources, and prompts.

use crate::protocol::{
    negotiate_protocol_version, JsonRpcRequest, JsonRpcResponse, McpHandler, McpPromptArgDef,
    McpPromptDef, McpResourceDef, ERR_INVALID_PARAMS, ERR_METHOD_NOT_FOUND,
};
use crate::tools::{all_tool_definitions, execute_tool, load_project_context};
use anakot_agents::context_builder::{build_context_markdown_with_extras, ContextExtras};
use anakot_agents::skill::SKILL_FILES;
use anakot_core::{AgentPromptRequest, SelectedObjectRef};
use anakot_tts::gemini_client::is_api_key_configured;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub struct AnakotMcpServer {
    pub explicit_project_root: Option<PathBuf>,
    pub active_project_root: Option<PathBuf>,
    pub config_dir: PathBuf,
}

impl AnakotMcpServer {
    pub fn new(config_dir: PathBuf, explicit_project_root: Option<PathBuf>) -> Self {
        Self {
            explicit_project_root,
            active_project_root: None,
            config_dir,
        }
    }

    fn list_resources(&self) -> Vec<McpResourceDef> {
        let mut resources = vec![
            McpResourceDef {
                uri: "anakot://studio/status".into(),
                name: "Anakot Studio Status".into(),
                description: "Live studio connection, active project, playhead, selection, and TTS status.".into(),
                mime_type: "application/json".into(),
            },
            McpResourceDef {
                uri: "anakot://project/manifest".into(),
                name: "Active Project Manifest".into(),
                description: "Full project.json manifest of the active Anakot project.".into(),
                mime_type: "application/json".into(),
            },
            McpResourceDef {
                uri: "anakot://project/context".into(),
                name: "Active Project Context".into(),
                description: "Human- and agent-readable markdown summary of timeline, tracks, clips, and rules.".into(),
                mime_type: "text/markdown".into(),
            },
            McpResourceDef {
                uri: "anakot://guide/skill".into(),
                name: "Anakot Editing Skill Guide".into(),
                description: "Bundled cutcode-video-editor SKILL.md workflow and MotionScene schema.".into(),
                mime_type: "text/markdown".into(),
            },
        ];

        if let Ok(ctx) = load_project_context(
            &self.config_dir,
            self.explicit_project_root.as_deref(),
            self.active_project_root.as_deref(),
        ) {
            for rel in ctx.motion_scenes.keys() {
                let name = rel.strip_prefix("motion/").unwrap_or(rel);
                resources.push(McpResourceDef {
                    uri: format!("anakot://project/motion/{name}"),
                    name: format!("Motion Scene: {name}"),
                    description: format!("Declarative JSON MotionScene `{rel}`."),
                    mime_type: "application/json".into(),
                });
            }
        }
        resources
    }

    fn read_resource(&mut self, uri: &str) -> Result<Value, (i32, String)> {
        let (mime, text) = match uri {
            "anakot://studio/status" => {
                let res = execute_tool(
                    &self.config_dir,
                    self.explicit_project_root.as_deref(),
                    &mut self.active_project_root,
                    "anakot_get_studio_status",
                    &json!({}),
                );
                let body = match res.content.first() {
                    Some(crate::protocol::ContentBlock::Text { text }) => text.clone(),
                    None => "{}".to_string(),
                };
                ("application/json", body)
            }
            "anakot://project/manifest" => {
                let ctx = load_project_context(
                    &self.config_dir,
                    self.explicit_project_root.as_deref(),
                    self.active_project_root.as_deref(),
                )
                .map_err(|e| (ERR_INVALID_PARAMS, e))?;
                let body = serde_json::to_string_pretty(&ctx.manifest)
                    .map_err(|e| (ERR_INVALID_PARAMS, e.to_string()))?;
                ("application/json", body)
            }
            "anakot://project/context" => {
                let ctx = load_project_context(
                    &self.config_dir,
                    self.explicit_project_root.as_deref(),
                    self.active_project_root.as_deref(),
                )
                .map_err(|e| (ERR_INVALID_PARAMS, e))?;
                let req = AgentPromptRequest {
                    run_id: None,
                    provider_id: anakot_core::AiProviderId::Claude,
                    project_root: ctx.manifest.root_dir.clone(),
                    prompt: String::new(),
                    manifest: ctx.manifest,
                    playhead_time: 0.0,
                    selected_clip_ids: Vec::new(),
                    include_playhead_context: false,
                    include_selected_clip_context: false,
                    include_templates_context: false,
                    reference_video: None,
                    custom_binary_path: None,
                    model: None,
                    thinking_level: None,
                    pty_session_id: None,
                    images: None,
                    selected_object: None::<SelectedObjectRef>,
                };
                let md = build_context_markdown_with_extras(
                    &req,
                    ContextExtras {
                        tts_configured: is_api_key_configured(),
                        preferences: None,
                        learned_skills: &[],
                        conversation_turns: 0,
                    },
                );
                ("text/markdown", md)
            }
            "anakot://guide/skill" => {
                let body = SKILL_FILES
                    .iter()
                    .find(|(p, _)| *p == "SKILL.md")
                    .map(|(_, c)| *c)
                    .unwrap_or("# Anakot Native Editing Guide");
                ("text/markdown", body.to_string())
            }
            other if other.starts_with("anakot://project/motion/") => {
                let file = &other["anakot://project/motion/".len()..];
                let rel = format!("motion/{file}");
                let ctx = load_project_context(
                    &self.config_dir,
                    self.explicit_project_root.as_deref(),
                    self.active_project_root.as_deref(),
                )
                .map_err(|e| (ERR_INVALID_PARAMS, e))?;
                let scene = ctx
                    .motion_scenes
                    .get(&rel)
                    .ok_or_else(|| (ERR_INVALID_PARAMS, format!("Motion scene `{rel}` not found")))?;
                let body = serde_json::to_string_pretty(scene)
                    .map_err(|e| (ERR_INVALID_PARAMS, e.to_string()))?;
                ("application/json", body)
            }
            other => {
                return Err((ERR_INVALID_PARAMS, format!("Unknown resource URI `{other}`")));
            }
        };

        Ok(json!({
            "contents": [{
                "uri": uri,
                "mimeType": mime,
                "text": text,
            }]
        }))
    }

    fn list_prompts(&self) -> Vec<McpPromptDef> {
        vec![
            McpPromptDef {
                name: "anakot_edit_workflow".into(),
                description: "Incremental scene-by-scene video editing workflow for Anakot Studio.".into(),
                arguments: vec![],
            },
            McpPromptDef {
                name: "anakot_motion_scene_author".into(),
                description: "Guide for authoring a declarative JSON MotionScene and committing it live.".into(),
                arguments: vec![McpPromptArgDef {
                    name: "topic".into(),
                    description: "Optional topic or creative goal for the motion scene.".into(),
                    required: false,
                }],
            },
        ]
    }

    fn get_prompt(&self, name: &str, arguments: &Value) -> Result<Value, (i32, String)> {
        match name {
            "anakot_edit_workflow" => Ok(json!({
                "description": "Incremental scene-by-scene video editing workflow for Anakot Studio.",
                "messages": [{
                    "role": "user",
                    "content": {
                        "type": "text",
                        "text": "Call `anakot_get_studio_status` and `anakot_get_project` first. Author multi-scene edits one scene at a time using `anakot_upsert_motion_scene` (with `place_on_track_id`) so the user sees live progress in Follow-AI mode. Use `anakot_edit_timeline`, `anakot_manage_modifiers`, `anakot_import_media`, and `anakot_generate_tts` as needed."
                    }
                }]
            })),
            "anakot_motion_scene_author" => {
                let topic = arguments
                    .get("topic")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("a clean animated motion scene");
                Ok(json!({
                    "description": "Author a declarative JSON MotionScene for Anakot Studio.",
                    "messages": [{
                        "role": "user",
                        "content": {
                            "type": "text",
                            "text": format!(
                                "Create {topic} in Anakot Studio. First inspect the canvas size/fps with `anakot_get_project` and read `anakot_get_editing_guide` (topic: `motion-graphics`). Then commit the scene using `anakot_upsert_motion_scene` with `place_on_track_id` set to an unlocked video track."
                            )
                        }
                    }]
                }))
            }
            other => Err((ERR_INVALID_PARAMS, format!("Unknown prompt `{other}`"))),
        }
    }
}

impl McpHandler for AnakotMcpServer {
    fn handle_request(&mut self, request: &JsonRpcRequest) -> JsonRpcResponse {
        let id = request.id.clone().unwrap_or(Value::Null);
        match request.method.as_str() {
            "initialize" => {
                let requested = request
                    .params
                    .get("protocolVersion")
                    .and_then(Value::as_str);
                let version = negotiate_protocol_version(requested);
                JsonRpcResponse::ok(
                    id,
                    json!({
                        "protocolVersion": version,
                        "capabilities": {
                            "tools": { "listChanged": false },
                            "resources": { "subscribe": false, "listChanged": false },
                            "prompts": { "listChanged": false }
                        },
                        "serverInfo": {
                            "name": "anakot",
                            "version": env!("CARGO_PKG_VERSION")
                        },
                        "instructions": "Control Anakot Native Studio directly: inspect projects, edit timelines, author declarative JSON MotionScenes scene-by-scene for live Follow-AI preview, import media, manage modifiers/markers, generate zero-leak Gemini TTS voiceovers, and export MP4 videos."
                    }),
                )
            }
            "ping" => JsonRpcResponse::ok(id, json!({})),
            "tools/list" => {
                let tools = all_tool_definitions();
                JsonRpcResponse::ok(id, json!({ "tools": tools }))
            }
            "tools/call" => {
                let Some(name) = request.params.get("name").and_then(Value::as_str) else {
                    return JsonRpcResponse::err(
                        id,
                        ERR_INVALID_PARAMS,
                        "tools/call requires string `params.name`",
                    );
                };
                let args = request
                    .params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let result = execute_tool(
                    &self.config_dir,
                    self.explicit_project_root.as_deref(),
                    &mut self.active_project_root,
                    name,
                    &args,
                );
                let val = serde_json::to_value(result).unwrap_or_else(|e| json!({ "isError": true, "content": [{ "type": "text", "text": e.to_string() }] }));
                JsonRpcResponse::ok(id, val)
            }
            "resources/list" => {
                let resources = self.list_resources();
                JsonRpcResponse::ok(id, json!({ "resources": resources }))
            }
            "resources/read" => {
                let Some(uri) = request.params.get("uri").and_then(Value::as_str) else {
                    return JsonRpcResponse::err(
                        id,
                        ERR_INVALID_PARAMS,
                        "resources/read requires string `params.uri`",
                    );
                };
                match self.read_resource(uri) {
                    Ok(val) => JsonRpcResponse::ok(id, val),
                    Err((code, msg)) => JsonRpcResponse::err(id, code, msg),
                }
            }
            "prompts/list" => {
                let prompts = self.list_prompts();
                JsonRpcResponse::ok(id, json!({ "prompts": prompts }))
            }
            "prompts/get" => {
                let Some(name) = request.params.get("name").and_then(Value::as_str) else {
                    return JsonRpcResponse::err(
                        id,
                        ERR_INVALID_PARAMS,
                        "prompts/get requires string `params.name`",
                    );
                };
                let args = request
                    .params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                match self.get_prompt(name, &args) {
                    Ok(val) => JsonRpcResponse::ok(id, val),
                    Err((code, msg)) => JsonRpcResponse::err(id, code, msg),
                }
            }
            other => JsonRpcResponse::err(
                id,
                ERR_METHOD_NOT_FOUND,
                format!("Method not found: {other}"),
            ),
        }
    }
}

pub fn server_with_default_config(explicit_project_root: Option<&Path>) -> AnakotMcpServer {
    let env_root = std::env::var("ANAKOT_PROJECT_DIR")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    AnakotMcpServer::new(
        crate::bridge::default_config_dir(),
        explicit_project_root.map(Path::to_path_buf).or(env_root),
    )
}
