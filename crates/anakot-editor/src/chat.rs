//! Native AI Co-Editor state, streaming Live Process Card telemetry,
//! clickable File & Scene-Landed jump chips, and non-blocking Hybrid Chat
//! (instant status replies + Queued Follow-ups + Steer Now).

use anakot_agents::{
    detect_providers, display_name, list_models, spawn_agent_run, HybridChatController,
    LiveRunSnapshot, MidRunAction, QueuedPrompt, RunRegistry, PROVIDER_ORDER,
};
use anakot_core::{
    infer_strip_type, AgentChatEvent, AgentChatEventKind, AgentPromptRequest, AiModelInfo,
    AiProviderId, AiProviderInfo, ProjectManifest, SelectedObjectRef,
};
use anakot_ui::TextEditState;
use chrono::{SecondsFormat, Utc};
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Instant;
use uuid::Uuid;

/// Clickable chip jumping the timeline playhead to a newly landed AI scene.
#[derive(Debug, Clone, PartialEq)]
pub struct LandedSceneChip {
    pub clip_id: String,
    pub label: String,
    pub time_sec: f64,
}

/// One tool execution step displayed inside the Live Process Card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolStep {
    pub tool_name: String,
    pub summary: String,
    pub file_path: Option<String>,
}

/// Streaming telemetry state for an in-flight AI co-editor run.
#[derive(Debug, Clone)]
pub struct ActiveRunState {
    pub run_id: String,
    pub provider_id: AiProviderId,
    pub started_at: Instant,
    pub elapsed_override_sec: Option<f64>,
    pub phase: String,
    pub active_file: Option<String>,
    pub thinking_notes: Vec<String>,
    pub tool_steps: Vec<ToolStep>,
    pub live_code_preview: Option<String>,
    pub code_preview_expanded: bool,
    pub edited_files: Vec<String>,
    pub landed_scenes: Vec<LandedSceneChip>,
    pub streamed_text: String,
}

impl ActiveRunState {
    pub fn new(run_id: String, provider_id: AiProviderId) -> Self {
        Self {
            run_id,
            provider_id,
            started_at: Instant::now(),
            elapsed_override_sec: None,
            phase: "Starting agent…".to_string(),
            active_file: None,
            thinking_notes: Vec::new(),
            tool_steps: Vec::new(),
            live_code_preview: None,
            code_preview_expanded: true,
            edited_files: Vec::new(),
            landed_scenes: Vec::new(),
            streamed_text: String::new(),
        }
    }

    pub fn elapsed_sec(&self) -> f64 {
        self.elapsed_override_sec
            .unwrap_or_else(|| self.started_at.elapsed().as_secs_f64())
    }

    pub fn formatted_elapsed(&self) -> String {
        let total = self.elapsed_sec().max(0.0).floor() as u64;
        format!("{:02}:{:02}", total / 60, total % 60)
    }
}

/// Completed or instant message rendered in the AI transcript.
#[derive(Debug, Clone)]
pub enum ChatEntry {
    User {
        text: String,
        timestamp: String,
    },
    InstantTelemetry {
        text: String,
        timestamp: String,
    },
    Assistant {
        provider_id: AiProviderId,
        text: String,
        phase_summary: Option<String>,
        edited_files: Vec<String>,
        landed_scenes: Vec<LandedSceneChip>,
        error: Option<String>,
        timestamp: String,
    },
}

/// Outcome of submitting the composer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmitOutcome {
    Ignored,
    InstantTelemetry,
    Queued { id: String, position: usize },
    Dispatched { run_id: String },
    Error(String),
}

