//! Studio frame renderer coordinating `UiBatchRenderer` (`ui_base` + `ui_overlay`),
//! `StageCompositor`, `WaveformRenderer`, `TextRenderer`, split-pane resizers,
//! modals (Export / Shortcuts), and headless `--snapshot <out.png>` PNG capture.

use crate::state::{ActiveDrag, ActiveStageVisual, EditorState, StageMediaStatus};
use crate::{
    ui_chat, ui_header, ui_inspector, ui_mcp, ui_preview, ui_settings, ui_timeline, ui_updater,
    ui_welcome,
};
use anakot_gpu::{
    ActiveTransitionPreset, GpuContext, OffscreenTarget, StageCompositor, UiBatchRenderer, UiRect,
    WaveformRenderer,
};
use anakot_media::{PreviewFrameLookup, PreviewMediaDecoder, DEFAULT_PREVIEW_MAX_DIM};
use anakot_ui::theme::{
    self, ACCENT_MAUVE, BG_ELEVATED, BG_PANEL, BORDER, BORDER_SUBTLE, RADIUS_CARD,
    RADIUS_CONTROL, STATUS_ERR, STATUS_OK, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use anakot_ui::{
    compute_studio_layout, draw_icon_button, draw_text_button, draw_text_input, ButtonTone, HitMap,
    Icon, InputState, StudioLayout, TextAlign, TextRenderer, TextStyle,
};
use std::path::{Path, PathBuf};

const STAGE_MEDIA_TEX_KEY: &str = "__stage_media__";

/// Full GPU rendering stack for Anakot Studio (shared by live window & headless snapshot).
pub struct StudioRenderer {
    pub ui_base: UiBatchRenderer,
    pub ui_overlay: UiBatchRenderer,
    pub compositor: StageCompositor,
    pub waveform: WaveformRenderer,
    pub text: TextRenderer,
    pub hits: HitMap,
    media_decoder: PreviewMediaDecoder,
    uploaded_stage_media: Option<(PathBuf, u64)>,
    base_atlas_ver: u64,
    overlay_atlas_ver: u64,
    stage_target: OffscreenTarget,
}

impl StudioRenderer {
    pub fn new(ctx: &GpuContext, target_format: wgpu::TextureFormat) -> Self {
        let stage_target = ctx.create_offscreen_target(960, 540);
        // StageCompositor ALWAYS renders into `stage_target` (Rgba8Unorm),
        // even when the window swapchain `target_format` is Bgra8Unorm!
        let compositor = StageCompositor::new(ctx, stage_target.format);
        Self {
            ui_base: UiBatchRenderer::new(ctx, target_format),
            ui_overlay: UiBatchRenderer::new(ctx, target_format),
            compositor,
            waveform: WaveformRenderer::new(ctx, target_format),
            text: TextRenderer::new(),
            hits: HitMap::new(),
            media_decoder: PreviewMediaDecoder::new(),
            uploaded_stage_media: None,
            base_atlas_ver: 0,
            overlay_atlas_ver: 0,
            stage_target,
        }
    }

    pub fn set_media_sync_mode(&mut self, enabled: bool) {
        self.media_decoder.set_sync_mode(enabled);
    }

    pub fn has_pending_media_decode(&self) -> bool {
        self.media_decoder.is_decoding_pending()
    }

    pub fn poll_media_decode(&mut self) -> bool {
        self.media_decoder.poll_results()
    }

    /// Render one complete studio frame into `target_view` inside a single
    /// `CommandEncoder` & `queue.submit()`.
    #[allow(clippy::too_many_arguments)]
    pub fn render_frame(
        &mut self,
        ctx: &GpuContext,
        target_view: &wgpu::TextureView,
        state: &mut EditorState,
        input: &mut InputState,
        logical_w: f32,
        logical_h: f32,
        scale_factor: f32,
    ) -> StudioLayout {
        self.hits.clear();
        let layout = compute_studio_layout(
            logical_w,
            logical_h,
            &state.layout_cfg,
            state.stage_aspect(),
        );

        self.text.set_scale_factor(scale_factor);
        self.text.begin_frame();

        self.ui_base
            .begin_frame(logical_w, logical_h, scale_factor, state.time_sec);
        self.ui_overlay
            .begin_frame(logical_w, logical_h, scale_factor, state.time_sec);
        self.waveform
            .begin_frame(logical_w, logical_h, scale_factor, state.time_sec);

        // Pack (or re-pack after an atlas reset) the embedded brand logo into
        // the shared UI atlas so every screen can draw it as a crisp textured quad.
        let brand_logo_uv = crate::branding::logo_rgba().and_then(|(w, h, rgba)| {
            self.text
                .register_rgba_image("anakot-brand-logo", w, h, rgba)
        });

        // Welcome / Recent Projects launcher: full-window screen before Studio editor.
        if state.welcome_active {
            let t = state.time_sec;
            let welcome_modal =
                state.updater.modal_open || state.show_settings_modal || state.show_mcp_modal;
            let mut welcome_masked_input = input.clone();
            if welcome_modal {
                welcome_masked_input.mouse_pressed = false;
                welcome_masked_input.mouse_down = false;
                welcome_masked_input.right_pressed = false;
                welcome_masked_input.double_clicked = false;
                welcome_masked_input.wheel_delta = [0.0, 0.0];
                welcome_masked_input.keys_pressed.clear();
            }
            {
                let welcome_input: &mut InputState = if welcome_modal {
                    &mut welcome_masked_input
                } else {
                    input
                };
                ui_welcome::render_welcome(
                    state,
                    layout.window,
                    &mut self.ui_base,
                    &mut self.text,
                    &mut self.hits,
                    welcome_input,
                    brand_logo_uv,
                    t,
                );
            }
            let mut fresh_welcome_modal_input = input.clone();
            fresh_welcome_modal_input.mouse_pressed = false;
            fresh_welcome_modal_input.mouse_down = false;
            let welcome_modal_input: &InputState = if welcome_modal {
                input
            } else {
                &fresh_welcome_modal_input
            };
            if state.updater.modal_open {
                let mut modal_input = (*welcome_modal_input).clone();
                ui_updater::render_update_modal(
                    &mut state.updater,
                    layout.window,
                    &mut self.ui_overlay,
                    &mut self.text,
                    &mut self.hits,
                    &mut modal_input,
                );
            } else if state.show_settings_modal {
                let modal_input = (*welcome_modal_input).clone();
                ui_settings::render_settings_modal(
                    state,
                    layout.window,
                    &mut self.ui_overlay,
                    &mut self.text,
                    &mut self.hits,
                    &modal_input,
                );
            } else if state.show_mcp_modal {
                let modal_input = (*welcome_modal_input).clone();
                ui_mcp::render_mcp_modal(
                    state,
                    layout.window,
                    &mut self.ui_overlay,
                    &mut self.text,
                    &mut self.hits,
                    &modal_input,
                );
            }
            self.text
                .sync_atlas(ctx, &mut self.ui_base, &mut self.base_atlas_ver);
            self.text
                .sync_atlas(ctx, &mut self.ui_overlay, &mut self.overlay_atlas_ver);
            state.last_draw_primitives =
                self.ui_base.primitive_count() + self.ui_overlay.primitive_count();
            let mut encoder = ctx
                .device()
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("anakot-welcome-frame"),
                });
            self.ui_base
                .render(ctx, &mut encoder, target_view, Some(theme::clear_color()));
            self.ui_overlay.render(ctx, &mut encoder, target_view, None);
            ctx.queue().submit(Some(encoder.finish()));
            return layout;
        }

        // Modal & floating dropdown input interception (BEFORE underlying panels!).
        let modal_open = state.updater.modal_open
            || state.show_export_modal
            || state.show_shortcuts_modal
            || state.show_settings_modal
            || state.show_mcp_modal;

        let mut masked_input = input.clone();
        if modal_open {
            masked_input.mouse_pressed = false;
            masked_input.mouse_down = false;
            masked_input.right_pressed = false;
            masked_input.double_clicked = false;
            masked_input.wheel_delta = [0.0, 0.0];
            masked_input.keys_pressed.clear();
        } else {
            // Render & handle any open floating dropdown/popover on `ui_overlay` BEFORE underlying
            // panels so option selection & outside-click dismissal never click through.
            let mut popover_consumed = ui_header::render_header_menu_popover(
                state,
                layout.header,
                &mut self.ui_overlay,
                &mut self.text,
                &mut self.hits,
                input,
            );
            if !popover_consumed {
                if let Some(insp_rect) = layout.inspector {
                    if ui_inspector::render_inspector_popovers(
                        state,
                        insp_rect,
                        layout.window,
                        &mut self.ui_overlay,
                        &mut self.text,
                        &mut self.hits,
                        input,
                    ) {
                        popover_consumed = true;
                    }
                }
            }
            if !popover_consumed {
                if let Some(ai_rect) = layout.ai_panel {
                    if ui_chat::render_chat_dropdown_popovers(
                        state,
                        ai_rect,
                        &mut self.ui_overlay,
                        &mut self.text,
                        &mut self.hits,
                        input,
                    ) {
                        popover_consumed = true;
                    }
                }
            }
            if popover_consumed {
                input.mouse_pressed = false;
                input.mouse_down = false;
                input.wheel_delta = [0.0, 0.0];
            }
        }

        let panel_input: &mut InputState = if modal_open { &mut masked_input } else { input };

        // Handle split-pane resize drags cleanly before panels render.
        handle_splitters(state, &layout, panel_input);

        // 1. Top 40px minimal header
        ui_header::render_header(
            state,
            layout.header,
            &mut self.ui_base,
            &mut self.text,
            &mut self.hits,
            panel_input,
            brand_logo_uv,
        );

        // 2. Left Contextual Inspector / Media Bin
        if let Some(insp_rect) = layout.inspector {
            ui_inspector::render_inspector(
                state,
                insp_rect,
                &mut self.ui_base,
                &mut self.text,
                &mut self.hits,
                panel_input,
            );
        }

        // 3. Center GPU Preview chrome & Transport Bar
        ui_preview::render_preview_chrome(
            state,
            &layout,
            &mut self.ui_base,
            &mut self.ui_overlay,
            &mut self.text,
            &mut self.hits,
            panel_input,
        );

        // 4. Right Native AI Co-Editor Panel
        if let Some(ai_rect) = layout.ai_panel {
            ui_chat::render_ai_panel(
                state,
                ai_rect,
                &mut self.ui_base,
                &mut self.text,
                &mut self.hits,
                panel_input,
            );
        }

        // 5. Bottom Minimalist GPU Timeline
        ui_timeline::render_timeline(
            state,
            &layout,
            &mut self.ui_base,
            &mut self.ui_overlay,
            &mut self.waveform,
            &mut self.text,
            &mut self.hits,
            panel_input,
        );

        // Resolve active video/image media frame BEFORE overlay so loading/error/ready
        // status renders accurately on the exact same frame.
        enum PreparedMediaDraw {
            Ready {
                width: u32,
                height: u32,
                local_t: f64,
                offset_xy: [f64; 2],
                scale_xy: [f64; 2],
                rotation_deg: f64,
                opacity: f64,
                transition: Option<ActiveTransitionPreset>,
                modifiers: Vec<anakot_core::VisualModifier>,
            },
            None,
        }

        let mut prepared_media = PreparedMediaDraw::None;
        let mut next_media_status = None;
        match state.active_stage_visual() {
            Some(ActiveStageVisual::Scene(_)) => {
                self.media_decoder.set_idle();
            }
            Some(ActiveStageVisual::Media(media)) => {
                let lookup = self.media_decoder.request_frame(
                    &media.resolved_path,
                    media.source_time_sec,
                    media.is_image,
                    state.is_playing,
                    DEFAULT_PREVIEW_MAX_DIM,
                );
                match lookup {
                    PreviewFrameLookup::Ready {
                        frame, revision, ..
                    } => {
                        let key = (media.resolved_path.clone(), revision);
                        if self.uploaded_stage_media.as_ref() != Some(&key) {
                            self.compositor.upload_media_frame(
                                ctx,
                                STAGE_MEDIA_TEX_KEY,
                                frame.width,
                                frame.height,
                                &frame.rgba,
                            );
                            self.uploaded_stage_media = Some(key);
                        }
                        next_media_status = Some(StageMediaStatus::Ready);
                        prepared_media = PreparedMediaDraw::Ready {
                            width: frame.width,
                            height: frame.height,
                            local_t: media.local_time_sec,
                            offset_xy: media.offset_xy,
                            scale_xy: media.scale_xy,
                            rotation_deg: media.rotation_deg,
                            opacity: media.opacity,
                            transition: media.transition,
                            modifiers: media.modifiers,
                        };
                    }
                    PreviewFrameLookup::Loading => {
                        next_media_status = Some(StageMediaStatus::Loading);
                    }
                    PreviewFrameLookup::Error(msg) => {
                        next_media_status = Some(StageMediaStatus::Error(msg));
                    }
                }
            }
            None => {
                self.media_decoder.set_idle();
            }
        }
        state.stage_media_status = next_media_status;

        // 6. Stage text layers, safe-area guides, and Follow-AI floating toast on overlay
        ui_preview::render_preview_stage_overlay(
            state,
            layout.preview_stage,
            &mut self.ui_overlay,
            &mut self.text,
        );

        // 7. Topmost Update / Export / Keyboard Shortcuts modals (rendered on `ui_overlay`).
        // If a modal was freshly opened by a button click during THIS frame (`!modal_open`),
        // suppress `mouse_pressed` so the opening click cannot immediately trigger backdrop dismiss.
        let mut fresh_modal_input = input.clone();
        fresh_modal_input.mouse_pressed = false;
        fresh_modal_input.mouse_down = false;
        let modal_input: &mut InputState = if modal_open {
            input
        } else {
            &mut fresh_modal_input
        };
        if state.updater.modal_open {
            ui_updater::render_update_modal(
                &mut state.updater,
                layout.window,
                &mut self.ui_overlay,
                &mut self.text,
                &mut self.hits,
                modal_input,
            );
        } else if state.show_export_modal {
            render_export_modal(
                state,
                layout.window,
                &mut self.ui_overlay,
                &mut self.text,
                &mut self.hits,
                modal_input,
            );
        } else if state.show_shortcuts_modal {
            render_shortcuts_modal(
                state,
                layout.window,
                &mut self.ui_overlay,
                &mut self.text,
                &mut self.hits,
                modal_input,
            );
        } else if state.show_settings_modal {
            ui_settings::render_settings_modal(
                state,
                layout.window,
                &mut self.ui_overlay,
                &mut self.text,
                &mut self.hits,
                modal_input,
            );
        } else if state.show_mcp_modal {
            ui_mcp::render_mcp_modal(
                state,
                layout.window,
                &mut self.ui_overlay,
                &mut self.text,
                &mut self.hits,
                modal_input,
            );
        }

        // Commit Inspector text fields cleanly when they lose focus (blur).
        if let Some(prev) = state.prev_focused_field.clone() {
            if input.focused_field.as_deref() != Some(prev.as_str()) {
                ui_inspector::commit_blurred_inspector_field(state, &prev);
            }
        }
        state.prev_focused_field = input.focused_field.clone();

        // Finalize any drag on mouse release
        if input.mouse_released {
            finalize_drag(state);
        }

        // Sync glyph atlas to both base and overlay renderers if new glyphs rasterized.
        self.text
            .sync_atlas(ctx, &mut self.ui_base, &mut self.base_atlas_ver);
        self.text
            .sync_atlas(ctx, &mut self.ui_overlay, &mut self.overlay_atlas_ver);

        // Resize offscreen stage target if viewport grew significantly.
        let desired_sw = ((layout.preview_stage.w * scale_factor).round() as u32).clamp(160, 1920);
        let desired_sh = ((layout.preview_stage.h * scale_factor).round() as u32).clamp(90, 1080);
        if self.stage_target.width != desired_sw || self.stage_target.height != desired_sh {
            self.stage_target = ctx.create_offscreen_target(desired_sw, desired_sh);
        }

        // Record UI primitive telemetry for the Inspector Performance tab.
        state.last_draw_primitives =
            self.ui_base.primitive_count() + self.ui_overlay.primitive_count();

        // Single command encoder for the entire frame (zero CPU readback!).
        let mut encoder = ctx
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("anakot-studio-frame"),
            });

        // Pass A: Render active MotionScene or decoded video/image frame + transitions + modifiers.
        if let Some((clip, scene, local_t, trans, mods)) = state.active_stage_scene() {
            let clip_dx = anakot_core::evaluate_clip_property_at(clip, "transform.x", local_t)
                .unwrap_or(clip.transform.x) as f32;
            let clip_dy = anakot_core::evaluate_clip_property_at(clip, "transform.y", local_t)
                .unwrap_or(clip.transform.y) as f32;
            let base_scale =
                anakot_core::evaluate_clip_property_at(clip, "transform.scale", local_t)
                    .unwrap_or(clip.transform.scale);
            let clip_sx = anakot_core::evaluate_clip_property_at(clip, "transform.scaleX", local_t)
                .or_else(|| {
                    anakot_core::evaluate_clip_property_at(clip, "transform.scale_x", local_t)
                })
                .or(clip.transform.scale_x)
                .unwrap_or(base_scale) as f32;
            let clip_sy = anakot_core::evaluate_clip_property_at(clip, "transform.scaleY", local_t)
                .or_else(|| {
                    anakot_core::evaluate_clip_property_at(clip, "transform.scale_y", local_t)
                })
                .or(clip.transform.scale_y)
                .unwrap_or(base_scale) as f32;
            let clip_op =
                anakot_core::evaluate_clip_property_at(clip, "transform.opacity", local_t)
                    .unwrap_or(clip.transform.opacity) as f32;
            self.compositor
                .render_scene_with_transform_preset_and_modifiers(
                    ctx,
                    &mut encoder,
                    &self.stage_target,
                    scene,
                    local_t,
                    [clip_dx, clip_dy],
                    [clip_sx, clip_sy],
                    clip_op,
                    trans,
                    &mods,
                    true,
                );
        } else if let PreparedMediaDraw::Ready {
            width,
            height,
            local_t,
            offset_xy,
            scale_xy,
            rotation_deg,
            opacity,
            transition,
            modifiers,
        } = prepared_media
        {
            self.compositor.render_media_frame_with_preset_and_modifiers(
                ctx,
                &mut encoder,
                &self.stage_target,
                STAGE_MEDIA_TEX_KEY,
                width,
                height,
                state.manifest.width,
                state.manifest.height,
                local_t,
                offset_xy,
                scale_xy,
                rotation_deg,
                opacity,
                transition,
                &modifiers,
            );
        } else {
            let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("stage-empty-clear"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.stage_target.view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.0667,
                            g: 0.0667,
                            b: 0.1059,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
        }

        // Pass B: Base UI chrome & panels
        self.ui_base
            .render(ctx, &mut encoder, target_view, Some(theme::clear_color()));

        // Pass C: GPU audio waveforms & right-edge vertical stereo dB meter
        self.waveform.render(ctx, &mut encoder, target_view);

        // Pass D: Zero-readback GPU blit of MotionScene into the rounded preview stage rect
        self.ui_base.draw_offscreen_target(
            ctx,
            &mut encoder,
            target_view,
            &self.stage_target,
            layout.preview_stage,
            8.0,
        );

        // Pass E: Crisp cosmic-text stage overlays, guides, playhead, snap guides, popovers & modals
        self.ui_overlay.render(ctx, &mut encoder, target_view, None);

        ctx.queue().submit(Some(encoder.finish()));

        layout
    }

    /// Headlessly render the full Anakot Studio UI to an offscreen RGBA8 PNG
    /// file (`--snapshot <out.png>`) for automated & visual inspection.
    pub fn render_snapshot_png(
        state: &mut EditorState,
        width: u32,
        height: u32,
        out_path: &Path,
    ) -> Result<(), String> {
        let ctx = GpuContext::new_headless().map_err(|e| e.to_string())?;
        let target = ctx.create_offscreen_target(width, height);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        renderer.set_media_sync_mode(true);
        let mut input = InputState::new();
        // Pass 1: warm up glyphs + auto-scroll layout heights, then Pass 2 captures final crisp frame.
        renderer.render_frame(
            &ctx,
            &target.view,
            state,
            &mut input,
            width as f32,
            height as f32,
            1.0,
        );
        renderer.render_frame(
            &ctx,
            &target.view,
            state,
            &mut input,
            width as f32,
            height as f32,
            1.0,
        );
        let rgba = ctx.readback_rgba8(&target).map_err(|e| e.to_string())?;
        write_rgba8_png(out_path, width, height, &rgba)
    }
}

