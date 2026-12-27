//! Non-blocking hybrid chat controller for active AI runs.
//!
//! Guarantees the chat composer is NEVER locked while an agent is working:
//! - Status / check-in queries (*"you done?"*, *"status?"*, *"what scene are you on?"*)
//!   return an instant inline telemetry response grounded in [`LiveRunSnapshot`]
//!   without stopping or interrupting the active worker.
//! - Substantive edit instructions sent mid-run are appended to a visible,
//!   editable/removable queue (`VecDeque<QueuedPrompt>`), with one-click
//!   [`HybridChatController::steer_now`] interrupt-and-redirect support that
//!   preserves all scenes already committed on disk.

use crate::dispatcher::RunRegistry;
use anakot_core::AiProviderId;
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use uuid::Uuid;

/// Live telemetry snapshot of an in-flight agent run used to answer mid-run
/// status check-ins instantaneously.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveRunSnapshot {
    pub run_id: String,
    pub provider_id: AiProviderId,
    pub is_running: bool,
    pub elapsed_sec: f64,
    pub current_phase: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_file: Option<String>,
    pub tool_calls_count: usize,
    #[serde(default)]
    pub scenes_landed: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_thinking_summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_code_preview: Option<String>,
}

impl Default for LiveRunSnapshot {
    fn default() -> Self {
        Self {
            run_id: String::new(),
            provider_id: AiProviderId::Claude,
            is_running: false,
            elapsed_sec: 0.0,
            current_phase: "Idle".to_string(),
            active_file: None,
            tool_calls_count: 0,
            scenes_landed: Vec::new(),
            last_thinking_summary: None,
            latest_code_preview: None,
        }
    }
}

/// A follow-up edit prompt queued while an AI worker is busy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueuedPrompt {
    pub id: String,
    pub text: String,
    pub created_at: String,
}

/// Result of submitting a user chat message while a run may be active.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MidRunAction {
    /// Instant telemetry reply — worker continues uninterrupted.
    InstantStatusReply(String),
    /// Added to the follow-up queue — will auto-dispatch after current run finishes,
    /// or user can click "Steer Now".
    Queued { id: String, position: usize },
    /// No active run — dispatch immediately as a normal agent turn.
    DispatchImmediately(String),
}

/// Outcome of clicking **Steer Now (Interrupt & Redirect)**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteerCommand {
    pub stopped_run_id: Option<String>,
    pub prompt_id: String,
    pub prompt_text: String,
    /// Full prompt augmented with preserved-scene context for the redirected run.
    pub steering_prompt: String,
}

/// Returns `true` when `text` is a short status/progress check-in rather than
/// a substantive editing instruction.
pub fn classify_is_status_query(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }

    // Long multi-clause instructions are almost certainly substantive edits.
    let word_count = trimmed.split_whitespace().count();
    if word_count > 12 {
        return false;
    }

    let normalized: String = trimmed
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c.is_whitespace() || c == '\'' {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect();
    let compact = normalized.split_whitespace().collect::<Vec<_>>().join(" ");

    // Action/edit verbs override status classification if the user is giving a command.
    const EDIT_VERBS: [&str; 18] = [
        "add", "change", "make", "edit", "cut", "trim", "delete", "remove", "replace", "move",
        "create", "build", "render", "export", "fix", "swap", "animate", "rewrite",
    ];
    let first_word = compact.split_whitespace().next().unwrap_or("");
    if EDIT_VERBS.contains(&first_word) {
        return false;
    }
    if compact.contains("status bar") || compact.contains("progress bar") {
        return false;
    }

    const EXACT_OR_PHRASES: [&str; 25] = [
        "status",
        "progress",
        "eta",
        "update",
        "you done",
        "u done",
        "are you done",
        "r u done",
        "done yet",
        "finished",
        "finished yet",
        "almost done",
        "still working",
        "still going",
        "still running",
        "what are you doing",
        "what r u doing",
        "what's happening",
        "whats happening",
        "what scene",
        "which scene",
        "where are you",
        "how far",
        "how long",
        "how's it going",
    ];

    EXACT_OR_PHRASES
        .iter()
        .any(|phrase| compact == *phrase || compact.contains(phrase))
}

fn format_elapsed(sec: f64) -> String {
    let total = sec.max(0.0).floor() as u64;
    let mins = total / 60;
    let rem = total % 60;
    format!("{mins:02}:{rem:02}")
}

