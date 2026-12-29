//! `winit 0.30` native desktop window application loop & keyboard shortcut
//! dispatcher for Anakot Studio.

use crate::renderer::StudioRenderer;
use crate::state::EditorState;
use crate::ui_updater::UpdaterUiPhase;
use anakot_core::{CollisionMode, RationalTime, RippleTrimSide, TimelineTool};
use anakot_gpu::{GpuContext, SurfaceState};
use anakot_ui::{InputState, KeyAction, Modifiers};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowAttributes, WindowId};

struct WindowGpu {
    window: Arc<Window>,
    ctx: GpuContext,
    surface: SurfaceState<'static>,
    renderer: StudioRenderer,
}

/// Top-level `winit` application handler owning `EditorState` and GPU surfaces.
pub struct AnakotApp {
    state: EditorState,
    input: InputState,
    gpu: Option<WindowGpu>,
    last_frame: Instant,
    initial_size: (u32, u32),
}

impl AnakotApp {
    pub fn new(state: EditorState, width: u32, height: u32) -> Self {
        Self {
            state,
            input: InputState::new(),
            gpu: None,
            last_frame: Instant::now(),
            initial_size: (width, height),
        }
    }

    pub fn run(self) -> Result<(), String> {
        let event_loop = EventLoop::new().map_err(|e| format!("failed to create event loop: {e}"))?;
        event_loop.set_control_flow(ControlFlow::Wait);
        let mut app = self;
        event_loop
            .run_app(&mut app)
            .map_err(|e| format!("event loop error: {e}"))
    }