fn handle_splitters(state: &mut EditorState, layout: &StudioLayout, input: &InputState) {
    if state.active_drag.is_none() && input.mouse_pressed {
        if let Some(r) = layout.left_splitter {
            if r.contains(input.mouse_pos[0], input.mouse_pos[1]) {
                state.active_drag = Some(ActiveDrag::ResizeLeftPane {
                    start_x: input.mouse_pos[0],
                    initial_w: state.layout_cfg.inspector_width,
                });
                return;
            }
        }
        if let Some(r) = layout.right_splitter {
            if r.contains(input.mouse_pos[0], input.mouse_pos[1]) {
                state.active_drag = Some(ActiveDrag::ResizeRightPane {
                    start_x: input.mouse_pos[0],
                    initial_w: state.layout_cfg.ai_panel_width,
                });
                return;
            }
        }
        if let Some(r) = layout.timeline_splitter {
            if r.contains(input.mouse_pos[0], input.mouse_pos[1]) {
                state.active_drag = Some(ActiveDrag::ResizeTimeline {
                    start_y: input.mouse_pos[1],
                    initial_h: state.layout_cfg.timeline_height,
                });
                return;
            }
        }
    }

    if input.mouse_down {
        match state.active_drag {
            Some(ActiveDrag::ResizeLeftPane { start_x, initial_w }) => {
                state.layout_cfg.inspector_width =
                    (initial_w + (input.mouse_pos[0] - start_x)).clamp(210.0, 420.0);
            }
            Some(ActiveDrag::ResizeRightPane { start_x, initial_w }) => {
                state.layout_cfg.ai_panel_width =
                    (initial_w - (input.mouse_pos[0] - start_x)).clamp(260.0, 480.0);
            }
            Some(ActiveDrag::ResizeTimeline { start_y, initial_h }) => {
                state.layout_cfg.timeline_height =
                    (initial_h - (input.mouse_pos[1] - start_y)).clamp(160.0, 460.0);
            }
            _ => {}
        }
    }
}

