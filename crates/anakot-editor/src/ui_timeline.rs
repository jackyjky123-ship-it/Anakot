//! Bottom Minimalist GPU Timeline:
//! - Far-left 44px vertical icon-only Tool Rail (Magnet N, Keyframes, Pointer V,
//!   Cut C, Overwrite Alt+O, Block Alt+B, New Track Alt+N).
//! - Compact Indigo V* / Emerald A* track headers (`[Eye/Speaker] [+] [Video/Mic]`).
//! - Crisp Time Ruler + Anakot surgical crimson pentagonal playhead.
//! - Smooth 60fps pointer-captured clip drag, trim, magnetic snap guides, marquee
//!   box-select, `Ctrl+Wheel` cursor-anchored zoom, corner diagonal intro/outro
//!   transition handles, emerald GPU waveforms, live crimson AI-added scene pulse,
//!   and right-edge vertical stereo dB meter (`0` to `-60 dB`).

use crate::state::{ActiveDrag, EditorState};
use anakot_core::{
    split_at_playhead, CollisionMode, StripType, TimelineTool, TrackKind, TransitionPlacement,
    TrimEdge,
};
use anakot_gpu::{StereoMeterDraw, UiBatchRenderer, UiRect, WaveformDraw, WaveformRenderer};
use anakot_ui::theme::{
    self, ACCENT_CRIMSON, ACCENT_CRIMSON_BRIGHT, BG_CANVAS, BG_PANEL, BG_WINDOW, BORDER,
    BORDER_SUBTLE, RADIUS_CLIP, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, TRACK_AUDIO,
    TRACK_AUDIO_BORDER, TRACK_AUDIO_FILL, TRACK_AUDIO_FILL_HOVER, TRACK_AUDIO_HIGH, TRACK_CAPTION,
    TRACK_CAPTION_FILL, TRACK_OVERLAY, TRACK_OVERLAY_BORDER, TRACK_OVERLAY_FILL, TRACK_ROW_GAP,
    TRACK_ROW_HEIGHT, TRACK_VIDEO, TRACK_VIDEO_BORDER, TRACK_VIDEO_FILL, TRACK_VIDEO_FILL_HOVER,
};
use anakot_ui::{
    draw_icon, draw_icon_button, ButtonTone, HitMap, Icon, InputState, StudioLayout, TextAlign,
    TextRenderer, TextStyle,
};

#[allow(clippy::too_many_arguments)]
pub fn render_timeline(
    state: &mut EditorState,
    layout: &StudioLayout,
    ui: &mut UiBatchRenderer,
    overlay: &mut UiBatchRenderer,
    wf: &mut WaveformRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    let (
        Some(tl_rect),
        Some(tool_rail),
        Some(headers_rect),
        Some(ruler_rect),
        Some(tracks_rect),
        Some(meter_rect),
    ) = (
        layout.timeline,
        layout.timeline_tool_rail,
        layout.timeline_headers,
        layout.timeline_ruler,
        layout.timeline_tracks,
        layout.stereo_meter,
    )
    else {
        return;
    };

    // Outer timeline background & top divider
    ui.push_rect(tl_rect, BG_PANEL);
    ui.push_line([tl_rect.x, tl_rect.y + 0.5], [tl_rect.x + tl_rect.w, tl_rect.y + 0.5], 1.0, BORDER);

    // 1. Far-left 44px vertical icon-only Tool Rail
    render_tool_rail(state, tool_rail, ui, hits, input);

    // 2. Track header corner cell above headers (aligns with ruler)
    let corner_r = UiRect::new(headers_rect.x, ruler_rect.y, headers_rect.w, ruler_rect.h);
    ui.push_rect(corner_r, BG_WINDOW);
    ui.push_line(
        [corner_r.x, corner_r.y + corner_r.h - 0.5],
        [corner_r.x + corner_r.w, corner_r.y + corner_r.h - 0.5],
        1.0,
        BORDER_SUBTLE,
    );
    ui.push_line(
        [corner_r.x + corner_r.w - 0.5, corner_r.y],
        [corner_r.x + corner_r.w - 0.5, headers_rect.y + headers_rect.h],
        1.0,
        BORDER_SUBTLE,
    );
    text.draw_label(
        ui,
        UiRect::new(corner_r.x + 10.0, corner_r.y, corner_r.w - 16.0, corner_r.h),
        "Tracks",
        TextStyle::ui(11.0, TEXT_MUTED),
    );

    // 3. Handle Ctrl+Wheel cursor-anchored zoom & plain wheel scroll inside timeline lanes
    if (tracks_rect.contains(input.mouse_pos[0], input.mouse_pos[1])
        || ruler_rect.contains(input.mouse_pos[0], input.mouse_pos[1]))
        && (input.wheel_delta[1].abs() > 0.01 || input.wheel_delta[0].abs() > 0.01)
    {
        if input.modifiers.primary() {
            let anchor_x = (input.mouse_pos[0] - tracks_rect.x).max(0.0) as f64;
            let anchor_time = state.scroll_x_sec + anchor_x / state.pixels_per_sec.max(1.0);
            let zoom_factor = if input.wheel_delta[1] > 0.0 { 1.15 } else { 1.0 / 1.15 };
            state.pixels_per_sec = (state.pixels_per_sec * zoom_factor).clamp(18.0, 420.0);
            state.scroll_x_sec = (anchor_time - anchor_x / state.pixels_per_sec).max(0.0);
        } else if input.modifiers.shift || input.wheel_delta[0].abs() > 0.01 {
            let dx = if input.wheel_delta[0].abs() > 0.01 {
                -input.wheel_delta[0]
            } else {
                -input.wheel_delta[1]
            };
            state.scroll_x_sec =
                (state.scroll_x_sec + (dx as f64 * 40.0) / state.pixels_per_sec.max(1.0)).max(0.0);
        } else {
            let total_rows_h = state.manifest.tracks.len() as f32 * (TRACK_ROW_HEIGHT + TRACK_ROW_GAP);
            let max_sy = (total_rows_h - tracks_rect.h + 16.0).max(0.0);
            state.scroll_y_px = (state.scroll_y_px - input.wheel_delta[1] * 26.0).clamp(0.0, max_sy);
        }
    }

    // 4. Time Ruler
    render_ruler(state, ruler_rect, ui, text, hits, input);

    // 5. Compact V*/A* Track Headers + Lanes + Clips + Waveforms
    render_tracks_and_clips(
        state,
        headers_rect,
        tracks_rect,
        ui,
        overlay,
        wf,
        text,
        hits,
        input,
    );

    // 6. Anakot Surgical Crimson Pentagonal Playhead (drawn on `overlay` above clips & waveforms)
    render_playhead(state, ruler_rect, tracks_rect, overlay);

    // 7. Right-Edge Vertical Stereo dB Meter (0 to -60 dB)
    render_stereo_meter(state, meter_rect, ui, wf, text);
}

