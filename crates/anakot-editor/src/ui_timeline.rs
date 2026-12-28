//! Bottom Minimalist GPU Timeline (Phase 7A Overhaul):
//! - Adaptive non-clipping far-left icon-only Tool Rail: all 7 tools (Magnet N,
//!   Keyframes, Pointer V, Cut C, Overwrite Alt+O, Block Alt+B, New Track Alt+N)
//!   always visible even at 960×600, with crisp hover tooltips on `overlay`.
//! - Compact Timeline Action Bar (`Split S`, `Duplicate`, `Delete`, `Zoom - / + / Fit`).
//! - Clean non-overlapping V*/A* Track Headers (`[Name] [Vis/Mute] [Lock] [+]`)
//!   with synchronized vertical mouse-wheel scrolling and strict visual +
//!   functional track Lock enforcement.
//! - Smooth zero-overlap `CollisionMode::Block` default edge-clamping drag & trim,
//!   topmost/selected clip hit priority, distinct trim-edge hover highlights,
//!   safe corner transition handles (`clip_w >= 44px`), working `Cut (C)` laser
//!   blade, draggable Horizontal Scrollbar, emerald GPU waveforms, and right-edge
//!   vertical stereo dB meter (`0` to `-60 dB`).

use crate::state::{ActiveDrag, EditorState};
use anakot_core::{
    split_at_playhead, CollisionMode, StripType, TimelineTool, TrackKind, TransitionPlacement,
    TrimEdge,
};
use anakot_gpu::{StereoMeterDraw, UiBatchRenderer, UiRect, WaveformDraw, WaveformRenderer};
use anakot_ui::theme::{
    self, ACCENT_CRIMSON, ACCENT_CRIMSON_BRIGHT, ACCENT_CRIMSON_SOFT, BG_CANVAS, BG_ELEVATED,
    BG_INPUT, BG_INPUT_HOVER, BG_PANEL, BG_WINDOW, BORDER, BORDER_SUBTLE, RADIUS_CLIP, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, TRACK_AUDIO, TRACK_AUDIO_BORDER, TRACK_AUDIO_FILL,
    TRACK_AUDIO_FILL_HOVER, TRACK_AUDIO_HIGH, TRACK_CAPTION, TRACK_CAPTION_FILL, TRACK_OVERLAY,
    TRACK_OVERLAY_BORDER, TRACK_OVERLAY_FILL, TRACK_ROW_GAP, TRACK_ROW_HEIGHT, TRACK_VIDEO,
    TRACK_VIDEO_BORDER, TRACK_VIDEO_FILL, TRACK_VIDEO_FILL_HOVER,
};
use anakot_ui::{
    draw_icon, draw_icon_button, draw_text_button, ButtonTone, HitMap, Icon, InputState,
    StudioLayout, TextAlign, TextRenderer, TextStyle,
};