/// Format an instant telemetry reply grounded in `snapshot`.
pub fn format_status_telemetry(snapshot: &LiveRunSnapshot) -> String {
    if !snapshot.is_running {
        return if snapshot.scenes_landed.is_empty() {
            "Idle — ready for your next edit.".to_string()
        } else {
            format!(
                "Finished — {} scene(s) on timeline ({}). Ready for your next instruction.",
                snapshot.scenes_landed.len(),
                snapshot.scenes_landed.join(", ")
            )
        };
    }

    let elapsed = format_elapsed(snapshot.elapsed_sec);
    let phase = if snapshot.current_phase.trim().is_empty() {
        "Working".to_string()
    } else {
        snapshot.current_phase.trim().to_string()
    };

    let mut parts = vec![format!("Still working ({elapsed}) · Phase: {phase}")];
    if let Some(file) = snapshot.active_file.as_deref().filter(|f| !f.trim().is_empty()) {
        parts.push(format!("Active file: `{file}`"));
    }
    parts.push(format!("Tool calls: {}", snapshot.tool_calls_count));
    if snapshot.scenes_landed.is_empty() {
        parts.push("Scenes landed so far: none yet (authoring first scene)".to_string());
    } else {
        parts.push(format!(
            "Scenes landed ({}): {}",
            snapshot.scenes_landed.len(),
            snapshot.scenes_landed.join(", ")
        ));
    }
    parts.join(" · ")
}

/// Stateful controller coordinating mid-run status replies, queued follow-ups,
/// and safe interrupt-and-steer transitions.
#[derive(Debug, Default, Clone)]
pub struct HybridChatController {
    queue: VecDeque<QueuedPrompt>,
}

impl HybridChatController {
    pub fn new() -> Self {
        Self::default()
    }

    /// Submit a chat message at any time (idle or mid-run).
    pub fn submit_mid_run_message(
        &mut self,
        text: &str,
        active_snapshot: &LiveRunSnapshot,
    ) -> MidRunAction {
        let trimmed = text.trim();
        if !active_snapshot.is_running {
            if classify_is_status_query(trimmed) {
                return MidRunAction::InstantStatusReply(format_status_telemetry(active_snapshot));
            }
            return MidRunAction::DispatchImmediately(trimmed.to_string());
        }

        if classify_is_status_query(trimmed) {
            return MidRunAction::InstantStatusReply(format_status_telemetry(active_snapshot));
        }

        let id = format!("q_{}", Uuid::new_v4().simple());
        let item = QueuedPrompt {
            id: id.clone(),
            text: trimmed.to_string(),
            created_at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        };
        self.queue.push_back(item);
        MidRunAction::Queued {
            id,
            position: self.queue.len(),
        }
    }

    /// Snapshot of currently queued follow-up prompts in FIFO order.
    pub fn queued_prompts(&self) -> Vec<QueuedPrompt> {
        self.queue.iter().cloned().collect()
    }

    pub fn queue_len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_queue_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Update the text of a queued prompt in place.
    pub fn edit_queued(&mut self, id: &str, new_text: impl Into<String>) -> bool {
        let trimmed = new_text.into().trim().to_string();
        if trimmed.is_empty() {
            return false;
        }
        if let Some(item) = self.queue.iter_mut().find(|q| q.id == id) {
            item.text = trimmed;
            true
        } else {
            false
        }
    }

    /// Remove a queued prompt by id.
    pub fn remove_queued(&mut self, id: &str) -> Option<QueuedPrompt> {
        let idx = self.queue.iter().position(|q| q.id == id)?;
        self.queue.remove(idx)
    }

    /// Pop the next queued prompt for auto-dispatch after an active run finishes.
    pub fn pop_next_queued(&mut self) -> Option<QueuedPrompt> {
        self.queue.pop_front()
    }

    /// Interrupt the active run via `registry` (preserving all already-committed
    /// scenes on disk) and immediately redirect to the queued prompt `id`.
    pub fn steer_now(
        &mut self,
        id: &str,
        active_run_id: Option<&str>,
        registry: Option<&RunRegistry>,
        landed_scenes: &[String],
    ) -> Option<SteerCommand> {
        let prompt = self.remove_queued(id)?;
        let stopped_run_id = match (active_run_id, registry) {
            (Some(run_id), Some(reg)) if !run_id.trim().is_empty() => {
                reg.stop(run_id);
                Some(run_id.to_string())
            }
            (Some(run_id), None) if !run_id.trim().is_empty() => Some(run_id.to_string()),
            _ => None,
        };

        let steering_prompt = build_steering_prompt(&prompt.text, landed_scenes);
        Some(SteerCommand {
            stopped_run_id,
            prompt_id: prompt.id,
            prompt_text: prompt.text,
            steering_prompt,
        })
    }

