//! Tauri-free multi-provider CLI dispatcher and upgraded NDJSON stream parser
//! extracting `Thinking` reasoning updates, active `phase` telemetry, and live
//! `code_preview` snippets from file-write/edit tool calls.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use anakot_core::{
    AgentChatEvent, AgentChatEventKind, AgentPromptRequest, AgentQuestion, AgentQuestionOption,
    AiProviderId,
};
use anakot_project::workspace as project_workspace;
use serde_json::{Map, Value};
use uuid::Uuid;

use super::{context_builder, providers, pty_manager, skill};

pub const RUN_ID_ENV: &str = "ANAKOT_RUN_ID";
pub const HEADLESS_CLI_ENV: &str = "ANAKOT_HEADLESS_CLI";
const MAX_CODE_PREVIEW_CHARS: usize = 2400;
const MAX_CODE_PREVIEW_LINES: usize = 40;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn now_timestamp() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// Incremental NDJSON stream parser across Claude Code, Codex, Antigravity,
/// and OpenCode — emitting `Thinking`, `ToolUse` (with `code_preview` and `phase`),
/// `FileChanged`, `Delta`, `Question`, `Completed`, and `Error` events.
pub struct NdjsonParser {
    run_id: String,
    provider_id: AiProviderId,
    buffer: String,
    started_emitted: bool,
    seen_tool_items: HashSet<String>,
}

impl NdjsonParser {
    pub fn new(run_id: impl Into<String>, provider_id: AiProviderId) -> Self {
        Self {
            run_id: run_id.into(),
            provider_id,
            buffer: String::new(),
            started_emitted: false,
            seen_tool_items: HashSet::new(),
        }
    }

    pub fn push_chunk(&mut self, chunk: &str) -> Vec<AgentChatEvent> {
        self.buffer.push_str(chunk);
        let mut events = Vec::new();
        while let Some(index) = self.buffer.find('\n') {
            let line: String = self.buffer.drain(..=index).collect();
            events.extend(self.parse_line(&line));
        }
        events
    }

    pub fn flush(&mut self) -> Vec<AgentChatEvent> {
        if self.buffer.trim().is_empty() {
            self.buffer.clear();
            return Vec::new();
        }
        let line = std::mem::take(&mut self.buffer);
        self.parse_line(&line)
    }