const MIN_TRANSITION_HANDLE_CLIP_W: f32 = 44.0;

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
        Some(action_bar),
        Some(tool_rail),
        Some(headers_rect),
        Some(ruler_rect),
        Some(tracks_rect),
        Some(hscroll_rect),
        Some(meter_rect),
    ) = (
        layout.timeline,
        layout.timeline_action_bar,
        layout.timeline_tool_rail,
        layout.timeline_headers,
        layout.timeline_ruler,
        layout.timeline_tracks,
        layout.timeline_hscroll,
        layout.stereo_meter,
    )
    else {
        return;
    };

    // Outer timeline background & top divider
    ui.push_rect(tl_rect, BG_PANEL);
    ui.push_line(
        [tl_rect.x, tl_rect.y + 0.5],
        [tl_rect.x + tl_rect.w, tl_rect.y + 0.5],
        1.0,
        BORDER,
    );

    // 1. Far-left adaptive non-clipping vertical Tool Rail (all 7 tools + hover tooltips)
    render_tool_rail(state, tool_rail, ui, overlay, text, hits, input);

    // 2. Compact Timeline Action Bar (Split, Duplicate, Delete, Zoom - / + / Fit)
    render_action_bar(state, action_bar, tracks_rect.w, ui, text, hits, input);

    // 3. Track header corner cell above headers (aligns cleanly with ruler)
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

    // 4. Handle Ctrl+Wheel cursor-anchored zoom & synchronized vertical/horizontal wheel scroll
    // over BOTH `headers_rect` and `tracks_rect` (and `ruler_rect`).
    let over_tracks_or_ruler = tracks_rect.contains(input.mouse_pos[0], input.mouse_pos[1])
        || ruler_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let over_headers = headers_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);

    if (over_tracks_or_ruler || over_headers)
        && (input.wheel_delta[1].abs() > 0.01 || input.wheel_delta[0].abs() > 0.01)
    {
        if over_tracks_or_ruler && input.modifiers.primary() {
            let anchor_x = (input.mouse_pos[0] - tracks_rect.x).max(0.0) as f64;
            let anchor_time = state.scroll_x_sec + anchor_x / state.pixels_per_sec.max(1.0);
            let zoom_factor = if input.wheel_delta[1] > 0.0 {
                1.15
            } else {
                1.0 / 1.15
            };
            state.pixels_per_sec = (state.pixels_per_sec * zoom_factor).clamp(18.0, 420.0);
            state.scroll_x_sec = (anchor_time - anchor_x / state.pixels_per_sec).max(0.0);
        } else if over_tracks_or_ruler
            && (input.modifiers.shift || input.wheel_delta[0].abs() > 0.01)
        {
            let dx = if input.wheel_delta[0].abs() > 0.01 {
                -input.wheel_delta[0]
            } else {
                -input.wheel_delta[1]
            };
            let max_sx = max_timeline_scroll_x(state, tracks_rect.w);
            state.scroll_x_sec = (state.scroll_x_sec
                + (dx as f64 * 40.0) / state.pixels_per_sec.max(1.0))
            .clamp(0.0, max_sx);
        } else {
            let total_rows_h =
                state.manifest.tracks.len() as f32 * (TRACK_ROW_HEIGHT + TRACK_ROW_GAP) + 12.0;
            let max_sy = (total_rows_h - tracks_rect.h).max(0.0);
            state.scroll_y_px = (state.scroll_y_px - input.wheel_delta[1] * 26.0).clamp(0.0, max_sy);
        }
    } else {
        let total_rows_h =
            state.manifest.tracks.len() as f32 * (TRACK_ROW_HEIGHT + TRACK_ROW_GAP) + 12.0;
        let max_sy = (total_rows_h - tracks_rect.h).max(0.0);
        state.scroll_y_px = state.scroll_y_px.clamp(0.0, max_sy);
    }

    // 5. Time Ruler
    render_ruler(state, ruler_rect, ui, text, hits, input);

    // 6. Clean Non-Overlapping Track Headers + Lanes + Clips + Waveforms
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

    // 7. Draggable Horizontal Scrollbar at the bottom of the tracks pane
    render_horizontal_scrollbar(state, hscroll_rect, tracks_rect.w, ui, hits, input);

    // 8. Anakot Surgical Crimson Pentagonal Playhead (drawn on `overlay` above clips & waveforms)
    render_playhead(state, ruler_rect, tracks_rect, overlay);

    // 9. Right-Edge Vertical Stereo dB Meter (0 to -60 dB)
    render_stereo_meter(state, meter_rect, ui, wf, text);
}

fn max_timeline_scroll_x(state: &EditorState, viewport_w: f32) -> f64 {
    let pps = state.pixels_per_sec.max(10.0);
    let visible_sec = (viewport_w.max(60.0) as f64) / pps;
    let total_span = (state.total_duration_sec() + 4.0).max(visible_sec * 1.15);
    (total_span - visible_sec).max(0.0)
}

