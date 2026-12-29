//! Native AI Co-Editor state, streaming Live Process Card telemetry,
//! clickable File & Scene-Landed jump chips, and non-blocking Hybrid Chat
//! (instant status replies + Queued Follow-ups + Steer Now).

use anakot_agents::{
    cached_or_static_models, detect_providers, display_name, list_models_with_refresh,
    run_provider_login, run_provider_logout, spawn_agent_run, thinking_levels_for,
    HybridChatController, LiveRunSnapshot, MidRunAction, QueuedPrompt, RunRegistry, PROVIDER_ORDER,
};
use anakot_core::{
    infer_strip_type, AgentChatEvent, AgentChatEventKind, AgentPromptRequest, AiModelInfo,
    AiProviderId, AiProviderInfo, AiThinkingLevelInfo, ChatImageAttachment, ProjectManifest,
    SelectedObjectRef, CHAT_IMAGE_MAX_COUNT,
};
use anakot_project::workspace as project_workspace;
use anakot_ui::TextEditState;
use base64::Engine as _;
use chrono::{SecondsFormat, Utc};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Instant;
use uuid::Uuid;

/// Pending image attached to the chat composer (saved under `.ai-editor/attachments/`
/// plus an optional in-memory RGBA8 thumbnail for crisp GPU preview).
#[derive(Debug, Clone)]
pub struct PendingChatImage {
    pub attachment: ChatImageAttachment,
    pub thumb_key: String,
    pub thumb_w: u32,
    pub thumb_h: u32,
    pub thumb_rgba: Option<Arc<Vec<u8>>>,
}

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
        images: Vec<ChatImageAttachment>,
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

type AuthActionResult = (AiProviderId, bool, Result<String, String>);