    /// Dispatch global studio keyboard shortcuts when no text field has focus.
    fn handle_global_shortcuts(&mut self) {
        if self.state.welcome_active {
            self.input.keys_pressed.clear();
            return;
        }
        if self.input.focused_field.is_some() {
            return;
        }
        let mods = self.input.modifiers;
        let keys = std::mem::take(&mut self.input.keys_pressed);

        for key in keys {
            match key {
                KeyAction::Escape => {
                    if self.state.updater.modal_open {
                        match self.state.updater.phase {
                            UpdaterUiPhase::Downloading { .. } => {
                                self.state.updater.cancel_download();
                                self.state.updater.dismiss_later();
                            }
                            UpdaterUiPhase::Verifying { .. }
                            | UpdaterUiPhase::Installing { .. } => {}
                            _ => {
                                self.state.updater.dismiss_later();
                            }
                        }
                    }
                    self.state.show_export_modal = false;
                    self.state.show_shortcuts_modal = false;
                    self.state.show_settings_modal = false;
                    self.state.show_mcp_modal = false;
                    self.state.show_header_menu = false;
                    self.state.show_add_modifier_menu = false;
                    self.state.open_transition_picker = None;
                    self.state.show_blend_menu = false;
                    self.state.show_easing_menu = None;
                    self.state.chat.show_provider_menu = false;
                    self.state.chat.show_model_menu = false;
                    self.state.chat.show_thinking_menu = false;
                    self.state.show_fps_dropdown = false;
                    self.state.select_object_mode = false;
                    if self.state.layout_cfg.fullscreen_preview {
                        self.state.layout_cfg.fullscreen_preview = false;
                    }
                }
                KeyAction::Space => {
                    self.state.is_playing = !self.state.is_playing;
                }
                KeyAction::ArrowLeft => {
                    let frame = RationalTime::from_frames(1, self.state.manifest.fps).to_seconds();
                    let next = (self.state.playhead_sec - frame).max(0.0);
                    self.state.user_scrub_to(next);
                }
                KeyAction::ArrowRight => {
                    let frame = RationalTime::from_frames(1, self.state.manifest.fps).to_seconds();
                    let next = (self.state.playhead_sec + frame).min(self.state.total_duration_sec());
                    self.state.user_scrub_to(next);
                }
                KeyAction::Delete | KeyAction::Backspace => {
                    self.state.delete_selected(mods.shift);
                }
                KeyAction::Character(ref ch) => {
                    let lower = ch.to_ascii_lowercase();
                    if mods.primary() {
                        match lower.as_str() {
                            "1" => {
                                self.state.layout_cfg.show_inspector =
                                    !self.state.layout_cfg.show_inspector;
                            }
                            "2" => {
                                self.state.layout_cfg.show_timeline =
                                    !self.state.layout_cfg.show_timeline;
                            }
                            "3" => {
                                self.state.layout_cfg.show_ai_panel =
                                    !self.state.layout_cfg.show_ai_panel;
                            }
                            "e" => {
                                self.state.show_export_modal = !self.state.show_export_modal;
                                self.state.show_shortcuts_modal = false;
                                self.state.show_settings_modal = false;
                                self.state.show_mcp_modal = false;
                            }
                            "," => {
                                if self.state.show_settings_modal {
                                    self.state.show_settings_modal = false;
                                } else {
                                    self.state.open_settings();
                                }
                            }
                            "k" => self.state.split_at_current_playhead(),
                            "d" => self.state.duplicate_selected(),
                            "c" if mods.shift => self.state.copy_selected_modifiers(),
                            "v" if mods.shift => self.state.replace_selected_clip_properties(),
                            "z" if mods.shift => self.state.redo(),
                            "z" => self.state.undo(),
                            "y" => self.state.redo(),
                            _ => {}
                        }
                    } else if mods.alt {
                        match lower.as_str() {
                            "o" => self.state.collision_mode = CollisionMode::Overwrite,
                            "b" => self.state.collision_mode = CollisionMode::Block,
                            "n" => self.state.collision_mode = CollisionMode::NewTrack,
                            _ => {}
                        }
                    } else {
                        match lower.as_str() {
                            "v" => {
                                self.state.active_tool = TimelineTool::Pointer;
                                self.state.select_object_mode = false;
                            }
                            "c" => {
                                self.state.active_tool = TimelineTool::Cut;
                                self.state.select_object_mode = false;
                            }
                            "o" => {
                                self.state.select_object_mode = !self.state.select_object_mode;
                                if self.state.select_object_mode {
                                    self.state.active_tool = TimelineTool::Pointer;
                                    self.state
                                        .show_toast("Select Object — drag a region over the preview");
                                }
                            }
                            "n" => self.state.magnet_snap = !self.state.magnet_snap,
                            "s" => self.state.split_at_current_playhead(),
                            "q" => self.state.ripple_trim_selected(RippleTrimSide::Start),
                            "w" => self.state.ripple_trim_selected(RippleTrimSide::End),
                            "f" => {
                                self.state.layout_cfg.fullscreen_preview =
                                    !self.state.layout_cfg.fullscreen_preview;
                            }
                            "r" => {
                                self.state.show_ruler = !self.state.show_ruler;
                                if !self.state.show_ruler {
                                    self.state.ruler_measure = None;
                                    self.state.show_toast("Ruler hidden");
                                } else {
                                    self.state.select_object_mode = false;
                                    self.state.show_toast(
                                        "Ruler ON (R) — drag on preview to measure px & angle",
                                    );
                                }
                            }
                            "k" if mods.shift => {
                                self.state.show_keyframes = !self.state.show_keyframes;
                            }
                            "k" => self.state.is_playing = !self.state.is_playing,
                            "j" => {
                                self.state.playback_speed = 0.5;
                                self.state.is_playing = true;
                            }
                            "l" => {
                                self.state.playback_speed = 2.0;
                                self.state.is_playing = true;
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

impl ApplicationHandler for AnakotApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        let attrs = WindowAttributes::default()
            .with_title("Anakot Studio — Pure-Rust GPU NLE")
            .with_window_icon(crate::branding::window_icon())
            .with_inner_size(LogicalSize::new(
                self.initial_size.0 as f64,
                self.initial_size.1 as f64,
            ))
            .with_min_inner_size(LogicalSize::new(720.0, 480.0));
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(err) => {
                eprintln!("anakot: failed to create window: {err}");
                event_loop.exit();
                return;
            }
        };
        let phys = window.inner_size();
        match GpuContext::new_for_surface(Arc::clone(&window), phys.width.max(1), phys.height.max(1)) {
            Ok((ctx, surface)) => {
                let renderer = StudioRenderer::new(&ctx, surface.format());
                window.request_redraw();
                self.gpu = Some(WindowGpu {
                    window,
                    ctx,
                    surface,
                    renderer,
                });
            }
            Err(err) => {
                eprintln!("anakot: failed to initialize wgpu surface: {err}");
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let scale = self
            .gpu
            .as_ref()
            .map(|g| g.window.scale_factor() as f32)
            .unwrap_or(1.0);

        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            WindowEvent::Resized(new_size) => {
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.surface.resize(&gpu.ctx, new_size.width, new_size.height);
                    gpu.window.request_redraw();
                }
            }
            WindowEvent::ModifiersChanged(mods) => {
                let s = mods.state();
                self.input.modifiers = Modifiers {
                    shift: s.shift_key(),
                    ctrl: s.control_key(),
                    alt: s.alt_key(),
                    meta: s.super_key(),
                };
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.input.mouse_pos = [position.x as f32 / scale, position.y as f32 / scale];
                if let Some(gpu) = &self.gpu {
                    gpu.window.request_redraw();
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                match (button, state) {
                    (MouseButton::Left, ElementState::Pressed) => {
                        // Blur focused field unless re-focused by clicking it this frame.
                        self.input.blur();
                        self.input.on_left_press();
                    }
                    (MouseButton::Left, ElementState::Released) => {
                        self.input.on_left_release();
                    }
                    (MouseButton::Right, ElementState::Pressed) => {
                        self.input.right_pressed = true;
                    }
                    _ => {}
                }
                if let Some(gpu) = &self.gpu {
                    gpu.window.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                match delta {
                    MouseScrollDelta::LineDelta(x, y) => {
                        self.input.wheel_delta[0] += x;
                        self.input.wheel_delta[1] += y;
                    }
                    MouseScrollDelta::PixelDelta(pos) => {
                        self.input.wheel_delta[0] += pos.x as f32 / 24.0;
                        self.input.wheel_delta[1] += pos.y as f32 / 24.0;
                    }
                }
                if let Some(gpu) = &self.gpu {
                    gpu.window.request_redraw();
                }
            }
            WindowEvent::DroppedFile(path) => {
                if !self.state.welcome_active {
                    let over_ai_panel = self
                        .gpu
                        .as_ref()
                        .map(|g| {
                            let phys = g.window.inner_size();
                            let sf = g.window.scale_factor() as f32;
                            let lw = (phys.width.max(1) as f32) / sf;
                            self.state.layout_cfg.show_ai_panel
                                && self.input.mouse_pos[0] >= lw - self.state.layout_cfg.ai_panel_width
                        })
                        .unwrap_or(false);
                    if over_ai_panel && anakot_media::is_image_path(&path) {
                        self.state.attach_chat_image_from_path(&path);
                    } else {
                        self.state.import_media_paths_async(vec![path]);
                    }
                    if let Some(gpu) = &self.gpu {
                        gpu.window.request_redraw();
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed {
                    if let Some(action) = translate_key(&event.logical_key) {
                        self.input.keys_pressed.push(action);
                    }
                    if let Some(gpu) = &self.gpu {
                        gpu.window.request_redraw();
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = now.duration_since(self.last_frame).as_secs_f32();
                self.last_frame = now;

                self.handle_global_shortcuts();
                let _keep_animating = self.state.tick(dt);

                if let Some(gpu) = self.gpu.as_mut() {
                    let phys = gpu.window.inner_size();
                    let sf = gpu.window.scale_factor() as f32;
                    let lw = (phys.width.max(1) as f32) / sf;
                    let lh = (phys.height.max(1) as f32) / sf;

                    match gpu.surface.surface.get_current_texture() {
                        Ok(frame) => {
                            let view = frame
                                .texture
                                .create_view(&wgpu::TextureViewDescriptor::default());
                            let was_welcome = self.state.welcome_active;
                            gpu.renderer.render_frame(
                                &gpu.ctx,
                                &view,
                                &mut self.state,
                                &mut self.input,
                                lw,
                                lh,
                                sf,
                            );
                            frame.present();
                            if was_welcome != self.state.welcome_active {
                                gpu.window.request_redraw();
                            }
                        }
                        Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                            gpu.surface.resize(&gpu.ctx, phys.width, phys.height);
                        }
                        Err(wgpu::SurfaceError::OutOfMemory) => {
                            event_loop.exit();
                        }
                        Err(_) => {}
                    }
                    self.input.end_frame();
                }
            }
            _ => {}
        }
    }

    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        if matches!(cause, StartCause::ResumeTimeReached { .. }) {
            let mut dirty = self.state.poll_background_events();
            if let Some(gpu) = self.gpu.as_mut() {
                if gpu.renderer.poll_media_decode() {
                    dirty = true;
                }
            }
            if dirty || self.is_animating() {
                if let Some(gpu) = &self.gpu {
                    gpu.window.request_redraw();
                }
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let animating = self.is_animating();
        let decoding_media = self
            .gpu
            .as_ref()
            .is_some_and(|g| g.renderer.has_pending_media_decode());

        if animating {
            // Pace animations cleanly at ~60Hz with WaitUntil instead of ControlFlow::Poll
            // so Wayland/X11 input events & compositor pings are never starved!
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(16),
            ));
        } else if decoding_media {
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(16),
            ));
            if let Some(gpu) = self.gpu.as_mut() {
                if gpu.renderer.poll_media_decode() {
                    gpu.window.request_redraw();
                }
            }
        } else if self.state.has_background_watchers() {
            // Wake every 60ms so external ProjectWatcher edits, async dialogs/imports,
            // and provider/model probe results render promptly when idle.
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(60),
            ));
            if self.state.poll_background_events() {
                if let Some(gpu) = &self.gpu {
                    gpu.window.request_redraw();
                }
            }
        } else {
            // Drain any fast background event (such as a startup update check finishing
            // right before going idle) so it can never be stranded in an mpsc channel.
            if self.state.poll_background_events() {
                if let Some(gpu) = &self.gpu {
                    gpu.window.request_redraw();
                }
            }
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}

impl AnakotApp {
    fn is_animating(&self) -> bool {
        let updater_animating = matches!(
            self.state.updater.phase,
            UpdaterUiPhase::Downloading { .. }
                | UpdaterUiPhase::Verifying { .. }
                | UpdaterUiPhase::Installing { .. }
        );
        self.state.is_playing
            || self.state.chat.is_working()
            || !self.state.ai_pulse_clips.is_empty()
            || self.state.toast.is_some()
            || self.state.tts_loading
            || self.state.export_loading
            || self.state.media_importing
            || updater_animating
            || self.state.active_drag.is_some()
            || self.input.focused_field.is_some()
    }
}

fn translate_key(key: &Key) -> Option<KeyAction> {
    match key {
        Key::Named(named) => match named {
            NamedKey::Backspace => Some(KeyAction::Backspace),
            NamedKey::Delete => Some(KeyAction::Delete),
            NamedKey::Enter => Some(KeyAction::Enter),
            NamedKey::Tab => Some(KeyAction::Tab),
            NamedKey::Escape => Some(KeyAction::Escape),
            NamedKey::ArrowLeft => Some(KeyAction::ArrowLeft),
            NamedKey::ArrowRight => Some(KeyAction::ArrowRight),
            NamedKey::ArrowUp => Some(KeyAction::ArrowUp),
            NamedKey::ArrowDown => Some(KeyAction::ArrowDown),
            NamedKey::Home => Some(KeyAction::Home),
            NamedKey::End => Some(KeyAction::End),
            NamedKey::Space => Some(KeyAction::Space),
            _ => None,
        },
        Key::Character(s) => {
            if s.is_empty() {
                None
            } else {
                Some(KeyAction::Character(s.to_string()))
            }
        }
        _ => None,
    }
}