    /// Interrupt the active run and immediately steer with inline prompt text.
    pub fn steer_now_inline(
        &mut self,
        text: &str,
        active_run_id: Option<&str>,
        registry: Option<&RunRegistry>,
        landed_scenes: &[String],
    ) -> SteerCommand {
        let stopped_run_id = match (active_run_id, registry) {
            (Some(run_id), Some(reg)) if !run_id.trim().is_empty() => {
                reg.stop(run_id);
                Some(run_id.to_string())
            }
            (Some(run_id), None) if !run_id.trim().is_empty() => Some(run_id.to_string()),
            _ => None,
        };
        let trimmed = text.trim().to_string();
        let steering_prompt = build_steering_prompt(&trimmed, landed_scenes);
        SteerCommand {
            stopped_run_id,
            prompt_id: format!("steer_{}", Uuid::new_v4().simple()),
            prompt_text: trimmed,
            steering_prompt,
        }
    }
}

fn build_steering_prompt(user_instruction: &str, landed_scenes: &[String]) -> String {
    if landed_scenes.is_empty() {
        format!(
            "[STEERING REDIRECT] The user redirected the previous in-flight run. \
             Inspect the current `project.json` and `motion/` files on disk, preserve any valid \
             committed work, and apply this new direction:\n\n{user_instruction}"
        )
    } else {
        format!(
            "[STEERING REDIRECT] The user redirected the previous run. Preserve already-committed \
             scenes on disk ({}) unless the instruction explicitly changes them, and apply:\n\n{}",
            landed_scenes.join(", "),
            user_instruction
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn active_snapshot() -> LiveRunSnapshot {
        LiveRunSnapshot {
            run_id: "run-99".into(),
            provider_id: AiProviderId::Claude,
            is_running: true,
            elapsed_sec: 14.2,
            current_phase: "Editing motion/scene-2.motion.json".into(),
            active_file: Some("motion/scene-2.motion.json".into()),
            tool_calls_count: 5,
            scenes_landed: vec!["Scene 1 · Hook (00:00)".into()],
            last_thinking_summary: Some("Animating lower third entrance".into()),
            latest_code_preview: None,
        }
    }

    #[test]
    fn classifies_status_checkins_without_hijacking_edit_commands() {
        for q in [
            "you done?",
            "Status?",
            "what scene are you on?",
            "progress?",
            "still working?",
            "how far along are you?",
            "done yet",
        ] {
            assert!(classify_is_status_query(q), "expected status query: {q}");
        }

        for cmd in [
            "Add a cobalt status bar at the bottom of Scene 2",
            "Change the title color to emerald and speed up the transition",
            "Make Scene 1 shorter by 1.5 seconds",
            "Update the progress bar animation",
        ] {
            assert!(!classify_is_status_query(cmd), "should NOT be status query: {cmd}");
        }
    }

    #[test]
    fn hybrid_controller_handles_status_queue_edit_remove_and_steer() {
        let mut ctrl = HybridChatController::new();
        let snap = active_snapshot();

        // Status query replies instantly without queueing.
        match ctrl.submit_mid_run_message("you done?", &snap) {
            MidRunAction::InstantStatusReply(reply) => {
                assert!(reply.contains("00:14"));
                assert!(reply.contains("motion/scene-2.motion.json"));
                assert!(reply.contains("Tool calls: 5"));
                assert!(reply.contains("Scene 1 · Hook"));
            }
            other => panic!("expected InstantStatusReply, got {other:?}"),
        }
        assert!(ctrl.is_queue_empty());

        // Substantive prompts queue cleanly.
        let id1 = match ctrl.submit_mid_run_message("Make Scene 2 punchier", &snap) {
            MidRunAction::Queued { id, position } => {
                assert_eq!(position, 1);
                id
            }
            other => panic!("expected Queued, got {other:?}"),
        };
        let id2 = match ctrl.submit_mid_run_message("Add outro CTA scene", &snap) {
            MidRunAction::Queued { id, position } => {
                assert_eq!(position, 2);
                id
            }
            other => panic!("expected Queued, got {other:?}"),
        };

        assert!(ctrl.edit_queued(&id1, "Make Scene 2 punchier with spring easing"));
        assert!(ctrl.remove_queued(&id2).is_some());
        assert_eq!(ctrl.queue_len(), 1);

        // Steer now stops active run and carries committed scene context.
        let registry = RunRegistry::new();
        let cmd = ctrl
            .steer_now(&id1, Some(&snap.run_id), Some(&registry), &snap.scenes_landed)
            .expect("steer command");
        assert_eq!(cmd.stopped_run_id.as_deref(), Some("run-99"));
        assert!(cmd.steering_prompt.contains("Scene 1 · Hook"));
        assert!(cmd.steering_prompt.contains("spring easing"));
        assert!(ctrl.is_queue_empty());
    }
}