fn finalize_drag(state: &mut EditorState) {
    let Some(drag) = state.active_drag.take() else {
        return;
    };
    state.active_snap_guide = None;
    state.marquee_rect = None;

    match drag {
        ActiveDrag::MoveClips { initial_manifest, .. }
        | ActiveDrag::MoveStageClip { initial_manifest, .. }
        | ActiveDrag::TrimClip { initial_manifest, .. }
        | ActiveDrag::TransitionHandle { initial_manifest, .. }
        | ActiveDrag::InspectorClipFloat { initial_manifest, .. }
        | ActiveDrag::InspectorScrubFloat { initial_manifest, .. }
        | ActiveDrag::MoveKeyframe { initial_manifest, .. }
        | ActiveDrag::InspectorVisualModParam { initial_manifest, .. }
        | ActiveDrag::InspectorAudioModParam { initial_manifest, .. }
            if state.manifest != initial_manifest =>
        {
            let committed = state.manifest.clone();
            // Restore baseline momentarily so HistoryStack records initial -> committed cleanly.
            state.history.replace_current(initial_manifest);
            state.commit_manifest(committed);
        }
        _ => {}
    }
}

fn render_export_modal(
    state: &mut EditorState,
    win: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    overlay.push_rect(win, theme::hex_alpha(0x000000, 0.55));
    let mw = 400.0_f32.min(win.w - 40.0);
    let mh = 216.0;
    let mr = UiRect::new((win.w - mw) * 0.5, (win.h - mh) * 0.5, mw, mh);
    hits.register("modal:export_backdrop", win, 55);
    hits.register("modal:export_card", mr, 58);
    if input.mouse_pressed && !mr.contains(input.mouse_pos[0], input.mouse_pos[1]) {
        state.show_export_modal = false;
        return;
    }
    overlay.push_shadow(mr, RADIUS_CARD, 18.0, theme::hex_alpha(0x000000, 0.7));
    overlay.push_rounded_rect(mr, BG_PANEL, RADIUS_CARD, BORDER, 1.0);

    text.draw_label(
        overlay,
        UiRect::new(mr.x + 16.0, mr.y + 12.0, mr.w - 50.0, 22.0),
        "Export Video (Offscreen wgpu → FFmpeg)",
        TextStyle::ui_bold(13.5, TEXT_PRIMARY),
    );
    if draw_icon_button(
        overlay,
        hits,
        input,
        "modal:close_export",
        UiRect::new(mr.x + mr.w - 34.0, mr.y + 10.0, 24.0, 24.0),
        Icon::Close,
        ButtonTone::Subtle,
        60,
    )
    .clicked
    {
        state.show_export_modal = false;
        return;
    }

    text.draw_label(
        overlay,
        UiRect::new(mr.x + 16.0, mr.y + 44.0, mr.w - 32.0, 18.0),
        &format!(
            "Target: {} × {} @ {}fps · Duration {}",
            state.manifest.width,
            state.manifest.height,
            state.manifest.fps.round() as i32,
            state.format_timecode(state.total_duration_sec())
        ),
        TextStyle::mono(11.5, TEXT_SECONDARY),
    );

    let _ = draw_text_input(
        overlay,
        text,
        hits,
        input,
        "modal:export_path",
        UiRect::new(mr.x + 16.0, mr.y + 74.0, mr.w - 32.0, 32.0),
        &mut state.export_path_edit,
        "out/anakot-export.mp4",
        false,
        state.time_sec,
        60,
    );

    if let Some(status) = &state.export_status {
        let col = if status.starts_with("Export failed") {
            STATUS_ERR
        } else {
            STATUS_OK
        };
        text.draw_label(
            overlay,
            UiRect::new(mr.x + 16.0, mr.y + 114.0, mr.w - 32.0, 20.0),
            status,
            TextStyle::ui(11.5, col),
        );
    }

    if draw_text_button(
        overlay,
        text,
        hits,
        input,
        "modal:export_start",
        UiRect::new(mr.x + mr.w - 146.0, mr.y + mr.h - 46.0, 130.0, 32.0),
        if state.export_loading {
            "Exporting…"
        } else {
            "Start Export"
        },
        Some(Icon::Export),
        ButtonTone::Accent,
        RADIUS_CONTROL,
        60,
    )
    .clicked
    {
        state.trigger_export();
    }
}