/// Complete state for the Right Native AI Co-Editor panel.
pub struct ChatUiState {
    pub providers: Vec<AiProviderInfo>,
    pub selected_provider: AiProviderId,
    pub models: Vec<AiModelInfo>,
    pub selected_model_idx: usize,
    pub show_provider_menu: bool,
    pub show_model_menu: bool,
    pub hybrid: HybridChatController,
    pub registry: Arc<RunRegistry>,
    pub active_run: Option<ActiveRunState>,
    pub messages: Vec<ChatEntry>,
    /// Explicit Selected Object from the preview stage Select Object tool
    /// (overrides clip-derived selection when dispatching an agent prompt).
    pub selected_object: Option<SelectedObjectRef>,
    pub composer: TextEditState,
    pub scroll_y: f32,
    pub auto_scroll_bottom: bool,
    event_rx: Option<Receiver<AgentChatEvent>>,
    provider_probe_rx: Option<Receiver<Vec<AiProviderInfo>>>,
}

impl Default for ChatUiState {
    fn default() -> Self {
        Self::new(false)
    }
}

impl ChatUiState {
    /// Construct chat state with empty welcome scene chips (used in tests).
    pub fn new(probe_providers: bool) -> Self {
        Self::new_with_welcome(probe_providers, Vec::new())
    }