/// Complete state for the Right Native AI Co-Editor panel.
pub struct ChatUiState {
    pub providers: Vec<AiProviderInfo>,
    pub selected_provider: AiProviderId,
    pub models: Vec<AiModelInfo>,
    pub selected_model_idx: usize,
    pub models_loading: bool,
    pub thinking_levels: Vec<AiThinkingLevelInfo>,
    pub selected_thinking_idx: usize,
    pub show_provider_menu: bool,
    pub show_model_menu: bool,
    pub show_thinking_menu: bool,
    pub model_menu_scroll: usize,
    pub auth_action_busy: bool,
    pub auth_action_status: Option<String>,
    pub hybrid: HybridChatController,
    pub registry: Arc<RunRegistry>,
    pub active_run: Option<ActiveRunState>,
    pub messages: Vec<ChatEntry>,
    /// Explicit Selected Object from the preview stage Select Object tool
    /// (overrides clip-derived selection when dispatching an agent prompt).
    pub selected_object: Option<SelectedObjectRef>,
    /// Attached/pasted images queued to send with the next composer message.
    pub pending_images: Vec<PendingChatImage>,
    pub composer: TextEditState,
    pub scroll_y: f32,
    pub auto_scroll_bottom: bool,
    probe_enabled: bool,
    event_rx: Option<Receiver<AgentChatEvent>>,
    provider_probe_rx: Option<Receiver<Vec<AiProviderInfo>>>,
    model_probe_rx: Option<(AiProviderId, Receiver<Vec<AiModelInfo>>)>,
    auth_action_rx: Option<Receiver<AuthActionResult>>,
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
        // Instant cached/static models — NEVER blocks UI thread on startup!
        let models = cached_or_static_models(selected_provider, None);
        let selected_model_idx = models.iter().position(|m| m.recommended).unwrap_or(0);
        let initial_model_id = models.get(selected_model_idx).map(|m| m.id.as_str());
        let thinking_levels = thinking_levels_for(selected_provider, initial_model_id);
        let selected_thinking_idx = thinking_levels
            .iter()
            .position(|t| t.recommended)
            .unwrap_or(0);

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
            text: "Ready to co-edit your timeline scene-by-scene. Ask me to build motion scenes, tweak transitions, paste reference images (Ctrl+V), or type \"status?\" anytime while I work.".to_string(),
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
            selected_model_idx,
            models_loading: false,
            thinking_levels,
            selected_thinking_idx,
            show_provider_menu: false,
            show_model_menu: false,
            show_thinking_menu: false,
            model_menu_scroll: 0,
            auth_action_busy: false,
            auth_action_status: None,
            hybrid: HybridChatController::new(),
            registry: Arc::new(RunRegistry::new()),
            active_run: None,
            messages: vec![welcome],
            selected_object: None,
            pending_images: Vec::new(),
            composer: TextEditState::new("", true),
            scroll_y: 0.0,
            auto_scroll_bottom: true,
            probe_enabled: probe_providers,
            event_rx: None,
            provider_probe_rx,
            model_probe_rx: None,
            auth_action_rx: None,
        }
    }

    pub fn is_working(&self) -> bool {
        self.active_run.is_some()
    }

    pub fn has_pending_background_work(&self) -> bool {
        self.provider_probe_rx.is_some()
            || self.model_probe_rx.is_some()
            || self.auth_action_rx.is_some()
            || self.event_rx.is_some()
    }

    pub fn selected_provider_info(&self) -> Option<&AiProviderInfo> {
        self.providers
            .iter()
            .find(|p| p.id == self.selected_provider)
    }

    /// Trigger a non-blocking background fetch of dynamic models for `provider_id`.
    pub fn spawn_model_probe(&mut self, provider_id: AiProviderId, force_refresh: bool) {
        if !self.probe_enabled {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.models_loading = true;
        self.model_probe_rx = Some((provider_id, rx));
        std::thread::spawn(move || {
            let fetched = list_models_with_refresh(provider_id, None, force_refresh);
            let _ = tx.send(fetched);
        });
    }

    /// Trigger a non-blocking background re-probe of all providers & auth status.
    pub fn refresh_providers_async(&mut self) {
        let (tx, rx) = mpsc::channel();
        self.provider_probe_rx = Some(rx);
        std::thread::spawn(move || {
            let detected = detect_providers(None);
            let _ = tx.send(detected);
        });
    }

    /// Launch provider login on a background thread (never blocks UI!).
    pub fn trigger_login(&mut self) {
        if self.auth_action_busy {
            return;
        }
        let pid = self.selected_provider;
        let (tx, rx) = mpsc::channel();
        self.auth_action_busy = true;
        self.auth_action_status = Some(format!("Opening {} login…", display_name(pid)));
        self.auth_action_rx = Some(rx);
        std::thread::spawn(move || {
            let res = run_provider_login(pid, None);
            let _ = tx.send((pid, true, res));
        });
    }

    /// Launch provider logout on a background thread (never blocks UI!).
    pub fn trigger_logout(&mut self) {
        if self.auth_action_busy {
            return;
        }
        let pid = self.selected_provider;
        let (tx, rx) = mpsc::channel();
        self.auth_action_busy = true;
        self.auth_action_status = Some(format!("Logging out of {}…", display_name(pid)));
        self.auth_action_rx = Some(rx);
        std::thread::spawn(move || {
            let res = run_provider_logout(pid, None);
            let _ = tx.send((pid, false, res));
        });
    }

    pub fn select_provider(&mut self, provider_id: AiProviderId) {
        self.selected_provider = provider_id;
        // Instant non-blocking cached/static list; refresh dynamically in background!
        self.models = cached_or_static_models(provider_id, None);
        self.selected_model_idx = self
            .models
            .iter()
            .position(|m| m.recommended)
            .unwrap_or(0);
        self.model_menu_scroll = 0;
        self.sync_thinking_levels();
        self.show_provider_menu = false;
        self.show_model_menu = false;
        self.show_thinking_menu = false;
        self.spawn_model_probe(provider_id, false);
    }

    pub fn select_model(&mut self, idx: usize) {
        if idx < self.models.len() {
            self.selected_model_idx = idx;
            self.sync_thinking_levels();
        }
        self.show_model_menu = false;
    }

    pub fn select_thinking_level(&mut self, idx: usize) {
        if idx < self.thinking_levels.len() {
            self.selected_thinking_idx = idx;
        }
        self.show_thinking_menu = false;
    }

    fn sync_thinking_levels(&mut self) {
        let prev_id = self
            .thinking_levels
            .get(self.selected_thinking_idx)
            .map(|t| t.id.clone());
        let model_id = self.models.get(self.selected_model_idx).map(|m| m.id.as_str());
        self.thinking_levels = thinking_levels_for(self.selected_provider, model_id);
        self.selected_thinking_idx = prev_id
            .as_deref()
            .and_then(|id| self.thinking_levels.iter().position(|t| t.id == id))
            .or_else(|| self.thinking_levels.iter().position(|t| t.recommended))
            .unwrap_or(0);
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

    pub fn selected_thinking_id(&self) -> Option<String> {
        self.thinking_levels
            .get(self.selected_thinking_idx)
            .map(|t| t.id.clone())
    }

    pub fn selected_thinking_label(&self) -> String {
        self.thinking_levels
            .get(self.selected_thinking_idx)
            .map(|t| t.label.clone())
            .unwrap_or_else(|| "Medium".to_string())
    }

    /// Attach a local image file to the composer (up to `CHAT_IMAGE_MAX_COUNT`).
    pub fn attach_image_from_path(
        &mut self,
        project_root: &Path,
        path: &Path,
    ) -> Result<String, String> {
        if self.pending_images.len() >= CHAT_IMAGE_MAX_COUNT {
            return Err(format!("Maximum {CHAT_IMAGE_MAX_COUNT} images per message"));
        }
        let bytes = std::fs::read(path)
            .map_err(|e| format!("Could not read image {}: {e}", path.display()))?;
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image.png")
            .to_string();
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        let attachment = project_workspace::save_chat_attachment(project_root, &file_name, &b64)
            .map_err(|e| e.to_string())?;
        let thumb = decode_png_thumbnail(&bytes);
        let (thumb_w, thumb_h, thumb_rgba) = match thumb {
            Some((w, h, rgba)) => (w, h, Some(Arc::new(rgba))),
            None => (0, 0, None),
        };
        let thumb_key = format!("chat-thumb:{}", attachment.id);
        let name = attachment.file_name.clone();
        self.pending_images.push(PendingChatImage {
            attachment,
            thumb_key,
            thumb_w,
            thumb_h,
            thumb_rgba,
        });
        Ok(name)
    }

    /// Read an image from the system clipboard (RGBA image data, Linux Wayland/X11
    /// PNG clipboard, or copied image file path) and attach it to the composer.
    /// Returns `Ok(Some(file_name))` if an image was pasted, `Ok(None)` if clipboard
    /// does not contain an image, or `Err(msg)` on error.
    pub fn paste_clipboard_image(
        &mut self,
        project_root: &Path,
    ) -> Result<Option<String>, String> {
        let Some(pasted) = read_system_clipboard_image() else {
            return Ok(None);
        };
        if self.pending_images.len() >= CHAT_IMAGE_MAX_COUNT {
            return Err(format!("Maximum {CHAT_IMAGE_MAX_COUNT} images per message"));
        }
        match pasted {
            ClipboardImageSource::FilePath(path) => {
                self.attach_image_from_path(project_root, &path).map(Some)
            }
            ClipboardImageSource::PngBytes(png_bytes) => {
                let file_name = format!(
                    "pasted-{}.png",
                    Utc::now().format("%H%M%S")
                );
                let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                let attachment =
                    project_workspace::save_chat_attachment(project_root, &file_name, &b64)
                        .map_err(|e| e.to_string())?;
                let (thumb_w, thumb_h, thumb_rgba) = match decode_png_thumbnail(&png_bytes) {
                    Some((w, h, rgba)) => (w, h, Some(Arc::new(rgba))),
                    None => (0, 0, None),
                };
                let thumb_key = format!("chat-thumb:{}", attachment.id);
                let name = attachment.file_name.clone();
                self.pending_images.push(PendingChatImage {
                    attachment,
                    thumb_key,
                    thumb_w,
                    thumb_h,
                    thumb_rgba,
                });
                Ok(Some(name))
            }
            ClipboardImageSource::Rgba { width, height, rgba } => {
                let png_bytes = encode_rgba_to_png(width, height, &rgba)?;
                let file_name = format!(
                    "pasted-{}.png",
                    Utc::now().format("%H%M%S")
                );
                let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                let attachment =
                    project_workspace::save_chat_attachment(project_root, &file_name, &b64)
                        .map_err(|e| e.to_string())?;
                let (tw, th, tr) = downscale_rgba_thumbnail(width, height, &rgba, 72);
                let thumb_key = format!("chat-thumb:{}", attachment.id);
                let name = attachment.file_name.clone();
                self.pending_images.push(PendingChatImage {
                    attachment,
                    thumb_key,
                    thumb_w: tw,
                    thumb_h: th,
                    thumb_rgba: Some(Arc::new(tr)),
                });
                Ok(Some(name))
            }
        }
    }

    pub fn remove_pending_image(&mut self, idx: usize) {
        if idx < self.pending_images.len() {
            self.pending_images.remove(idx);
        }
    }

    /// Copy an attached chat image back to the system clipboard.
    pub fn copy_attachment_to_clipboard(
        &self,
        attachment: &ChatImageAttachment,
    ) -> Result<String, String> {
        let path = Path::new(&attachment.absolute_path);
        let bytes = std::fs::read(path)
            .map_err(|e| format!("Could not read attached image: {e}"))?;
        let (w, h, rgba) = if let Some(decoded) = decode_png_full(&bytes) {
            decoded
        } else {
            let frame = anakot_media::decode_media_frame_rgba(path, 0.0, true, 2048)
                .map_err(|e| format!("Could not decode image: {e}"))?;
            (frame.width, frame.height, (*frame.rgba).clone())
        };
        write_system_clipboard_image(w, h, &rgba, &bytes)?;
        Ok(attachment.file_name.clone())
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
        let mut raw = self.composer.text.clone();
        if raw.trim().is_empty() && !self.pending_images.is_empty() {
            raw = "Inspect the attached image(s).".to_string();
        }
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
        // Tell the user clearly if the selected provider is installed but not logged in.
        if !self.is_working() {
            if let Some(info) = self.selected_provider_info().cloned() {
                if info.available && info.authenticated == Some(false) {
                    let msg = info.auth_hint.unwrap_or_else(|| {
                        format!(
                            "You are not logged in to {}. Click Login above to sign in first.",
                            display_name(self.selected_provider)
                        )
                    });
                    self.messages.push(ChatEntry::Assistant {
                        provider_id: self.selected_provider,
                        text: String::new(),
                        phase_summary: Some("Login Required".to_string()),
                        edited_files: Vec::new(),
                        landed_scenes: Vec::new(),
                        error: Some(msg.clone()),
                        timestamp: now_hms(),
                    });
                    self.auto_scroll_bottom = true;
                    return SubmitOutcome::Error(msg);
                }
            }
        }

        let snapshot = self.live_snapshot();
        match self.hybrid.submit_mid_run_message(text, &snapshot) {
            MidRunAction::Ignored => SubmitOutcome::Ignored,
            MidRunAction::InstantStatusReply(reply) => {
                self.messages.push(ChatEntry::User {
                    text: text.trim().to_string(),
                    images: Vec::new(),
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
                let images: Vec<ChatImageAttachment> = self
                    .pending_images
                    .drain(..)
                    .map(|item| item.attachment)
                    .collect();
                self.messages.push(ChatEntry::User {
                    text: prompt.clone(),
                    images: images.clone(),
                    timestamp: now_hms(),
                });
                self.auto_scroll_bottom = true;
                self.dispatch_run(
                    prompt,
                    images,
                    project_root,
                    manifest,
                    playhead_sec,
                    selected_clip_ids,
                )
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
            images: Vec::new(),
            timestamp: now_hms(),
        });
        self.auto_scroll_bottom = true;
        self.dispatch_run(
            cmd.steering_prompt,
            Vec::new(),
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

    /// Poll background provider detection, async model fetching, login/logout
    /// actions, and active agent event channel.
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
                let mut switched_provider = None;
                if let Some(first_avail) = detected.iter().find(|p| p.available) {
                    if !detected
                        .iter()
                        .any(|p| p.id == self.selected_provider && p.available)
                    {
                        switched_provider = Some(first_avail.id);
                    }
                }
                self.providers = detected;
                self.provider_probe_rx = None;
                if let Some(pid) = switched_provider {
                    // Instant cached/static list + async background model probe (ZERO UI freeze!)
                    self.select_provider(pid);
                } else {
                    self.spawn_model_probe(self.selected_provider, false);
                }
                dirty = true;
            }
        }

        let model_probe_result = self
            .model_probe_rx
            .as_ref()
            .and_then(|(pid, rx)| match rx.try_recv() {
                Ok(models) => Some((*pid, Some(models))),
                Err(mpsc::TryRecvError::Disconnected) => Some((*pid, None)),
                Err(mpsc::TryRecvError::Empty) => None,
            });
        if let Some((pid, maybe_models)) = model_probe_result {
            self.model_probe_rx = None;
            self.models_loading = false;
            if pid == self.selected_provider {
                if let Some(fetched) = maybe_models {
                    if !fetched.is_empty() {
                        let prev_id = self.selected_model_id();
                        self.models = fetched;
                        self.selected_model_idx = prev_id
                            .as_deref()
                            .and_then(|id| self.models.iter().position(|m| m.id == id))
                            .or_else(|| self.models.iter().position(|m| m.recommended))
                            .unwrap_or(0);
                        self.model_menu_scroll = 0;
                        self.sync_thinking_levels();
                    }
                }
            }
            dirty = true;
        }

        let auth_done = self
            .auth_action_rx
            .as_ref()
            .and_then(|rx| match rx.try_recv() {
                Ok(res) => Some(Some(res)),
                Err(mpsc::TryRecvError::Disconnected) => Some(None),
                Err(mpsc::TryRecvError::Empty) => None,
            });
        if let Some(maybe_res) = auth_done {
            self.auth_action_rx = None;
            self.auth_action_busy = false;
            self.auth_action_status = None;
            if let Some((pid, is_login, res)) = maybe_res {
                match res {
                    Ok(msg) => {
                        if let Some(p) = self.providers.iter_mut().find(|p| p.id == pid) {
                            p.authenticated = Some(is_login);
                            p.auth_hint = if is_login {
                                None
                            } else {
                                Some(format!(
                                    "{} is not logged in. Click Login to sign in.",
                                    display_name(pid)
                                ))
                            };
                        }
                        self.messages.push(ChatEntry::Assistant {
                            provider_id: pid,
                            text: msg,
                            phase_summary: Some(if is_login {
                                "Signed In".to_string()
                            } else {
                                "Logged Out".to_string()
                            }),
                            edited_files: Vec::new(),
                            landed_scenes: Vec::new(),
                            error: None,
                            timestamp: now_hms(),
                        });
                    }
                    Err(err) => {
                        self.messages.push(ChatEntry::Assistant {
                            provider_id: pid,
                            text: String::new(),
                            phase_summary: Some(if is_login {
                                "Login Notice".to_string()
                            } else {
                                "Logout Failed".to_string()
                            }),
                            edited_files: Vec::new(),
                            landed_scenes: Vec::new(),
                            error: Some(err),
                            timestamp: now_hms(),
                        });
                    }
                }
                self.auto_scroll_bottom = true;
                self.refresh_providers_async();
            }
            dirty = true;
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
                    images: Vec::new(),
                    timestamp: now_hms(),
                });
                let _ = self.dispatch_run(
                    next.text,
                    Vec::new(),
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
        images: Vec<ChatImageAttachment>,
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
            thinking_level: self.selected_thinking_id(),
            pty_session_id: None,
            images: if images.is_empty() { None } else { Some(images) },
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
            images: Vec::new(),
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
        let _ = self.hybrid.submit_mid_run_message("Add Scene 3 mauve CTA card with 0.5s dissolve", &snap);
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

enum ClipboardImageSource {
    Rgba { width: u32, height: u32, rgba: Vec<u8> },
    PngBytes(Vec<u8>),
    FilePath(PathBuf),
}

fn read_system_clipboard_image() -> Option<ClipboardImageSource> {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        if let Ok(img) = cb.get_image() {
            if img.width > 0 && img.height > 0 && !img.bytes.is_empty() {
                return Some(ClipboardImageSource::Rgba {
                    width: img.width as u32,
                    height: img.height as u32,
                    rgba: img.bytes.into_owned(),
                });
            }
        }
        // Check if clipboard holds a copied image file path or `file://` URI.
        if let Ok(txt) = cb.get_text() {
            if let Some(path) = parse_image_path_from_clipboard_text(&txt) {
                return Some(ClipboardImageSource::FilePath(path));
            }
        }
    }

    // Wayland / X11 fallback for image/png clipboard targets.
    if let Ok(wl_paste) = which::which("wl-paste") {
        if let Ok(out) = std::process::Command::new(wl_paste)
            .args(["--no-newline", "--type", "image/png"])
            .output()
        {
            if out.status.success() && out.stdout.len() >= 8 && out.stdout.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
                return Some(ClipboardImageSource::PngBytes(out.stdout));
            }
        }
    }
    if let Ok(xclip) = which::which("xclip") {
        if let Ok(out) = std::process::Command::new(xclip)
            .args(["-selection", "clipboard", "-t", "image/png", "-o"])
            .output()
        {
            if out.status.success() && out.stdout.len() >= 8 && out.stdout.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
                return Some(ClipboardImageSource::PngBytes(out.stdout));
            }
        }
    }
    None
}

fn parse_image_path_from_clipboard_text(raw: &str) -> Option<PathBuf> {
    let first_line = raw.lines().map(str::trim).find(|l| !l.is_empty())?;
    let candidate = if let Some(uri) = first_line.strip_prefix("file://") {
        uri.replace("%20", " ")
    } else {
        first_line.trim_matches(['"', '\'']).to_string()
    };
    let path = PathBuf::from(&candidate);
    if path.is_file() && anakot_media::is_image_path(&path) {
        Some(path)
    } else {
        None
    }
}

fn write_system_clipboard_image(
    width: u32,
    height: u32,
    rgba: &[u8],
    raw_bytes: &[u8],
) -> Result<(), String> {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        let img = arboard::ImageData {
            width: width as usize,
            height: height as usize,
            bytes: std::borrow::Cow::Borrowed(rgba),
        };
        if cb.set_image(img).is_ok() {
            return Ok(());
        }
    }
    // Wayland fallback via `wl-copy --type image/png`.
    if let Ok(wl_copy) = which::which("wl-copy") {
        let png_bytes = if raw_bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
            raw_bytes.to_vec()
        } else {
            encode_rgba_to_png(width, height, rgba)?
        };
        if let Ok(mut child) = std::process::Command::new(wl_copy)
            .args(["--type", "image/png"])
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                use std::io::Write as _;
                let _ = stdin.write_all(&png_bytes);
            }
            if child.wait().is_ok_and(|s| s.success()) {
                return Ok(());
            }
        }
    }
    Err("Could not copy image to system clipboard".to_string())
}

