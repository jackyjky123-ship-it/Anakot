//! Center GPU Preview Stage:
//! - Slim vertical left Preview Tool Rail (status check, live FPS, playback speed
//!   x0.5/x1/x2, safe-area guides toggle, Follow AI toggle pill ON by default).
//! - Live 16:9 `wgpu` `StageCompositor` viewport with crisp `cosmic-text` text
//!   layers, optional safe-area guides, and Follow-AI floating toast.
//! - Sleek minimalist Transport Bar underneath (`<< ▶/⏸ >>`, crimson scrubber
//!   slider, tabular `HH:MM:SS.FF / HH:MM:SS.FF`, fullscreen toggle `F`).

use crate::state::{ActiveDrag, EditorState};
use anakot_core::{
    evaluate_clip_property_at, evaluate_scene, EvaluatedPrimitiveKind, TextAlign as CoreTextAlign,
};
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme::{
    self, ACCENT_CRIMSON, ACCENT_CRIMSON_BRIGHT, ACCENT_CRIMSON_SOFT, BG_CANVAS, BG_ELEVATED,
    BG_INPUT, BG_WINDOW, BORDER, BORDER_SUBTLE, RADIUS_CONTROL, STATUS_OK, STATUS_WARN,
    TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use anakot_ui::{
    draw_icon_button, draw_slider, ButtonTone, HitMap, Icon, InputState, StudioLayout, TextAlign,
    TextRenderer, TextStyle,
};

pub fn render_preview_chrome(
    state: &mut EditorState,
    layout: &StudioLayout,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    // Canvas backdrop
    ui.push_rect(layout.center_zone, BG_CANVAS);

    // Slim left Preview Tool Rail
    if layout.preview_rail.w >= 24.0 {
        render_preview_rail(state, layout.preview_rail, ui, text, hits, input);
    }

    // Subtle elevation & crisp rim around the 16:9 stage viewport
    let stage = layout.preview_stage;
    ui.push_shadow(stage, 8.0, 14.0, theme::hex_alpha(0x000000, 0.55));
    ui.push_rounded_rect(
        UiRect::new(stage.x - 1.0, stage.y - 1.0, stage.w + 2.0, stage.h + 2.0),
        theme::hex(0x0a0a0d),
        9.0,
        BORDER_SUBTLE,
        1.0,
    );

    // Sleek minimalist Transport Bar underneath
    render_transport_bar(state, layout.transport_bar, ui, text, hits, input);
}

fn render_preview_rail(
    state: &mut EditorState,
    rail: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    ui.push_rect(rail, BG_WINDOW);
    ui.push_line(
        [rail.x + rail.w - 0.5, rail.y],
        [rail.x + rail.w - 0.5, rail.y + rail.h],
        1.0,
        BORDER_SUBTLE,
    );

    let cx = rail.x + rail.w * 0.5;
    let btn_w = (rail.w - 10.0).clamp(28.0, 36.0);
    let bx = cx - btn_w * 0.5;
    let mut y = rail.y + 12.0;

    // 1. Live readiness check icon (or crimson AI indicator)
    let status_r = UiRect::new(bx, y, btn_w, 24.0);
    let icon_col = if state.chat.is_working() {
        ACCENT_CRIMSON_BRIGHT
    } else {
        STATUS_OK
    };
    anakot_ui::draw_icon(
        ui,
        if state.chat.is_working() {
            Icon::Sparkles
        } else {
            Icon::Check
        },
        UiRect::new(cx - 7.0, status_r.y + 5.0, 14.0, 14.0),
        icon_col,
    );
    y += 30.0;

    // 2. Live FPS readout
    let fps_r = UiRect::new(rail.x + 2.0, y, rail.w - 4.0, 20.0);
    text.draw_label(
        ui,
        fps_r,
        &format!("{}", state.live_fps.round() as i32),
        TextStyle::mono(11.5, TEXT_SECONDARY).with_align(TextAlign::Center),
    );
    y += 28.0;

    // 3. Playback speed button (cycles x0.5 -> x1 -> x2)
    let speed_r = UiRect::new(bx, y, btn_w, 26.0);
    hits.register("preview:speed", speed_r, 8);
    let speed_hov = speed_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    ui.push_rounded_rect(
        speed_r,
        if speed_hov { BG_INPUT } else { [0.0; 4] },
        RADIUS_CONTROL,
        if speed_hov { BORDER } else { [0.0; 4] },
        if speed_hov { 1.0 } else { 0.0 },
    );
    let speed_label = if (state.playback_speed - 0.5).abs() < 0.05 {
        "x0.5"
    } else if (state.playback_speed - 2.0).abs() < 0.05 {
        "x2"
    } else {
        "x1"
    };
    text.draw_label(
        ui,
        speed_r,
        speed_label,
        TextStyle::mono(11.0, if speed_hov { TEXT_PRIMARY } else { TEXT_SECONDARY })
            .with_align(TextAlign::Center),
    );
    if speed_hov && input.mouse_pressed {
        state.playback_speed = if (state.playback_speed - 1.0).abs() < 0.05 {
            2.0
        } else if (state.playback_speed - 2.0).abs() < 0.05 {
            0.5
        } else {
            1.0
        };
    }
    y += 32.0;

    // 4. Safe-area Guides toggle
    if draw_icon_button(
        ui,
        hits,
        input,
        "preview:guides",
        UiRect::new(bx, y, btn_w, btn_w),
        Icon::Guides,
        if state.show_guides {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        8,
    )
    .clicked
    {
        state.show_guides = !state.show_guides;
    }
    y += btn_w + 10.0;

    // 5. Follow AI toggle pill (ON by default — surgical crimson highlight!)
    let follow_r = UiRect::new(bx, y, btn_w, 46.0);
    hits.register("preview:follow_ai", follow_r, 8);
    let follow_hov = follow_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let (fill, border, fg) = if state.follow_ai {
        (
            if follow_hov {
                theme::hex_alpha(0xe0315a, 0.34)
            } else {
                ACCENT_CRIMSON_SOFT
            },
            ACCENT_CRIMSON,
            ACCENT_CRIMSON_BRIGHT,
        )
    } else if state.follow_ai_paused_by_user {
        (
            if follow_hov { BG_INPUT } else { BG_ELEVATED },
            STATUS_WARN,
            STATUS_WARN,
        )
    } else {
        (
            if follow_hov { BG_INPUT } else { [0.0; 4] },
            BORDER_SUBTLE,
            TEXT_MUTED,
        )
    };
    ui.push_rounded_rect(follow_r, fill, RADIUS_CONTROL, border, 1.0);
    anakot_ui::draw_icon(
        ui,
        Icon::FollowAi,
        UiRect::new(cx - 7.5, follow_r.y + 7.0, 15.0, 15.0),
        fg,
    );
    text.draw_label(
        ui,
        UiRect::new(follow_r.x + 1.0, follow_r.y + 25.0, follow_r.w - 2.0, 16.0),
        if state.follow_ai { "AI" } else { "OFF" },
        TextStyle::ui_bold(9.5, fg).with_align(TextAlign::Center),
    );
    if follow_hov && input.mouse_pressed {
        state.toggle_follow_ai();
    }
}

fn render_transport_bar(
    state: &mut EditorState,
    bar: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    ui.push_rect(bar, BG_WINDOW);
    ui.push_line([bar.x, bar.y + 0.5], [bar.x + bar.w, bar.y + 0.5], 1.0, BORDER_SUBTLE);

    let compact = bar.w < 420.0;
    let btn_s = if compact { 24.0 } else { 28.0 };
    let gap = if compact { 3.0 } else { 4.0 };
    let pad_x = if compact { 8.0 } else { 14.0 };
    let by = bar.y + (bar.h - btn_s) * 0.5;
    let mut lx = bar.x + pad_x;

    // << Rewind
    if draw_icon_button(
        ui,
        hits,
        input,
        "transport:rewind",
        UiRect::new(lx, by, btn_s, btn_s),
        Icon::Rewind,
        ButtonTone::Subtle,
        8,
    )
    .clicked
    {
        let target = (state.playhead_sec - 1.0).max(0.0);
        state.user_scrub_to(target);
    }
    lx += btn_s + gap;

    // Play / Pause
    if draw_icon_button(
        ui,
        hits,
        input,
        "transport:play_pause",
        UiRect::new(lx, by, btn_s + 4.0, btn_s),
        if state.is_playing { Icon::Pause } else { Icon::Play },
        if state.is_playing {
            ButtonTone::Crimson
        } else {
            ButtonTone::Filled
        },
        8,
    )
    .clicked
    {
        state.is_playing = !state.is_playing;
    }
    lx += btn_s + 4.0 + gap;

    // >> FastForward
    if draw_icon_button(
        ui,
        hits,
        input,
        "transport:forward",
        UiRect::new(lx, by, btn_s, btn_s),
        Icon::FastForward,
        ButtonTone::Subtle,
        8,
    )
    .clicked
    {
        let target = (state.playhead_sec + 1.0).min(state.total_duration_sec());
        state.user_scrub_to(target);
    }
    lx += btn_s + if compact { 10.0 } else { 14.0 };

    // Right side: Fullscreen button + responsive tabular timecode readout
    let fs_r = UiRect::new(bar.x + bar.w - btn_s - pad_x, by, btn_s, btn_s);
    if draw_icon_button(
        ui,
        hits,
        input,
        "transport:fullscreen",
        fs_r,
        Icon::Fullscreen,
        if state.layout_cfg.fullscreen_preview {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        8,
    )
    .clicked
    {
        state.layout_cfg.fullscreen_preview = !state.layout_cfg.fullscreen_preview;
    }

    let tc_text = if compact {
        state.format_timecode(state.playhead_sec)
    } else {
        format!(
            "{} / {}",
            state.format_timecode(state.playhead_sec),
            state.format_timecode(state.total_duration_sec())
        )
    };
    let tc_style = TextStyle::mono(if compact { 11.0 } else { 12.0 }, TEXT_PRIMARY)
        .with_align(TextAlign::Right);
    let (measured_tc_w, _) = text.measure_line(&tc_text, tc_style);
    let tc_w = (measured_tc_w + 8.0).min((fs_r.x - lx - 12.0).max(60.0));
    let tc_r = UiRect::new(fs_r.x - tc_w - 8.0, bar.y, tc_w, bar.h);
    text.draw_label(ui, tc_r, &tc_text, tc_style);

    // Center crimson scrubber slider: strictly bounded between `lx` and `tc_r.x` with knob clearance
    let slider_avail = tc_r.x - lx - 14.0;
    if slider_avail >= 24.0 {
        let slider_r = UiRect::new(lx, bar.y + (bar.h - 22.0) * 0.5, slider_avail, 22.0);
        let total = state.total_duration_sec().max(0.01);
        let norm = (state.playhead_sec / total).clamp(0.0, 1.0) as f32;
        let dragging = matches!(state.active_drag, Some(ActiveDrag::ScrubTransport));
        let (started, ptr_t) = draw_slider(
            ui,
            hits,
            input,
            "transport:scrubber",
            slider_r,
            norm,
            dragging,
            8,
        );
        if started {
            state.active_drag = Some(ActiveDrag::ScrubTransport);
            state.user_scrub_to(ptr_t as f64 * total);
        } else if dragging && input.mouse_down {
            let t = ((input.mouse_pos[0] - slider_r.x) / slider_r.w.max(1.0)).clamp(0.0, 1.0);
            state.user_scrub_to(t as f64 * total);
        }
    }
}

/// Render crisp `cosmic-text` MotionScene text layers, safe-area guides, and
/// Follow-AI toast overlays directly ON TOP of the blitted `StageCompositor` viewport.
pub fn render_preview_stage_overlay(
    state: &EditorState,
    stage: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
) {
    overlay.push_clip(stage);

    let mut drew_stage_content = false;

    if let Some((clip, scene, local_t, trans, _mods)) = state.active_stage_scene() {
        drew_stage_content = true;
        let frame = evaluate_scene(scene, local_t);
        let sx = stage.w / frame.width.max(1) as f32;
        let sy = stage.h / frame.height.max(1) as f32;

        // Evaluate keyframed clip transform opacity & position offset.
        let clip_opacity = evaluate_clip_property_at(clip, "transform.opacity", local_t)
            .unwrap_or(clip.transform.opacity) as f32;
        let clip_dx = (evaluate_clip_property_at(clip, "transform.x", local_t)
            .unwrap_or(clip.transform.x) as f32)
            * sx;
        let clip_dy = (evaluate_clip_property_at(clip, "transform.y", local_t)
            .unwrap_or(clip.transform.y) as f32)
            * sy;

        // Match StageCompositor 29-preset transition opacity & slide offset for crisp text layers.
        let (trans_alpha, trans_dx, trans_dy) = match trans {
            None => (1.0_f32, 0.0_f32, 0.0_f32),
            Some(tr) => tr
                .preset
                .evaluate_overlay_transform(tr.progress, stage.w, stage.h),
        };

        for prim in &frame.primitives {
            if let EvaluatedPrimitiveKind::Text {
                content,
                font_size,
                color,
                font_weight,
                align,
                line_height,
            } = &prim.kind
            {
                let rx = stage.x + prim.bounds[0] * sx + trans_dx + clip_dx;
                let ry = stage.y + prim.bounds[1] * sy + trans_dy + clip_dy;
                let rw = (prim.bounds[2] * sx).max(20.0);
                let rh = (prim.bounds[3] * sy).max(16.0);
                let scaled_fs = (*font_size * sy * prim.scale[1]).clamp(8.0, 120.0);
                let scaled_lh = (scaled_fs * *line_height).max(scaled_fs + 2.0);
                let mut col = *color;
                col[3] *= prim.opacity * clip_opacity * trans_alpha;
                if col[3] <= 0.01 {
                    continue;
                }
                let ui_align = match align {
                    CoreTextAlign::Left => TextAlign::Left,
                    CoreTextAlign::Center => TextAlign::Center,
                    CoreTextAlign::Right => TextAlign::Right,
                };
                text.draw_stage_text(
                    overlay,
                    UiRect::new(rx, ry, rw, rh),
                    content,
                    TextStyle {
                        font_size: scaled_fs,
                        line_height: scaled_lh,
                        color: col,
                        bold: *font_weight >= 600,
                        monospace: false,
                        align: ui_align,
                    },
                );
            }
        }
    }

    // Render all visible clip-level `TextStripData` overlays at playhead (works both over
    // MotionScenes AND standalone caption/text clips when no MotionScene is active).
    let t = state.playhead_sec;
    let sy_stage = stage.h / state.manifest.height.max(1) as f32;
    let sx_stage = stage.w / state.manifest.width.max(1) as f32;
    for clip in &state.manifest.clips {
        let Some(txt) = &clip.text else {
            continue;
        };
        if txt.text.trim().is_empty()
            || clip.muted == Some(true)
            || t < clip.timeline_start
            || t > clip.timeline_end()
        {
            continue;
        }
        let track_visible = state
            .manifest
            .tracks
            .iter()
            .find(|tr| tr.id == clip.track_id)
            .is_none_or(|tr| !tr.hidden && !tr.muted);
        if !track_visible {
            continue;
        }
        drew_stage_content = true;
        let local_t = (t - clip.timeline_start).clamp(0.0, clip.duration);
        let clip_op = evaluate_clip_property_at(clip, "transform.opacity", local_t)
            .unwrap_or(clip.transform.opacity) as f32;
        if clip_op <= 0.01 {
            continue;
        }
        let dx = (evaluate_clip_property_at(clip, "transform.x", local_t)
            .unwrap_or(clip.transform.x) as f32)
            * sx_stage;
        let dy = (evaluate_clip_property_at(clip, "transform.y", local_t)
            .unwrap_or(clip.transform.y) as f32)
            * sy_stage;
        let scaled_fs = (txt.size as f32 * sy_stage).clamp(11.0, 96.0);
        let scaled_lh = (scaled_fs * state.text_line_height.clamp(0.8, 2.4)).max(scaled_fs + 2.0);
        let ui_align = match txt.align {
            CoreTextAlign::Left => TextAlign::Left,
            CoreTextAlign::Center => TextAlign::Center,
            CoreTextAlign::Right => TextAlign::Right,
        };
        let is_mono = txt
            .font_family
            .as_deref()
            .is_some_and(|f| f.eq_ignore_ascii_case("monospace"));
        let is_bold = txt.bold.unwrap_or(true);
        let mut fg = parse_hex_rgba(&txt.color, TEXT_PRIMARY);
        fg[3] *= clip_op;

        let box_r = UiRect::new(
            stage.x + stage.w * 0.08 + dx,
            stage.y + stage.h * 0.72 + dy,
            stage.w * 0.84,
            stage.h * 0.24,
        );
        let style = TextStyle {
            font_size: scaled_fs,
            line_height: scaled_lh,
            color: fg,
            bold: is_bold,
            monospace: is_mono,
            align: ui_align,
        };

        // Optional background box behind text
        if txt.box_enabled.unwrap_or(false) {
            let pad = txt.box_margin.unwrap_or(10.0) as f32 * sy_stage.max(0.5);
            let measured_h = text.measure_wrapped_height(&txt.text, box_r.w - pad * 2.0, style);
            let bg_r = UiRect::new(
                box_r.x - pad * 0.5,
                box_r.y - pad * 0.5,
                box_r.w + pad,
                (measured_h + pad).min(box_r.h + pad),
            );
            let mut bg_col = txt
                .box_color
                .as_deref()
                .map(|c| parse_hex_rgba(c, theme::hex_alpha(0x15151a, 0.82)))
                .unwrap_or_else(|| theme::hex_alpha(0x15151a, 0.82));
            bg_col[3] *= 0.85 * clip_op;
            overlay.push_rounded_rect(bg_r, bg_col, 6.0, [0.0; 4], 0.0);
        }

        // Optional drop shadow
        if let Some(sh) = &txt.shadow {
            let mut sh_col = parse_hex_rgba(&sh.color, theme::hex_alpha(0x000000, 0.75));
            sh_col[3] *= 0.72 * clip_op;
            let sdx = (sh.dx as f32 * sx_stage).clamp(-12.0, 12.0);
            let sdy = (sh.dy as f32 * sy_stage).clamp(-12.0, 12.0);
            text.draw_stage_text(
                overlay,
                UiRect::new(box_r.x + sdx, box_r.y + sdy, box_r.w, box_r.h),
                &txt.text,
                TextStyle {
                    color: sh_col,
                    ..style
                },
            );
        }

        // Optional crisp outline stroke (4 cardinal offsets)
        if let Some(out) = &txt.outline {
            let mut out_col = parse_hex_rgba(&out.color, theme::hex(0x0f0f12));
            out_col[3] *= clip_op;
            let ow = (out.width as f32 * sy_stage).clamp(1.0, 4.0);
            for (ox, oy) in [(-ow, 0.0), (ow, 0.0), (0.0, -ow), (0.0, ow)] {
                text.draw_stage_text(
                    overlay,
                    UiRect::new(box_r.x + ox, box_r.y + oy, box_r.w, box_r.h),
                    &txt.text,
                    TextStyle {
                        color: out_col,
                        ..style
                    },
                );
            }
        }

        text.draw_stage_text(overlay, box_r, &txt.text, style);
    }

    if !drew_stage_content {
        // Empty stage state
        text.draw_label(
            overlay,
            stage,
            "No active video clip at playhead",
            TextStyle::ui(13.0, TEXT_MUTED).with_align(TextAlign::Center),
        );
    }

    // Optional safe-area guides (10% action safe, 20% title safe, center crosshair)
    if state.show_guides {
        let guide_col = theme::hex_alpha(0xff5c82, 0.45);
        let m1x = stage.w * 0.05;
        let m1y = stage.h * 0.05;
        overlay.push_rounded_rect(
            UiRect::new(stage.x + m1x, stage.y + m1y, stage.w - m1x * 2.0, stage.h - m1y * 2.0),
            [0.0; 4],
            0.0,
            guide_col,
            1.0,
        );
        let m2x = stage.w * 0.10;
        let m2y = stage.h * 0.10;
        overlay.push_rounded_rect(
            UiRect::new(stage.x + m2x, stage.y + m2y, stage.w - m2x * 2.0, stage.h - m2y * 2.0),
            [0.0; 4],
            0.0,
            theme::hex_alpha(0x5c7cfa, 0.45),
            1.0,
        );
        let cx = stage.x + stage.w * 0.5;
        let cy = stage.y + stage.h * 0.5;
        overlay.push_line([cx - 10.0, cy], [cx + 10.0, cy], 1.0, guide_col);
        overlay.push_line([cx, cy - 10.0], [cx, cy + 10.0], 1.0, guide_col);
    }

    // Floating Follow-AI status / toast badge at top-center of stage
    if let Some((msg, alpha_rem)) = &state.toast {
        let a = (*alpha_rem).clamp(0.0, 1.0);
        let (tw, _) = text.measure_line(msg, TextStyle::ui(11.5, TEXT_PRIMARY));
        let pill_w = (tw + 26.0).clamp(110.0, stage.w - 24.0);
        let pill_r = UiRect::new(stage.x + (stage.w - pill_w) * 0.5, stage.y + 10.0, pill_w, 26.0);
        overlay.push_rounded_rect(
            pill_r,
            theme::with_alpha(BG_ELEVATED, 0.94 * a),
            13.0,
            theme::with_alpha(ACCENT_CRIMSON, 0.85 * a),
            1.0,
        );
        text.draw_label(
            overlay,
            UiRect::new(pill_r.x + 10.0, pill_r.y, pill_r.w - 20.0, pill_r.h),
            msg,
            TextStyle::ui(11.5, theme::with_alpha(TEXT_PRIMARY, a)).with_align(TextAlign::Center),
        );
    }

    overlay.pop_clip();
}

/// Parse `#RRGGBB` or `#RRGGBBAA` hex color strings into normalized RGBA floats.
fn parse_hex_rgba(raw: &str, fallback: [f32; 4]) -> [f32; 4] {
    let hex = raw.trim().trim_start_matches('#');
    match hex.len() {
        6 => {
            if let Ok(rgb) = u32::from_str_radix(hex, 16) {
                return theme::hex(rgb);
            }
        }
        8 => {
            if let Ok(rgba) = u32::from_str_radix(hex, 16) {
                let r = ((rgba >> 24) & 0xFF) as f32 / 255.0;
                let g = ((rgba >> 16) & 0xFF) as f32 / 255.0;
                let b = ((rgba >> 8) & 0xFF) as f32 / 255.0;
                let a = (rgba & 0xFF) as f32 / 255.0;
                return [r, g, b, a];
            }
        }
        _ => {}
    }
    fallback
}