    fn parse_line(&mut self, line: &str) -> Vec<AgentChatEvent> {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.starts_with('{') {
            return Vec::new();
        }
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            return Vec::new();
        };
        if !value.is_object() {
            return Vec::new();
        }
        self.handle_value(&value)
    }

    fn build_event(
        &self,
        kind: AgentChatEventKind,
        text: Option<String>,
        tool_name: Option<String>,
        file_path: Option<String>,
        code_preview: Option<String>,
        phase: Option<String>,
    ) -> AgentChatEvent {
        AgentChatEvent {
            run_id: self.run_id.clone(),
            provider_id: self.provider_id,
            kind,
            text: non_empty(text),
            tool_name: non_empty(tool_name),
            file_path: non_empty(file_path),
            code_preview: non_empty(code_preview),
            phase: non_empty(phase),
            questions: None,
            timestamp: now_timestamp(),
        }
    }

    fn event(
        &self,
        kind: AgentChatEventKind,
        text: Option<String>,
        tool_name: Option<String>,
        file_path: Option<String>,
    ) -> AgentChatEvent {
        self.build_event(kind, text, tool_name, file_path, None, None)
    }

    fn thinking_event(&self, text: Option<String>) -> Vec<AgentChatEvent> {
        match non_empty(text) {
            Some(thought) => vec![self.build_event(
                AgentChatEventKind::Thinking,
                Some(thought),
                None,
                None,
                None,
                Some("Thinking".to_string()),
            )],
            None => Vec::new(),
        }
    }

    fn question_event(
        &self,
        text: Option<String>,
        questions: Vec<AgentQuestion>,
    ) -> AgentChatEvent {
        AgentChatEvent {
            run_id: self.run_id.clone(),
            provider_id: self.provider_id,
            kind: AgentChatEventKind::Question,
            text: non_empty(text),
            tool_name: None,
            file_path: None,
            code_preview: None,
            phase: Some("Waiting for your choice".to_string()),
            questions: Some(questions),
            timestamp: now_timestamp(),
        }
    }

    fn started_event(&mut self, text: Option<String>) -> Vec<AgentChatEvent> {
        if self.started_emitted {
            return Vec::new();
        }
        self.started_emitted = true;
        vec![self.build_event(
            AgentChatEventKind::Started,
            text.or_else(|| Some("Session started".to_string())),
            None,
            None,
            None,
            Some("Starting".to_string()),
        )]
    }

    fn completed_event(&self, text: Option<String>) -> Vec<AgentChatEvent> {
        let text = text
            .filter(|value| !value.trim().is_empty() && !is_machine_finish_reason(value));
        vec![self.build_event(
            AgentChatEventKind::Completed,
            Some(text.unwrap_or_else(|| "Completed".to_string())),
            None,
            None,
            None,
            Some("Completed".to_string()),
        )]
    }

    fn error_event(&self, text: Option<String>) -> Vec<AgentChatEvent> {
        vec![self.build_event(
            AgentChatEventKind::Error,
            text.or_else(|| Some("Agent reported an error".to_string())),
            None,
            None,
            None,
            Some("Error".to_string()),
        )]
    }

    fn handle_value(&mut self, value: &Value) -> Vec<AgentChatEvent> {
        let Some(obj) = value.as_object() else {
            return Vec::new();
        };
        let top_type = obj
            .get("type")
            .and_then(Value::as_str)
            .or_else(|| obj.get("event_type").and_then(Value::as_str))
            .or_else(|| obj.get("kind").and_then(Value::as_str))
            .or_else(|| obj.get("event").and_then(Value::as_str))
            .unwrap_or("");

        if matches!(top_type, "stream_event" | "event") {
            if let Some(nested) = obj
                .get("event")
                .or_else(|| obj.get("payload"))
                .or_else(|| obj.get("data"))
                .filter(|nested| nested.is_object())
            {
                return self.handle_value(nested);
            }
        }

        if matches!(
            top_type,
            "error" | "fatal" | "turn.failed" | "session.error" | "failed" | "exception"
        ) || (top_type.is_empty()
            && obj
                .get("error")
                .is_some_and(|err| !err.is_null() && err.as_bool() != Some(false)))
            || (top_type != "tool_result"
                && top_type != "result"
                && obj.get("is_error").and_then(Value::as_bool) == Some(true))
        {
            return self.error_event(Some(extract_error_text(obj)));
        }

        if top_type == "result" {
            let nested_result = obj.get("result").and_then(Value::as_object);
            let nested_status = nested_result
                .and_then(|r| r.get("status"))
                .and_then(Value::as_str);
            let nested_is_error = nested_status.is_some_and(|s| {
                matches!(
                    s.to_ascii_lowercase().as_str(),
                    "error" | "failed" | "failure"
                )
            });
            let is_error = obj.get("is_error").and_then(Value::as_bool) == Some(true)
                || obj
                    .get("status")
                    .and_then(Value::as_str)
                    .is_some_and(|s| s.eq_ignore_ascii_case("error"))
                || nested_is_error
                || obj
                    .get("subtype")
                    .and_then(Value::as_str)
                    .is_some_and(|s| s.contains("error"));
            if is_error {
                let text = nested_result
                    .filter(|_| nested_is_error)
                    .map(extract_error_text)
                    .unwrap_or_else(|| extract_error_text(obj));
                return self.error_event(Some(text));
            }
            let text = first_string_in(obj, &["result", "message", "text", "summary"]).or_else(
                || {
                    obj.get("result")
                        .filter(|v| !v.is_null())
                        .and_then(value_to_message)
                },
            );
            return self.completed_event(text);
        }

        if matches!(
            top_type,
            "question"
                | "ask_user"
                | "ask_user_question"
                | "ask_question"
                | "user_question"
                | "question_request"
        ) {
            let questions = parse_questions_from_value(value);
            if !questions.is_empty() {
                let text = questions.first().map(|q| q.question.clone());
                return vec![self.question_event(text, questions)];
            }
        }

        let is_start = match top_type {
            "system" => {
                let subtype = obj.get("subtype").and_then(Value::as_str);
                subtype.is_none() || subtype == Some("init")
            }
            "init" | "thread.started" | "session.started" | "session_start" | "started"
            | "start" | "step_start" => true,
            _ => false,
        };
        if is_start {
            return self.started_event(None);
        }

        if top_type == "step_finish" {
            return self.handle_step_finish(obj);
        }
        if matches!(
            top_type,
            "turn.completed"
                | "completed"
                | "done"
                | "finish"
                | "message.completed"
                | "response.completed"
        ) {
            let text = first_string_in(obj, &["result", "response", "text", "message", "summary"])
                .or_else(|| {
                    obj.get("part")
                        .and_then(Value::as_object)
                        .and_then(|part| first_string_in(part, &["text"]))
                });
            return self.completed_event(text);
        }

        match top_type {
            "content_block_start" => {
                let Some(block) = obj.get("content_block") else {
                    return Vec::new();
                };
                let block_type = block.get("type").and_then(Value::as_str).unwrap_or("");
                if block_type == "tool_use" {
                    return self.handle_tool_event(block);
                }
                if block_type == "thinking" || block_type == "reasoning" {
                    let thought = first_string_in_map(block, &["thinking", "text", "summary"]);
                    return self.thinking_event(thought);
                }
                if block_type == "text" {
                    return self.delta_from(block);
                }
                Vec::new()
            }
            "content_block_delta" => {
                let Some(delta) = obj.get("delta") else {
                    return Vec::new();
                };
                let delta_type = delta.get("type").and_then(Value::as_str).unwrap_or("text_delta");
                if delta_type.contains("thinking") || delta_type.contains("reasoning") {
                    let thought = first_string_in_map(delta, &["thinking", "text", "delta"]);
                    return self.thinking_event(thought);
                }
                if delta_type.contains("input_json") {
                    return Vec::new();
                }
                self.delta_from(delta)
            }
            "assistant" | "message" | "assistant_message" | "agent_message" | "response" => {
                self.handle_message_event(obj)
            }
            "text" => {
                if let Some(part) = obj.get("part") {
                    let part_type = part.get("type").and_then(Value::as_str).unwrap_or("text");
                    if part_type.contains("reasoning") || part_type.contains("thinking") {
                        let thought = first_string_in_map(part, &["text", "thinking", "summary"]);
                        return self.thinking_event(thought);
                    }
                    return self.delta_from(part);
                }
                self.delta_from(value)
            }
            "delta" | "message.delta" | "output_text_delta" | "text_delta" | "token" => {
                self.delta_from(value)
            }
            "reasoning" | "thinking" | "thought" | "plan_update" => {
                let thought = first_string_in(obj, &["thinking", "reasoning", "text", "summary"])
                    .or_else(|| {
                        obj.get("part")
                            .and_then(Value::as_object)
                            .and_then(|p| first_string_in(p, &["text", "thinking", "summary"]))
                    });
                self.thinking_event(thought)
            }
            "tool_use" | "tool_call" | "function_call" | "tool_start" | "tool_completed"
            | "tool" => self.handle_tool_event(value),
            "file_changed" | "file_change" | "file_edit" | "patch" | "patch_applied" => {
                self.handle_file_event(value)
            }
            "item.started" | "item.updated" | "item.completed" => {
                self.handle_codex_item(value, top_type)
            }
            "step_update" => self.handle_agy_step_update(obj),
            "tool_result" | "content_block_stop" => Vec::new(),
            _ => {
                if let Some(delta) = obj.get("delta").and_then(value_to_message) {
                    let kind = if top_type.contains("error") {
                        AgentChatEventKind::Error
                    } else {
                        AgentChatEventKind::Delta
                    };
                    return vec![self.event(kind, Some(delta), None, None)];
                }
                Vec::new()
            }
        }
    }

    fn handle_step_finish(&mut self, obj: &Map<String, Value>) -> Vec<AgentChatEvent> {
        let part = obj.get("part").and_then(Value::as_object);
        let reason = part
            .and_then(|part| part.get("reason"))
            .or_else(|| obj.get("reason"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let normalized = reason.to_ascii_lowercase();
        if matches!(
            normalized.as_str(),
            "tool-calls"
                | "tool_calls"
                | "toolcalls"
                | "tool"
                | "tools"
                | "tool-use"
                | "tool_use"
                | "continue"
                | "continuing"
        ) {
            return Vec::new();
        }
        if matches!(
            normalized.as_str(),
            "error" | "failed" | "failure" | "cancelled" | "canceled"
        ) {
            return self.error_event(Some(extract_error_text(obj)));
        }
        let text = part
            .and_then(|part| first_string_in(part, &["text", "message"]))
            .or_else(|| {
                part.and_then(|part| {
                    part.get("state")
                        .and_then(Value::as_object)
                        .and_then(|state| first_string_in(state, &["text", "message"]))
                })
            })
            .or_else(|| first_string_in(obj, &["result", "response", "text", "message", "summary"]));
        self.completed_event(text)
    }

    fn handle_agy_step_update(&mut self, obj: &Map<String, Value>) -> Vec<AgentChatEvent> {
        let update = obj
            .get("step_update")
            .and_then(Value::as_object)
            .unwrap_or(obj);
        let state = update
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let step_type = update
            .get("step_type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();

        if step_type.contains("think") || step_type.contains("reason") || step_type.contains("plan")
        {
            let thought = first_string_in(update, &["text_delta", "thought", "thinking", "text"]);
            return self.thinking_event(thought);
        }

        if step_type.contains("tool") {
            let tool_info = update.get("tool_info").cloned().unwrap_or(Value::Null);
            let tool_name = first_string_in(update, &["tool_name", "tool"])
                .or_else(|| {
                    tool_info
                        .as_object()
                        .and_then(|info| first_string_in(info, &["name", "tool_name", "tool"]))
                })
                .unwrap_or_else(|| "tool".to_string());
            let conversation = update
                .get("conversation_id")
                .or_else(|| obj.get("conversation_id"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let step_index = update.get("step_index").and_then(Value::as_u64).unwrap_or(0);
            let base_key = format!("agy:{conversation}:{step_index}:{tool_name}");
            let params = tool_info
                .get("parameters")
                .or_else(|| tool_info.get("arguments"))
                .or_else(|| update.get("parameters"))
                .cloned()
                .unwrap_or(Value::Null);
            let file_path = find_file_path(&params)
                .or_else(|| find_file_path(&tool_info))
                .or_else(|| find_file_path(&Value::Object(update.clone())));
            let code_preview = extract_code_preview(&params).or_else(|| extract_code_preview(&tool_info));
            let phase = derive_tool_phase(&tool_name, file_path.as_deref());

            if is_question_tool(&tool_name) {
                let questions = parse_questions_from_value(&params);
                if !questions.is_empty()
                    && self.seen_tool_items.insert(format!("{base_key}:question"))
                {
                    let text = questions.first().map(|q| q.question.clone());
                    return vec![self.question_event(text, questions)];
                }
            }

            let mut events = Vec::new();
            if self.seen_tool_items.insert(format!("{base_key}:use")) {
                let summary = tool_summary(&params, &tool_info, &Value::Object(update.clone()));
                events.push(self.build_event(
                    AgentChatEventKind::ToolUse,
                    summary,
                    Some(tool_name.clone()),
                    file_path.clone(),
                    code_preview.clone(),
                    Some(phase.clone()),
                ));
            }
            if state == "done" && is_modifying_tool(&tool_name) {
                if let Some(path) = file_path {
                    if self.seen_tool_items.insert(format!("{base_key}:file")) {
                        events.push(self.build_event(
                            AgentChatEventKind::FileChanged,
                            Some(format!("Updated {path}")),
                            Some(tool_name),
                            Some(path),
                            code_preview,
                            Some(phase),
                        ));
                    }
                }
            }
            return events;
        }

        if state == "error" {
            let source = update
                .get("error")
                .and_then(Value::as_object)
                .unwrap_or(update);
            return self.error_event(Some(extract_error_text(source)));
        }

        if step_type.contains("agent_response")
            || step_type.contains("assistant")
            || step_type.contains("response")
        {
            if let Some(delta) = update.get("text_delta").and_then(Value::as_str) {
                if !delta.is_empty() {
                    return vec![self.build_event(
                        AgentChatEventKind::Delta,
                        Some(delta.to_string()),
                        None,
                        None,
                        None,
                        Some("Responding".to_string()),
                    )];
                }
            }
            return self.delta_from(&Value::Object(update.clone()));
        }

        Vec::new()
    }

    fn delta_from(&self, value: &Value) -> Vec<AgentChatEvent> {
        let text = if let Some(obj) = value.as_object() {
            first_string_in(obj, &["text", "delta", "content", "output_text"]).or_else(|| {
                obj.get("delta")
                    .and_then(Value::as_object)
                    .and_then(|delta| first_string_in(delta, &["text", "content"]))
            })
        } else {
            value_to_message(value)
        };
        match non_empty(text) {
            Some(text) => vec![self.build_event(
                AgentChatEventKind::Delta,
                Some(text),
                None,
                None,
                None,
                Some("Responding".to_string()),
            )],
            None => Vec::new(),
        }
    }

    fn handle_message_event(&mut self, obj: &Map<String, Value>) -> Vec<AgentChatEvent> {
        let message = obj.get("message");
        let source = message.and_then(Value::as_object).unwrap_or(obj);
        let role = source
            .get("role")
            .and_then(Value::as_str)
            .or_else(|| obj.get("role").and_then(Value::as_str));
        if matches!(role, Some("user") | Some("system") | Some("tool")) {
            return Vec::new();
        }
        if let Some(text) = message.and_then(Value::as_str) {
            return self.delta_from(&Value::String(text.to_string()));
        }

        let mut events = Vec::new();
        let content = source
            .get("content")
            .or_else(|| source.get("text"))
            .or_else(|| obj.get("content"));

        if let Some(content) = content {
            match content {
                Value::String(text) => events.extend(self.delta_from(&Value::String(text.clone()))),
                Value::Array(blocks) => {
                    for block in blocks {
                        match block {
                            Value::String(text) => {
                                events.extend(self.delta_from(&Value::String(text.clone())));
                            }
                            Value::Object(block_obj) => {
                                let block_type =
                                    block_obj.get("type").and_then(Value::as_str).unwrap_or("");
                                match block_type {
                                    "text" | "output_text" => {
                                        events.extend(self.delta_from(block));
                                    }
                                    "tool_use" | "tool_call" | "function_call" => {
                                        events.extend(self.handle_tool_event(block));
                                    }
                                    "thinking" | "reasoning" => {
                                        let thought = first_string_in(
                                            block_obj,
                                            &["thinking", "text", "summary"],
                                        );
                                        events.extend(self.thinking_event(thought));
                                    }
                                    "redacted_thinking" => {}
                                    _ => {
                                        if block_obj.contains_key("text") {
                                            events.extend(self.delta_from(block));
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Value::Object(content_obj) => {
                    if let Some(text) = first_string_in(content_obj, &["text", "content"]) {
                        events.extend(self.delta_from(&Value::String(text)));
                    }
                }
                _ => {}
            }
        }

        if let Some(tool_calls) = source.get("tool_calls").and_then(Value::as_array) {
            for call in tool_calls {
                events.extend(self.handle_tool_event(call));
            }
        }

        events
    }

    fn handle_tool_event(&mut self, value: &Value) -> Vec<AgentChatEvent> {
        let part = value
            .get("part")
            .filter(|part| part.is_object())
            .unwrap_or(value);
        let part_obj = part.as_object();

        let name = first_string_in_map(value, &["tool", "tool_name", "toolName", "name"])
            .or_else(|| part_obj.and_then(|obj| first_string_in(obj, &["tool", "name", "tool_name"])))
            .or_else(|| {
                value
                    .get("function")
                    .and_then(Value::as_object)
                    .and_then(|function| first_string_in(function, &["name"]))
            });
        let Some(name) = name else {
            return Vec::new();
        };

        let state_input = part_obj
            .and_then(|obj| obj.get("state"))
            .and_then(Value::as_object)
            .and_then(|state| state.get("input"));
        let raw_input = state_input
            .or_else(|| part_obj.and_then(|obj| obj.get("input")))
            .or_else(|| part_obj.and_then(|obj| obj.get("arguments")))
            .or_else(|| value.get("input"))
            .or_else(|| value.get("parameters"))
            .or_else(|| value.get("arguments"))
            .or_else(|| value.get("args"))
            .or_else(|| {
                value
                    .get("function")
                    .and_then(Value::as_object)
                    .and_then(|function| function.get("arguments"))
            });
        let normalized_input = raw_input.map(parse_maybe_json).unwrap_or(Value::Null);

        if is_question_tool(&name) {
            let questions = parse_questions_from_value(&normalized_input);
            if !questions.is_empty() {
                let text = questions.first().map(|q| q.question.clone());
                return vec![self.question_event(text, questions)];
            }
        }

        let file_path = find_file_path(&normalized_input).or_else(|| find_file_path(value));
        let summary = tool_summary(&normalized_input, part, value);
        let code_preview =
            extract_code_preview(&normalized_input).or_else(|| extract_code_preview(value));
        let phase = derive_tool_phase(&name, file_path.as_deref());

        let mut events = vec![self.build_event(
            AgentChatEventKind::ToolUse,
            summary,
            Some(name.clone()),
            file_path.clone(),
            code_preview.clone(),
            Some(phase.clone()),
        )];

        if is_modifying_tool(&name) {
            if let Some(path) = file_path {
                events.push(self.build_event(
                    AgentChatEventKind::FileChanged,
                    Some(format!("Updated {path}")),
                    Some(name),
                    Some(path),
                    code_preview,
                    Some(phase),
                ));
            }
        }
        events
    }

    fn handle_file_event(&self, value: &Value) -> Vec<AgentChatEvent> {
        let tool_name = first_string_in_map(value, &["tool", "tool_name", "toolName", "name"]);
        let mut paths = paths_from_changes(value);
        if paths.is_empty() {
            if let Some(path) = find_file_path(value) {
                paths.push(path);
            }
        }
        let text = first_string_in_map(value, &["text", "message", "summary"]);
        let code_preview = extract_code_preview(value);
        paths
            .into_iter()
            .map(|path| {
                let phase = format!("Editing {path}");
                self.build_event(
                    AgentChatEventKind::FileChanged,
                    Some(text.clone().unwrap_or_else(|| format!("Updated {path}"))),
                    tool_name.clone(),
                    Some(path),
                    code_preview.clone(),
                    Some(phase),
                )
            })
            .collect()
    }

    fn handle_codex_item(&mut self, value: &Value, _top_type: &str) -> Vec<AgentChatEvent> {
        let item = value.get("item").unwrap_or(value);
        let Some(item_obj) = item.as_object() else {
            return Vec::new();
        };
        let item_type = item_obj.get("type").and_then(Value::as_str).unwrap_or("");

        match item_type {
            "agent_message" | "assistant_message" => {
                if let Some(text) = first_string_in(item_obj, &["text", "message", "content"]) {
                    self.delta_from(&Value::String(text))
                } else {
                    Vec::new()
                }
            }
            "reasoning" | "plan_update" | "todo_list" => {
                let thought = first_string_in(item_obj, &["text", "summary", "reasoning"]);
                self.thinking_event(thought)
            }
            "error" => self.error_event(Some(extract_error_text(item_obj))),
            "command_execution" | "shell" | "exec_command" | "local_shell_call" => {
                let key = item_dedup_key(item_obj, "command");
                if !self.seen_tool_items.insert(key) {
                    return Vec::new();
                }
                let command = first_string_in(item_obj, &["command", "cmd", "text"]);
                vec![self.build_event(
                    AgentChatEventKind::ToolUse,
                    command.clone(),
                    Some("command_execution".to_string()),
                    None,
                    None,
                    Some(
                        command
                            .as_deref()
                            .map(|c| format!("Running {}", truncate(c.to_string(), 48)))
                            .unwrap_or_else(|| "Running command".to_string()),
                    ),
                )]
            }
            "file_change" => {
                let mut paths = paths_from_changes(item);
                if paths.is_empty() {
                    if let Some(path) = find_file_path(item) {
                        paths.push(path);
                    }
                }
                let tool_name = first_string_in(item_obj, &["tool", "tool_name"]);
                let preview = extract_code_preview(item);
                paths
                    .into_iter()
                    .map(|path| {
                        let phase = format!("Editing {path}");
                        self.build_event(
                            AgentChatEventKind::FileChanged,
                            Some(format!("Updated {path}")),
                            tool_name.clone(),
                            Some(path),
                            preview.clone(),
                            Some(phase),
                        )
                    })
                    .collect()
            }
            _ => {
                if item_type.contains("tool") {
                    self.handle_tool_event(item)
                } else {
                    Vec::new()
                }
            }
        }
    }
}

/// Extract a live code / JSON / diff preview from a tool call payload so the
/// AI Assistant panel can stream real-time code changes.
pub fn extract_code_preview(value: &Value) -> Option<String> {
    let obj = value.as_object()?;

    // Direct diff/patch payload takes priority.
    for key in ["diff", "patch", "unified_diff", "changes_preview"] {
        if let Some(raw) = obj.get(key).and_then(Value::as_str) {
            if !raw.trim().is_empty() {
                return Some(clip_preview(raw));
            }
        }
    }

    // Search/replace edit pair -> render concise `- old / + new` diff preview.
    let old_str = obj
        .get("old_string")
        .or_else(|| obj.get("Target"))
        .or_else(|| obj.get("TargetContent"))
        .and_then(Value::as_str);
    let new_str = obj
        .get("new_string")
        .or_else(|| obj.get("Replacement"))
        .or_else(|| obj.get("ReplacementContent"))
        .and_then(Value::as_str);
    if let (Some(old), Some(new)) = (old_str, new_str) {
        let mut diff = String::new();
        for line in old.lines().take(12) {
            diff.push_str("- ");
            diff.push_str(line);
            diff.push('\n');
        }
        for line in new.lines().take(24) {
            diff.push_str("+ ");
            diff.push_str(line);
            diff.push('\n');
        }
        if !diff.trim().is_empty() {
            return Some(clip_preview(diff.trim_end()));
        }
    }

    // Full-file write content (`write_file`, `Write`, `create_file`).
    for key in ["content", "Content", "CodeContent", "file_content", "body"] {
        if let Some(raw) = obj.get(key).and_then(Value::as_str) {
            if !raw.trim().is_empty() {
                return Some(clip_preview(raw));
            }
        }
    }

    // Batch `Edits` array.
    if let Some(edits) = obj
        .get("Edits")
        .or_else(|| obj.get("edits"))
        .and_then(Value::as_array)
    {
        for edit in edits {
            if let Some(preview) = extract_code_preview(edit) {
                return Some(preview);
            }
        }
    }

    // Nested `changes` array (Codex `file_change`).
    if let Some(changes) = obj.get("changes").and_then(Value::as_array) {
        for change in changes {
            if let Some(preview) = extract_code_preview(change) {
                return Some(preview);
            }
        }
    }

    None
}

fn clip_preview(raw: &str) -> String {
    let mut lines: Vec<&str> = raw.lines().take(MAX_CODE_PREVIEW_LINES).collect();
    let line_truncated = raw.lines().count() > MAX_CODE_PREVIEW_LINES;
    let joined = lines.join("\n");
    lines.clear();
    let mut out = if joined.chars().count() > MAX_CODE_PREVIEW_CHARS {
        let mut s: String = joined.chars().take(MAX_CODE_PREVIEW_CHARS).collect();
        s.push_str("\n…");
        s
    } else {
        joined
    };
    if line_truncated && !out.ends_with('…') {
        out.push_str("\n…");
    }
    out
}

fn derive_tool_phase(tool_name: &str, file_path: Option<&str>) -> String {
    let lower = tool_name.to_ascii_lowercase();
    if let Some(path) = file_path {
        if is_modifying_tool(tool_name) {
            return format!("Editing {path}");
        }
        if lower.contains("read") || lower.contains("view") || lower.contains("open") {
            return format!("Reading {path}");
        }
        return format!("Working on {path}");
    }
    if lower.contains("bash") || lower.contains("command") || lower.contains("shell") {
        return "Running command".to_string();
    }
    format!("Using {tool_name}")
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|text| !text.is_empty())
}

fn is_machine_finish_reason(text: &str) -> bool {
    matches!(
        text.trim().to_ascii_lowercase().as_str(),
        "tool-calls" | "tool_calls" | "toolcalls" | "stop" | "end_turn" | "end-turn"
    )
}

fn is_question_tool(name: &str) -> bool {
    let normalized: String = name
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    matches!(
        normalized.as_str(),
        "askuserquestion" | "askquestion" | "askuser" | "userquestion" | "requestuserinput"
    ) || normalized.contains("askuserquestion")
        || normalized.contains("askquestion")
}

fn parse_questions_from_value(value: &Value) -> Vec<AgentQuestion> {
    let owned;
    let value = match value {
        Value::String(text) => match serde_json::from_str::<Value>(text) {
            Ok(parsed) => {
                owned = parsed;
                &owned
            }
            Err(_) => return Vec::new(),
        },
        other => other,
    };
    if let Some(raw_questions) = value.get("questions") {
        let parsed = parse_maybe_json(raw_questions);
        if let Some(array) = parsed.as_array() {
            return parse_question_list(array);
        }
    }
    if value
        .get("question")
        .and_then(Value::as_str)
        .is_some_and(|q| !q.trim().is_empty())
    {
        return parse_question_list(std::slice::from_ref(value));
    }
    Vec::new()
}

fn parse_question_list(items: &[Value]) -> Vec<AgentQuestion> {
    let mut questions = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let Some(question) = first_string_in(obj, &["question", "text", "message", "prompt"])
            .filter(|text| !text.trim().is_empty())
        else {
            continue;
        };
        let header =
            first_string_in(obj, &["header", "title", "label"]).filter(|t| !t.trim().is_empty());
        let multi_select = obj
            .get("multiSelect")
            .or_else(|| obj.get("multi_select"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let id = first_string_in(obj, &["id"])
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| format!("q-{}", index + 1));
        let mut options = Vec::new();
        if let Some(raw_opts) = obj
            .get("options")
            .or_else(|| obj.get("choices"))
            .and_then(Value::as_array)
        {
            for raw in raw_opts {
                match raw {
                    Value::String(s) if !s.trim().is_empty() => options.push(AgentQuestionOption {
                        label: s.trim().to_string(),
                        description: None,
                        recommended: false,
                    }),
                    Value::Object(m) => {
                        if let Some(label) = first_string_in(m, &["label", "text", "title"]) {
                            options.push(AgentQuestionOption {
                                label,
                                description: first_string_in(m, &["description", "detail"]),
                                recommended: m
                                    .get("recommended")
                                    .and_then(Value::as_bool)
                                    .unwrap_or(false),
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        if !options.is_empty() && !options.iter().any(|o| o.recommended) {
            options[0].recommended = true;
        }
        questions.push(AgentQuestion {
            id,
            header,
            question,
            multi_select,
            options,
        });
    }
    questions
}

fn value_to_message(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => non_empty(Some(text.trim().to_string())),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(boolean) => Some(boolean.to_string()),
        Value::Object(map) => {
            for key in [
                "message", "detail", "text", "reason", "result", "content", "response",
            ] {
                if let Some(found) = map.get(key).and_then(value_to_message) {
                    return Some(found);
                }
            }
            None
        }
        _ => None,
    }
}

fn first_string_in(map: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(value) = map.get(*key) {
            if let Some(text) = value_to_message(value) {
                return Some(text);
            }
        }
    }
    None
}

fn first_string_in_map(value: &Value, keys: &[&str]) -> Option<String> {
    value.as_object().and_then(|map| first_string_in(map, keys))
}

fn extract_error_text(obj: &Map<String, Value>) -> String {
    if let Some(error) = obj.get("error").and_then(value_to_message) {
        return error;
    }
    first_string_in(obj, &["message", "result", "text", "detail", "reason"])
        .unwrap_or_else(|| "Agent reported an error".to_string())
}

fn parse_maybe_json(value: &Value) -> Value {
    match value {
        Value::String(text) => serde_json::from_str::<Value>(text).unwrap_or_else(|_| value.clone()),
        other => other.clone(),
    }
}

fn find_file_path(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.starts_with('{') {
                serde_json::from_str::<Value>(trimmed)
                    .ok()
                    .and_then(|parsed| find_file_path(&parsed))
            } else {
                None
            }
        }
        Value::Array(items) => items.iter().find_map(find_file_path),
        Value::Object(map) => {
            for (key, val) in map {
                let norm = key.to_ascii_lowercase().replace(['_', '-'], "");
                if matches!(
                    norm.as_str(),
                    "filepath" | "path" | "targetfile" | "filename" | "file" | "absolutepath"
                ) {
                    if let Some(p) = val.as_str().filter(|s| !s.trim().is_empty()) {
                        return Some(p.trim().to_string());
                    }
                }
            }
            if let Some(input) = map.get("input").or_else(|| map.get("arguments")) {
                if let Some(path) = find_file_path(input) {
                    return Some(path);
                }
            }
            None
        }
        _ => None,
    }
}

fn paths_from_changes(value: &Value) -> Vec<String> {
    let mut paths = Vec::new();
    if let Some(changes) = value
        .get("changes")
        .or_else(|| value.get("files"))
        .and_then(Value::as_array)
    {
        for change in changes {
            if let Some(path) = find_file_path(change) {
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
        }
    }
    paths
}

fn is_modifying_tool(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    const MODIFYING: [&str; 10] = [
        "write", "edit", "create", "patch", "replace", "apply", "move", "delete", "remove",
        "sed_file",
    ];
    MODIFYING.iter().any(|needle| lower.contains(needle))
}

fn tool_summary(input: &Value, part: &Value, value: &Value) -> Option<String> {
    if let Some(obj) = input.as_object() {
        for key in [
            "command",
            "cmd",
            "CommandLine",
            "query",
            "title",
            "description",
            "file_path",
            "filePath",
            "path",
            "Path",
        ] {
            if let Some(text) = obj.get(key).and_then(value_to_message) {
                return Some(truncate(text, 240));
            }
        }
    }
    for candidate in [part, value] {
        if let Some(obj) = candidate.as_object() {
            if let Some(text) = first_string_in(obj, &["summary", "description", "text"]) {
                return Some(truncate(text, 240));
            }
        }
    }
    None
}

fn truncate(text: String, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text
    } else {
        let mut clipped: String = text.chars().take(max_chars).collect();
        clipped.push('…');
        clipped
    }
}

fn item_dedup_key(item: &Map<String, Value>, fallback: &str) -> String {
    if let Some(id) = item.get("id").and_then(Value::as_str) {
        return format!(
            "{}:{id}",
            item.get("type").and_then(Value::as_str).unwrap_or(fallback)
        );
    }
    if let Some(command) = item.get("command").and_then(Value::as_str) {
        return format!("{fallback}:{command}");
    }
    format!("{fallback}:item")
}

/// Control handle for an in-flight agent process.
pub struct RunControl {
    child: Mutex<Option<Child>>,
    pid: Option<u32>,
    stopped: AtomicBool,
}

impl RunControl {
    fn new(child: Child, pid: u32) -> Self {
        Self {
            child: Mutex::new(Some(child)),
            pid: Some(pid),
            stopped: AtomicBool::new(false),
        }
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(pid) = self.pid {
            pty_manager::terminate_process_group(pid);
        }
        let mut guard = lock(&self.child);
        if let Some(child) = guard.as_mut() {
            let _ = child.kill();
        }
    }

    fn poll_exit(&self) -> std::io::Result<Option<std::process::ExitStatus>> {
        let mut guard = lock(&self.child);
        match guard.as_mut() {
            Some(child) => child.try_wait(),
            None => Ok(None),
        }
    }
}

/// Thread-safe registry of active agent runs keyed by `run_id`.
#[derive(Default)]
pub struct RunRegistry {
    runs: Mutex<HashMap<String, Arc<RunControl>>>,
}

impl RunRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn contains(&self, run_id: &str) -> bool {
        lock(&self.runs).contains_key(run_id)
    }

    pub fn active_count(&self) -> usize {
        lock(&self.runs).len()
    }

    fn try_insert(&self, run_id: String, control: Arc<RunControl>) -> bool {
        let mut runs = lock(&self.runs);
        if runs.contains_key(&run_id) {
            return false;
        }
        runs.insert(run_id, control);
        true
    }

    fn remove(&self, run_id: &str) {
        lock(&self.runs).remove(run_id);
    }

    pub fn stop(&self, run_id: &str) -> bool {
        let control = lock(&self.runs).remove(run_id);
        if let Some(control) = control {
            control.stop();
            true
        } else {
            false
        }
    }
}

fn configure_agent_environment(
    command: &mut Command,
    cli_bin: &Path,
    run_id: &str,
    secrets_file_has_key: bool,
) {
    command.env("ANAKOT_CLI_BIN", cli_bin);
    command.env(RUN_ID_ENV, run_id);
    command.env(HEADLESS_CLI_ENV, "1");
    if secrets_file_has_key {
        command.env_remove(anakot_tts::gemini_client::GEMINI_API_KEY_ENV);
    }
}

/// Spawn a provider CLI in the project root and stream parsed events to `on_event`.
pub fn spawn_agent_run<F>(
    request: AgentPromptRequest,
    registry: &Arc<RunRegistry>,
    on_event: F,
) -> Result<String, String>
where
    F: Fn(AgentChatEvent) + Send + Sync + 'static,
{
    let run_id = request
        .run_id
        .clone()
        .filter(|id| !id.trim().is_empty())
        .unwrap_or_else(|| format!("run-{}", Uuid::new_v4()));

    if registry.contains(&run_id) {
        return Err(format!("Agent run `{run_id}` is already active"));
    }

    let binary =
        providers::resolve_binary(request.provider_id, request.custom_binary_path.as_deref())?;

    let resolved_root = project_workspace::resolve_project_workspace(&request.project_root);
    let project_root = resolved_root.as_path();
    let history = project_workspace::read_agent_history(project_root).unwrap_or_default();
    context_builder::write_conversation_file(project_root, &history)?;
    context_builder::write_context_file(project_root, &request)?;
    skill::ensure_project_skill_files(project_root).map_err(|err| {
        format!(
            "Failed to write Anakot editing skill to {}: {err}",
            project_root.join(skill::SKILL_RELATIVE_DIR).display()
        )
    })?;

    let prompt = skill::build_agent_prompt_for_request(&request, &run_id);
    let attached_files: Vec<String> = request
        .images
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .filter_map(|img| {
            let abs = img.absolute_path.trim();
            if !abs.is_empty() && Path::new(abs).is_file() {
                Some(abs.to_string())
            } else {
                let rel = project_root.join(img.relative_path.trim());
                if rel.is_file() {
                    Some(rel.to_string_lossy().into_owned())
                } else {
                    None
                }
            }
        })
        .collect();
    let args = providers::build_prompt_args_with_options(
        request.provider_id,
        &prompt,
        request.model.as_deref(),
        request.thinking_level.as_deref(),
        &attached_files,
    );
    let cli_bin = std::env::current_exe()
        .map_err(|err| format!("Failed to locate anakot executable: {err}"))?;
    let has_secrets_file_key = anakot_tts::gemini_client::saved_api_key_configured();

    let mut command = Command::new(&binary);
    command
        .args(&args)
        .current_dir(project_root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if request.provider_id == AiProviderId::Claude
        && request
            .thinking_level
            .as_deref()
            .is_some_and(|l| l.eq_ignore_ascii_case("off") || l.eq_ignore_ascii_case("none"))
    {
        command.env("MAX_THINKING_TOKENS", "0");
    }
    configure_agent_environment(&mut command, &cli_bin, &run_id, has_secrets_file_key);
    pty_manager::configure_new_process_group(&mut command);

    let mut child = command.spawn().map_err(|err| {
        format!(
            "Failed to start {} (`{}`): {err}",
            providers::display_name(request.provider_id),
            binary.display()
        )
    })?;
    let pid = child.id();

    let stdout = match child.stdout.take() {
        Some(stdout) => stdout,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Failed to capture agent stdout".to_string());
        }
    };
    let stderr = child.stderr.take();

    let control = Arc::new(RunControl::new(child, pid));
    if !registry.try_insert(run_id.clone(), Arc::clone(&control)) {
        control.stop();
        if let Some(mut child) = lock(&control.child).take() {
            let _ = child.wait();
        }
        return Err(format!("Agent run `{run_id}` is already active"));
    }

    let provider_id = request.provider_id;
    let terminal_emitted = Arc::new(Mutex::new(false));
    let on_event: Arc<dyn Fn(AgentChatEvent) + Send + Sync> = Arc::new(on_event);
    let emit: Arc<dyn Fn(AgentChatEvent) + Send + Sync> = {
        let on_event = Arc::clone(&on_event);
        let terminal_emitted = Arc::clone(&terminal_emitted);
        Arc::new(move |mut event: AgentChatEvent| {
            let is_terminal = matches!(
                event.kind,
                AgentChatEventKind::Completed
                    | AgentChatEventKind::Error
                    | AgentChatEventKind::Stopped
            );
            if event.kind == AgentChatEventKind::Error {
                if let Some(text) = event.text.as_deref() {
                    event.text = Some(project_workspace::scrub_sensitive_text(text));
                }
            }
            let mut finished = lock(&terminal_emitted);
            if *finished {
                return;
            }
            if is_terminal {
                *finished = true;
            }
            on_event(event);
        })
    };

    let stdout_emit = Arc::clone(&emit);
    let stdout_run_id = run_id.clone();
    let stdout_handle = std::thread::spawn(move || {
        let mut parser = NdjsonParser::new(stdout_run_id, provider_id);
        let mut reader = BufReader::new(stdout);
        let mut frame = Vec::new();
        loop {
            frame.clear();
            match reader.read_until(b'\n', &mut frame) {
                Ok(0) => break,
                Ok(_) => {
                    let chunk = String::from_utf8_lossy(&frame);
                    for event in parser.push_chunk(chunk.as_ref()) {
                        stdout_emit(event);
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        for event in parser.flush() {
            stdout_emit(event);
        }
    });

    let stderr_buffer = Arc::new(Mutex::new(String::new()));
    let stderr_handle = {
        let stderr_buffer = Arc::clone(&stderr_buffer);
        std::thread::spawn(move || {
            let Some(stderr) = stderr else {
                return;
            };
            let mut reader = BufReader::new(stderr);
            let mut frame = Vec::new();
            loop {
                frame.clear();
                match reader.read_until(b'\n', &mut frame) {
                    Ok(0) => break,
                    Ok(_) => {
                        let mut guard = lock(&stderr_buffer);
                        let captured = guard.chars().count();
                        if captured < 4096 {
                            let remaining = 4096 - captured;
                            let chunk = String::from_utf8_lossy(&frame);
                            guard.extend(chunk.chars().take(remaining));
                        }
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        })
    };

    let waiter_run_id = run_id.clone();
    let waiter_registry = Arc::clone(registry);
    let waiter_control = Arc::clone(&control);
    std::thread::spawn(move || {
        let status = loop {
            match waiter_control.poll_exit() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => std::thread::sleep(Duration::from_millis(15)),
                Err(_) => break None,
            }
        };
        let _ = stdout_handle.join();
        let _ = stderr_handle.join();
        *lock(&waiter_control.child) = None;

        if waiter_control.is_stopped() {
            emit(AgentChatEvent {
                run_id: waiter_run_id.clone(),
                provider_id,
                kind: AgentChatEventKind::Stopped,
                text: Some("Stopped by user".to_string()),
                tool_name: None,
                file_path: None,
                code_preview: None,
                phase: Some("Stopped".to_string()),
                questions: None,
                timestamp: now_timestamp(),
            });
        } else if let Some(exit_status) = status.filter(|s| !s.success()) {
            let stderr_text = project_workspace::scrub_sensitive_text(lock(&stderr_buffer).trim());
            let msg = if stderr_text.is_empty() {
                format!(
                    "{} exited with status {exit_status}",
                    providers::display_name(provider_id)
                )
            } else {
                truncate(stderr_text, 1000)
            };
            emit(AgentChatEvent {
                run_id: waiter_run_id.clone(),
                provider_id,
                kind: AgentChatEventKind::Error,
                text: Some(msg),
                tool_name: None,
                file_path: None,
                code_preview: None,
                phase: Some("Error".to_string()),
                questions: None,
                timestamp: now_timestamp(),
            });
        } else {
            emit(AgentChatEvent {
                run_id: waiter_run_id.clone(),
                provider_id,
                kind: AgentChatEventKind::Completed,
                text: Some("Completed".to_string()),
                tool_name: None,
                file_path: None,
                code_preview: None,
                phase: Some("Completed".to_string()),
                questions: None,
                timestamp: now_timestamp(),
            });
        }

        waiter_registry.remove(&waiter_run_id);
    });

    Ok(run_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ndjson_parser_streams_thinking_phase_and_live_code_preview() {
        let mut parser = NdjsonParser::new("run-live", AiProviderId::Claude);

        let stream = concat!(
            "{\"type\":\"system\",\"subtype\":\"init\"}\n",
            "{\"type\":\"content_block_delta\",\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"Planning Scene 1 kinetic hook\"}}\n",
            "{\"type\":\"tool_use\",\"name\":\"write_file\",\"input\":{\"path\":\"motion/scene-1.motion.json\",\"content\":\"{\\n  \\\"id\\\": \\\"scene-1\\\"\\n}\"}}\n",
            "{\"type\":\"tool_use\",\"name\":\"edit_file\",\"input\":{\"file_path\":\"project.json\",\"old_string\":\"\\\"clips\\\": []\",\"new_string\":\"\\\"clips\\\": [{\\\"id\\\":\\\"scene-1\\\"}]\"}}\n",
            "{\"type\":\"result\",\"result\":\"Committed Scene 1.\"}\n"
        );

        let events = parser.push_chunk(stream);
        assert!(events.iter().any(|e| e.kind == AgentChatEventKind::Started));

        let thinking = events
            .iter()
            .find(|e| e.kind == AgentChatEventKind::Thinking)
            .expect("expected Thinking event");
        assert!(thinking.text.as_deref().unwrap().contains("Scene 1"));
        assert_eq!(thinking.phase.as_deref(), Some("Thinking"));

        let write_tool = events
            .iter()
            .find(|e| {
                e.kind == AgentChatEventKind::ToolUse
                    && e.file_path.as_deref() == Some("motion/scene-1.motion.json")
            })
            .expect("expected write_file tool event");
        assert_eq!(
            write_tool.phase.as_deref(),
            Some("Editing motion/scene-1.motion.json")
        );
        assert!(write_tool
            .code_preview
            .as_deref()
            .unwrap()
            .contains("\"id\": \"scene-1\""));

        let edit_change = events
            .iter()
            .find(|e| {
                e.kind == AgentChatEventKind::FileChanged
                    && e.file_path.as_deref() == Some("project.json")
            })
            .expect("expected edit_file FileChanged event");
        let diff_preview = edit_change.code_preview.as_deref().unwrap();
        assert!(diff_preview.contains("- \"clips\": []"));
        assert!(diff_preview.contains("+ \"clips\": [{\"id\":\"scene-1\"}]"));
    }

    #[test]
    fn ndjson_parser_extracts_codex_reasoning_and_file_change() {
        let mut parser = NdjsonParser::new("run-codex", AiProviderId::Codex);
        let events = parser.push_chunk(concat!(
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"reasoning\",\"text\":\"Designing lower third timing\"}}\n",
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"file_change\",\"changes\":[{\"path\":\"motion/scene-2.motion.json\",\"diff\":\"+\\\"duration\\\": 3.5\"}]}}\n"
        ));
        assert!(events
            .iter()
            .any(|e| e.kind == AgentChatEventKind::Thinking));
        let fc = events
            .iter()
            .find(|e| e.kind == AgentChatEventKind::FileChanged)
            .unwrap();
        assert_eq!(fc.file_path.as_deref(), Some("motion/scene-2.motion.json"));
        assert!(fc
            .code_preview
            .as_deref()
            .unwrap()
            .contains("\"duration\": 3.5"));
    }
}