fn encode_rgba_to_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("PNG header error: {e}"))?;
        writer
            .write_image_data(rgba)
            .map_err(|e| format!("PNG encode error: {e}"))?;
    }
    Ok(out)
}

fn decode_png_full(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if bytes.len() < 8 || !bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        return None;
    }
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for px in raw.as_chunks::<3>().0 {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for px in raw.as_chunks::<2>().0 {
                out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for &g in raw {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        _ => return None,
    };
    Some((info.width, info.height, rgba))
}

fn decode_png_thumbnail(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let (w, h, rgba) = decode_png_full(bytes)?;
    Some(downscale_rgba_thumbnail(w, h, &rgba, 72))
}

fn downscale_rgba_thumbnail(src_w: u32, src_h: u32, rgba: &[u8], max_dim: u32) -> (u32, u32, Vec<u8>) {
    if src_w == 0 || src_h == 0 {
        return (1, 1, vec![0, 0, 0, 0]);
    }
    let scale = (max_dim as f32 / src_w.max(src_h) as f32).min(1.0);
    let dst_w = ((src_w as f32 * scale).round() as u32).max(1);
    let dst_h = ((src_h as f32 * scale).round() as u32).max(1);
    if dst_w == src_w && dst_h == src_h {
        return (dst_w, dst_h, rgba.to_vec());
    }
    let mut out = vec![0u8; (dst_w * dst_h * 4) as usize];
    for y in 0..dst_h {
        let sy = ((y as f32 + 0.5) * src_h as f32 / dst_h as f32)
            .floor()
            .clamp(0.0, (src_h - 1) as f32) as u32;
        for x in 0..dst_w {
            let sx = ((x as f32 + 0.5) * src_w as f32 / dst_w as f32)
                .floor()
                .clamp(0.0, (src_w - 1) as f32) as u32;
            let si = ((sy * src_w + sx) * 4) as usize;
            let di = ((y * dst_w + x) * 4) as usize;
            if si + 4 <= rgba.len() {
                out[di..di + 4].copy_from_slice(&rgba[si..si + 4]);
            }
        }
    }
    (dst_w, dst_h, out)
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

    #[test]
    fn thinking_level_syncs_per_provider_login_blocks_unauth_and_image_attaches() {
        let demo = create_demo_project();
        let mut chat = ChatUiState::new(false);

        // Switching provider updates thinking levels per provider without blocking.
        chat.select_provider(AiProviderId::Agy);
        assert!(chat.thinking_levels.iter().any(|t| t.id == "xhigh"));
        chat.select_provider(AiProviderId::OpenCode);
        assert!(chat.models.iter().all(|m| m.id.starts_with("opencode/")));

        // Unauthenticated provider tells user to log in instead of failing silently.
        if let Some(p) = chat
            .providers
            .iter_mut()
            .find(|p| p.id == AiProviderId::OpenCode)
        {
            p.available = true;
            p.authenticated = Some(false);
            p.auth_hint = Some("OpenCode is not logged in.".into());
        }
        let outcome = chat.submit_text("Make an intro", None, &demo.manifest, 0.0, &[]);
        assert!(matches!(outcome, SubmitOutcome::Error(msg) if msg.contains("not logged in")));

        // Image attachment encodes PNG, saves to project workspace, and builds thumbnail.
        let tmp = tempfile::tempdir().unwrap();
        let img_path = tmp.path().join("sample.png");
        let rgba = [200u8, 120, 240, 255].repeat(8 * 8);
        let png_bytes = encode_rgba_to_png(8, 8, &rgba).unwrap();
        std::fs::write(&img_path, &png_bytes).unwrap();

        let attached_name = chat.attach_image_from_path(tmp.path(), &img_path).unwrap();
        assert_eq!(attached_name, "sample.png");
        assert_eq!(chat.pending_images.len(), 1);
        assert_eq!(chat.pending_images[0].thumb_w, 8);
        assert!(chat.pending_images[0].thumb_rgba.is_some());
    }
}