#[allow(clippy::too_many_arguments)]
fn render_action_bar(
    state: &mut EditorState,
    bar: UiRect,
    tracks_w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) {
    ui.push_rect(bar, BG_WINDOW);
    ui.push_line(
        [bar.x, bar.y + bar.h - 0.5],
        [bar.x + bar.w, bar.y + bar.h - 0.5],
        1.0,
        BORDER_SUBTLE,
    );

    let compact = bar.w < 540.0;
    let bh = 20.0;
    let by = bar.y + (bar.h - bh) * 0.5;
    let mut lx = bar.x + 8.0;

    // Split (S)
    let split_w = if compact { 46.0 } else { 62.0 };
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "timeline:action_split",
        UiRect::new(lx, by, split_w, bh),
        if compact { "Split" } else { "Split S" },
        None,
        ButtonTone::Filled,
        5.0,
        10,
    )
    .clicked
    {
        state.split_at_current_playhead();
    }
    lx += split_w + 5.0;

    // Duplicate (Ctrl+D)
    let dup_w = if compact { 44.0 } else { 66.0 };
    let has_sel = !state.selected_clip_ids.is_empty();
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "timeline:action_duplicate",
        UiRect::new(lx, by, dup_w, bh),
        if compact { "Dup" } else { "Duplicate" },
        None,
        if has_sel {
            ButtonTone::Filled
        } else {
            ButtonTone::Subtle
        },
        5.0,
        10,
    )
    .clicked
    {
        state.duplicate_selected();
    }
    lx += dup_w + 5.0;

    // Delete (Del)
    let del_w = if compact { 42.0 } else { 54.0 };
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "timeline:action_delete",
        UiRect::new(lx, by, del_w, bh),
        if compact { "Del" } else { "Delete" },
        None,
        if has_sel {
            ButtonTone::CrimsonOutline
        } else {
            ButtonTone::Subtle
        },
        5.0,
        10,
    )
    .clicked
    {
        state.delete_selected(false);
    }
    lx += del_w + 8.0;

    // Active collision mode indicator chip (if room allows)
    let mode_label = match state.collision_mode {
        CollisionMode::Block => "Block",
        CollisionMode::Overwrite => "Overwrite",
        CollisionMode::NewTrack => "New Track",
    };
    let right_group_w = if compact { 114.0 } else { 156.0 };
    if bar.x + bar.w - right_group_w - lx > 72.0 {
        let chip_r = UiRect::new(lx, by + 1.0, 66.0, bh - 2.0);
        ui.push_rounded_rect(chip_r, BG_ELEVATED, 5.0, BORDER_SUBTLE, 1.0);
        text.draw_label(
            ui,
            chip_r,
            mode_label,
            TextStyle::ui(10.0, TEXT_SECONDARY).with_align(TextAlign::Center),
        );
    }

    // Right side: Zoom - | Zoom readout | Zoom + | Fit
    let mut rx = bar.x + bar.w - 8.0;
    let fit_w = 34.0;
    rx -= fit_w;
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "timeline:zoom_fit",
        UiRect::new(rx, by, fit_w, bh),
        "Fit",
        None,
        ButtonTone::Filled,
        5.0,
        10,
    )
    .clicked
    {
        state.zoom_timeline_fit(tracks_w);
    }

    rx -= 24.0;
    if draw_icon_button(
        ui,
        hits,
        input,
        "timeline:zoom_in",
        UiRect::new(rx, by, 20.0, bh),
        Icon::Plus,
        ButtonTone::Filled,
        10,
    )
    .clicked
    {
        state.pixels_per_sec = (state.pixels_per_sec * 1.25).clamp(18.0, 420.0);
    }

    if !compact {
        rx -= 46.0;
        text.draw_label(
            ui,
            UiRect::new(rx, by, 44.0, bh),
            &format!("{}%", (state.pixels_per_sec / 86.0 * 100.0).round() as i32),
            TextStyle::mono(10.0, TEXT_SECONDARY).with_align(TextAlign::Center),
        );
    }

    rx -= 24.0;
    if draw_icon_button(
        ui,
        hits,
        input,
        "timeline:zoom_out",
        UiRect::new(rx, by, 20.0, bh),
        Icon::Minus,
        ButtonTone::Filled,
        10,
    )
    .clicked
    {
        state.pixels_per_sec = (state.pixels_per_sec / 1.25).clamp(18.0, 420.0);
        let max_sx = max_timeline_scroll_x(state, tracks_w);
        state.scroll_x_sec = state.scroll_x_sec.clamp(0.0, max_sx);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_tool_rail(
    state: &mut EditorState,
    rail: UiRect,
    ui: &mut UiBatchRenderer,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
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

    // Adaptive sizing guarantees all 7 tools fit cleanly with ZERO clipping even at 960×600!
    let top_pad = 6.0;
    let bot_pad = 6.0;
    let divider_extra = 10.0; // 2 subtle section dividers (5px each)
    let avail_h = (rail.h - top_pad - bot_pad - divider_extra).max(120.0);
    let btn_s = ((avail_h - 18.0) / 7.0).clamp(17.0, 28.0).floor();
    let gap = ((avail_h - btn_s * 7.0) / 6.0).clamp(2.0, 5.0).floor();
    let bx = rail.x + (rail.w - btn_s) * 0.5;
    let mut y = rail.y + top_pad;

    let mut hovered_tooltip: Option<(UiRect, &'static str)> = None;

    // 1. Magnet (N)
    let r1 = UiRect::new(bx, y, btn_s, btn_s);
    let resp1 = draw_icon_button(
        ui,
        hits,
        input,
        "timeline:tool_magnet",
        r1,
        Icon::Magnet,
        if state.magnet_snap {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        10,
    );
    if resp1.hovered {
        hovered_tooltip = Some((r1, "Magnet Snap (N)"));
    }
    if resp1.clicked {
        state.magnet_snap = !state.magnet_snap;
    }
    y += btn_s + gap;

    // 2. Keyframes (Shift+K)
    let r2 = UiRect::new(bx, y, btn_s, btn_s);
    let resp2 = draw_icon_button(
        ui,
        hits,
        input,
        "timeline:tool_keyframes",
        r2,
        Icon::Keyframes,
        if state.show_keyframes {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        10,
    );
    if resp2.hovered {
        hovered_tooltip = Some((r2, "Show Keyframes (Shift+K)"));
    }
    if resp2.clicked {
        state.show_keyframes = !state.show_keyframes;
    }
    y += btn_s + gap + 2.0;

    ui.push_line(
        [rail.x + 8.0, y],
        [rail.x + rail.w - 8.0, y],
        1.0,
        BORDER_SUBTLE,
    );
    y += 3.0;

    // 3. Pointer (V)
    let r3 = UiRect::new(bx, y, btn_s, btn_s);
    let resp3 = draw_icon_button(
        ui,
        hits,
        input,
        "timeline:tool_pointer",
        r3,
        Icon::Pointer,
        if state.active_tool == TimelineTool::Pointer {
            ButtonTone::CrimsonOutline
        } else {
            ButtonTone::Subtle
        },
        10,
    );
    if resp3.hovered {
        hovered_tooltip = Some((r3, "Pointer Tool (V)"));
    }
    if resp3.clicked {
        state.active_tool = TimelineTool::Pointer;
    }
    y += btn_s + gap;

    // 4. Cut (C)
    let r4 = UiRect::new(bx, y, btn_s, btn_s);
    let resp4 = draw_icon_button(
        ui,
        hits,
        input,
        "timeline:tool_cut",
        r4,
        Icon::Cut,
        if state.active_tool == TimelineTool::Cut {
            ButtonTone::CrimsonOutline
        } else {
            ButtonTone::Subtle
        },
        10,
    );
    if resp4.hovered {
        hovered_tooltip = Some((r4, "Cut / Razor (C)"));
    }
    if resp4.clicked {
        state.active_tool = TimelineTool::Cut;
    }
    y += btn_s + gap + 2.0;

    ui.push_line(
        [rail.x + 8.0, y],
        [rail.x + rail.w - 8.0, y],
        1.0,
        BORDER_SUBTLE,
    );
    y += 3.0;

    // 5. Overwrite (Alt+O)
    let r5 = UiRect::new(bx, y, btn_s, btn_s);
    let resp5 = draw_icon_button(
        ui,
        hits,
        input,
        "timeline:mode_overwrite",
        r5,
        Icon::Overwrite,
        if state.collision_mode == CollisionMode::Overwrite {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        10,
    );
    if resp5.hovered {
        hovered_tooltip = Some((r5, "Overwrite Mode (Alt+O)"));
    }
    if resp5.clicked {
        state.collision_mode = CollisionMode::Overwrite;
        state.show_toast("Collision: Overwrite (Alt+O)");
    }
    y += btn_s + gap;

    // 6. Block (Alt+B)
    let r6 = UiRect::new(bx, y, btn_s, btn_s);
    let resp6 = draw_icon_button(
        ui,
        hits,
        input,
        "timeline:mode_block",
        r6,
        Icon::Block,
        if state.collision_mode == CollisionMode::Block {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        10,
    );
    if resp6.hovered {
        hovered_tooltip = Some((r6, "Block Mode — No Overlap (Alt+B)"));
    }
    if resp6.clicked {
        state.collision_mode = CollisionMode::Block;
        state.show_toast("Collision: Block (Alt+B)");
    }
    y += btn_s + gap;

    // 7. New Track (Alt+N)
    let r7 = UiRect::new(bx, y, btn_s, btn_s);
    let resp7 = draw_icon_button(
        ui,
        hits,
        input,
        "timeline:mode_new_track",
        r7,
        Icon::NewTrack,
        if state.collision_mode == CollisionMode::NewTrack {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        10,
    );
    if resp7.hovered {
        hovered_tooltip = Some((r7, "New Track Mode (Alt+N)"));
    }
    if resp7.clicked {
        state.collision_mode = CollisionMode::NewTrack;
        state.show_toast("Collision: New Track (Alt+N)");
    }

    // Crisp hover tooltip pill drawn on `overlay` right next to the tool rail
    if let Some((anchor, label)) = hovered_tooltip {
        let style = TextStyle::ui(11.0, TEXT_PRIMARY);
        let (tw, _) = text.measure_line(label, style);
        let tip_w = (tw + 16.0).clamp(90.0, 220.0);
        let tip_h = 22.0;
        let tip_y = (anchor.y + (anchor.h - tip_h) * 0.5)
            .clamp(rail.y + 4.0, rail.y + rail.h - tip_h - 4.0);
        let tip_r = UiRect::new(rail.x + rail.w + 6.0, tip_y, tip_w, tip_h);
        overlay.push_shadow(tip_r, 6.0, 8.0, theme::hex_alpha(0x000000, 0.55));
        overlay.push_rounded_rect(tip_r, BG_ELEVATED, 6.0, BORDER, 1.0);
        text.draw_label(
            overlay,
            UiRect::new(tip_r.x + 8.0, tip_r.y, tip_r.w - 16.0, tip_r.h),
            label,
            style,
        );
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
    hits.register("timeline:ruler", ruler, 12);
    ui.push_rect(ruler, BG_WINDOW);
    ui.push_line(
        [ruler.x, ruler.y + ruler.h - 0.5],
        [ruler.x + ruler.w, ruler.y + ruler.h - 0.5],
        1.0,
        BORDER_SUBTLE,
    );

    let pps = state.pixels_per_sec.max(10.0);
    let step_sec = choose_ruler_step(pps);
    let first_tick = (state.scroll_x_sec / step_sec).floor() * step_sec;
    let visible_end = state.scroll_x_sec + (ruler.w as f64 / pps) + step_sec;

    ui.push_clip(ruler);
    let mut t = first_tick.max(0.0);
    while t <= visible_end {
        let x = ruler.x + ((t - state.scroll_x_sec) * pps) as f32;
        if x >= ruler.x - 40.0 && x <= ruler.x + ruler.w + 40.0 {
            ui.push_line(
                [x, ruler.y + ruler.h - 7.0],
                [x, ruler.y + ruler.h],
                1.0,
                BORDER,
            );
            text.draw_label(
                ui,
                UiRect::new(x + 3.0, ruler.y + 1.0, 64.0, 14.0),
                &format_ruler_label(t),
                TextStyle::mono(9.5, TEXT_MUTED),
            );
        }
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

    // Build track row Y map + clean non-overlapping track headers
    let mut track_rects: Vec<(String, TrackKind, UiRect)> = Vec::with_capacity(tracks_sorted.len());
    let mut toggle_track_vis: Option<(String, TrackKind)> = None;
    let mut toggle_track_lock: Option<String> = None;
    let mut add_track_kind: Option<TrackKind> = None;
    let mut clicked_track_select: Option<String> = None;

    let pointer_in_headers = headers_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    ui.push_clip(headers_rect);
    for (idx, tr) in tracks_sorted.iter().enumerate() {
        let row_y = tracks_rect.y + 4.0 + idx as f32 * (TRACK_ROW_HEIGHT + TRACK_ROW_GAP)
            - state.scroll_y_px;
        let lane_r = UiRect::new(tracks_rect.x, row_y, tracks_rect.w, TRACK_ROW_HEIGHT);
        track_rects.push((tr.id.clone(), tr.kind, lane_r));

        let hdr_r = UiRect::new(headers_rect.x, row_y, headers_rect.w - 1.0, TRACK_ROW_HEIGHT);
        if hdr_r.y + hdr_r.h < headers_rect.y || hdr_r.y > headers_rect.y + headers_rect.h {
            continue;
        }
        let accent = match tr.kind {
            TrackKind::Video => TRACK_VIDEO,
            TrackKind::Audio => TRACK_AUDIO,
            TrackKind::Caption => TRACK_CAPTION,
            TrackKind::Comment => TRACK_OVERLAY,
        };

        let is_selected_track = state.selected_track_id.as_deref() == Some(tr.id.as_str());
        let hdr_bg = if is_selected_track {
            theme::hex(0x232330)
        } else if tr.locked {
            theme::hex(0x16161e)
        } else {
            theme::hex(0x181820)
        };
        ui.push_rect(hdr_r, hdr_bg);
        ui.push_rect(
            UiRect::new(
                hdr_r.x,
                hdr_r.y + 2.0,
                if is_selected_track { 4.0 } else { 3.0 },
                hdr_r.h - 4.0,
            ),
            if is_selected_track {
                ACCENT_CRIMSON_BRIGHT
            } else {
                accent
            },
        );
        ui.push_line(
            [hdr_r.x, hdr_r.y + hdr_r.h],
            [hdr_r.x + hdr_r.w, hdr_r.y + hdr_r.h],
            1.0,
            BORDER_SUBTLE,
        );

        // Right-aligned non-overlapping icon trio: [Vis/Mute] [Lock] [+]
        let icon_s = 22.0;
        let icon_gap = 4.0;
        let iy = hdr_r.y + (hdr_r.h - icon_s) * 0.5;
        let trio_w = icon_s * 3.0 + icon_gap * 2.0;
        let trio_x = (hdr_r.x + hdr_r.w - trio_w - 6.0).max(hdr_r.x + 42.0);

        // Track name cell strictly bounded left of `trio_x` (zero overlap!)
        let name_hit = UiRect::new(
            hdr_r.x + 5.0,
            hdr_r.y,
            (trio_x - (hdr_r.x + 7.0)).max(24.0),
            hdr_r.h,
        );
        hits.register(format!("track:select:{}", tr.id), name_hit.intersect(headers_rect), 10);
        if pointer_in_headers
            && name_hit.contains(input.mouse_pos[0], input.mouse_pos[1])
            && input.mouse_pressed
        {
            clicked_track_select = Some(tr.id.clone());
        }
        text.draw_label(
            ui,
            UiRect::new(name_hit.x + 4.0, name_hit.y, (name_hit.w - 6.0).max(16.0), name_hit.h),
            &tr.name,
            TextStyle::mono(
                11.5,
                if is_selected_track {
                    TEXT_PRIMARY
                } else if tr.locked {
                    TEXT_MUTED
                } else {
                    accent
                },
            ),
        );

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

        let vis_r = UiRect::new(trio_x, iy, icon_s, icon_s);
        let vis_resp = draw_icon_button(
            ui,
            hits,
            input,
            &format!("track:vis:{}", tr.id),
            vis_r,
            vis_icon,
            if tr.hidden || tr.muted {
                ButtonTone::Subtle
            } else {
                ButtonTone::Filled
            },
            10,
        );
        if pointer_in_headers && vis_resp.clicked {
            toggle_track_vis = Some((tr.id.clone(), tr.kind));
        }

        let lock_r = UiRect::new(trio_x + icon_s + icon_gap, iy, icon_s, icon_s);
        let lock_resp = draw_icon_button(
            ui,
            hits,
            input,
            &format!("track:lock:{}", tr.id),
            lock_r,
            if tr.locked { Icon::Lock } else { Icon::Unlock },
            if tr.locked {
                ButtonTone::CrimsonOutline
            } else {
                ButtonTone::Subtle
            },
            10,
        );
        if pointer_in_headers && lock_resp.clicked {
            toggle_track_lock = Some(tr.id.clone());
        }

        let add_r = UiRect::new(trio_x + (icon_s + icon_gap) * 2.0, iy, icon_s, icon_s);
        let add_resp = draw_icon_button(
            ui,
            hits,
            input,
            &format!("track:add:{}", tr.id),
            add_r,
            Icon::Plus,
            ButtonTone::Subtle,
            10,
        );
        if pointer_in_headers && add_resp.clicked {
            add_track_kind = Some(tr.kind);
        }
    }
    ui.pop_clip();

    if let Some(tid) = clicked_track_select {
        state.select_track(Some(tid));
    }
    if let Some((tid, kind)) = toggle_track_vis {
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
    if let Some(tid) = toggle_track_lock {
        let mut next = state.manifest.clone();
        let mut locked_now = false;
        if let Some(tr) = next.tracks.iter_mut().find(|t| t.id == tid) {
            tr.locked = !tr.locked;
            locked_now = tr.locked;
        }
        state.commit_manifest(next);
        state.show_toast(if locked_now {
            "Track locked"
        } else {
            "Track unlocked"
        });
    }
    if let Some(kind) = add_track_kind {
        state.add_track(kind);
    }

    // Track lane backgrounds + clip rendering & topmost/selected hit-testing
    ui.push_clip(tracks_rect);
    overlay.push_clip(tracks_rect);

    for (tid, _kind, lane_r) in &track_rects {
        let is_locked = state
            .manifest
            .tracks
            .iter()
            .find(|t| t.id == *tid)
            .is_some_and(|t| t.locked);
        ui.push_rect(
            *lane_r,
            if is_locked {
                theme::hex_alpha(0x121218, 0.92)
            } else {
                theme::hex_alpha(0x16161d, 0.85)
            },
        );
        ui.push_line(
            [lane_r.x, lane_r.y + lane_r.h],
            [lane_r.x + lane_r.w, lane_r.y + lane_r.h],
            1.0,
            BORDER_SUBTLE,
        );
    }

    // Order clips so unselected draw first and selected draw last (topmost wins hit-test!)
    let mut ordered_clips = state.manifest.clips.clone();
    ordered_clips.sort_by_key(|c| {
        if state.selected_clip_ids.iter().any(|id| id == &c.id) {
            1u8
        } else {
            0u8
        }
    });

    let pointer_in_tracks = tracks_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let mut visible_clip_entries: Vec<(anakot_core::Clip, UiRect, bool)> = Vec::new();

    for clip in &ordered_clips {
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
        let is_locked = clip.locked == Some(true)
            || state
                .manifest
                .tracks
                .iter()
                .find(|t| t.id == clip.track_id)
                .is_some_and(|t| t.locked);
        let selected = state.selected_clip_ids.iter().any(|id| id == &clip.id);
        let z_order = if selected { 16 } else { 14 };
        hits.register(format!("clip:{}", clip.id), clip_r.intersect(tracks_rect), z_order);

        let hovered = pointer_in_tracks && clip_r.contains(input.mouse_pos[0], input.mouse_pos[1]);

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
        let mut fill = if hovered && !is_locked {
            hover_fill
        } else {
            base_fill
        };
        if is_locked {
            fill = theme::with_alpha(fill, 0.55);
        }
        let border = if ai_pulse > 0.05 {
            theme::lerp_color(base_border, ACCENT_CRIMSON_BRIGHT, ai_pulse)
        } else if selected {
            ACCENT_CRIMSON_BRIGHT
        } else if is_locked {
            BORDER
        } else {
            base_border
        };
        let border_w = if selected || ai_pulse > 0.05 { 2.0 } else { 1.0 };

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
                UiRect::new(
                    clip_r.x + 1.0,
                    clip_r.y + 1.0,
                    (clip_r.w - 2.0).max(2.0),
                    title_strip_h,
                ),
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

        // Clip title label (with small lock badge when track/clip is locked)
        if clip_r.w >= 32.0 {
            let lock_pad = if is_locked { 16.0 } else { 0.0 };
            let lbl_r = UiRect::new(
                clip_r.x + 8.0 + lock_pad,
                clip_r.y + 1.0,
                (clip_r.w - 16.0 - lock_pad).max(4.0),
                15.0,
            )
            .intersect(tracks_rect);
            if is_locked && clip_r.w >= 24.0 {
                draw_icon(
                    ui,
                    Icon::Lock,
                    UiRect::new(clip_r.x + 6.0, clip_r.y + 3.0, 11.0, 11.0),
                    TEXT_MUTED,
                );
            }
            if lbl_r.w > 4.0 && lbl_r.h > 4.0 {
                text.draw_label(
                    ui,
                    lbl_r,
                    &clip.name,
                    TextStyle::ui_bold(10.5, if is_locked { TEXT_SECONDARY } else { TEXT_PRIMARY }),
                );
            }
        }

        // Intro / Outro transition visual ramps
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

        // Safe corner transition handles: ONLY shown & interactive when clip_r.w >= 44px!
        if !is_locked && clip_r.w >= MIN_TRANSITION_HANDLE_CLIP_W && (hovered || selected) {
            overlay.push_circle(
                clip_r.x + 7.0,
                clip_r.y + 6.0,
                3.0,
                ACCENT_CRIMSON_BRIGHT,
                [0.0; 4],
                0.0,
            );
            overlay.push_circle(
                clip_r.x + clip_r.w - 7.0,
                clip_r.y + 6.0,
                3.0,
                ACCENT_CRIMSON_BRIGHT,
                [0.0; 4],
                0.0,
            );
        }

        // Distinct hover highlights on left/right trim edges (unlocked clips in Pointer mode)
        if !is_locked && hovered && state.active_tool == TimelineTool::Pointer {
            let edge_w = 7.0_f32.min(clip_r.w * 0.28);
            let mx = input.mouse_pos[0];
            if mx <= clip_r.x + edge_w {
                overlay.push_rounded_rect(
                    UiRect::new(clip_r.x + 1.0, clip_r.y + 3.0, 3.5, (clip_r.h - 6.0).max(6.0)),
                    TEXT_PRIMARY,
                    2.0,
                    [0.0; 4],
                    0.0,
                );
            } else if mx >= clip_r.x + clip_r.w - edge_w {
                overlay.push_rounded_rect(
                    UiRect::new(
                        clip_r.x + clip_r.w - 4.5,
                        clip_r.y + 3.0,
                        3.5,
                        (clip_r.h - 6.0).max(6.0),
                    ),
                    TEXT_PRIMARY,
                    2.0,
                    [0.0; 4],
                    0.0,
                );
            }
        }

        // Keyframe diamonds on clip when Keyframes mode is ON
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

        visible_clip_entries.push((clip.clone(), clip_r, is_locked));
    }

    // Resolve clip click in REVERSE order so topmost / selected clip ALWAYS wins hit-testing!
    let mut clicked_any_clip = false;
    let mut split_request: Option<(String, f64)> = None;
    if pointer_in_tracks && input.mouse_pressed && state.active_drag.is_none() {
        let mx = input.mouse_pos[0];
        let my = input.mouse_pos[1];
        if let Some((clip, clip_r, is_locked)) = visible_clip_entries
            .iter()
            .rev()
            .find(|(_, r, _)| r.contains(mx, my))
        {
            clicked_any_clip = true;
            let selected = state.selected_clip_ids.iter().any(|id| id == &clip.id);
            let cursor_t = state.scroll_x_sec + ((mx - tracks_rect.x) as f64 / pps);

            if *is_locked {
                // Locked tracks cannot be cut, dragged, trimmed, or modified!
                if !selected {
                    state.select_single_clip(Some(clip.id.clone()));
                }
                state.show_toast("Track is locked — unlock to edit");
            } else if state.active_tool == TimelineTool::Cut {
                split_request = Some((clip.id.clone(), cursor_t));
            } else {
                if input.modifiers.shift {
                    if !selected {
                        state.selected_clip_ids.push(clip.id.clone());
                    }
                } else if !selected {
                    state.select_single_clip(Some(clip.id.clone()));
                }

                let allow_trans_handles = clip_r.w >= MIN_TRANSITION_HANDLE_CLIP_W;
                let handle_size = 11.0_f32;
                let top_corner = my <= clip_r.y + handle_size;
                let trim_zone = 7.0_f32.min(clip_r.w * 0.28);
                let left_edge = mx <= clip_r.x + trim_zone;
                let right_edge = mx >= clip_r.x + clip_r.w - trim_zone;

                if allow_trans_handles && top_corner && mx <= clip_r.x + handle_size + 4.0 {
                    state.active_drag = Some(ActiveDrag::TransitionHandle {
                        clip_id: clip.id.clone(),
                        placement: TransitionPlacement::Intro,
                        initial_manifest: state.manifest.clone(),
                    });
                } else if allow_trans_handles
                    && top_corner
                    && mx >= clip_r.x + clip_r.w - handle_size - 4.0
                {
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
    if state.active_tool == TimelineTool::Cut && pointer_in_tracks {
        overlay.push_line(
            [input.mouse_pos[0], tracks_rect.y],
            [input.mouse_pos[0], tracks_rect.y + tracks_rect.h],
            1.5,
            ACCENT_CRIMSON_BRIGHT,
        );
        draw_icon(
            overlay,
            Icon::Cut,
            UiRect::new(input.mouse_pos[0] + 4.0, tracks_rect.y + 4.0, 12.0, 12.0),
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
    if !clicked_any_clip && pointer_in_tracks && input.mouse_pressed && state.active_drag.is_none() {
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
                    )
                    .filter(|tid| {
                        !state
                            .manifest
                            .tracks
                            .iter()
                            .find(|t| t.id == *tid)
                            .is_some_and(|t| t.locked)
                    });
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
                    let raw_t =
                        state.scroll_x_sec + ((input.mouse_pos[0] - tracks_rect.x) as f64 / pps);
                    let snapped_t = state.snap_time(raw_t.max(0.0), std::slice::from_ref(&clip_id));
                    state.preview_trim_clip(&initial_manifest, &clip_id, edge, snapped_t);
                }
                ActiveDrag::TransitionHandle {
                    clip_id,
                    placement,
                    initial_manifest,
                } => {
                    if let Some(c) = initial_manifest.clips.iter().find(|c| c.id == clip_id) {
                        let cursor_t = state.scroll_x_sec
                            + ((input.mouse_pos[0] - tracks_rect.x) as f64 / pps);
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
            ACCENT_CRIMSON_SOFT,
            3.0,
            ACCENT_CRIMSON_BRIGHT,
            1.0,
        );
    }

    overlay.pop_clip();
    ui.pop_clip();
}

fn render_horizontal_scrollbar(
    state: &mut EditorState,
    bar: UiRect,
    tracks_w: f32,
    ui: &mut UiBatchRenderer,
    hits: &mut HitMap,
    input: &InputState,
) {
    ui.push_rect(bar, BG_WINDOW);
    ui.push_line([bar.x, bar.y + 0.5], [bar.x + bar.w, bar.y + 0.5], 1.0, BORDER_SUBTLE);

    let pps = state.pixels_per_sec.max(10.0);
    let visible_sec = (tracks_w.max(60.0) as f64) / pps;
    let total_span = (state.total_duration_sec() + 4.0).max(visible_sec * 1.15);
    let max_scroll = (total_span - visible_sec).max(0.0);
    state.scroll_x_sec = state.scroll_x_sec.clamp(0.0, max_scroll);

    let track_r = UiRect::new(bar.x + 4.0, bar.y + 2.0, (bar.w - 8.0).max(20.0), (bar.h - 4.0).max(4.0));
    hits.register("timeline:hscroll_track", track_r, 12);
    ui.push_rounded_rect(track_r, BG_CANVAS, 4.0, BORDER_SUBTLE, 1.0);

    let frac_vis = (visible_sec / total_span).clamp(0.10, 1.0) as f32;
    let thumb_w = (track_r.w * frac_vis).clamp(28.0, track_r.w);
    let travel_px = (track_r.w - thumb_w).max(1.0);
    let scroll_frac = if max_scroll > 1e-4 {
        (state.scroll_x_sec / max_scroll).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let thumb_r = UiRect::new(
        track_r.x + travel_px * scroll_frac,
        track_r.y + 1.0,
        thumb_w,
        (track_r.h - 2.0).max(4.0),
    );
    hits.register("timeline:hscroll_thumb", thumb_r, 13);

    let dragging = matches!(state.active_drag, Some(ActiveDrag::TimelineHScroll { .. }));
    let thumb_hov = thumb_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    ui.push_rounded_rect(
        thumb_r,
        if dragging {
            ACCENT_CRIMSON_BRIGHT
        } else if thumb_hov {
            BG_INPUT_HOVER
        } else {
            BG_INPUT
        },
        3.0,
        if dragging || thumb_hov {
            ACCENT_CRIMSON
        } else {
            BORDER
        },
        1.0,
    );

    if input.mouse_pressed && state.active_drag.is_none() {
        let sec_per_px = if max_scroll > 1e-4 {
            max_scroll / (travel_px as f64)
        } else {
            0.0
        };
        if thumb_hov {
            state.active_drag = Some(ActiveDrag::TimelineHScroll {
                start_mouse_x: input.mouse_pos[0],
                initial_scroll_x: state.scroll_x_sec,
                sec_per_px,
            });
        } else if track_r.contains(input.mouse_pos[0], input.mouse_pos[1]) && max_scroll > 1e-4 {
            let target_frac = ((input.mouse_pos[0] - track_r.x - thumb_w * 0.5) / travel_px)
                .clamp(0.0, 1.0) as f64;
            state.scroll_x_sec = target_frac * max_scroll;
            state.active_drag = Some(ActiveDrag::TimelineHScroll {
                start_mouse_x: input.mouse_pos[0],
                initial_scroll_x: state.scroll_x_sec,
                sec_per_px,
            });
        }
    } else if input.mouse_down {
        if let Some(ActiveDrag::TimelineHScroll {
            start_mouse_x,
            initial_scroll_x,
            sec_per_px,
        }) = state.active_drag
        {
            let dx = (input.mouse_pos[0] - start_mouse_x) as f64;
            state.scroll_x_sec = (initial_scroll_x + dx * sec_per_px).clamp(0.0, max_scroll);
        }
    }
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
        [px, ruler.y + 11.0],
        [px, tracks.y + tracks.h],
        1.75,
        ACCENT_CRIMSON,
    );

    // Pentagonal playhead cap at top of ruler
    let head_w = 13.0;
    let top_y = ruler.y + 3.0;
    overlay.push_rounded_rect_radii(
        UiRect::new(px - head_w * 0.5, top_y, head_w, 8.0),
        ACCENT_CRIMSON_BRIGHT,
        [3.0, 3.0, 1.0, 1.0],
        [0.0; 4],
        0.0,
    );
    for i in 0..5 {
        let t = i as f32 / 4.0;
        let half = (head_w * 0.5) * (1.0 - t);
        let y = top_y + 8.0 + t * 5.0;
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

    let bar_r = UiRect::new(
        meter.x + 6.0,
        meter.y + 10.0,
        13.0,
        (meter.h - 20.0).max(20.0),
    );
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