    /// Construct chat state populated with the loaded project's actual scene chips.
    pub fn new_with_welcome(probe_providers: bool, welcome_scenes: Vec<LandedSceneChip>) -> Self {
        let default_providers: Vec<AiProviderInfo> = PROVIDER_ORDER
            .iter()
            .map(|&id| AiProviderInfo {
                id,
                display_name: display_name(id).to_string(),
                binary_name: match id {
                    AiProviderId::Claude => "claude",
                    AiProviderId::Codex => "codex",
                    AiProviderId::Agy => "agy",
                    AiProviderId::OpenCode => "opencode",
                }
                .to_string(),
                resolved_path: None,
                available: false,
                version: None,
                install_hint: None,
                authenticated: None,
                auth_hint: None,
            })
            .collect();

        let selected_provider = AiProviderId::Claude;
        let models = list_models(selected_provider, None);

        let provider_probe_rx = if probe_providers {
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let detected = detect_providers(None);
                let _ = tx.send(detected);
            });
            Some(rx)
        } else {
            None
        };

        let welcome = ChatEntry::Assistant {
            provider_id: selected_provider,
            text: "Ready to co-edit your timeline scene-by-scene. Ask me to build motion scenes, tweak transitions, or type \"status?\" anytime while I work.".to_string(),
            phase_summary: Some("Studio Ready".to_string()),
            edited_files: Vec::new(),
            landed_scenes: welcome_scenes,
            error: None,
            timestamp: now_hms(),
        };

        Self {
            providers: default_providers,
            selected_provider,
            models,
            selected_model_idx: 0,
            show_provider_menu: false,
            show_model_menu: false,
            hybrid: HybridChatController::new(),
            registry: Arc::new(RunRegistry::new()),
            active_run: None,
            messages: vec![welcome],
            selected_object: None,
            composer: TextEditState::new("", true),
            scroll_y: 0.0,
            auto_scroll_bottom: true,
            event_rx: None,
            provider_probe_rx,
        }
    }

    pub fn is_working(&self) -> bool {
        self.active_run.is_some()
    }

    pub fn has_pending_provider_probe(&self) -> bool {
        self.provider_probe_rx.is_some()
    }

    pub fn select_provider(&mut self, provider_id: AiProviderId) {
        self.selected_provider = provider_id;
        self.models = list_models(provider_id, None);
        self.selected_model_idx = self
            .models
            .iter()
            .position(|m| m.recommended)
            .unwrap_or(0);
        self.show_provider_menu = false;
        self.show_model_menu = false;
    }

    pub fn selected_model_id(&self) -> Option<String> {
        self.models
            .get(self.selected_model_idx)
            .map(|m| m.id.clone())
    }

    pub fn selected_model_label(&self) -> String {
        self.models
            .get(self.selected_model_idx)
            .map(|m| m.label.clone())
            .unwrap_or_else(|| "Default".to_string())
    }

    pub fn queued_prompts(&self) -> Vec<QueuedPrompt> {
        self.hybrid.queued_prompts()
    }

    /// Build a live telemetry snapshot for [`HybridChatController`].
    pub fn live_snapshot(&self) -> LiveRunSnapshot {
        match &self.active_run {
            Some(run) => LiveRunSnapshot {
                run_id: run.run_id.clone(),
                provider_id: run.provider_id,
                is_running: true,
                elapsed_sec: run.elapsed_sec(),
                current_phase: run.phase.clone(),
                active_file: run.active_file.clone(),
                tool_calls_count: run.tool_steps.len(),
                scenes_landed: run
                    .landed_scenes
                    .iter()
                    .map(|s| format!("{} ({})", s.label, format_mm_ss(s.time_sec)))
                    .collect(),
                last_thinking_summary: run.thinking_notes.last().cloned(),
                latest_code_preview: run.live_code_preview.clone(),
            },
            None => LiveRunSnapshot {
                provider_id: self.selected_provider,
                is_running: false,
                ..LiveRunSnapshot::default()
            },
        }
    }

    /// Always-unlocked composer submission (never blocked during active runs).
    pub fn submit_composer(
        &mut self,
        project_root: Option<&Path>,
        manifest: &ProjectManifest,
        playhead_sec: f64,
        selected_clip_ids: &[String],
    ) -> SubmitOutcome {
        let raw = self.composer.text.clone();
        let outcome = self.submit_text(&raw, project_root, manifest, playhead_sec, selected_clip_ids);
        if outcome != SubmitOutcome::Ignored {
            self.composer.clear();
        }
        outcome
    }

    /// Submit arbitrary prompt text through [`HybridChatController`].
    pub fn submit_text(
        &mut self,
        text: &str,
        project_root: Option<&Path>,
        manifest: &ProjectManifest,
        playhead_sec: f64,
        selected_clip_ids: &[String],
    ) -> SubmitOutcome {
        let snapshot = self.live_snapshot();
        match self.hybrid.submit_mid_run_message(text, &snapshot) {
            MidRunAction::Ignored => SubmitOutcome::Ignored,
            MidRunAction::InstantStatusReply(reply) => {
                self.messages.push(ChatEntry::User {
                    text: text.trim().to_string(),
                    timestamp: now_hms(),
                });
                self.messages.push(ChatEntry::InstantTelemetry {
                    text: reply,
                    timestamp: now_hms(),
                });
                self.auto_scroll_bottom = true;
                SubmitOutcome::InstantTelemetry
            }
            MidRunAction::Queued { id, position } => {
                self.auto_scroll_bottom = true;
                SubmitOutcome::Queued { id, position }
            }
            MidRunAction::DispatchImmediately(prompt) => {
                self.messages.push(ChatEntry::User {
                    text: prompt.clone(),
                    timestamp: now_hms(),
                });
                self.auto_scroll_bottom = true;
                self.dispatch_run(prompt, project_root, manifest, playhead_sec, selected_clip_ids)
            }
        }
    }

    /// Remove a queued follow-up prompt by ID.
    pub fn remove_queued(&mut self, id: &str) -> bool {
        self.hybrid.remove_queued(id).is_some()
    }

    /// Interrupt active run cleanly (preserving scenes on disk) and immediately
    /// dispatch queued follow-up `id`.
    pub fn steer_now(
        &mut self,
        id: &str,
        project_root: Option<&Path>,
        manifest: &ProjectManifest,
        playhead_sec: f64,
        selected_clip_ids: &[String],
    ) -> SubmitOutcome {
        let active_id = self.active_run.as_ref().map(|r| r.run_id.clone());
        let landed: Vec<String> = self
            .active_run
            .as_ref()
            .map(|r| r.landed_scenes.iter().map(|s| s.label.clone()).collect())
            .unwrap_or_default();

        let Some(cmd) =
            self.hybrid
                .steer_now(id, active_id.as_deref(), Some(&self.registry), &landed)
        else {
            return SubmitOutcome::Ignored;
        };

        // Finalize the interrupted card so the user keeps a record of scenes landed.
        if let Some(prev) = self.active_run.take() {
            self.messages.push(ChatEntry::Assistant {
                provider_id: prev.provider_id,
                text: if prev.streamed_text.trim().is_empty() {
                    "Redirected mid-run (already committed scenes preserved on disk).".to_string()
                } else {
                    prev.streamed_text
                },
                phase_summary: Some("Redirected".to_string()),
                edited_files: prev.edited_files,
                landed_scenes: prev.landed_scenes,
                error: None,
                timestamp: now_hms(),
            });
        }
        self.event_rx = None;

        self.messages.push(ChatEntry::User {
            text: format!("[Steer Now] {}", cmd.prompt_text),
            timestamp: now_hms(),
        });
        self.auto_scroll_bottom = true;
        self.dispatch_run(
            cmd.steering_prompt,
            project_root,
            manifest,
            playhead_sec,
            selected_clip_ids,
        )
    }

    /// Stop the active agent run without steering.
    pub fn stop_active_run(&mut self) {
        if let Some(run) = self.active_run.take() {
            self.registry.stop(&run.run_id);
            self.messages.push(ChatEntry::Assistant {
                provider_id: run.provider_id,
                text: if run.streamed_text.trim().is_empty() {
                    "Run stopped by user. Any scenes already written remain on the timeline."
                        .to_string()
                } else {
                    run.streamed_text
                },
                phase_summary: Some("Stopped".to_string()),
                edited_files: run.edited_files,
                landed_scenes: run.landed_scenes,
                error: None,
                timestamp: now_hms(),
            });
            self.event_rx = None;
            self.auto_scroll_bottom = true;
        }
    }

    /// Record a newly landed scene from `ProjectWatcher`'s `SceneDiff` so it
    /// appears immediately as a clickable jump chip in the active Live Process Card.
    pub fn record_landed_scene(&mut self, clip_id: String, label: String, time_sec: f64) {
        let chip = LandedSceneChip {
            clip_id: clip_id.clone(),
            label,
            time_sec,
        };
        if let Some(run) = self.active_run.as_mut() {
            if !run.landed_scenes.iter().any(|c| c.clip_id == clip_id) {
                run.landed_scenes.push(chip);
            }
        }
    }

    /// Apply a single [`AgentChatEvent`] directly (used both by live polling and tests).
    pub fn apply_agent_event(&mut self, event: AgentChatEvent) {
        let is_current = self
            .active_run
            .as_ref()
            .is_some_and(|r| r.run_id == event.run_id);
        if !is_current {
            return;
        }

        match event.kind {
            AgentChatEventKind::Started => {
                if let Some(run) = self.active_run.as_mut() {
                    run.phase = event.phase.unwrap_or_else(|| "Connected".to_string());
                }
            }
            AgentChatEventKind::Thinking => {
                if let Some(run) = self.active_run.as_mut() {
                    if let Some(phase) = event.phase {
                        run.phase = phase;
                    }
                    if let Some(text) = event.text {
                        run.thinking_notes.push(text);
                        if run.thinking_notes.len() > 8 {
                            run.thinking_notes.remove(0);
                        }
                    }
                }
            }
            AgentChatEventKind::ToolUse => {
                if let Some(run) = self.active_run.as_mut() {
                    let tool_name = event.tool_name.unwrap_or_else(|| "tool".to_string());
                    let summary = event
                        .text
                        .or_else(|| event.file_path.clone())
                        .unwrap_or_else(|| tool_name.clone());
                    if let Some(phase) = event.phase {
                        run.phase = phase;
                    }
                    if let Some(path) = event.file_path.clone() {
                        run.active_file = Some(path);
                    }
                    if let Some(preview) = event.code_preview {
                        run.live_code_preview = Some(preview);
                    }
                    run.tool_steps.push(ToolStep {
                        tool_name,
                        summary,
                        file_path: event.file_path,
                    });
                    if run.tool_steps.len() > 12 {
                        run.tool_steps.remove(0);
                    }
                }
            }
            AgentChatEventKind::FileChanged => {
                if let Some(run) = self.active_run.as_mut() {
                    if let Some(phase) = event.phase {
                        run.phase = phase;
                    }
                    if let Some(path) = event.file_path {
                        run.active_file = Some(path.clone());
                        if !run.edited_files.contains(&path) {
                            run.edited_files.push(path);
                        }
                    }
                    if let Some(preview) = event.code_preview {
                        run.live_code_preview = Some(preview);
                    }
                }
            }
            AgentChatEventKind::Delta => {
                if let Some(run) = self.active_run.as_mut() {
                    if let Some(phase) = event.phase {
                        run.phase = phase;
                    }
                    if let Some(delta) = event.text {
                        run.streamed_text.push_str(&delta);
                    }
                }
            }
            AgentChatEventKind::Question => {
                if let Some(run) = self.active_run.as_mut() {
                    run.phase = "Waiting for your reply".to_string();
                    if let Some(q) = event.text {
                        run.streamed_text.push_str(&format!("\n{q}"));
                    }
                }
            }
            AgentChatEventKind::Completed => {
                if let Some(run) = self.active_run.take() {
                    let elapsed_str = run.formatted_elapsed();
                    let tools_count = run.tool_steps.len();
                    let final_text = if !run.streamed_text.trim().is_empty() {
                        run.streamed_text
                    } else {
                        event.text.unwrap_or_else(|| "Completed.".to_string())
                    };
                    let summary = format!("Completed in {elapsed_str} · {tools_count} tool(s)");
                    self.messages.push(ChatEntry::Assistant {
                        provider_id: run.provider_id,
                        text: final_text,
                        phase_summary: Some(summary),
                        edited_files: run.edited_files,
                        landed_scenes: run.landed_scenes,
                        error: None,
                        timestamp: now_hms(),
                    });
                    self.event_rx = None;
                }
            }
            AgentChatEventKind::Error => {
                if let Some(run) = self.active_run.take() {
                    let err_msg = event
                        .text
                        .unwrap_or_else(|| "Agent encountered an error.".to_string());
                    self.messages.push(ChatEntry::Assistant {
                        provider_id: run.provider_id,
                        text: run.streamed_text,
                        phase_summary: Some("Error".to_string()),
                        edited_files: run.edited_files,
                        landed_scenes: run.landed_scenes,
                        error: Some(err_msg),
                        timestamp: now_hms(),
                    });
                    self.event_rx = None;
                }
            }
            AgentChatEventKind::Stopped => {
                if let Some(run) = self.active_run.take() {
                    self.messages.push(ChatEntry::Assistant {
                        provider_id: run.provider_id,
                        text: if run.streamed_text.trim().is_empty() {
                            "Stopped.".to_string()
                        } else {
                            run.streamed_text
                        },
                        phase_summary: Some("Stopped".to_string()),
                        edited_files: run.edited_files,
                        landed_scenes: run.landed_scenes,
                        error: None,
                        timestamp: now_hms(),
                    });
                    self.event_rx = None;
                }
            }
        }
        self.auto_scroll_bottom = true;
    }

    /// Poll background provider detection and active agent event channel.
    /// Automatically dispatches the next queued follow-up when a run finishes.
    pub fn poll_events(
        &mut self,
        project_root: Option<&Path>,
        manifest: &ProjectManifest,
        playhead_sec: f64,
        selected_clip_ids: &[String],
    ) -> bool {
        let mut dirty = false;

        if let Some(rx) = &self.provider_probe_rx {
            if let Ok(detected) = rx.try_recv() {
                if let Some(first_avail) = detected.iter().find(|p| p.available) {
                    if !detected
                        .iter()
                        .any(|p| p.id == self.selected_provider && p.available)
                    {
                        self.selected_provider = first_avail.id;
                        self.models = list_models(first_avail.id, None);
                        self.selected_model_idx = self
                            .models
                            .iter()
                            .position(|m| m.recommended)
                            .unwrap_or(0);
                    }
                }
                self.providers = detected;
                self.provider_probe_rx = None;
                dirty = true;
            }
        }

        let mut pending_events = Vec::new();
        if let Some(rx) = &self.event_rx {
            while let Ok(evt) = rx.try_recv() {
                pending_events.push(evt);
            }
        }
        for evt in pending_events {
            self.apply_agent_event(evt);
            dirty = true;
        }

        // Auto-dispatch next queued follow-up once idle.
        if self.active_run.is_none() {
            if let Some(next) = self.hybrid.pop_next_queued() {
                self.messages.push(ChatEntry::User {
                    text: next.text.clone(),
                    timestamp: now_hms(),
                });
                let _ = self.dispatch_run(
                    next.text,
                    project_root,
                    manifest,
                    playhead_sec,
                    selected_clip_ids,
                );
                self.auto_scroll_bottom = true;
                dirty = true;
            }
        }

        dirty
    }

    /// Resolve the Selected Object sent with agent prompts: explicit preview-stage
    /// selection wins over clip-derived selection.
    pub fn effective_selected_object(
        &self,
        manifest: &ProjectManifest,
        selected_clip_ids: &[String],
    ) -> Option<SelectedObjectRef> {
        self.selected_object
            .clone()
            .or_else(|| build_selected_object(manifest, selected_clip_ids))
    }

    fn dispatch_run(
        &mut self,
        prompt: String,
        project_root: Option<&Path>,
        manifest: &ProjectManifest,
        playhead_sec: f64,
        selected_clip_ids: &[String],
    ) -> SubmitOutcome {
        let root_str = project_root
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| manifest.root_dir.clone());
        let run_id = format!("run-{}", Uuid::new_v4().simple());

        let selected_object = self.effective_selected_object(manifest, selected_clip_ids);

        let request = AgentPromptRequest {
            run_id: Some(run_id.clone()),
            provider_id: self.selected_provider,
            project_root: root_str,
            prompt,
            manifest: manifest.clone(),
            playhead_time: playhead_sec,
            selected_clip_ids: selected_clip_ids.to_vec(),
            include_playhead_context: true,
            include_selected_clip_context: true,
            include_templates_context: false,
            reference_video: None,
            custom_binary_path: None,
            model: self.selected_model_id(),
            pty_session_id: None,
            images: None,
            selected_object,
        };

        let (tx, rx) = mpsc::channel();
        match spawn_agent_run(request, &self.registry, move |evt| {
            let _ = tx.send(evt);
        }) {
            Ok(actual_id) => {
                self.active_run = Some(ActiveRunState::new(
                    actual_id.clone(),
                    self.selected_provider,
                ));
                self.event_rx = Some(rx);
                SubmitOutcome::Dispatched { run_id: actual_id }
            }
            Err(err) => {
                self.messages.push(ChatEntry::Assistant {
                    provider_id: self.selected_provider,
                    text: String::new(),
                    phase_summary: Some("Provider Unavailable".to_string()),
                    edited_files: Vec::new(),
                    landed_scenes: Vec::new(),
                    error: Some(err.clone()),
                    timestamp: now_hms(),
                });
                SubmitOutcome::Error(err)
            }
        }
    }

    /// Populate a realistic mid-run AI streaming state for `--demo-ai-streaming`
    /// snapshot verification & visual QA (shows Live Process Card, Live Code
    /// Preview, clickable Scene Landed chips, Instant Status Reply, and Queued Follow-ups).
    pub fn seed_demo_streaming_state(&mut self) {
        self.messages.clear();
        self.messages.push(ChatEntry::User {
            text: "Build a 3-scene launch teaser with bold kinetic typography and smooth fade transitions.".into(),
            timestamp: "20:44:02".into(),
        });

        let mut run = ActiveRunState::new("run-demo-live".into(), AiProviderId::Claude);
        run.elapsed_override_sec = Some(14.0);
        run.phase = "Editing motion/scene-2-lower-third.motion.json".into();
        run.active_file = Some("motion/scene-2-lower-third.motion.json".into());
        run.thinking_notes = vec![
            "Committed Scene 1 hook onto V2 (00:00-00:04.5).".into(),
            "Tuning spring easing for Scene 2 callout bar entrance.".into(),
        ];
        run.tool_steps = vec![
            ToolStep {
                tool_name: "write_file".into(),
                summary: "motion/scene-1-hook.motion.json".into(),
                file_path: Some("motion/scene-1-hook.motion.json".into()),
            },
            ToolStep {
                tool_name: "edit_file".into(),
                summary: "project.json · added clip-scene-1".into(),
                file_path: Some("project.json".into()),
            },
            ToolStep {
                tool_name: "write_file".into(),
                summary: "motion/scene-2-lower-third.motion.json".into(),
                file_path: Some("motion/scene-2-lower-third.motion.json".into()),
            },
        ];
        run.edited_files = vec![
            "motion/scene-1-hook.motion.json".into(),
            "motion/scene-2-lower-third.motion.json".into(),
        ];
        run.landed_scenes = vec![
            LandedSceneChip {
                clip_id: "clip-scene-1".into(),
                label: "Scene 1 · Studio Hook".into(),
                time_sec: 0.0,
            },
            LandedSceneChip {
                clip_id: "clip-scene-2".into(),
                label: "Scene 2 · Feature Callout".into(),
                time_sec: 4.5,
            },
        ];
        run.live_code_preview = Some(
            "{\n  \"id\": \"scene-2-lower-third\",\n  \"duration\": 4.0,\n  \"layers\": [\n    { \"id\": \"lt-bg\", \"kind\": \"rounded_rect\", \"cornerRadius\": 16 }\n  ]\n}"
                .into(),
        );
        run.code_preview_expanded = true;
        self.active_run = Some(run);

        let snap = self.live_snapshot();
        // Add an instant status check-in + a queued follow-up edit.
        let _ = self.submit_text("you done?", None, &anakot_core::create_demo_project().manifest, 0.0, &[]);
        let _ = self.hybrid.submit_mid_run_message("Add Scene 3 crimson CTA card with 0.5s dissolve", &snap);
        self.composer.set_text("Make Scene 2 punchier...");
    }
}