fn render_shortcuts_modal(
    state: &mut EditorState,
    win: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) {
    overlay.push_rect(win, theme::hex_alpha(0x000000, 0.55));
    let mw = 800.0_f32.min(win.w - 32.0);
    let mh = 436.0_f32.min(win.h - 28.0);
    let mr = UiRect::new((win.w - mw) * 0.5, (win.h - mh) * 0.5, mw, mh);
    hits.register("modal:shortcuts_backdrop", win, 55);
    hits.register("modal:shortcuts_card", mr, 58);
    if input.mouse_pressed && !mr.contains(input.mouse_pos[0], input.mouse_pos[1]) {
        state.show_shortcuts_modal = false;
        return;
    }
    overlay.push_shadow(mr, RADIUS_CARD, 18.0, theme::hex_alpha(0x000000, 0.7));
    overlay.push_rounded_rect(mr, BG_PANEL, RADIUS_CARD, BORDER, 1.0);

    text.draw_label(
        overlay,
        UiRect::new(mr.x + 16.0, mr.y + 11.0, mr.w - 52.0, 22.0),
        "Anakot Studio Keyboard Shortcuts",
        TextStyle::ui_bold(13.5, TEXT_PRIMARY),
    );
    if draw_icon_button(
        overlay,
        hits,
        input,
        "modal:close_shortcuts",
        UiRect::new(mr.x + mr.w - 34.0, mr.y + 9.0, 24.0, 24.0),
        Icon::Close,
        ButtonTone::Subtle,
        60,
    )
    .clicked
    {
        state.show_shortcuts_modal = false;
        return;
    }
    overlay.push_line(
        [mr.x + 14.0, mr.y + 40.0],
        [mr.x + mr.w - 14.0, mr.y + 40.0],
        1.0,
        BORDER_SUBTLE,
    );

    let pad_x = 14.0_f32;
    let gap = 14.0_f32;
    let col_w = (mw - pad_x * 2.0 - gap) * 0.5;
    let key_w = 114.0_f32.min(col_w * 0.36);

    let left_sections: &[(&str, &[(&str, &str)])] = &[
        (
            "PLAYBACK & NAVIGATION",
            &[
                ("Space", "Play / Pause preview"),
                ("K", "Play / Pause & reset speed to 1x"),
                ("J / L", "Slow (0.5x) / Fast (2x) playback"),
                ("1", "Reset playback speed to 1x"),
                ("Left / Right", "Step 1 frame back / forward"),
                ("Ctrl+Scroll", "Zoom timeline in / out"),
                ("Shift+Scroll", "Pan timeline horizontally"),
            ],
        ),
        (
            "TOOLS & PREVIEW",
            &[
                ("V / C", "Pointer / Cut (Razor) tool"),
                ("O", "Toggle Select Object region mode"),
                ("R", "Toggle Ruler & measure overlay"),
                ("F", "Toggle Fullscreen preview"),
                ("N", "Toggle magnetic snap"),
            ],
        ),
    ];

    let right_sections: &[(&str, &[(&str, &str)])] = &[
        (
            "TIMELINE & EDITING",
            &[
                ("S / Ctrl+K", "Split clip at playhead"),
                ("Q / W", "Ripple trim clip start / end"),
                ("Del / Shift+Del", "Delete / Ripple delete selected"),
                ("Ctrl+D", "Duplicate selected clip"),
                ("Ctrl+Z / Y", "Undo / Redo (or Ctrl+Shift+Z)"),
                ("Ctrl+Shift+C / V", "Copy / Replace clip properties"),
                ("Shift+K", "Toggle Keyframes lane"),
                ("Alt+O / B / N", "Overwrite / Block / New Track"),
            ],
        ),
        (
            "WORKSPACE & MODALS",
            &[
                ("Ctrl+1 / 2 / 3", "Toggle Inspector / Timeline / AI"),
                ("Ctrl+E", "Toggle Export modal"),
                ("Ctrl+,", "Toggle Settings modal"),
                ("?", "Toggle Keyboard Shortcuts guide"),
                ("Esc", "Close modal / menu / fullscreen"),
            ],
        ),
    ];

    let draw_column = |overlay: &mut UiBatchRenderer,
                       text: &mut TextRenderer,
                       x: f32,
                       start_y: f32,
                       sections: &[(&str, &[(&str, &str)])]| {
        let mut y = start_y;
        for (sec_idx, (title, rows)) in sections.iter().enumerate() {
            if sec_idx > 0 {
                y += 10.0;
            }
            text.draw_label(
                overlay,
                UiRect::new(x + 2.0, y, col_w - 4.0, 14.0),
                title,
                TextStyle::ui_bold(10.0, TEXT_SECONDARY),
            );
            y += 18.0;
            for (keys, desc) in *rows {
                let row = UiRect::new(x, y, col_w, 20.0);
                overlay.push_rounded_rect(row, BG_ELEVATED, 4.0, BORDER_SUBTLE, 1.0);
                text.draw_label(
                    overlay,
                    UiRect::new(row.x + 8.0, row.y, key_w, row.h),
                    keys,
                    TextStyle::mono(10.5, ACCENT_MAUVE),
                );
                let desc_x = row.x + key_w + 14.0;
                text.draw_label(
                    overlay,
                    UiRect::new(desc_x, row.y, (row.x + row.w - desc_x - 8.0).max(40.0), row.h),
                    desc,
                    TextStyle::ui(10.5, TEXT_SECONDARY).with_align(TextAlign::Left),
                );
                y += 22.0;
            }
        }
    };

    let content_y = mr.y + 52.0;
    draw_column(overlay, text, mr.x + pad_x, content_y, left_sections);
    draw_column(
        overlay,
        text,
        mr.x + pad_x + col_w + gap,
        content_y,
        right_sections,
    );

    text.draw_label(
        overlay,
        UiRect::new(mr.x + 16.0, mr.y + mr.h - 24.0, mr.w - 32.0, 16.0),
        "Press ? or Esc to close · Click x1 / x2 / x0.5 on the preview rail to cycle speed",
        TextStyle::ui(10.5, TEXT_MUTED).with_align(TextAlign::Center),
    );
}

/// Write tightly-packed RGBA8 bytes to a PNG file on disk.
pub fn write_rgba8_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let writer = std::io::BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut png_writer = encoder.write_header().map_err(|e| e.to_string())?;
    png_writer
        .write_image_data(rgba)
        .map_err(|e| e.to_string())?;
    Ok(())
}
