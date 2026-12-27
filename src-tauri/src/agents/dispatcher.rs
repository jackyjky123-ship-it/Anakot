//! Structured prompt dispatch and provider NDJSON stream parsing.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{Map, Value};
use uuid::Uuid;

use crate::models::agent::{
    AgentChatEvent, AgentChatEventKind, AgentPromptRequest, AgentQuestion, AgentQuestionOption,
    AiProviderId,
};
use crate::project::workspace as project_workspace;

use super::context_builder;
use super::providers;
use super::pty_manager;
use super::skill;

/// Environment variable set on child AI agent processes containing the active
/// run id so agents can name staged learned-skill proposals deterministically.
pub const RUN_ID_ENV: &str = "ANAKOT_RUN_ID";

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Resolve the agent working directory to an absolute path outside the source
/// tree for relative project roots (such as the in-memory demo project).
/// Writing `.ai-editor/CONTEXT.md` under a relative path would otherwise land
/// inside `src-tauri/` and make `tauri dev` rebuild/restart on every prompt.
pub fn resolve_project_workspace(project_root: &str) -> PathBuf {
    let trimmed = project_root.trim();
    let path = Path::new(trimmed);
    if path.is_absolute() {
        return path.to_path_buf();
    }
    let base = dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("anakot")
        .join("workspaces");
    resolve_relative_workspace(trimmed, &base)
}

fn resolve_relative_workspace(project_root: &str, base: &Path) -> PathBuf {
    let mut safe = PathBuf::new();
    for component in Path::new(project_root).components() {
        if let Component::Normal(part) = component {
            safe.push(part);
        }
    }
    if safe.as_os_str().is_empty() {
        safe.push("default-project");
    }
    base.join(safe)
}