pub fn build_selected_object(
    manifest: &ProjectManifest,
    selected_clip_ids: &[String],
) -> Option<SelectedObjectRef> {
    let primary_id = selected_clip_ids.first()?;
    let clip = manifest.clips.iter().find(|c| &c.id == primary_id)?;
    let track_name = manifest
        .tracks
        .iter()
        .find(|t| t.id == clip.track_id)
        .map(|t| t.name.clone());
    Some(SelectedObjectRef {
        clip_id: clip.id.clone(),
        name: clip.name.clone(),
        strip_type: infer_strip_type(clip),
        track_id: clip.track_id.clone(),
        track_name,
        motion_module: clip.motion_path().map(str::to_string),
    })
}

fn now_hms() -> String {
    let iso = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
    iso.get(11..19).unwrap_or("00:00:00").to_string()
}

pub fn format_mm_ss(sec: f64) -> String {
    let total = sec.max(0.0).floor() as u64;
    format!("{:02}:{:02}", total / 60, total % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use anakot_core::create_demo_project;

    #[test]
    fn explicit_selected_object_overrides_clip_derived_selection() {
        let demo = create_demo_project();
        let mut chat = ChatUiState::new(false);
        let clip_selected = chat.effective_selected_object(&demo.manifest, &["clip-scene-1".into()]);
        assert_eq!(clip_selected.unwrap().clip_id, "clip-scene-1");

        chat.selected_object = Some(SelectedObjectRef {
            clip_id: "clip-scene-2".into(),
            name: "Callout Title".into(),
            strip_type: anakot_core::StripType::Motion,
            track_id: "track-v2".into(),
            track_name: Some("V2".into()),
            motion_module: Some("motion/scene-2-lower-third.motion.json".into()),
        });
        let explicit = chat
            .effective_selected_object(&demo.manifest, &["clip-scene-1".into()])
            .unwrap();
        assert_eq!(explicit.clip_id, "clip-scene-2");
        assert_eq!(explicit.name, "Callout Title");
    }

    #[test]
    fn mid_run_status_reply_and_queueing_never_block_composer() {
        let demo = create_demo_project();
        let mut chat = ChatUiState::new(false);
        let mut run = ActiveRunState::new("run-live-1".into(), AiProviderId::Claude);
        run.elapsed_override_sec = Some(19.0);
        run.phase = "Editing motion/scene-2.motion.json".into();
        run.active_file = Some("motion/scene-2.motion.json".into());
        run.landed_scenes.push(LandedSceneChip {
            clip_id: "clip-scene-1".into(),
            label: "Scene 1 · Hook".into(),
            time_sec: 0.0,
        });
        chat.active_run = Some(run);

        // Status query produces instant inline telemetry without stopping worker.
        chat.composer.set_text("you done?");
        let r1 = chat.submit_composer(None, &demo.manifest, 0.0, &[]);
        assert_eq!(r1, SubmitOutcome::InstantTelemetry);
        assert!(chat.is_working());
        assert!(chat.composer.text.is_empty());
        assert!(chat.queued_prompts().is_empty());
        assert!(matches!(
            chat.messages.last(),
            Some(ChatEntry::InstantTelemetry { text, .. }) if text.contains("00:19") && text.contains("motion/scene-2.motion.json")
        ));

        // Substantive edit queues cleanly while worker continues.
        chat.composer.set_text("Make Scene 2 title bigger and add fade out");
        let r2 = chat.submit_composer(None, &demo.manifest, 0.0, &[]);
        let qid = match r2 {
            SubmitOutcome::Queued { id, position } => {
                assert_eq!(position, 1);
                id
            }
            other => panic!("expected Queued, got {other:?}"),
        };
        assert_eq!(chat.queued_prompts().len(), 1);
        assert!(chat.is_working());

        // Remove queued works.
        assert!(chat.remove_queued(&qid));
        assert!(chat.queued_prompts().is_empty());
    }

    #[test]
    fn agent_events_populate_live_process_card_and_finalize_on_complete() {
        let mut chat = ChatUiState::new(false);
        chat.active_run = Some(ActiveRunState::new("run-42".into(), AiProviderId::Agy));

        chat.apply_agent_event(AgentChatEvent {
            run_id: "run-42".into(),
            provider_id: AiProviderId::Agy,
            kind: AgentChatEventKind::Thinking,
            text: Some("Planning Scene 3 CTA card".into()),
            tool_name: None,
            file_path: None,
            code_preview: None,
            phase: Some("Planning".into()),
            questions: None,
            timestamp: String::new(),
        });
        chat.apply_agent_event(AgentChatEvent {
            run_id: "run-42".into(),
            provider_id: AiProviderId::Agy,
            kind: AgentChatEventKind::ToolUse,
            text: Some("Writing motion/scene-3.motion.json".into()),
            tool_name: Some("write_file".into()),
            file_path: Some("motion/scene-3.motion.json".into()),
            code_preview: Some("{ \"id\": \"scene-3\" }".into()),
            phase: Some("Editing motion/scene-3.motion.json".into()),
            questions: None,
            timestamp: String::new(),
        });
        chat.record_landed_scene("clip-3".into(), "Scene 3 · CTA".into(), 8.5);

        let run = chat.active_run.as_ref().unwrap();
        assert_eq!(run.thinking_notes.len(), 1);
        assert_eq!(run.tool_steps.len(), 1);
        assert_eq!(run.live_code_preview.as_deref(), Some("{ \"id\": \"scene-3\" }"));
        assert_eq!(run.landed_scenes.len(), 1);

        chat.apply_agent_event(AgentChatEvent {
            run_id: "run-42".into(),
            provider_id: AiProviderId::Agy,
            kind: AgentChatEventKind::Completed,
            text: Some("Added Scene 3 CTA!".into()),
            tool_name: None,
            file_path: None,
            code_preview: None,
            phase: Some("Completed".into()),
            questions: None,
            timestamp: String::new(),
        });

        assert!(!chat.is_working());
        assert!(matches!(
            chat.messages.last(),
            Some(ChatEntry::Assistant { landed_scenes, text, .. })
                if landed_scenes.len() == 1 && text.contains("Added Scene 3")
        ));
    }
}