fn render_tool_rail(
    state: &mut EditorState,
    rail: UiRect,
    ui: &mut UiBatchRenderer,
    hits: &mut HitMap,
    input: &InputState,
) {
    ui.push_rect(rail, BG_WINDOW);
    ui.push_line(
        [rail.x + rail.w - 0.5, rail.y],
        [rail.x + rail.w - 0.5, rail.y + rail.h],
        1.0,
        BORDER_SUBTLE,
    );

    let btn_s = 30.0;
    let bx = rail.x + (rail.w - btn_s) * 0.5;
    let mut y = rail.y + 8.0;

    // Magnet (N)
    if draw_icon_button(
        ui,
        hits,
        input,
        "timeline:tool_magnet",
        UiRect::new(bx, y, btn_s, btn_s),
        Icon::Magnet,
        if state.magnet_snap {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        10,
    )
    .clicked
    {
        state.magnet_snap = !state.magnet_snap;
    }
    y += btn_s + 4.0;

    // Keyframes toggle
    if draw_icon_button(
        ui,
        hits,
        input,
        "timeline:tool_keyframes",
        UiRect::new(bx, y, btn_s, btn_s),
        Icon::Keyframes,
        if state.show_keyframes {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        10,
    )
    .clicked
    {
        state.show_keyframes = !state.show_keyframes;
    }
    y += btn_s + 6.0;

    ui.push_line([rail.x + 8.0, y], [rail.x + rail.w - 8.0, y], 1.0, BORDER_SUBTLE);
    y += 6.0;

    // Pointer (V)
    if draw_icon_button(
        ui,
        hits,
        input,
        "timeline:tool_pointer",
        UiRect::new(bx, y, btn_s, btn_s),
        Icon::Pointer,
        if state.active_tool == TimelineTool::Pointer {
            ButtonTone::CrimsonOutline
        } else {
            ButtonTone::Subtle
        },
        10,
    )
    .clicked
    {
        state.active_tool = TimelineTool::Pointer;
    }
    y += btn_s + 4.0;

    // Cut (C)
    if draw_icon_button(
        ui,
        hits,
        input,
        "timeline:tool_cut",
        UiRect::new(bx, y, btn_s, btn_s),
        Icon::Cut,
        if state.active_tool == TimelineTool::Cut {
            ButtonTone::CrimsonOutline
        } else {
            ButtonTone::Subtle
        },
        10,
    )
    .clicked
    {
        state.active_tool = TimelineTool::Cut;
    }
    y += btn_s + 6.0;

    ui.push_line([rail.x + 8.0, y], [rail.x + rail.w - 8.0, y], 1.0, BORDER_SUBTLE);
    y += 6.0;

    // Overwrite (Alt+O)
    if draw_icon_button(
        ui,
        hits,
        input,
        "timeline:mode_overwrite",
        UiRect::new(bx, y, btn_s, btn_s),
        Icon::Overwrite,
        if state.collision_mode == CollisionMode::Overwrite {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        10,
    )
    .clicked
    {
        state.collision_mode = CollisionMode::Overwrite;
    }
    y += btn_s + 4.0;

    // Block (Alt+B)
    if draw_icon_button(
        ui,
        hits,
        input,
        "timeline:mode_block",
        UiRect::new(bx, y, btn_s, btn_s),
        Icon::Block,
        if state.collision_mode == CollisionMode::Block {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        10,
    )
    .clicked
    {
        state.collision_mode = CollisionMode::Block;
    }
    y += btn_s + 4.0;

    // New Track (Alt+N)
    if y + btn_s <= rail.y + rail.h
        && draw_icon_button(
            ui,
            hits,
            input,
            "timeline:mode_new_track",
            UiRect::new(bx, y, btn_s, btn_s),
            Icon::NewTrack,
            if state.collision_mode == CollisionMode::NewTrack {
                ButtonTone::Active
            } else {
                ButtonTone::Subtle
            },
            10,
        )
        .clicked
    {
        state.collision_mode = CollisionMode::NewTrack;
    }
}

fn render_ruler(
    state: &mut EditorState,
    ruler: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) {
    ui.push_rect(ruler, BG_WINDOW);
    ui.push_line(
        [ruler.x, ruler.y + ruler.h - 0.5],
        [ruler.x + ruler.w, ruler.y + ruler.h - 0.5],
        1.0,
        BORDER_SUBTLE,
    );
    hits.register("timeline:ruler", ruler, 12);

    let pps = state.pixels_per_sec.max(10.0);
    let step_sec = choose_ruler_step(pps);
    let first_tick = (state.scroll_x_sec / step_sec).floor() * step_sec;
    let visible_end = state.scroll_x_sec + (ruler.w as f64 / pps) + step_sec;

    ui.push_clip(ruler);
    let mut t = first_tick.max(0.0);
    while t <= visible_end {
        let x = ruler.x + ((t - state.scroll_x_sec) * pps) as f32;
        if x >= ruler.x - 20.0 && x <= ruler.x + ruler.w + 20.0 {
            ui.push_line(
                [x, ruler.y + ruler.h - 7.0],
                [x, ruler.y + ruler.h],
                1.0,
                BORDER,
            );
            let label = format_ruler_label(t);
            text.draw_label(
                ui,
                UiRect::new(x + 4.0, ruler.y + 2.0, 56.0, 16.0),
                &label,
                TextStyle::mono(10.5, TEXT_MUTED),
            );
        }
        // Subtle half-step minor tick
        let mid_x = x + (step_sec * 0.5 * pps) as f32;
        if mid_x >= ruler.x && mid_x <= ruler.x + ruler.w {
            ui.push_line(
                [mid_x, ruler.y + ruler.h - 4.0],
                [mid_x, ruler.y + ruler.h],
                1.0,
                BORDER_SUBTLE,
            );
        }
        t += step_sec;
    }

    // Render markers on ruler
    if let Some(markers) = &state.manifest.markers {
        for m in markers {
            let mx = ruler.x + ((m.time - state.scroll_x_sec) * pps) as f32;
            if mx >= ruler.x && mx <= ruler.x + ruler.w {
                ui.push_circle(mx, ruler.y + ruler.h - 5.0, 3.0, TRACK_CAPTION, [0.0; 4], 0.0);
            }
        }
    }
    ui.pop_clip();

    // Pointer scrub on ruler -> auto-pauses Follow-AI!
    if ruler.contains(input.mouse_pos[0], input.mouse_pos[1]) && input.mouse_pressed {
        state.active_drag = Some(ActiveDrag::ScrubRuler);
        let target_t = state.scroll_x_sec + ((input.mouse_pos[0] - ruler.x) as f64 / pps);
        state.user_scrub_to(target_t.max(0.0));
    } else if matches!(state.active_drag, Some(ActiveDrag::ScrubRuler)) && input.mouse_down {
        let target_t = state.scroll_x_sec + ((input.mouse_pos[0] - ruler.x) as f64 / pps);
        state.user_scrub_to(target_t.max(0.0));
    }
}

#[allow(clippy::too_many_arguments)]
fn render_tracks_and_clips(
    state: &mut EditorState,
    headers_rect: UiRect,
    tracks_rect: UiRect,
    ui: &mut UiBatchRenderer,
    overlay: &mut UiBatchRenderer,
    wf: &mut WaveformRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) {
    ui.push_rect(tracks_rect, BG_CANVAS);
    ui.push_rect(headers_rect, BG_PANEL);

    let pps = state.pixels_per_sec.max(10.0);
    let mut tracks_sorted = state.manifest.tracks.clone();
    tracks_sorted.sort_by_key(|t| t.order);

    // Subtle vertical grid lines aligned with ruler major ticks
    let step_sec = choose_ruler_step(pps);
    let first_tick = (state.scroll_x_sec / step_sec).floor() * step_sec;
    let visible_end = state.scroll_x_sec + (tracks_rect.w as f64 / pps) + step_sec;
    ui.push_clip(tracks_rect);
    let mut gt = first_tick.max(0.0);
    while gt <= visible_end {
        let gx = tracks_rect.x + ((gt - state.scroll_x_sec) * pps) as f32;
        if gx >= tracks_rect.x && gx <= tracks_rect.x + tracks_rect.w {
            ui.push_line(
                [gx, tracks_rect.y],
                [gx, tracks_rect.y + tracks_rect.h],
                1.0,
                theme::hex_alpha(0x242430, 0.55),
            );
        }
        gt += step_sec;
    }
    ui.pop_clip();

    // Build track row Y map
    let mut track_rects: Vec<(String, TrackKind, UiRect)> = Vec::with_capacity(tracks_sorted.len());
    let mut toggle_track_idx: Option<(String, TrackKind)> = None;
    let mut add_track_kind: Option<TrackKind> = None;
    let mut clicked_track_select: Option<String> = None;

    ui.push_clip(headers_rect);
    for (idx, tr) in tracks_sorted.iter().enumerate() {
        let row_y = tracks_rect.y + 6.0 + idx as f32 * (TRACK_ROW_HEIGHT + TRACK_ROW_GAP)
            - state.scroll_y_px;
        let lane_r = UiRect::new(tracks_rect.x, row_y, tracks_rect.w, TRACK_ROW_HEIGHT);
        track_rects.push((tr.id.clone(), tr.kind, lane_r));

        let hdr_r = UiRect::new(headers_rect.x, row_y, headers_rect.w - 1.0, TRACK_ROW_HEIGHT);
        let accent = match tr.kind {
            TrackKind::Video => TRACK_VIDEO,
            TrackKind::Audio => TRACK_AUDIO,
            TrackKind::Caption => TRACK_CAPTION,
            TrackKind::Comment => TRACK_OVERLAY,
        };

        // Compact track header row: [V2] [Eye/Speaker] [+] [Video/Mic]
        let is_selected_track = state.selected_track_id.as_deref() == Some(tr.id.as_str());
        ui.push_rect(
            hdr_r,
            if is_selected_track {
                theme::hex(0x232330)
            } else {
                theme::hex(0x181820)
            },
        );
        ui.push_rect(
            UiRect::new(hdr_r.x, hdr_r.y + 2.0, if is_selected_track { 4.0 } else { 3.0 }, hdr_r.h - 4.0),
            if is_selected_track { ACCENT_CRIMSON_BRIGHT } else { accent },
        );
        ui.push_line(
            [hdr_r.x, hdr_r.y + hdr_r.h],
            [hdr_r.x + hdr_r.w, hdr_r.y + hdr_r.h],
            1.0,
            BORDER_SUBTLE,
        );

        let name_hit = UiRect::new(hdr_r.x + 4.0, hdr_r.y, 42.0, hdr_r.h);
        hits.register(format!("track:select:{}", tr.id), name_hit, 10);
        if name_hit.contains(input.mouse_pos[0], input.mouse_pos[1]) && input.mouse_pressed {
            clicked_track_select = Some(tr.id.clone());
        }

        text.draw_label(
            ui,
            UiRect::new(hdr_r.x + 10.0, hdr_r.y, 34.0, hdr_r.h),
            &tr.name,
            TextStyle::mono(12.0, if is_selected_track { TEXT_PRIMARY } else { accent }),
        );

        let icon_s = 24.0;
        let iy = hdr_r.y + (hdr_r.h - icon_s) * 0.5;
        let vis_icon = match tr.kind {
            TrackKind::Audio => {
                if tr.muted {
                    Icon::VolumeMute
                } else {
                    Icon::Volume
                }
            }
            _ => {
                if tr.hidden {
                    Icon::EyeOff
                } else {
                    Icon::Eye
                }
            }
        };
        let mut hx = hdr_r.x + 48.0;
        if draw_icon_button(
            ui,
            hits,
            input,
            &format!("track:vis:{}", tr.id),
            UiRect::new(hx, iy, icon_s, icon_s),
            vis_icon,
            if tr.hidden || tr.muted {
                ButtonTone::Subtle
            } else {
                ButtonTone::Filled
            },
            10,
        )
        .clicked
        {
            toggle_track_idx = Some((tr.id.clone(), tr.kind));
        }
        hx += icon_s + 6.0;

        if draw_icon_button(
            ui,
            hits,
            input,
            &format!("track:add:{}", tr.id),
            UiRect::new(hx, iy, icon_s, icon_s),
            Icon::Plus,
            ButtonTone::Subtle,
            10,
        )
        .clicked
        {
            add_track_kind = Some(tr.kind);
        }
        hx += icon_s + 6.0;

        draw_icon(
            ui,
            if tr.kind == TrackKind::Audio {
                Icon::Mic
            } else {
                Icon::Video
            },
            UiRect::new(hx + 4.0, iy + 5.0, 14.0, 14.0),
            TEXT_SECONDARY,
        );
    }
    ui.pop_clip();

    if let Some(tid) = clicked_track_select {
        state.select_track(Some(tid));
    }
    if let Some((tid, kind)) = toggle_track_idx {
        let mut next = state.manifest.clone();
        if let Some(tr) = next.tracks.iter_mut().find(|t| t.id == tid) {
            if kind == TrackKind::Audio {
                tr.muted = !tr.muted;
            } else {
                tr.hidden = !tr.hidden;
            }
        }
        state.commit_manifest(next);
    }
    if let Some(kind) = add_track_kind {
        state.add_track(kind);
    }

    // Track lane backgrounds + clip rendering & hit-testing
    ui.push_clip(tracks_rect);
    overlay.push_clip(tracks_rect);

    for (_tid, _kind, lane_r) in &track_rects {
        ui.push_rect(*lane_r, theme::hex_alpha(0x16161d, 0.85));
        ui.push_line(
            [lane_r.x, lane_r.y + lane_r.h],
            [lane_r.x + lane_r.w, lane_r.y + lane_r.h],
            1.0,
            BORDER_SUBTLE,
        );
    }

    let mut clicked_any_clip = false;
    let mut split_request: Option<(String, f64)> = None;
    let clips_snapshot = state.manifest.clips.clone();

    for clip in &clips_snapshot {
        let Some((_, _, lane_r)) = track_rects.iter().find(|(id, _, _)| id == &clip.track_id)
        else {
            continue;
        };
        let cx0 = tracks_rect.x + ((clip.timeline_start - state.scroll_x_sec) * pps) as f32;
        let cw = ((clip.duration * pps) as f32).max(10.0);
        if cx0 + cw < tracks_rect.x || cx0 > tracks_rect.x + tracks_rect.w {
            continue;
        }
        let clip_r = UiRect::new(cx0, lane_r.y + 2.0, cw, lane_r.h - 4.0);
        hits.register(format!("clip:{}", clip.id), clip_r, 14);

        let selected = state.selected_clip_ids.iter().any(|id| id == &clip.id);
        let hovered = clip_r.contains(input.mouse_pos[0], input.mouse_pos[1]);

        let (base_fill, hover_fill, base_border) = match clip.kind {
            TrackKind::Audio => (TRACK_AUDIO_FILL, TRACK_AUDIO_FILL_HOVER, TRACK_AUDIO_BORDER),
            TrackKind::Caption => (TRACK_CAPTION_FILL, TRACK_CAPTION_FILL, TRACK_CAPTION),
            TrackKind::Comment => (TRACK_OVERLAY_FILL, TRACK_OVERLAY_FILL, TRACK_OVERLAY_BORDER),
            TrackKind::Video => {
                if clip.strip_type == Some(StripType::Color)
                    || clip.strip_type == Some(StripType::Effect)
                {
                    (TRACK_OVERLAY_FILL, TRACK_OVERLAY_FILL, TRACK_OVERLAY_BORDER)
                } else {
                    (TRACK_VIDEO_FILL, TRACK_VIDEO_FILL_HOVER, TRACK_VIDEO_BORDER)
                }
            }
        };

        let ai_pulse = state.ai_pulse_clips.get(&clip.id).copied().unwrap_or(0.0);
        let fill = if hovered { hover_fill } else { base_fill };
        let border = if ai_pulse > 0.05 {
            theme::lerp_color(base_border, ACCENT_CRIMSON_BRIGHT, ai_pulse)
        } else if selected {
            ACCENT_CRIMSON_BRIGHT
        } else {
            base_border
        };
        let border_w = if selected || ai_pulse > 0.05 { 2.0 } else { 1.0 };

        // Subtle crimson glow halo when AI just landed this scene!
        if ai_pulse > 0.05 {
            ui.push_shadow(
                clip_r,
                RADIUS_CLIP,
                8.0,
                theme::with_alpha(ACCENT_CRIMSON_BRIGHT, ai_pulse * 0.65),
            );
        }

        ui.push_rounded_rect(clip_r, fill, RADIUS_CLIP, border, border_w);

        // GPU Audio Waveform inside audio clips (strictly below the 16px title strip!)
        if clip.kind == TrackKind::Audio {
            let title_strip_h = 16.0_f32.min(clip_r.h * 0.45);
            ui.push_rounded_rect_radii(
                UiRect::new(clip_r.x + 1.0, clip_r.y + 1.0, (clip_r.w - 2.0).max(2.0), title_strip_h),
                theme::hex_alpha(0x113d2a, 0.88),
                [RADIUS_CLIP - 1.0, RADIUS_CLIP - 1.0, 0.0, 0.0],
                [0.0; 4],
                0.0,
            );
            if let Some(peaks) = &clip.waveform_peaks {
                if !peaks.is_empty() {
                    let wf_y = clip_r.y + title_strip_h + 1.5;
                    let wf_h = (clip_r.y + clip_r.h - wf_y - 2.0).max(6.0);
                    let wf_r = UiRect::new(clip_r.x + 2.0, wf_y, (clip_r.w - 4.0).max(2.0), wf_h);
                    wf.push_waveform(&WaveformDraw {
                        rect: wf_r,
                        clip_rect: Some(tracks_rect.intersect(clip_r)),
                        peaks,
                        color_low: TRACK_AUDIO,
                        color_high: TRACK_AUDIO_HIGH,
                    });
                }
            }
        }

        // Clip title label (clipped neatly inside clip rect, guaranteed clear of waveforms)
        if clip_r.w >= 34.0 {
            let lbl_r = UiRect::new(clip_r.x + 8.0, clip_r.y + 1.0, clip_r.w - 16.0, 15.0)
                .intersect(tracks_rect);
            if lbl_r.w > 4.0 && lbl_r.h > 4.0 {
                text.draw_label(ui, lbl_r, &clip.name, TextStyle::ui_bold(10.5, TEXT_PRIMARY));
            }
        }

        // Corner diagonal Intro / Outro transition ramps & draggable handles
        let handle_size = 11.0_f32.min(clip_r.w * 0.25);
        if let Some(intro) = &clip.intro_transition {
            let iw = ((intro.duration * pps) as f32).clamp(10.0, clip_r.w * 0.5);
            overlay.push_line(
                [clip_r.x + 1.0, clip_r.y + clip_r.h - 2.0],
                [clip_r.x + iw, clip_r.y + 2.0],
                1.5,
                theme::hex_alpha(0xffffff, 0.72),
            );
        }
        if let Some(outro) = &clip.outro_transition {
            let ow = ((outro.duration * pps) as f32).clamp(10.0, clip_r.w * 0.5);
            overlay.push_line(
                [clip_r.x + clip_r.w - ow, clip_r.y + 2.0],
                [clip_r.x + clip_r.w - 1.0, clip_r.y + clip_r.h - 2.0],
                1.5,
                theme::hex_alpha(0xffffff, 0.72),
            );
        }
        // Subtle corner transition handle dots on hover/select
        if hovered || selected {
            overlay.push_circle(
                clip_r.x + 6.0,
                clip_r.y + 6.0,
                3.0,
                ACCENT_CRIMSON_BRIGHT,
                [0.0; 4],
                0.0,
            );
            overlay.push_circle(
                clip_r.x + clip_r.w - 6.0,
                clip_r.y + 6.0,
                3.0,
                ACCENT_CRIMSON_BRIGHT,
                [0.0; 4],
                0.0,
            );
        }

        // Keyframe diamonds when Keyframes mode is ON
        if state.show_keyframes {
            if let Some(kfs) = &clip.keyframes {
                for list in kfs.values() {
                    for kf in list {
                        let kx = clip_r.x + (kf.time * pps) as f32;
                        let ky = clip_r.y + clip_r.h - 8.0;
                        if kx >= clip_r.x + 3.0 && kx <= clip_r.x + clip_r.w - 3.0 {
                            overlay.push_circle(kx, ky, 3.2, TRACK_OVERLAY, [0.0; 4], 0.0);
                        }
                    }
                }
            }
        }

        // Clip pointer interactions
        if hovered && input.mouse_pressed && state.active_drag.is_none() {
            clicked_any_clip = true;
            let mx = input.mouse_pos[0];
            let my = input.mouse_pos[1];
            let cursor_t = state.scroll_x_sec + ((mx - tracks_rect.x) as f64 / pps);

            if state.active_tool == TimelineTool::Cut {
                split_request = Some((clip.id.clone(), cursor_t));
            } else {
                // Select clip (Shift adds to multi-selection)
                if input.modifiers.shift {
                    if !selected {
                        state.selected_clip_ids.push(clip.id.clone());
                    }
                } else if !selected {
                    state.select_single_clip(Some(clip.id.clone()));
                }

                let top_corner = my <= clip_r.y + handle_size;
                let left_edge = mx <= clip_r.x + 8.0;
                let right_edge = mx >= clip_r.x + clip_r.w - 8.0;

                if top_corner && mx <= clip_r.x + handle_size + 4.0 {
                    state.active_drag = Some(ActiveDrag::TransitionHandle {
                        clip_id: clip.id.clone(),
                        placement: TransitionPlacement::Intro,
                        initial_manifest: state.manifest.clone(),
                    });
                } else if top_corner && mx >= clip_r.x + clip_r.w - handle_size - 4.0 {
                    state.active_drag = Some(ActiveDrag::TransitionHandle {
                        clip_id: clip.id.clone(),
                        placement: TransitionPlacement::Outro,
                        initial_manifest: state.manifest.clone(),
                    });
                } else if left_edge {
                    state.active_drag = Some(ActiveDrag::TrimClip {
                        clip_id: clip.id.clone(),
                        edge: TrimEdge::Start,
                        initial_manifest: state.manifest.clone(),
                    });
                } else if right_edge {
                    state.active_drag = Some(ActiveDrag::TrimClip {
                        clip_id: clip.id.clone(),
                        edge: TrimEdge::End,
                        initial_manifest: state.manifest.clone(),
                    });
                } else {
                    state.active_drag = Some(ActiveDrag::MoveClips {
                        anchor_mouse_x: mx,
                        initial_manifest: state.manifest.clone(),
                        clip_ids: state.selected_clip_ids.clone(),
                        dragged_clip_kind: clip.kind,
                        initial_start_sec: clip.timeline_start,
                    });
                }
            }
        }
    }

    // Cut tool hover laser indicator
    if state.active_tool == TimelineTool::Cut
        && tracks_rect.contains(input.mouse_pos[0], input.mouse_pos[1])
    {
        overlay.push_line(
            [input.mouse_pos[0], tracks_rect.y],
            [input.mouse_pos[0], tracks_rect.y + tracks_rect.h],
            1.5,
            ACCENT_CRIMSON_BRIGHT,
        );
    }

    if let Some((cid, cut_t)) = split_request {
        let mut next = state.manifest.clone();
        if let Ok(created) = split_at_playhead(&mut next, cut_t, Some(&[cid])) {
            if !created.is_empty() {
                state.commit_manifest(next);
                state.selected_clip_ids = created;
                state.show_toast("Split clip (Cut tool)");
            }
        }
    }

    // Empty timeline click starts marquee box-select
    if !clicked_any_clip
        && tracks_rect.contains(input.mouse_pos[0], input.mouse_pos[1])
        && input.mouse_pressed
        && state.active_drag.is_none()
    {
        state.select_single_clip(None);
        state.active_drag = Some(ActiveDrag::MarqueeSelect {
            origin: input.mouse_pos,
        });
    }

    // Update active pointer-captured timeline drag
    if let Some(drag) = state.active_drag.clone() {
        if input.mouse_down {
            match drag {
                ActiveDrag::MoveClips {
                    anchor_mouse_x,
                    initial_manifest,
                    clip_ids,
                    dragged_clip_kind,
                    initial_start_sec,
                } => {
                    let raw_delta = (input.mouse_pos[0] - anchor_mouse_x) as f64 / pps;
                    let snapped_start =
                        state.snap_time((initial_start_sec + raw_delta).max(0.0), &clip_ids);
                    let delta = snapped_start - initial_start_sec;
                    let target_track = resolve_drag_target_track(
                        &track_rects,
                        input.mouse_pos[1],
                        clip_ids.len(),
                        dragged_clip_kind,
                    );
                    state.preview_move_clips(
                        &initial_manifest,
                        &clip_ids,
                        delta,
                        target_track.as_deref(),
                    );
                }
                ActiveDrag::TrimClip {
                    clip_id,
                    edge,
                    initial_manifest,
                } => {
                    let raw_t = state.scroll_x_sec + ((input.mouse_pos[0] - tracks_rect.x) as f64 / pps);
                    let snapped_t = state.snap_time(raw_t.max(0.0), std::slice::from_ref(&clip_id));
                    state.preview_trim_clip(&initial_manifest, &clip_id, edge, snapped_t);
                }
                ActiveDrag::TransitionHandle {
                    clip_id,
                    placement,
                    initial_manifest,
                } => {
                    if let Some(c) = initial_manifest.clips.iter().find(|c| c.id == clip_id) {
                        let cursor_t =
                            state.scroll_x_sec + ((input.mouse_pos[0] - tracks_rect.x) as f64 / pps);
                        let dur = match placement {
                            TransitionPlacement::Intro => (cursor_t - c.timeline_start).max(0.0),
                            TransitionPlacement::Outro => (c.timeline_end() - cursor_t).max(0.0),
                            TransitionPlacement::Cut => 0.3,
                        };
                        state.preview_transition_handle(&initial_manifest, &clip_id, placement, dur);
                    }
                }
                ActiveDrag::MarqueeSelect { origin } => {
                    let cur = input.mouse_pos;
                    let x0 = origin[0].min(cur[0]);
                    let y0 = origin[1].min(cur[1]);
                    let x1 = origin[0].max(cur[0]);
                    let y1 = origin[1].max(cur[1]);
                    let m_rect = UiRect::new(x0, y0, (x1 - x0).max(1.0), (y1 - y0).max(1.0));
                    state.marquee_rect = Some(m_rect);
                    let t0 = state.scroll_x_sec + ((x0 - tracks_rect.x) as f64 / pps);
                    let t1 = state.scroll_x_sec + ((x1 - tracks_rect.x) as f64 / pps);
                    let hit_tracks: Vec<String> = track_rects
                        .iter()
                        .filter(|(_, _, r)| r.y + r.h >= y0 && r.y <= y1)
                        .map(|(id, _, _)| id.clone())
                        .collect();
                    state.apply_marquee_select(t0.max(0.0), t1.max(0.0), &hit_tracks);
                }
                _ => {}
            }
        }
    }

    // Draw magnetic snap guide line when snapping
    if let Some(snap_t) = state.active_snap_guide {
        let sx = tracks_rect.x + ((snap_t - state.scroll_x_sec) * pps) as f32;
        if sx >= tracks_rect.x && sx <= tracks_rect.x + tracks_rect.w {
            overlay.push_line(
                [sx, tracks_rect.y],
                [sx, tracks_rect.y + tracks_rect.h],
                1.5,
                TRACK_CAPTION,
            );
        }
    }

    // Draw marquee box-selection rectangle
    if let Some(mr) = state.marquee_rect {
        overlay.push_rounded_rect(
            mr,
            theme::hex_alpha(0xe0315a, 0.16),
            3.0,
            ACCENT_CRIMSON_BRIGHT,
            1.0,
        );
    }

    overlay.pop_clip();
    ui.pop_clip();
}

fn render_playhead(
    state: &EditorState,
    ruler: UiRect,
    tracks: UiRect,
    overlay: &mut UiBatchRenderer,
) {
    let pps = state.pixels_per_sec.max(10.0);
    let px = ruler.x + ((state.playhead_sec - state.scroll_x_sec) * pps) as f32;
    if px < ruler.x - 10.0 || px > ruler.x + ruler.w + 10.0 {
        return;
    }

    // Vertical Anakot Surgical Crimson playhead beam
    overlay.push_line(
        [px, ruler.y + 12.0],
        [px, tracks.y + tracks.h],
        1.75,
        ACCENT_CRIMSON,
    );

    // Pentagonal playhead cap at top of ruler
    let head_w = 13.0;
    let top_y = ruler.y + 4.0;
    overlay.push_rounded_rect_radii(
        UiRect::new(px - head_w * 0.5, top_y, head_w, 9.0),
        ACCENT_CRIMSON_BRIGHT,
        [3.0, 3.0, 1.0, 1.0],
        [0.0; 4],
        0.0,
    );
    // Tapered pentagonal point
    for i in 0..5 {
        let t = i as f32 / 4.0;
        let half = (head_w * 0.5) * (1.0 - t);
        let y = top_y + 9.0 + t * 5.0;
        overlay.push_line([px - half, y], [px + half, y], 1.6, ACCENT_CRIMSON_BRIGHT);
    }
}

fn render_stereo_meter(
    state: &EditorState,
    meter: UiRect,
    ui: &mut UiBatchRenderer,
    wf: &mut WaveformRenderer,
    text: &mut TextRenderer,
) {
    ui.push_rect(meter, BG_WINDOW);
    ui.push_line(
        [meter.x + 0.5, meter.y],
        [meter.x + 0.5, meter.y + meter.h],
        1.0,
        BORDER_SUBTLE,
    );

    let bar_r = UiRect::new(meter.x + 6.0, meter.y + 10.0, 13.0, (meter.h - 20.0).max(20.0));
    wf.push_stereo_meter(&StereoMeterDraw {
        rect: bar_r,
        clip_rect: Some(meter),
        left_norm: state.stereo_meter[0],
        right_norm: state.stereo_meter[1],
        left_peak_norm: state.stereo_meter[2],
        right_peak_norm: state.stereo_meter[3],
    });

    // dB scale ticks (0 down to -60 dB)
    let ticks = [0, -6, -12, -18, -24, -36, -48, -60];
    for db in ticks {
        let norm = (1.0 - (-db as f32 / 60.0)).clamp(0.0, 1.0);
        let ty = bar_r.y + (1.0 - norm) * bar_r.h;
        text.draw_label(
            ui,
            UiRect::new(bar_r.x + bar_r.w + 2.0, ty - 6.0, 21.0, 12.0),
            &format!("{db}"),
            TextStyle::mono(8.5, TEXT_MUTED).with_align(TextAlign::Left),
        );
    }
}

/// Resolve the compatible target track during a clip drag:
/// - Multi-clip selection (`selected_count > 1`) preserves each clip's original track (`None`).
/// - Single-clip drag only allows switching to tracks with matching [`TrackKind`].
pub fn resolve_drag_target_track(
    track_rects: &[(String, TrackKind, UiRect)],
    mouse_y: f32,
    selected_count: usize,
    dragged_kind: TrackKind,
) -> Option<String> {
    if selected_count > 1 {
        return None;
    }
    track_rects
        .iter()
        .find(|(_, kind, r)| *kind == dragged_kind && mouse_y >= r.y && mouse_y <= r.y + r.h)
        .map(|(id, _, _)| id.clone())
}

fn choose_ruler_step(pps: f64) -> f64 {
    let target_px = 84.0;
    let raw = target_px / pps.max(1.0);
    const STEPS: [f64; 10] = [0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0];
    for s in STEPS {
        if s >= raw {
            return s;
        }
    }
    120.0
}

fn format_ruler_label(sec: f64) -> String {
    if sec < 60.0 {
        format!("{sec:.1}s")
    } else {
        let mins = (sec / 60.0).floor() as u64;
        let rem = (sec % 60.0).floor() as u64;
        format!("{mins}:{rem:02}")
    }
}