fn now_timestamp() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// Incremental parser for provider NDJSON streams.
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

    /// Feed an arbitrary chunk (possibly partial lines) and return parsed events.
    pub fn push_chunk(&mut self, chunk: &str) -> Vec<AgentChatEvent> {
        self.buffer.push_str(chunk);
        let mut events = Vec::new();
        while let Some(index) = self.buffer.find('\n') {
            let line: String = self.buffer.drain(..=index).collect();
            events.extend(self.parse_line(&line));
        }
        events
    }

    /// Flush any trailing line that did not end with a newline.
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

    fn event(
        &self,
        kind: AgentChatEventKind,
        text: Option<String>,
        tool_name: Option<String>,
        file_path: Option<String>,
    ) -> AgentChatEvent {
        AgentChatEvent {
            run_id: self.run_id.clone(),
            provider_id: self.provider_id,
            kind,
            text: non_empty(text),
            tool_name: non_empty(tool_name),
            file_path: non_empty(file_path),
            questions: None,
            timestamp: now_timestamp(),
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
            questions: Some(questions),
            timestamp: now_timestamp(),
        }
    }

    fn started_event(&mut self, text: Option<String>) -> Vec<AgentChatEvent> {
        if self.started_emitted {
            return Vec::new();
        }
        self.started_emitted = true;
        vec![self.event(
            AgentChatEventKind::Started,
            text.or_else(|| Some("Session started".to_string())),
            None,
            None,
        )]
    }

    fn completed_event(&self, text: Option<String>) -> Vec<AgentChatEvent> {
        let text = text
            .filter(|value| !value.trim().is_empty() && !is_machine_finish_reason(value));
        vec![self.event(
            AgentChatEventKind::Completed,
            Some(text.unwrap_or_else(|| "Completed".to_string())),
            None,
            None,
        )]
    }

    fn error_event(&self, text: Option<String>) -> Vec<AgentChatEvent> {
        vec![self.event(
            AgentChatEventKind::Error,
            text.or_else(|| Some("Agent reported an error".to_string())),
            None,
            None,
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

        // Wrapped transport events (e.g. Claude `stream_event`).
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

        // Errors first: some providers report errors as result/turn events or
        // untyped error envelopes.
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
                .and_then(|result| result.get("status"))
                .and_then(Value::as_str);
            let nested_is_error = nested_status.is_some_and(|status| {
                matches!(
                    status.to_ascii_lowercase().as_str(),
                    "error" | "failed" | "failure"
                )
            });
            let is_error = obj.get("is_error").and_then(Value::as_bool) == Some(true)
                || obj
                    .get("status")
                    .and_then(Value::as_str)
                    .is_some_and(|status| status.eq_ignore_ascii_case("error"))
                || nested_is_error;
            let subtype_has_error = obj
                .get("subtype")
                .and_then(Value::as_str)
                .is_some_and(|subtype| subtype.contains("error"));
            if is_error || subtype_has_error {
                let text = nested_result
                    .filter(|_| nested_is_error)
                    .map(extract_error_text)
                    .unwrap_or_else(|| extract_error_text(obj));
                return self.error_event(Some(text));
            }
        }

        // Structured questions from providers or the studio question protocol.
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
                let text = questions.first().map(|question| question.question.clone());
                return vec![self.question_event(text, questions)];
            }
        }

        // Start markers.
        let is_start = match top_type {
            "system" => {
                let subtype = obj.get("subtype").and_then(Value::as_str);
                subtype.is_none() || subtype == Some("init")
            }
            "init" | "thread.started" | "session.started" | "session_start" | "started" | "start"
            | "step_start" => true,
            _ => false,
        };
        if is_start {
            return self.started_event(None);
        }

        // Completion markers.
        if top_type == "result" {
            let text = first_string_in(obj, &["result", "message", "text", "summary"])
                .or_else(|| {
                    obj.get("result")
                        .filter(|value| !value.is_null())
                        .and_then(value_to_message)
                });
            return self.completed_event(text);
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
            // Never surface machine finish reasons (e.g. "stop") as message text.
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
                if delta_type.contains("thinking") || delta_type.contains("input_json") {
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
                        return Vec::new();
                    }
                    return self.delta_from(part);
                }
                self.delta_from(value)
            }
            "delta" | "message.delta" | "output_text_delta" | "text_delta" | "token" => {
                self.delta_from(value)
            }
            "tool_use" | "tool_call" | "function_call" | "tool_start" | "tool_completed" | "tool" => {
                self.handle_tool_event(value)
            }
            "file_changed" | "file_change" | "file_edit" | "patch" | "patch_applied" => {
                self.handle_file_event(value)
            }
            "item.started" | "item.updated" | "item.completed" => {
                self.handle_codex_item(value, top_type)
            }
            "step_update" => self.handle_agy_step_update(obj),
            "reasoning" | "thinking" | "tool_result" | "content_block_stop" => Vec::new(),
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

    /// OpenCode emits `step_finish` at every step boundary. Only a terminal
    /// reason (or process exit) completes the run; `tool-calls` means another
    /// step follows, and machine reasons are never shown as assistant text.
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
            let step_index = update
                .get("step_index")
                .and_then(Value::as_u64)
                .unwrap_or(0);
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

            if is_question_tool(&tool_name) {
                let questions = parse_questions_from_value(&params)
                    .into_iter()
                    .chain(parse_questions_from_value(&tool_info))
                    .chain(parse_questions_from_value(&Value::Object(update.clone())))
                    .collect::<Vec<_>>();
                if !questions.is_empty() && self.seen_tool_items.insert(format!("{base_key}:question")) {
                    let text = questions.first().map(|question| question.question.clone());
                    return vec![self.question_event(text, questions)];
                }
            }

            let mut events = Vec::new();
            if state == "error" {
                // Recoverable tool error inside a multi-step agent turn: record
                // it on the tool card rather than fatally terminating the run.
                let source = update
                    .get("error")
                    .and_then(Value::as_object)
                    .unwrap_or(update);
                let err_text = extract_error_text(source);
                if self.seen_tool_items.insert(format!("{base_key}:error")) {
                    events.push(self.event(
                        AgentChatEventKind::ToolUse,
                        Some(format!("Error: {err_text}")),
                        Some(tool_name),
                        file_path,
                    ));
                }
                return events;
            }
            if self.seen_tool_items.insert(format!("{base_key}:use")) {
                let summary = tool_summary(
                    &params,
                    &tool_info,
                    &Value::Object(update.clone()),
                );
                events.push(self.event(
                    AgentChatEventKind::ToolUse,
                    summary,
                    Some(tool_name.clone()),
                    file_path.clone(),
                ));
            }
            if state == "done" && is_modifying_tool(&tool_name) {
                if let Some(path) = file_path {
                    if self.seen_tool_items.insert(format!("{base_key}:file")) {
                        events.push(self.event(
                            AgentChatEventKind::FileChanged,
                            Some(format!("Updated {path}")),
                            Some(tool_name),
                            Some(path),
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
                    return vec![self.event(
                        AgentChatEventKind::Delta,
                        Some(delta.to_string()),
                        None,
                        None,
                    )];
                }
            }
            return self.delta_from(&Value::Object(update.clone()));
        }

        Vec::new()
    }

    fn delta_from(&self, value: &Value) -> Vec<AgentChatEvent> {
        let text = if let Some(obj) = value.as_object() {
            first_string_in(obj, &["text", "delta", "content", "output_text"])
                .or_else(|| {
                    obj.get("delta")
                        .and_then(Value::as_object)
                        .and_then(|delta| first_string_in(delta, &["text", "content"]))
                })
        } else {
            value_to_message(value)
        };
        match non_empty(text) {
            Some(text) => vec![self.event(AgentChatEventKind::Delta, Some(text), None, None)],
            None => Vec::new(),
        }
    }

    fn handle_message_event(&mut self, obj: &Map<String, Value>) -> Vec<AgentChatEvent> {
        let message = obj.get("message");
        let source = message
            .and_then(Value::as_object)
            .unwrap_or(obj);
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
                Value::String(text) => {
                    events.extend(self.delta_from(&Value::String(text.clone())));
                }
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
                                    "thinking" | "reasoning" | "redacted_thinking" => {}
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
        let normalized_input = raw_input
            .map(parse_maybe_json)
            .unwrap_or(Value::Null);

        if is_question_tool(&name) {
            let questions = parse_questions_from_value(&normalized_input);
            if !questions.is_empty() {
                let text = questions.first().map(|question| question.question.clone());
                return vec![self.question_event(text, questions)];
            }
        }

        let file_path = find_file_path(&normalized_input).or_else(|| find_file_path(value));
        let summary = tool_summary(&normalized_input, part, value);

        let mut events = vec![self.event(
            AgentChatEventKind::ToolUse,
            summary,
            Some(name.clone()),
            file_path.clone(),
        )];

        if is_modifying_tool(&name) {
            if let Some(path) = file_path {
                events.push(self.event(
                    AgentChatEventKind::FileChanged,
                    Some(format!("Updated {path}")),
                    Some(name),
                    Some(path),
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
        paths
            .into_iter()
            .map(|path| {
                self.event(
                    AgentChatEventKind::FileChanged,
                    Some(
                        text.clone()
                            .unwrap_or_else(|| format!("Updated {path}")),
                    ),
                    tool_name.clone(),
                    Some(path),
                )
            })
            .collect()
    }

    fn handle_codex_item(&mut self, value: &Value, top_type: &str) -> Vec<AgentChatEvent> {
        let item = value.get("item").unwrap_or(value);
        let Some(item_obj) = item.as_object() else {
            return Vec::new();
        };
        let item_type = item_obj
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("");

        match item_type {
            "agent_message" | "assistant_message" => {
                if let Some(text) = first_string_in(item_obj, &["text", "message", "content"]) {
                    self.delta_from(&Value::String(text))
                } else {
                    Vec::new()
                }
            }
            "reasoning" | "todo_list" | "plan_update" => Vec::new(),
            "error" => {
                self.error_event(Some(extract_error_text(item_obj)))
            }
            "command_execution" | "shell" | "exec_command" | "local_shell_call" => {
                let key = item_dedup_key(item_obj, "command");
                if !self.seen_tool_items.insert(key) {
                    return Vec::new();
                }
                let command = first_string_in(item_obj, &["command", "cmd", "text"]);
                let mut events = vec![self.event(
                    AgentChatEventKind::ToolUse,
                    command,
                    Some("command_execution".to_string()),
                    None,
                )];
                if let Some(path) = find_file_path(item) {
                    if is_modifying_tool("shell") && path_was_written(item_obj) {
                        events.push(self.event(
                            AgentChatEventKind::FileChanged,
                            Some(format!("Updated {path}")),
                            Some("command_execution".to_string()),
                            Some(path),
                        ));
                    }
                }
                events
            }
            "mcp_tool_call" => {
                let key = item_dedup_key(item_obj, "mcp_tool_call");
                if !self.seen_tool_items.insert(key) {
                    return Vec::new();
                }
                let server = item_obj
                    .get("server")
                    .and_then(Value::as_str)
                    .unwrap_or("mcp");
                let tool = item_obj
                    .get("tool")
                    .and_then(Value::as_str)
                    .unwrap_or("tool");
                let tool_name = format!("{server}.{tool}");
                let input = item_obj
                    .get("arguments")
                    .or_else(|| item_obj.get("input"))
                    .cloned()
                    .unwrap_or(Value::Null);
                let file_path = find_file_path(&input);
                let mut events = vec![self.event(
                    AgentChatEventKind::ToolUse,
                    tool_summary(&input, item, value),
                    Some(tool_name.clone()),
                    file_path.clone(),
                )];
                if let Some(path) = file_path {
                    if is_modifying_tool(tool) {
                        events.push(self.event(
                            AgentChatEventKind::FileChanged,
                            Some(format!("Updated {path}")),
                            Some(tool_name),
                            Some(path),
                        ));
                    }
                }
                events
            }
            "web_search" => {
                let key = item_dedup_key(item_obj, "web_search");
                if !self.seen_tool_items.insert(key) {
                    return Vec::new();
                }
                let query = first_string_in(item_obj, &["query", "text"]);
                vec![self.event(
                    AgentChatEventKind::ToolUse,
                    query,
                    Some("web_search".to_string()),
                    None,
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
                paths
                    .into_iter()
                    .map(|path| {
                        self.event(
                            AgentChatEventKind::FileChanged,
                            Some(format!("Updated {path}")),
                            tool_name.clone(),
                            Some(path),
                        )
                    })
                    .collect()
            }
            _ => {
                if item_type.contains("tool") {
                    let _ = top_type;
                    self.handle_tool_event(item)
                } else {
                    Vec::new()
                }
            }
        }
    }
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|text| !text.is_empty())
}

/// Provider step/result machine reasons that must never become chat prose.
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
        let parsed_questions = parse_maybe_json(raw_questions);
        if let Some(array) = parsed_questions.as_array() {
            let questions = parse_question_list(array);
            if !questions.is_empty() {
                return questions;
            }
        }
    }
    if value
        .get("question")
        .and_then(Value::as_str)
        .is_some_and(|question| !question.trim().is_empty())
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
        let header = first_string_in(obj, &["header", "title", "label"])
            .filter(|text| !text.trim().is_empty());
        let multi_select = obj
            .get("multiSelect")
            .or_else(|| obj.get("multi_select"))
            .or_else(|| obj.get("is_multi_select"))
            .or_else(|| obj.get("isMultiSelect"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let id = first_string_in(obj, &["id"])
            .filter(|text| !text.trim().is_empty())
            .unwrap_or_else(|| format!("q-{}", index + 1));
        let mut options = parse_question_options(obj);
        normalize_recommended(&mut options);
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

fn parse_question_options(obj: &Map<String, Value>) -> Vec<AgentQuestionOption> {
    let Some(raw_options) = obj
        .get("options")
        .or_else(|| obj.get("choices"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let mut options = Vec::new();
    for raw in raw_options {
        let (label, description, explicit_recommended) = match raw {
            Value::String(text) => (text.trim().to_string(), None, false),
            Value::Object(map) => {
                let label = first_string_in(map, &["label", "text", "title", "value"])
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                let description = first_string_in(map, &["description", "detail", "hint"])
                    .filter(|text| !text.trim().is_empty());
                let recommended = map
                    .get("recommended")
                    .or_else(|| map.get("isRecommended"))
                    .or_else(|| map.get("recommendedOption"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                (label, description, recommended)
            }
            _ => continue,
        };
        if label.is_empty() {
            continue;
        }
        let mentioned = label.to_ascii_lowercase().contains("recommended")
            || description
                .as_deref()
                .is_some_and(|text| text.to_ascii_lowercase().contains("recommended"));
        options.push(AgentQuestionOption {
            label,
            description,
            recommended: explicit_recommended || mentioned,
        });
    }
    options
}

fn normalize_recommended(options: &mut [AgentQuestionOption]) {
    if options.is_empty() || options.iter().any(|option| option.recommended) {
        return;
    }
    if let Some(first) = options.first_mut() {
        first.recommended = true;
    }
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
            if let Some(data) = map.get("data").and_then(value_to_message) {
                return Some(data);
            }
            if let Some(name) = map.get("name").and_then(Value::as_str) {
                if !name.is_empty() {
                    return Some(name.to_string());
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
    if let Some(error) = obj.get("error") {
        if let Some(text) = value_to_message(error) {
            let name = error
                .as_object()
                .and_then(|map| map.get("name"))
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty() && !text.contains(name));
            if let Some(name) = name {
                return format!("{name}: {text}");
            }
            return text;
        }
    }
    for key in ["message", "result", "text", "detail", "reason", "response"] {
        if let Some(text) = obj.get(key).and_then(value_to_message) {
            if !text.is_empty() {
                return text;
            }
        }
    }
    if let Some(part) = obj.get("part").and_then(Value::as_object) {
        if let Some(text) = first_string_in(part, &["text", "reason", "message"]) {
            return text;
        }
    }
    "Agent reported an error".to_string()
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
                if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
                    return find_file_path(&parsed);
                }
            }
            None
        }
        Value::Array(items) => items.iter().find_map(find_file_path),
        Value::Object(map) => {
            for (key, value) in map {
                let normalized = key.to_ascii_lowercase().replace(['_', '-'], "");
                let normalized = normalized.as_str();
                let is_path_key = normalized == "filepath"
                    || normalized == "path"
                    || normalized == "targetfile"
                    || normalized == "filename"
                    || normalized == "file"
                    || normalized == "notebookpath"
                    || normalized == "absolutepath";
                if is_path_key {
                    if let Some(path) = value.as_str() {
                        if !path.trim().is_empty() {
                            return Some(path.trim().to_string());
                        }
                    }
                }
            }
            if let Some(input) = map.get("input").or_else(|| map.get("arguments")) {
                if let Some(path) = find_file_path(input) {
                    return Some(path);
                }
            }
            if let Some(state) = map.get("state").and_then(Value::as_object) {
                if let Some(input) = state.get("input") {
                    if let Some(path) = find_file_path(input) {
                        return Some(path);
                    }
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
        "write",
        "edit",
        "create",
        "patch",
        "replace",
        "apply",
        "move",
        "delete",
        "remove",
        "sed_file",
    ];
    MODIFYING.iter().any(|needle| lower.contains(needle))
}

fn path_was_written(item: &Map<String, Value>) -> bool {
    let kind = item
        .get("kind")
        .or_else(|| item.get("change_type"))
        .and_then(Value::as_str)
        .unwrap_or("");
    kind.eq_ignore_ascii_case("update") || kind.eq_ignore_ascii_case("add") || kind.is_empty()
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
        if !obj.is_empty() {
            if let Ok(serialized) = serde_json::to_string(input) {
                return Some(truncate(serialized, 240));
            }
        }
    } else if let Some(text) = value_to_message(input) {
        return Some(truncate(text, 240));
    }

    for candidate in [part, value] {
        if let Some(obj) = candidate.as_object() {
            if let Some(state) = obj.get("state").and_then(Value::as_object) {
                if let Some(title) = state.get("title").and_then(Value::as_str) {
                    if !title.is_empty() {
                        return Some(title.to_string());
                    }
                }
            }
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
        return format!("{}:{id}", item.get("type").and_then(Value::as_str).unwrap_or(fallback));
    }
    if let Some(command) = item.get("command").and_then(Value::as_str) {
        return format!("{fallback}:{command}");
    }
    format!(
        "{fallback}:{}",
        serde_json::to_string(&Value::Object(item.clone())).unwrap_or_default()
    )
}

/// Control handle for an in-flight agent run.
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

    /// Kill the agent process and its child processes.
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

/// Thread-safe registry of active agent runs, keyed by `run_id`.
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

    /// Stop and remove a run. Unknown ids return `false` without error.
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

/// Apply the studio's zero-leak voiceover & run-scoped environment to a child
/// agent CLI.
///
/// `ANAKOT_CLI_BIN` points agents at the running anakot executable so they can
/// call `"$ANAKOT_CLI_BIN" --tts-cli`; `ANAKOT_RUN_ID` exposes the current run
/// id for staging learned-skill proposals; when the saved secrets file already
/// holds a key, strip any inherited `GEMINI_API_KEY` so the agent cannot read
/// it from its environment.
fn configure_agent_environment(
    command: &mut Command,
    cli_bin: &Path,
    run_id: &str,
    secrets_file_has_key: bool,
) {
    command.env("ANAKOT_CLI_BIN", cli_bin);
    command.env(RUN_ID_ENV, run_id);
    command.env(crate::HEADLESS_CLI_ENV, "1");
    if secrets_file_has_key {
        command.env_remove(crate::tts::gemini_client::GEMINI_API_KEY_ENV);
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

    let binary = providers::resolve_binary(request.provider_id, request.custom_binary_path.as_deref())?;

    let resolved_root = resolve_project_workspace(&request.project_root);
    let project_root = resolved_root.as_path();
    let history = project_workspace::read_agent_history(project_root).unwrap_or_default();
    context_builder::write_conversation_file(project_root, &history)?;
    context_builder::write_context_file(project_root, &request)?;
    skill::ensure_project_skill_files(project_root).map_err(|err| {
        format!(
            "Failed to write anakot editing skill to {}: {err}",
            project_root.join(skill::SKILL_RELATIVE_DIR).display()
        )
    })?;

    let prompt = skill::build_agent_prompt_for_request(&request, &run_id);
    let args = providers::build_prompt_args_with_model(
        request.provider_id,
        &prompt,
        request.model.as_deref(),
    );
    let cli_bin = std::env::current_exe().map_err(|err| {
        format!("Failed to locate the anakot executable for voiceover CLI: {err}")
    })?;
    let has_secrets_file_key = crate::tts::gemini_client::saved_api_key_configured();
    let mut command = Command::new(&binary);
    command
        .args(&args)
        .current_dir(project_root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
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
    // Serialized terminal-event gate: guarantees every run emits at most ONE
    // terminal event (Completed | Error | Stopped) and zero late events after
    // it, with strict ordering across stdout reader and exit waiter threads.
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

    let stdout_plain_buffer = Arc::new(Mutex::new(String::new()));
    let stdout_emit = Arc::clone(&emit);
    let stdout_run_id = run_id.clone();
    let stdout_plain_ref = Arc::clone(&stdout_plain_buffer);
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
                    let trimmed = chunk.trim();
                    if !trimmed.is_empty() && !trimmed.starts_with('{') {
                        let mut guard = lock(&stdout_plain_ref);
                        let captured = guard.chars().count();
                        if captured < 2048 {
                            let remaining = 2048 - captured;
                            if !guard.is_empty() {
                                guard.push('\n');
                            }
                            guard.extend(trimmed.chars().take(remaining));
                        }
                    }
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
                questions: None,
                timestamp: now_timestamp(),
            });
        } else {
            match status {
                Some(exit_status) if !exit_status.success() => {
                    let stderr_text =
                        project_workspace::scrub_sensitive_text(lock(&stderr_buffer).trim());
                    let stdout_plain =
                        project_workspace::scrub_sensitive_text(lock(&stdout_plain_buffer).trim());
                    let text = if !stderr_text.is_empty() {
                        truncate(stderr_text, 1000)
                    } else if !stdout_plain.is_empty() {
                        truncate(stdout_plain, 1000)
                    } else {
                        format!(
                            "{} exited with status {exit_status}",
                            providers::display_name(provider_id)
                        )
                    };
                    emit(AgentChatEvent {
                        run_id: waiter_run_id.clone(),
                        provider_id,
                        kind: AgentChatEventKind::Error,
                        text: Some(text),
                        tool_name: None,
                        file_path: None,
                        questions: None,
                        timestamp: now_timestamp(),
                    });
                }
                Some(_) => {
                    emit(AgentChatEvent {
                        run_id: waiter_run_id.clone(),
                        provider_id,
                        kind: AgentChatEventKind::Completed,
                        text: Some("Completed".to_string()),
                        tool_name: None,
                        file_path: None,
                        questions: None,
                        timestamp: now_timestamp(),
                    });
                }
                None => {
                    emit(AgentChatEvent {
                        run_id: waiter_run_id.clone(),
                        provider_id,
                        kind: AgentChatEventKind::Error,
                        text: Some("Agent process terminated unexpectedly".to_string()),
                        tool_name: None,
                        file_path: None,
                        questions: None,
                        timestamp: now_timestamp(),
                    });
                }
            }
        }

        waiter_registry.remove(&waiter_run_id);
    });

    Ok(run_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::agent::AgentPromptRequest;
    use crate::models::project::{ProjectManifest, ReferenceVideoInfo};
    use std::sync::mpsc;
    use std::time::Instant;

    fn kinds(events: &[AgentChatEvent]) -> Vec<AgentChatEventKind> {
        events.iter().map(|event| event.kind).collect()
    }

    fn minimal_manifest() -> ProjectManifest {
        ProjectManifest {
            version: "1.0.0".to_string(),
            id: "proj-1".to_string(),
            name: "Parser Test Project".to_string(),
            root_dir: "/tmp/project".to_string(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            tracks: Vec::new(),
            clips: Vec::new(),
            templates: Vec::new(),
            markers: None,
            start_frame: None,
            end_frame: None,
            preview_range: None,
            color_management: None,
            created_at: "2026-12-14T00:00:00Z".to_string(),
            updated_at: "2026-12-14T00:00:00Z".to_string(),
        }
    }

    fn sample_request(project_root: &str, custom_binary_path: Option<String>) -> AgentPromptRequest {
        AgentPromptRequest {
            run_id: Some("run-test".to_string()),
            provider_id: AiProviderId::Claude,
            project_root: project_root.to_string(),
            prompt: "Do the task".to_string(),
            manifest: minimal_manifest(),
            playhead_time: 1.0,
            selected_clip_ids: Vec::new(),
            include_playhead_context: true,
            include_selected_clip_context: false,
            include_templates_context: false,
            reference_video: None::<ReferenceVideoInfo>,
            custom_binary_path,
            model: None,
            pty_session_id: None,
            images: None,
            selected_object: None,
        }
    }

    fn make_executable_script(path: &Path, body: &str) {
        std::fs::write(path, body).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(path).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(path, perms).unwrap();
        }
    }

    #[test]
    fn relative_project_roots_resolve_to_runtime_workspace() {
        let base = Path::new("/tmp/cutcode-runtime-workspaces");
        assert_eq!(
            resolve_relative_workspace("cutcode-studio-demo", base),
            base.join("cutcode-studio-demo")
        );
        assert_eq!(
            resolve_relative_workspace("../outside/demo", base),
            base.join("outside").join("demo")
        );
        assert_eq!(
            resolve_relative_workspace("", base),
            base.join("default-project")
        );

        let resolved = resolve_project_workspace("cutcode-studio-demo");
        assert!(resolved.is_absolute());
        let repo_demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("cutcode-studio-demo");
        assert!(!resolved.starts_with(repo_demo));
    }

    #[test]
    fn absolute_project_roots_are_preserved() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_string_lossy().into_owned();
        assert_eq!(resolve_project_workspace(&root), temp.path());
    }

    #[test]
    fn claude_stream_parser_maps_all_event_kinds() {
        let mut parser = NdjsonParser::new("run-1", AiProviderId::Claude);
        let stream = concat!(
            "{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"s1\"}\n",
            "{\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[",
            "{\"type\":\"text\",\"text\":\"I will update the clip.\"},",
            "{\"type\":\"tool_use\",\"id\":\"tu1\",\"name\":\"Write\",\"input\":{\"file_path\":\"motion/lower_third.ts\",\"content\":\"x\"}}",
            "]}}\n",
            "{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"result\":\"Done\"}\n",
        );
        let events = parser.push_chunk(stream);
        assert_eq!(
            kinds(&events),
            vec![
                AgentChatEventKind::Started,
                AgentChatEventKind::Delta,
                AgentChatEventKind::ToolUse,
                AgentChatEventKind::FileChanged,
                AgentChatEventKind::Completed,
            ]
        );
        assert_eq!(events[1].text.as_deref(), Some("I will update the clip."));
        assert_eq!(events[2].tool_name.as_deref(), Some("Write"));
        assert_eq!(events[3].file_path.as_deref(), Some("motion/lower_third.ts"));
        assert_eq!(events[4].text.as_deref(), Some("Done"));
        assert!(events.iter().all(|event| event.run_id == "run-1"));
        assert!(events
            .iter()
            .all(|event| event.provider_id == AiProviderId::Claude));
    }

    #[test]
    fn codex_jsonl_parser_maps_started_tool_file_delta_completed() {
        let mut parser = NdjsonParser::new("run-2", AiProviderId::Codex);
        let stream = concat!(
            "{\"type\":\"thread.started\",\"thread_id\":\"t1\"}\n",
            "{\"type\":\"item.started\",\"item\":{\"id\":\"i1\",\"type\":\"command_execution\",\"command\":\"ls\"}}\n",
            "{\"type\":\"item.completed\",\"item\":{\"id\":\"i1\",\"type\":\"command_execution\",\"command\":\"ls\",\"exit_code\":0}}\n",
            "{\"type\":\"item.completed\",\"item\":{\"id\":\"i2\",\"type\":\"file_change\",\"changes\":[{\"path\":\"project.json\",\"kind\":\"update\"}]}}\n",
            "{\"type\":\"item.completed\",\"item\":{\"id\":\"i3\",\"type\":\"agent_message\",\"text\":\"All set.\"}}\n",
            "{\"type\":\"turn.completed\",\"usage\":{}}\n",
        );
        let events = parser.push_chunk(stream);
        assert_eq!(
            kinds(&events),
            vec![
                AgentChatEventKind::Started,
                AgentChatEventKind::ToolUse,
                AgentChatEventKind::FileChanged,
                AgentChatEventKind::Delta,
                AgentChatEventKind::Completed,
            ]
        );
        assert_eq!(events[1].tool_name.as_deref(), Some("command_execution"));
        assert_eq!(events[1].text.as_deref(), Some("ls"));
        assert_eq!(events[2].file_path.as_deref(), Some("project.json"));
        assert_eq!(events[3].text.as_deref(), Some("All set."));
    }

    #[test]
    fn agy_stream_parser_maps_events() {
        let mut parser = NdjsonParser::new("run-3", AiProviderId::Agy);
        let stream = concat!(
            "{\"type\":\"init\",\"session_id\":\"g1\",\"model\":\"gemini\"}\n",
            "{\"type\":\"message\",\"role\":\"assistant\",\"content\":\"Hello from Antigravity\"}\n",
            "{\"type\":\"tool_use\",\"tool_name\":\"write_file\",\"parameters\":{\"file_path\":\"motion/intro.ts\"}}\n",
            "{\"type\":\"result\",\"status\":\"success\"}\n",
        );
        let events = parser.push_chunk(stream);
        assert_eq!(
            kinds(&events),
            vec![
                AgentChatEventKind::Started,
                AgentChatEventKind::Delta,
                AgentChatEventKind::ToolUse,
                AgentChatEventKind::FileChanged,
                AgentChatEventKind::Completed,
            ]
        );
        assert_eq!(events[1].text.as_deref(), Some("Hello from Antigravity"));
        assert_eq!(events[2].tool_name.as_deref(), Some("write_file"));
        assert_eq!(events[3].file_path.as_deref(), Some("motion/intro.ts"));
    }

    #[test]
    fn agy_cli_stream_parser_handles_event_and_step_update_format() {
        let mut parser = NdjsonParser::new("run-agy-cli", AiProviderId::Agy);
        let stream = concat!(
            "{\"event\":\"init\",\"conversation_id\":\"c1\",\"init\":{\"cwd\":\"/tmp\"}}\n",
            "{\"event\":\"step_update\",\"step_update\":{\"conversation_id\":\"c1\",\"step_index\":0,\"state\":\"DONE\",\"step_type\":\"user_input\"}}\n",
            "{\"event\":\"step_update\",\"step_update\":{\"conversation_id\":\"c1\",\"step_index\":1,\"state\":\"ACTIVE\",\"step_type\":\"agent_response\",\"text_delta\":\"Hi \"}}\n",
            "{\"event\":\"step_update\",\"step_update\":{\"conversation_id\":\"c1\",\"step_index\":1,\"state\":\"DONE\",\"step_type\":\"agent_response\",\"text_delta\":\"there\"}}\n",
            "{\"event\":\"step_update\",\"step_update\":{\"conversation_id\":\"c1\",\"step_index\":2,\"state\":\"ACTIVE\",\"step_type\":\"tool\",\"tool_name\":\"write_file\",\"tool_info\":{\"name\":\"write_file\",\"parameters\":{\"Path\":\"motion/intro.ts\"}}}}\n",
            "{\"event\":\"step_update\",\"step_update\":{\"conversation_id\":\"c1\",\"step_index\":2,\"state\":\"DONE\",\"step_type\":\"tool\",\"tool_name\":\"write_file\",\"tool_info\":{\"name\":\"write_file\",\"parameters\":{\"Path\":\"motion/intro.ts\"}}}}\n",
            "{\"event\":\"result\",\"result\":{\"conversation_id\":\"c1\",\"status\":\"SUCCESS\",\"response\":\"Hi there\"}}\n",
        );
        let events = parser.push_chunk(stream);
        assert_eq!(
            kinds(&events),
            vec![
                AgentChatEventKind::Started,
                AgentChatEventKind::Delta,
                AgentChatEventKind::Delta,
                AgentChatEventKind::ToolUse,
                AgentChatEventKind::FileChanged,
                AgentChatEventKind::Completed,
            ]
        );
        assert_eq!(events[1].text.as_deref(), Some("Hi "));
        assert_eq!(events[2].text.as_deref(), Some("there"));
        assert_eq!(events[3].tool_name.as_deref(), Some("write_file"));
        assert_eq!(events[4].file_path.as_deref(), Some("motion/intro.ts"));
        assert_eq!(events[5].text.as_deref(), Some("Hi there"));
    }

    #[test]
    fn agy_step_update_handles_tool_errors_tool_info_names_questions_and_sed() {
        let mut parser = NdjsonParser::new("run-agy-edges", AiProviderId::Agy);
        // Tool-level errors are recoverable inside multi-step turns and must
        // not emit a fatal Error event that terminates the chat UI early.
        let tool_error_events = parser.push_chunk(
            "{\"event\":\"step_update\",\"step_update\":{\"conversation_id\":\"c1\",\"step_index\":3,\"state\":\"ERROR\",\"step_type\":\"tool\",\"tool_name\":\"read_file\",\"error\":\"permission denied\"}}\n",
        );
        assert_eq!(kinds(&tool_error_events), vec![AgentChatEventKind::ToolUse]);
        assert!(tool_error_events[0]
            .text
            .as_deref()
            .unwrap_or_default()
            .contains("permission denied"));

        // Non-tool step errors remain fatal run errors.
        let fatal_events = parser.push_chunk(
            "{\"event\":\"step_update\",\"step_update\":{\"conversation_id\":\"c1\",\"step_index\":6,\"state\":\"ERROR\",\"step_type\":\"agent_response\",\"error\":\"model overloaded\"}}\n",
        );
        assert_eq!(kinds(&fatal_events), vec![AgentChatEventKind::Error]);
        assert!(fatal_events[0]
            .text
            .as_deref()
            .unwrap_or_default()
            .contains("model overloaded"));

        let tool_events = parser.push_chunk(
            "{\"event\":\"step_update\",\"step_update\":{\"conversation_id\":\"c1\",\"step_index\":4,\"state\":\"DONE\",\"step_type\":\"tool\",\"tool_info\":{\"name\":\"sed_file\",\"parameters\":{\"Path\":\"motion/title.ts\"}}}}\n",
        );
        assert_eq!(
            kinds(&tool_events),
            vec![AgentChatEventKind::ToolUse, AgentChatEventKind::FileChanged]
        );
        assert_eq!(tool_events[0].tool_name.as_deref(), Some("sed_file"));
        assert_eq!(tool_events[1].file_path.as_deref(), Some("motion/title.ts"));
        assert!(is_modifying_tool("sed_file"));

        let question_events = parser.push_chunk(
            "{\"event\":\"step_update\",\"step_update\":{\"conversation_id\":\"c1\",\"step_index\":5,\"state\":\"ACTIVE\",\"step_type\":\"tool\",\"tool_info\":{\"name\":\"ask_question\",\"parameters\":{\"questions\":[{\"id\":\"pace\",\"question\":\"Pick pacing\",\"is_multi_select\":true,\"options\":[{\"label\":\"Fast\"},{\"label\":\"Slow\"}]}]}}}}\n",
        );
        assert_eq!(kinds(&question_events), vec![AgentChatEventKind::Question]);
        let questions = question_events[0].questions.as_ref().expect("questions");
        assert_eq!(questions[0].id, "pace");
        assert!(questions[0].multi_select);
    }

    #[test]
    fn opencode_json_parser_maps_events() {
        let mut parser = NdjsonParser::new("run-4", AiProviderId::OpenCode);
        let stream = concat!(
            "{\"type\":\"step_start\",\"sessionID\":\"s\"}\n",
            "{\"type\":\"text\",\"part\":{\"type\":\"text\",\"text\":\"Editing\"}}\n",
            "{\"type\":\"tool_use\",\"part\":{\"type\":\"tool\",\"tool\":\"edit\",\"state\":{\"input\":{\"filePath\":\"motion/lower_third.ts\"}}}}\n",
            "{\"type\":\"step_finish\",\"part\":{\"reason\":\"stop\"}}\n",
        );
        let events = parser.push_chunk(stream);
        assert_eq!(
            kinds(&events),
            vec![
                AgentChatEventKind::Started,
                AgentChatEventKind::Delta,
                AgentChatEventKind::ToolUse,
                AgentChatEventKind::FileChanged,
                AgentChatEventKind::Completed,
            ]
        );
        assert_eq!(events[1].text.as_deref(), Some("Editing"));
        assert_eq!(events[2].tool_name.as_deref(), Some("edit"));
        assert_eq!(events[3].file_path.as_deref(), Some("motion/lower_third.ts"));
        assert_eq!(events[4].text.as_deref(), Some("Completed"));
    }

    #[test]
    fn opencode_multistep_tool_run_does_not_complete_on_tool_calls_step_finish() {
        let mut parser = NdjsonParser::new("run-opencode-multi", AiProviderId::OpenCode);
        let stream = concat!(
            "{\"type\":\"step_start\",\"sessionID\":\"s\"}\n",
            "{\"type\":\"tool_use\",\"part\":{\"type\":\"tool\",\"tool\":\"write\",\"state\":{\"status\":\"completed\",\"input\":{\"content\":\"hello world\\n\",\"path\":\"/tmp/near-live-tool/test.txt\"}}}}\n",
            "{\"type\":\"step_finish\",\"part\":{\"type\":\"step-finish\",\"reason\":\"tool-calls\"}}\n",
            "{\"type\":\"step_start\",\"sessionID\":\"s\"}\n",
            "{\"type\":\"text\",\"part\":{\"type\":\"text\",\"text\":\"DONE\"}}\n",
            "{\"type\":\"step_finish\",\"part\":{\"type\":\"step-finish\",\"reason\":\"stop\"}}\n",
        );
        let events = parser.push_chunk(stream);
        assert_eq!(
            kinds(&events),
            vec![
                AgentChatEventKind::Started,
                AgentChatEventKind::ToolUse,
                AgentChatEventKind::FileChanged,
                AgentChatEventKind::Delta,
                AgentChatEventKind::Completed,
            ]
        );
        assert_eq!(events[1].tool_name.as_deref(), Some("write"));
        assert_eq!(events[2].file_path.as_deref(), Some("/tmp/near-live-tool/test.txt"));
        assert_eq!(events[3].text.as_deref(), Some("DONE"));
        let completed: Vec<_> = events
            .iter()
            .filter(|event| event.kind == AgentChatEventKind::Completed)
            .collect();
        assert_eq!(completed.len(), 1, "only the terminal step may complete");
        let completed_text = completed[0].text.as_deref().unwrap_or("");
        assert!(!completed_text.eq_ignore_ascii_case("tool-calls"));
        assert!(!completed_text.eq_ignore_ascii_case("stop"));
        assert_eq!(completed_text, "Completed");
    }

    #[test]
    fn parser_handles_provider_error_shapes() {
        let mut claude = NdjsonParser::new("r", AiProviderId::Claude);
        let events = claude.push_chunk(
            "{\"type\":\"result\",\"is_error\":true,\"result\":\"Permission denied\"}\n",
        );
        assert_eq!(kinds(&events), vec![AgentChatEventKind::Error]);
        assert_eq!(events[0].text.as_deref(), Some("Permission denied"));

        let mut codex = NdjsonParser::new("r", AiProviderId::Codex);
        let events = codex.push_chunk(
            "{\"type\":\"turn.failed\",\"error\":{\"message\":\"Model failed\"}}\n",
        );
        assert_eq!(kinds(&events), vec![AgentChatEventKind::Error]);
        assert_eq!(events[0].text.as_deref(), Some("Model failed"));

        let mut opencode = NdjsonParser::new("r", AiProviderId::OpenCode);
        let events = opencode.push_chunk(
            "{\"type\":\"error\",\"error\":{\"name\":\"ProviderError\",\"data\":{\"message\":\"Quota exceeded\"}}}\n",
        );
        assert_eq!(kinds(&events), vec![AgentChatEventKind::Error]);
        let text = events[0].text.as_deref().unwrap_or_default();
        assert!(text.contains("ProviderError"));
        assert!(text.contains("Quota exceeded"));
    }

    #[test]
    fn parser_tolerates_noise_and_fragmented_lines() {
        let mut parser = NdjsonParser::new("run-5", AiProviderId::Claude);
        assert!(parser.push_chunk("not json noise\n{\"broken\":\n\n").is_empty());

        let payload = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"fragmented ok"}]}}"#;
        let (first, second) = payload.split_at(payload.len() / 2);
        assert!(parser.push_chunk(first).is_empty());
        assert!(parser.push_chunk(second).is_empty());
        let events = parser.push_chunk("\r\n");
        assert_eq!(kinds(&events), vec![AgentChatEventKind::Delta]);
        assert_eq!(events[0].text.as_deref(), Some("fragmented ok"));

        let trailing = r#"{"type":"result","subtype":"success","result":"final"}"#;
        assert!(parser.push_chunk(trailing).is_empty());
        let flushed = parser.flush();
        assert_eq!(kinds(&flushed), vec![AgentChatEventKind::Completed]);
        assert_eq!(flushed[0].text.as_deref(), Some("final"));
    }

    #[test]
    fn parser_handles_claude_stream_event_delta_and_nested_tool_blocks() {
        let mut parser = NdjsonParser::new("run-6", AiProviderId::Claude);
        let stream = concat!(
            "{\"type\":\"stream_event\",\"event\":{\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"Hi\"}}}\n",
            "{\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"tool_use\",\"id\":\"t1\",\"name\":\"Edit\",\"input\":{\"file_path\":\"a.ts\"}}}\n",
            "{\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"text\",\"text\":\"There\"}}\n",
        );
        let events = parser.push_chunk(stream);
        assert_eq!(
            kinds(&events),
            vec![
                AgentChatEventKind::Delta,
                AgentChatEventKind::ToolUse,
                AgentChatEventKind::FileChanged,
                AgentChatEventKind::Delta,
            ]
        );
        assert_eq!(events[0].text.as_deref(), Some("Hi"));
        assert_eq!(events[3].text.as_deref(), Some("There"));
    }

    #[test]
    fn parser_ignores_user_messages() {
        let mut parser = NdjsonParser::new("run-7", AiProviderId::Agy);
        let events = parser.push_chunk("{\"type\":\"message\",\"role\":\"user\",\"content\":\"prompt\"}\n");
        assert!(events.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn dispatch_writes_context_and_streams_events_end_to_end() {
        let temp = tempfile::tempdir().unwrap();
        let script = temp.path().join("fake-claude");
        make_executable_script(
            &script,
            concat!(
                "#!/bin/sh\n",
                "printf '%s\\n' '{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"s1\"}'\n",
                "printf '%s\\n' '{\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"Hello from fake\"}]}}'\n",
                "printf '%s\\n' '{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"result\":\"Done\"}'\n",
            ),
        );

        let registry = Arc::new(RunRegistry::new());
        let (tx, rx) = mpsc::channel();
        let request = sample_request(
            &temp.path().to_string_lossy(),
            Some(script.to_string_lossy().into_owned()),
        );
        let run_id = spawn_agent_run(request, &registry, move |event| {
            let _ = tx.send(event);
        })
        .unwrap();
        assert_eq!(run_id, "run-test");

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut events = Vec::new();
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(event) => {
                    let is_completed = event.kind == AgentChatEventKind::Completed;
                    events.push(event);
                    if is_completed {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        let event_kinds = kinds(&events);
        assert!(event_kinds.contains(&AgentChatEventKind::Started));
        assert!(event_kinds.contains(&AgentChatEventKind::Delta));
        assert!(event_kinds.contains(&AgentChatEventKind::Completed));

        let context_path = temp.path().join(".ai-editor").join("CONTEXT.md");
        assert!(context_path.exists());
        let context = std::fs::read_to_string(&context_path).unwrap();
        assert!(context.contains("Parser Test Project"));
        assert!(context.contains(skill::SKILL_ENTRY_RELATIVE));

        assert!(temp
            .path()
            .join(skill::SKILL_RELATIVE_DIR)
            .join("SKILL.md")
            .is_file());
        assert!(temp
            .path()
            .join(skill::SKILL_RELATIVE_DIR)
            .join("references")
            .join("motion-graphics.md")
            .is_file());

        let deadline = Instant::now() + Duration::from_secs(2);
        while registry.contains("run-test") && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!registry.contains("run-test"));
        assert_eq!(registry.active_count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn dispatch_injects_skill_and_context_paths_into_cli_prompt() {
        let temp = tempfile::tempdir().unwrap();
        let arg_file = temp.path().join("captured-args.txt");
        let script = temp.path().join("fake-claude");
        let body = format!(
            concat!(
                "#!/bin/sh\n",
                "printf '%s\\n' \"$@\" > '{}'\n",
                "printf '%s\\n' '{{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"result\":\"Done\"}}'\n",
            ),
            arg_file.to_string_lossy()
        );
        make_executable_script(&script, &body);

        let registry = Arc::new(RunRegistry::new());
        let request = sample_request(
            &temp.path().to_string_lossy(),
            Some(script.to_string_lossy().into_owned()),
        );
        spawn_agent_run(request, &registry, |_| {}).unwrap();

        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if arg_file.exists() && !registry.contains("run-test") {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!registry.contains("run-test"), "agent process did not finish");
        let captured = std::fs::read_to_string(&arg_file).unwrap();
        assert!(captured.contains("-p"));
        assert!(captured.contains(".ai-editor/CONTEXT.md"));
        assert!(captured.contains(skill::SKILL_ENTRY_RELATIVE));
        assert!(captured.contains(".ai-editor/skills/cutcode-video-editor/references/"));
        assert!(captured.contains("User request:\nDo the task"));
        assert!(temp
            .path()
            .join(skill::SKILL_RELATIVE_DIR)
            .join("references")
            .join("keyframes.md")
            .is_file());
    }

    #[cfg(unix)]
    #[test]
    fn dispatch_missing_binary_returns_actionable_error() {
        let temp = tempfile::tempdir().unwrap();
        let registry = Arc::new(RunRegistry::new());
        let request = sample_request(
            &temp.path().to_string_lossy(),
            Some("/definitely/missing/claude".to_string()),
        );
        let err = spawn_agent_run(request, &registry, |_| {}).unwrap_err();
        assert!(err.contains("Claude"));
        assert!(err.contains("/definitely/missing/claude"));
        assert!(err.contains("not found"));
        assert_eq!(registry.active_count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn stopping_run_kills_child_and_emits_stopped_event() {
        let temp = tempfile::tempdir().unwrap();
        let script = temp.path().join("slow-claude");
        make_executable_script(&script, "#!/bin/sh\nsleep 30\n");

        let registry = Arc::new(RunRegistry::new());
        let (tx, rx) = mpsc::channel();
        let request = sample_request(
            &temp.path().to_string_lossy(),
            Some(script.to_string_lossy().into_owned()),
        );
        let run_id = spawn_agent_run(request, &registry, move |event| {
            let _ = tx.send(event);
        })
        .unwrap();

        std::thread::sleep(Duration::from_millis(100));
        assert!(registry.contains(&run_id));
        assert!(registry.stop(&run_id));
        assert!(!registry.stop(&run_id));

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut stopped = None;
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(event) => {
                    if event.kind == AgentChatEventKind::Stopped {
                        stopped = Some(event);
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        let stopped = stopped.expect("expected a Stopped chat event");
        assert_eq!(stopped.run_id, "run-test");
        assert_eq!(stopped.provider_id, AiProviderId::Claude);
    }

    #[cfg(unix)]
    #[test]
    fn dispatch_nonzero_exit_emits_error_with_stderr_and_cleans_registry() {
        let temp = tempfile::tempdir().unwrap();
        let script = temp.path().join("failing-claude");
        make_executable_script(
            &script,
            "#!/bin/sh\necho 'boom: provider rejected the request' >&2\nexit 3\n",
        );

        let registry = Arc::new(RunRegistry::new());
        let (tx, rx) = mpsc::channel();
        let request = sample_request(
            &temp.path().to_string_lossy(),
            Some(script.to_string_lossy().into_owned()),
        );
        let run_id = spawn_agent_run(request, &registry, move |event| {
            let _ = tx.send(event);
        })
        .unwrap();
        assert_eq!(run_id, "run-test");

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut failure = None;
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(event) => {
                    if event.kind == AgentChatEventKind::Error {
                        failure = Some(event);
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        let failure = failure.expect("expected an Error chat event for non-zero exit");
        assert_eq!(failure.run_id, "run-test");
        assert_eq!(failure.provider_id, AiProviderId::Claude);
        assert!(failure
            .text
            .as_deref()
            .unwrap_or_default()
            .contains("provider rejected the request"));

        let deadline = Instant::now() + Duration::from_secs(2);
        while registry.contains("run-test") && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!registry.contains("run-test"));
        assert_eq!(registry.active_count(), 0);
    }

    #[test]
    fn ask_user_question_tool_maps_to_question_event_with_recommended_option() {
        let mut parser = NdjsonParser::new("run-q", AiProviderId::Claude);
        let stream = concat!(
            "{\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[",
            "{\"type\":\"tool_use\",\"id\":\"q1\",\"name\":\"AskUserQuestion\",\"input\":{",
            "\"questions\":[{\"question\":\"Which style?\",\"header\":\"Style\",",
            "\"multiSelect\":false,\"options\":[",
            "{\"label\":\"Cinematic\",\"description\":\"Moody\",\"recommended\":true},",
            "{\"label\":\"Playful\",\"description\":\"Bright\"}]}]}}]}}\n",
        );
        let events = parser.push_chunk(stream);
        assert_eq!(kinds(&events), vec![AgentChatEventKind::Question]);
        let question_event = &events[0];
        assert_eq!(question_event.text.as_deref(), Some("Which style?"));
        let questions = question_event.questions.as_ref().expect("questions");
        assert_eq!(questions.len(), 1);
        assert_eq!(questions[0].id, "q-1");
        assert_eq!(questions[0].header.as_deref(), Some("Style"));
        assert_eq!(questions[0].options.len(), 2);
        assert!(questions[0].options[0].recommended);
        assert!(!questions[0].options[1].recommended);
    }

    #[test]
    fn structured_question_line_marks_first_option_recommended_when_missing() {
        let mut parser = NdjsonParser::new("run-q2", AiProviderId::OpenCode);
        let stream = concat!(
            "{\"type\":\"ask_user_question\",\"questions\":[{",
            "\"id\":\"pace\",\"question\":\"How fast should the intro be?\",",
            "\"multiSelect\":true,\"options\":[",
            "{\"label\":\"Quick\",\"description\":\"1 second\"},",
            "{\"label\":\"Cinematic\",\"description\":\"4 seconds\"}]}]}\n",
        );
        let events = parser.push_chunk(stream);
        assert_eq!(kinds(&events), vec![AgentChatEventKind::Question]);
        let questions = events[0].questions.as_ref().expect("questions");
        assert_eq!(questions[0].id, "pace");
        assert!(questions[0].multi_select);
        assert!(questions[0].options[0].recommended);
        assert!(!questions[0].options[1].recommended);
    }

    #[cfg(unix)]
    #[test]
    fn dispatch_preserves_multibyte_utf8_across_stream_frames() {
        let temp = tempfile::tempdir().unwrap();
        let unicode = "ภาษาไทย—🙂";
        let make_line = |padding: usize| {
            serde_json::to_string(&serde_json::json!({
                "type": "assistant",
                "message": {
                    "role": "assistant",
                    "content": [{
                        "type": "text",
                        "text": format!("{}{}{}", "A".repeat(padding), unicode, "B".repeat(24))
                    }]
                }
            }))
            .unwrap()
        };
        let base = make_line(0);
        let unicode_start = base.find(unicode).unwrap();
        let padding = 4095usize.saturating_sub(unicode_start);
        let line = make_line(padding);
        assert_eq!(
            line.find(unicode).unwrap(),
            4095,
            "UTF-8 sequence must straddle the old 4096-byte read boundary"
        );
        let expected_text = format!(
            "{}{}{}",
            "A".repeat(padding),
            unicode,
            "B".repeat(24)
        );
        let payload_path = temp.path().join("stdout.ndjson");
        std::fs::write(&payload_path, format!("{line}\n")).unwrap();
        let script = temp.path().join("cat-claude");
        make_executable_script(
            &script,
            &format!("#!/bin/sh\ncat '{}'\n", payload_path.display()),
        );

        let registry = Arc::new(RunRegistry::new());
        let (tx, rx) = mpsc::channel();
        let request = sample_request(
            &temp.path().to_string_lossy(),
            Some(script.to_string_lossy().into_owned()),
        );
        spawn_agent_run(request, &registry, move |event| {
            let _ = tx.send(event);
        })
        .unwrap();

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut delta_text = String::new();
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(event) => {
                    if event.kind == AgentChatEventKind::Delta {
                        delta_text.push_str(event.text.as_deref().unwrap_or(""));
                    }
                    if event.kind == AgentChatEventKind::Completed {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        assert_eq!(delta_text, expected_text);
        assert!(!delta_text.contains('\u{FFFD}'));
    }

    #[cfg(unix)]
    #[test]
    fn dispatch_preserves_multibyte_utf8_in_stderr_error() {
        let temp = tempfile::tempdir().unwrap();
        let thai = "ก".repeat(400);
        let payload_path = temp.path().join("stderr.txt");
        std::fs::write(&payload_path, format!("{thai} boom\n")).unwrap();
        let script = temp.path().join("failing-utf8-claude");
        make_executable_script(
            &script,
            &format!("#!/bin/sh\ncat '{}' >&2\nexit 3\n", payload_path.display()),
        );

        let registry = Arc::new(RunRegistry::new());
        let (tx, rx) = mpsc::channel();
        let request = sample_request(
            &temp.path().to_string_lossy(),
            Some(script.to_string_lossy().into_owned()),
        );
        spawn_agent_run(request, &registry, move |event| {
            let _ = tx.send(event);
        })
        .unwrap();

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut error_text = None;
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(event) if event.kind == AgentChatEventKind::Error => {
                    error_text = event.text;
                    break;
                }
                Ok(_) => continue,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        let error_text = error_text.expect("expected stderr error event");
        assert!(error_text.contains(&thai));
        assert!(!error_text.contains('\u{FFFD}'));
    }

    #[test]
    fn configure_agent_environment_sets_cli_bin_and_strips_key_when_saved_in_secrets() {
        let cli_bin = Path::new("/opt/anakot/bin/anakot");
        let mut command = Command::new("echo");
        command.env(
            crate::tts::gemini_client::GEMINI_API_KEY_ENV,
            "AIzaSyCHILD_MUST_NOT_SEE_ME",
        );
        configure_agent_environment(&mut command, cli_bin, "run-env-1", true);

        let envs: HashMap<std::ffi::OsString, Option<std::ffi::OsString>> = command
            .get_envs()
            .map(|(k, v)| (k.to_os_string(), v.map(|val| val.to_os_string())))
            .collect();
        assert_eq!(
            envs.get(std::ffi::OsStr::new("ANAKOT_CLI_BIN")),
            Some(&Some(cli_bin.as_os_str().to_os_string()))
        );
        assert_eq!(
            envs.get(std::ffi::OsStr::new(RUN_ID_ENV)),
            Some(&Some(std::ffi::OsString::from("run-env-1")))
        );
        assert_eq!(
            envs.get(std::ffi::OsStr::new(crate::HEADLESS_CLI_ENV)),
            Some(&Some(std::ffi::OsString::from("1")))
        );
        assert_eq!(
            envs.get(std::ffi::OsStr::new(
                crate::tts::gemini_client::GEMINI_API_KEY_ENV
            )),
            Some(&None),
            "GEMINI_API_KEY must be removed when secrets.json holds a key"
        );
    }

    #[test]
    fn configure_agent_environment_preserves_env_key_when_not_in_secrets_file() {
        let cli_bin = Path::new("/opt/anakot/bin/anakot");
        let mut command = Command::new("echo");
        command.env(
            crate::tts::gemini_client::GEMINI_API_KEY_ENV,
            "AIzaSyENV_ONLY_KEY",
        );
        configure_agent_environment(&mut command, cli_bin, "run-env-2", false);

        let envs: HashMap<std::ffi::OsString, Option<std::ffi::OsString>> = command
            .get_envs()
            .map(|(k, v)| (k.to_os_string(), v.map(|val| val.to_os_string())))
            .collect();
        assert_eq!(
            envs.get(std::ffi::OsStr::new("ANAKOT_CLI_BIN")),
            Some(&Some(cli_bin.as_os_str().to_os_string()))
        );
        assert_eq!(
            envs.get(std::ffi::OsStr::new(RUN_ID_ENV)),
            Some(&Some(std::ffi::OsString::from("run-env-2")))
        );
        assert_eq!(
            envs.get(std::ffi::OsStr::new(crate::HEADLESS_CLI_ENV)),
            Some(&Some(std::ffi::OsString::from("1")))
        );
        assert_eq!(
            envs.get(std::ffi::OsStr::new(
                crate::tts::gemini_client::GEMINI_API_KEY_ENV
            )),
            Some(&Some(std::ffi::OsString::from("AIzaSyENV_ONLY_KEY")))
        );
    }

    #[cfg(unix)]
    #[test]
    fn configure_agent_environment_strips_gemini_key_in_spawned_child_process() {
        let secret = "AIzaSyUNIX_SUBPROCESS_SECRET_999";
        let cli_bin = Path::new("/usr/local/bin/anakot");
        let mut command = Command::new("/bin/sh");
        command
            .arg("-c")
            .arg("printf '%s|%s|%s' \"$ANAKOT_CLI_BIN\" \"$ANAKOT_RUN_ID\" \"${GEMINI_API_KEY:-UNSET}\"")
            .env(crate::tts::gemini_client::GEMINI_API_KEY_ENV, secret);
        configure_agent_environment(&mut command, cli_bin, "run-child-7", true);

        let output = command.output().expect("child shell should run");
        assert!(output.status.success());
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(stdout, "/usr/local/bin/anakot|run-child-7|UNSET");
        assert!(!stdout.contains(secret));
    }

    #[cfg(unix)]
    #[test]
    fn dispatch_emits_strictly_one_terminal_event_and_drops_late_events() {
        let temp = tempfile::tempdir().unwrap();
        let script = temp.path().join("noisy-terminal-claude");
        // Emits Error, then a duplicate Completed, then a late Delta.
        make_executable_script(
            &script,
            concat!(
                "#!/bin/sh\n",
                "printf '%s\\n' '{\"type\":\"system\",\"subtype\":\"init\"}'\n",
                "printf '%s\\n' '{\"type\":\"error\",\"error\":{\"message\":\"Fatal parser error\"}}'\n",
                "printf '%s\\n' '{\"type\":\"result\",\"subtype\":\"success\",\"result\":\"Should be dropped\"}'\n",
                "printf '%s\\n' '{\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"Late delta\"}]}}'\n",
                "exit 1\n",
            ),
        );

        let registry = Arc::new(RunRegistry::new());
        let (tx, rx) = mpsc::channel();
        let request = sample_request(
            &temp.path().to_string_lossy(),
            Some(script.to_string_lossy().into_owned()),
        );
        spawn_agent_run(request, &registry, move |event| {
            let _ = tx.send(event);
        })
        .unwrap();

        let deadline = Instant::now() + Duration::from_secs(5);
        while registry.contains("run-test") && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!registry.contains("run-test"));

        let events: Vec<AgentChatEvent> = rx.try_iter().collect();
        let terminal_events: Vec<&AgentChatEvent> = events
            .iter()
            .filter(|e| {
                matches!(
                    e.kind,
                    AgentChatEventKind::Completed
                        | AgentChatEventKind::Error
                        | AgentChatEventKind::Stopped
                )
            })
            .collect();
        assert_eq!(
            terminal_events.len(),
            1,
            "expected exactly one terminal event, got {events:?}"
        );
        assert_eq!(terminal_events[0].kind, AgentChatEventKind::Error);
        assert_eq!(
            events.last().map(|e| e.kind),
            Some(AgentChatEventKind::Error),
            "no late events may follow terminal event: {events:?}"
        );
        assert!(terminal_events[0]
            .text
            .as_deref()
            .unwrap_or("")
            .contains("Fatal parser error"));
    }

    #[cfg(unix)]
    #[test]
    fn dispatch_empty_stdout_exit_zero_emits_single_completed_event() {
        let temp = tempfile::tempdir().unwrap();
        let script = temp.path().join("silent-claude");
        make_executable_script(&script, "#!/bin/sh\nexit 0\n");

        let registry = Arc::new(RunRegistry::new());
        let (tx, rx) = mpsc::channel();
        let request = sample_request(
            &temp.path().to_string_lossy(),
            Some(script.to_string_lossy().into_owned()),
        );
        spawn_agent_run(request, &registry, move |event| {
            let _ = tx.send(event);
        })
        .unwrap();

        let deadline = Instant::now() + Duration::from_secs(5);
        while registry.contains("run-test") && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let events: Vec<AgentChatEvent> = rx.try_iter().collect();
        assert_eq!(kinds(&events), vec![AgentChatEventKind::Completed]);
    }

    #[cfg(unix)]
    #[test]
    fn dispatch_writes_conversation_md_and_exposes_run_id_env() {
        use crate::models::agent::{AgentHistoryEntry, AgentHistoryRole};

        let temp = tempfile::tempdir().unwrap();
        project_workspace::append_agent_history(
            temp.path(),
            AgentHistoryEntry {
                id: "h-1".to_string(),
                run_id: Some("run-prev".to_string()),
                role: AgentHistoryRole::User,
                content: "Keep the pacing punchy for 9:16".to_string(),
                provider_id: Some(AiProviderId::OpenCode),
                model: Some("anthropic/claude-sonnet-4-5".to_string()),
                status: None,
                error: None,
                images: None,
                selected_object: None,
                reference_video_name: None,
                timestamp: "2026-12-27T00:00:00Z".to_string(),
            },
        )
        .unwrap();

        let env_capture = temp.path().join("captured-run-id.txt");
        let script = temp.path().join("env-claude");
        make_executable_script(
            &script,
            &format!(
                "#!/bin/sh\nprintf '%s' \"$ANAKOT_RUN_ID\" > '{}'\nprintf '%s\\n' '{{\"type\":\"result\",\"result\":\"OK\"}}'\n",
                env_capture.display()
            ),
        );

        let registry = Arc::new(RunRegistry::new());
        let request = sample_request(
            &temp.path().to_string_lossy(),
            Some(script.to_string_lossy().into_owned()),
        );
        spawn_agent_run(request, &registry, |_| {}).unwrap();

        let deadline = Instant::now() + Duration::from_secs(5);
        while registry.contains("run-test") && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(std::fs::read_to_string(&env_capture).unwrap(), "run-test");
        let conv = std::fs::read_to_string(temp.path().join(".ai-editor/CONVERSATION.md")).unwrap();
        assert!(conv.contains("Keep the pacing punchy for 9:16"));
        assert!(conv.contains("opencode / anthropic/claude-sonnet-4-5"));
    }

    #[test]
    fn parser_detects_untyped_json_error_envelopes() {
        let mut parser = NdjsonParser::new("run-err", AiProviderId::OpenCode);
        let events = parser.push_chunk("{\"error\":{\"message\":\"Authentication expired\"}}\n");
        assert_eq!(kinds(&events), vec![AgentChatEventKind::Error]);
        assert!(events[0]
            .text
            .as_deref()
            .unwrap_or("")
            .contains("Authentication expired"));
    }

    #[cfg(unix)]
    #[test]
    fn dispatch_scrubs_secrets_from_stderr_and_stdout_error_events() {
        let temp = tempfile::tempdir().unwrap();
        let leaked_key = "AIzaSyDISPATCH_STDERR_LEAK_CHECK_9876";

        // 1. Nonzero exit leaking key on stderr.
        let stderr_script = temp.path().join("fail-stderr");
        make_executable_script(
            &stderr_script,
            &format!("#!/bin/sh\necho 'failed with key {leaked_key}' >&2\nexit 2\n"),
        );
        let registry = Arc::new(RunRegistry::new());
        let (tx, rx) = mpsc::channel();
        let mut req = sample_request(
            &temp.path().to_string_lossy(),
            Some(stderr_script.to_string_lossy().into_owned()),
        );
        req.run_id = Some("run-sec-stderr".to_string());
        spawn_agent_run(req, &registry, move |event| {
            let _ = tx.send(event);
        })
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while registry.contains("run-sec-stderr") && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let events: Vec<AgentChatEvent> = rx.try_iter().collect();
        let err = events
            .iter()
            .find(|e| e.kind == AgentChatEventKind::Error)
            .expect("expected Error event");
        let text = err.text.as_deref().unwrap_or("");
        assert!(!text.contains(leaked_key), "stderr secret leaked: {text}");
        assert!(text.contains("[REDACTED]"), "expected redaction: {text}");

        // 2. Nonzero exit leaking key on plain stdout (empty stderr).
        let stdout_script = temp.path().join("fail-stdout");
        make_executable_script(
            &stdout_script,
            &format!("#!/bin/sh\necho 'plain stdout error {leaked_key}'\nexit 2\n"),
        );
        let (tx2, rx2) = mpsc::channel();
        let mut req2 = sample_request(
            &temp.path().to_string_lossy(),
            Some(stdout_script.to_string_lossy().into_owned()),
        );
        req2.run_id = Some("run-sec-stdout".to_string());
        spawn_agent_run(req2, &registry, move |event| {
            let _ = tx2.send(event);
        })
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while registry.contains("run-sec-stdout") && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let events2: Vec<AgentChatEvent> = rx2.try_iter().collect();
        let err2 = events2
            .iter()
            .find(|e| e.kind == AgentChatEventKind::Error)
            .expect("expected Error event for stdout");
        let text2 = err2.text.as_deref().unwrap_or("");
        assert!(!text2.contains(leaked_key), "stdout secret leaked: {text2}");
        assert!(text2.contains("[REDACTED]"), "expected redaction: {text2}");
    }
}
