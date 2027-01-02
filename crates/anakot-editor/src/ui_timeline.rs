//! Bottom Minimalist GPU Timeline (Phase 7A Overhaul):
//! - The adaptive non-clipping Tool Rail (Magnet N, Keyframes, Pointer V, Cut C,
//!   Overwrite Alt+O, Block Alt+B, New Track Alt+N) is rendered on the right edge
//!   of the preview center zone (`ui_preview.rs`), always visible even at 960×600.
//! - Compact Timeline Action Bar (`Split S`, `Duplicate`, `Delete`, `Zoom - / + / Fit`).
//! - Clean non-overlapping V*/A* Track Headers (`[Name] [Vis/Mute] [Lock] [+]`)
//!   with synchronized vertical mouse-wheel scrolling and strict visual +
//!   functional track Lock enforcement.
//! - Smooth zero-overlap `CollisionMode::Block` default edge-clamping drag & trim,
//!   topmost/selected clip hit priority, distinct trim-edge hover highlights,
//!   safe corner transition handles (`clip_w >= 44px`), working `Cut (C)` laser
//!   blade, draggable Horizontal Scrollbar, emerald GPU waveforms, and right-edge
//!   vertical stereo dB meter (`0` to `-60 dB`).

use crate::state::{ActiveDrag, EditorState, TrackAddMenuState};
use anakot_core::{
    split_at_playhead, StripType, TimelineTool, TrackKind, TransitionPlacement, TrimEdge,
};
use anakot_gpu::{StereoMeterDraw, UiBatchRenderer, UiRect, WaveformDraw, WaveformRenderer};
use anakot_ui::theme::{self, TRACK_AE_BLUE_BORDER, TRACK_AE_BLUE_FILL, TRACK_AE_BLUE_HOVER, TRACK_AUDIO, TRACK_AUDIO_BORDER, TRACK_AUDIO_HIGH, TRACK_CAPTION, TRACK_CAPTION_GOLD_BORDER, TRACK_CAPTION_GOLD_FILL, TRACK_CAPTION_GOLD_HOVER, TRACK_EFFECT_BORDER, TRACK_EFFECT_FILL, TRACK_EFFECT_HOVER, TRACK_KEYFRAME_SUBROW_HEIGHT, TRACK_OVERLAY_BORDER, TRACK_OVERLAY_FILL, TRACK_ROW_GAP, TRACK_ROW_HEIGHT};
use anakot_ui::{
    draw_icon, draw_icon_button, draw_popover_frame, draw_popover_row, draw_text_button,
    ButtonTone, HitMap, Icon, InputState, StudioLayout, TextAlign, TextRenderer, TextStyle,
};

const MIN_TRANSITION_HANDLE_CLIP_W: f32 = 44.0;

/// Render and handle the context-aware timeline track `+` popover on `overlay`
/// BEFORE underlying studio panels handle pointer input (zero click-through!).
pub fn render_track_add_menu_popover(
    state: &mut EditorState,
    win: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> bool {
    let Some(menu) = state.track_add_menu.clone() else {
        return false;
    };
    let Some(track) = state
        .manifest
        .tracks
        .iter()
        .find(|t| t.id == menu.track_id)
        .cloned()
    else {
        state.track_add_menu = None;
        return false;
    };

    // Clicking the trigger `+` button a second time toggles the menu closed cleanly.
    if input.mouse_pressed && menu.anchor.contains(input.mouse_pos[0], input.mouse_pos[1]) {
        state.track_add_menu = None;
        return true;
    }

    let row_h = 28.0;
    let hdr_h = 22.0;
    let (primary_rows, add_track_label, widest_row_label) = match track.kind {
        TrackKind::Video => (4usize, "Add Video Track", "Add Video Track"),
        TrackKind::Audio => (2usize, "Add Audio Track", "Voiceover / Text to Speech…"),
        TrackKind::Caption => (3usize, "Add Caption Track", "Add Caption Track"),
        TrackKind::Comment => (0usize, "Add Track", "Unlock Track"),
    };
    let div_h = if primary_rows > 0 { 9.0 } else { 0.0 };
    let header_title = format!("Add to {}", track.name);
    let (hdr_w, _) = text.measure_line(&header_title, TextStyle::ui_bold(10.5, theme::active_theme().text_muted));
    let (row_w, _) = text.measure_line(widest_row_label, TextStyle::ui(11.5, theme::active_theme().text_primary));
    let hdr_needed = hdr_w + if track.locked { 78.0 } else { 24.0 };
    let row_needed = 27.0 + row_w + 22.0;
    let mw = hdr_needed.max(row_needed).clamp(146.0, 226.0);
    let mh = 5.0 + hdr_h + primary_rows as f32 * row_h + div_h + 2.0 * row_h + 5.0;

    let min_x = win.x + 8.0;
    let max_x = (win.x + win.w - mw - 8.0).max(min_x);
    let menu_x = menu.anchor.x.clamp(min_x, max_x);
    // Prefer opening above the bottom timeline `+` button when below would overflow window.
    let mut menu_y = menu.anchor.y - mh - 4.0;
    if menu_y < win.y + 8.0 {
        menu_y = (menu.anchor.y + menu.anchor.h + 4.0).min((win.y + win.h - mh - 8.0).max(win.y + 8.0));
    }
    let menu_r = UiRect::new(menu_x, menu_y, mw, mh);
    hits.register("popover:track_add_menu", menu_r, 55);
    draw_popover_frame(overlay, menu_r);

    // Popover header: track label + optional red Locked badge
    let mut ry = menu_r.y + 5.0;
    text.draw_label(
        overlay,
        UiRect::new(
            menu_r.x + 11.0,
            ry,
            (menu_r.w - if track.locked { 72.0 } else { 20.0 }).max(32.0),
            hdr_h,
        ),
        &header_title,
        TextStyle::ui_bold(10.5, theme::active_theme().text_muted),
    );
    if track.locked {
        let lock_pill = UiRect::new(menu_r.x + menu_r.w - 58.0, ry + 3.0, 50.0, 17.0);
        overlay.push_rounded_rect(
            lock_pill,
            theme::hex_alpha(0xf38ba8, 0.16),
            theme::active_theme().radius_pill,
            theme::hex_alpha(0xf38ba8, 0.55),
            1.0,
        );
        text.draw_label(
            overlay,
            lock_pill,
            "Locked",
            TextStyle::ui_bold(9.5, theme::active_theme().status_err).with_align(TextAlign::Center),
        );
    }
    ry += hdr_h;

    let mut consumed = false;
    match track.kind {
        TrackKind::Video => {
            let r_imp = UiRect::new(menu_r.x + 5.0, ry, menu_r.w - 10.0, row_h);
            if draw_popover_row(
                overlay,
                text,
                hits,
                input,
                "timeline:add_menu:import_media",
                r_imp,
                "Import Media…",
                Some(Icon::Video),
                None,
                false,
                60,
            )
            .clicked
            {
                state.track_add_menu = None;
                state.begin_track_media_import(&track.id, TrackKind::Video);
                return true;
            }
            ry += row_h;

            let r_txt = UiRect::new(menu_r.x + 5.0, ry, menu_r.w - 10.0, row_h);
            if draw_popover_row(
                overlay,
                text,
                hits,
                input,
                "timeline:add_menu:text",
                r_txt,
                "Text",
                Some(Icon::TextLayer),
                None,
                false,
                60,
            )
            .clicked
            {
                state.track_add_menu = None;
                state.add_text_layer_on_track(&track.id);
                return true;
            }
            ry += row_h;

            let r_shp = UiRect::new(menu_r.x + 5.0, ry, menu_r.w - 10.0, row_h);
            if draw_popover_row(
                overlay,
                text,
                hits,
                input,
                "timeline:add_menu:shape",
                r_shp,
                "Shape",
                Some(Icon::Shapes),
                None,
                false,
                60,
            )
            .clicked
            {
                state.track_add_menu = None;
                state.add_shape_layer_on_track(&track.id);
                return true;
            }
            ry += row_h;

            let r_paint = UiRect::new(menu_r.x + 5.0, ry, menu_r.w - 10.0, row_h);
            if draw_popover_row(
                overlay,
                text,
                hits,
                input,
                "timeline:add_menu:paint",
                r_paint,
                "Paint",
                Some(Icon::Palette),
                None,
                false,
                60,
            )
            .clicked
            {
                state.track_add_menu = None;
                state.add_paint_layer_on_track(&track.id);
                return true;
            }
            ry += row_h;
        }
        TrackKind::Audio => {
            let r_aud = UiRect::new(menu_r.x + 5.0, ry, menu_r.w - 10.0, row_h);
            if draw_popover_row(
                overlay,
                text,
                hits,
                input,
                "timeline:add_menu:import_audio",
                r_aud,
                "Import Audio…",
                Some(Icon::Volume),
                None,
                false,
                60,
            )
            .clicked
            {
                state.track_add_menu = None;
                state.begin_track_media_import(&track.id, TrackKind::Audio);
                return true;
            }
            ry += row_h;

            let r_vo = UiRect::new(menu_r.x + 5.0, ry, menu_r.w - 10.0, row_h);
            if draw_popover_row(
                overlay,
                text,
                hits,
                input,
                "timeline:add_menu:voiceover",
                r_vo,
                "Voiceover / Text to Speech…",
                Some(Icon::Mic),
                None,
                false,
                60,
            )
            .clicked
            {
                state.track_add_menu = None;
                state.begin_track_voiceover(&track.id);
                return true;
            }
            ry += row_h;
        }
        TrackKind::Caption => {
            let r_txt = UiRect::new(menu_r.x + 5.0, ry, menu_r.w - 10.0, row_h);
            if draw_popover_row(
                overlay,
                text,
                hits,
                input,
                "timeline:add_menu:text",
                r_txt,
                "Text",
                Some(Icon::TextLayer),
                None,
                false,
                60,
            )
            .clicked
            {
                state.track_add_menu = None;
                state.add_text_layer_on_track(&track.id);
                return true;
            }
            ry += row_h;

            let r_shp = UiRect::new(menu_r.x + 5.0, ry, menu_r.w - 10.0, row_h);
            if draw_popover_row(
                overlay,
                text,
                hits,
                input,
                "timeline:add_menu:shape",
                r_shp,
                "Shape",
                Some(Icon::Shapes),
                None,
                false,
                60,
            )
            .clicked
            {
                state.track_add_menu = None;
                state.add_shape_layer_on_track(&track.id);
                return true;
            }
            ry += row_h;

            let r_paint = UiRect::new(menu_r.x + 5.0, ry, menu_r.w - 10.0, row_h);
            if draw_popover_row(
                overlay,
                text,
                hits,
                input,
                "timeline:add_menu:paint",
                r_paint,
                "Paint",
                Some(Icon::Palette),
                None,
                false,
                60,
            )
            .clicked
            {
                state.track_add_menu = None;
                state.add_paint_layer_on_track(&track.id);
                return true;
            }
            ry += row_h;
        }
        TrackKind::Comment => {}
    }

    if primary_rows > 0 {
        let div_y = ry + 4.5;
        overlay.push_line(
            [menu_r.x + 10.0, div_y],
            [menu_r.x + menu_r.w - 10.0, div_y],
            1.0,
            theme::active_theme().border_subtle,
        );
        ry += 9.0;
    }

    let r_lock = UiRect::new(menu_r.x + 5.0, ry, menu_r.w - 10.0, row_h);
    if draw_popover_row(
        overlay,
        text,
        hits,
        input,
        "timeline:add_menu:lock_track",
        r_lock,
        if track.locked {
            "Unlock Track"
        } else {
            "Lock Track"
        },
        Some(if track.locked { Icon::Unlock } else { Icon::Lock }),
        None,
        track.locked,
        60,
    )
    .clicked
    {
        state.track_add_menu = None;
        let mut next = state.manifest.clone();
        let mut locked_now = false;
        if let Some(tr) = next.tracks.iter_mut().find(|t| t.id == track.id) {
            tr.locked = !tr.locked;
            locked_now = tr.locked;
        }
        state.commit_manifest(next);
        state.show_toast(if locked_now {
            "Track locked"
        } else {
            "Track unlocked"
        });
        return true;
    }
    ry += row_h;

    let r_add_tr = UiRect::new(menu_r.x + 5.0, ry, menu_r.w - 10.0, row_h);
    if draw_popover_row(
        overlay,
        text,
        hits,
        input,
        "timeline:add_menu:add_track",
        r_add_tr,
        add_track_label,
        Some(Icon::Plus),
        None,
        false,
        60,
    )
    .clicked
    {
        state.track_add_menu = None;
        state.add_track(track.kind);
        consumed = true;
    }

    if input.mouse_pressed && !consumed {
        state.track_add_menu = None;
        consumed = true;
    }

    consumed || (input.mouse_pressed && menu_r.contains(input.mouse_pos[0], input.mouse_pos[1]))
}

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
        Some(headers_rect),
        Some(ruler_rect),
        Some(tracks_rect),
        Some(hscroll_rect),
        Some(meter_rect),
    ) = (
        layout.timeline,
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
    ui.push_rect(tl_rect, theme::active_theme().bg_panel);
    ui.push_line(
        [tl_rect.x, tl_rect.y + 0.5],
        [tl_rect.x + tl_rect.w, tl_rect.y + 0.5],
        1.0,
        theme::active_theme().border,
    );

    // 1. Track header corner cell above track headers (aligns cleanly with ruler)
    // Houses compact zoom controls (- 100% + Fit) with zero separate action-bar clutter.
    let corner_r = UiRect::new(headers_rect.x, ruler_rect.y, headers_rect.w, ruler_rect.h);
    ui.push_rect(corner_r, theme::active_theme().bg_window);
    ui.push_line(
        [corner_r.x, corner_r.y + corner_r.h - 0.5],
        [corner_r.x + corner_r.w, corner_r.y + corner_r.h - 0.5],
        1.0,
        theme::active_theme().border_subtle,
    );
    ui.push_line(
        [corner_r.x + corner_r.w - 0.5, corner_r.y],
        [corner_r.x + corner_r.w - 0.5, headers_rect.y + headers_rect.h],
        1.0,
        theme::active_theme().border_subtle,
    );
    state.last_timeline_tracks_width = tracks_rect.w.max(60.0);
    render_ruler_corner_zoom(state, corner_r, tracks_rect.w, ui, text, hits, input);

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
            let scroll_speed = state.timeline_scroll_speed_factor();
            state.scroll_x_sec = (state.scroll_x_sec
                + (dx as f64 * 40.0 * scroll_speed) / state.pixels_per_sec.max(1.0))
            .clamp(0.0, max_sx);
        } else {
            let total_rows_h = compute_total_timeline_rows_height(state);
            let max_sy = (total_rows_h - tracks_rect.h).max(0.0);
            state.scroll_y_px = (state.scroll_y_px - input.wheel_delta[1] * 26.0).clamp(0.0, max_sy);
        }
    } else {
        let total_rows_h = compute_total_timeline_rows_height(state);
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

    // 8. Anakot Surgical Accent Pentagonal Playhead (drawn on `overlay` above clips & waveforms)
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

/// Compact zoom strip tucked inside the top-left ruler corner above track headers.
#[allow(clippy::too_many_arguments)]
fn render_ruler_corner_zoom(
    state: &mut EditorState,
    corner: UiRect,
    tracks_w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) {
    let bh = (corner.h - 4.0).clamp(16.0, 20.0);
    let by = corner.y + (corner.h - bh) * 0.5;
    let mut rx = corner.x + corner.w - 6.0;

    let fit_w = 30.0;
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
        ButtonTone::Subtle,
        4.0,
        10,
    )
    .clicked
    {
        state.zoom_timeline_fit(tracks_w);
    }

    rx -= 20.0;
    if draw_icon_button(
        ui,
        text,
        hits,
        input,
        "timeline:zoom_in",
        UiRect::new(rx, by, 18.0, bh),
        Icon::Plus,
        ButtonTone::Subtle,
        10,
    )
    .clicked
    {
        state.pixels_per_sec = (state.pixels_per_sec * 1.25).clamp(18.0, 420.0);
    }

    let show_pct = corner.w >= 140.0;
    if show_pct {
        rx -= 38.0;
        text.draw_label(
            ui,
            UiRect::new(rx, by, 36.0, bh),
            &format!("{}%", (state.pixels_per_sec / 86.0 * 100.0).round() as i32),
            TextStyle::mono(9.5, theme::active_theme().text_muted).with_align(TextAlign::Center),
        );
    }

    rx -= 20.0;
    if draw_icon_button(
        ui,
        text,
        hits,
        input,
        "timeline:zoom_out",
        UiRect::new(rx, by, 18.0, bh),
        Icon::Minus,
        ButtonTone::Subtle,
        10,
    )
    .clicked
    {
        state.pixels_per_sec = (state.pixels_per_sec / 1.25).clamp(18.0, 420.0);
        let max_sx = max_timeline_scroll_x(state, tracks_w);
        state.scroll_x_sec = state.scroll_x_sec.clamp(0.0, max_sx);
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
    ui.push_rect(ruler, theme::active_theme().bg_window);
    ui.push_line(
        [ruler.x, ruler.y + ruler.h - 0.5],
        [ruler.x + ruler.w, ruler.y + ruler.h - 0.5],
        1.0,
        theme::active_theme().border_subtle,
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
                theme::active_theme().border,
            );
            text.draw_label(
                ui,
                UiRect::new(x + 3.0, ruler.y + 1.0, 64.0, 14.0),
                &format_ruler_label(t),
                TextStyle::mono(9.5, theme::active_theme().text_muted),
            );
        }
        let mid_x = x + (step_sec * 0.5 * pps) as f32;
        if mid_x >= ruler.x && mid_x <= ruler.x + ruler.w {
            ui.push_line(
                [mid_x, ruler.y + ruler.h - 4.0],
                [mid_x, ruler.y + ruler.h],
                1.0,
                theme::active_theme().border_subtle,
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
    ui.push_rect(tracks_rect, theme::active_theme().bg_canvas);
    ui.push_rect(headers_rect, theme::active_theme().bg_panel);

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
                theme::with_alpha(theme::active_theme().border_subtle, 0.6),
            );
        }
        gt += step_sec;
    }
    ui.pop_clip();

    // Build track row Y map + clean non-overlapping After Effects-style track headers
    // (including expandable keyframe property sub-rows right beneath each track!)
    let mut track_rects: Vec<(String, TrackKind, UiRect)> = Vec::with_capacity(tracks_sorted.len());
    let mut kf_subrow_layout: Vec<(KeyframeTrackRow, UiRect)> = Vec::new();
    let mut toggle_track_vis: Option<(String, TrackKind)> = None;
    let mut toggle_track_expand: Option<String> = None;
    let mut open_add_menu: Option<TrackAddMenuState> = None;
    let mut kind_action: Option<(String, TrackKind)> = None;
    let mut clicked_track_select: Option<String> = None;
    let mut jump_kf_time: Option<(String, f64)> = None;

    let pointer_in_headers = headers_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let mut cursor_y = tracks_rect.y + 4.0 - state.scroll_y_px;
    ui.push_clip(headers_rect);
    for tr in &tracks_sorted {
        let row_y = cursor_y;
        let lane_r = UiRect::new(tracks_rect.x, row_y, tracks_rect.w, TRACK_ROW_HEIGHT);
        track_rects.push((tr.id.clone(), tr.kind, lane_r));
        cursor_y += TRACK_ROW_HEIGHT + TRACK_ROW_GAP;

        let subrows = collect_track_keyframe_rows(state, &tr.id);
        let has_kfs = !subrows.is_empty();
        let is_expanded = has_kfs && state.is_track_keyframes_expanded(&tr.id);

        let hdr_r = UiRect::new(headers_rect.x, row_y, headers_rect.w - 1.0, TRACK_ROW_HEIGHT);
        let hdr_visible = hdr_r.y + hdr_r.h >= headers_rect.y && hdr_r.y <= headers_rect.y + headers_rect.h;
        if hdr_visible {
            let pill_fill = match tr.kind {
                TrackKind::Video => {
                    if tr.locked {
                        theme::hex(0x274775)
                    } else {
                        theme::hex(0x3584e4)
                    }
                }
                TrackKind::Audio => {
                    if tr.locked {
                        theme::hex(0x235938)
                    } else {
                        theme::hex(0x2d8a4e)
                    }
                }
                TrackKind::Caption => TRACK_CAPTION_GOLD_FILL,
                TrackKind::Comment => TRACK_OVERLAY_FILL,
            };

            let is_selected_track = state.selected_track_id.as_deref() == Some(tr.id.as_str());
            let th = theme::active_theme();
            let hdr_bg = if is_selected_track {
                th.bg_timeline_track_hdr_hover
            } else if tr.locked {
                th.bg_timeline_subrow
            } else {
                th.bg_timeline_track_hdr
            };
            ui.push_rect(hdr_r, hdr_bg);
            ui.push_line(
                [hdr_r.x, hdr_r.y + hdr_r.h],
                [hdr_r.x + hdr_r.w, hdr_r.y + hdr_r.h],
                1.0,
                theme::active_theme().border_subtle,
            );

            // Clean Shrimply-style track header:
            // [Colored Track Pill (V2/V1/A1/A2)] [Vis/Mute Pill] [+] [Video/Mic Icon]
            let pill_w = 40.0_f32.min((hdr_r.w * 0.28).max(32.0));
            let pill_r = UiRect::new(hdr_r.x, hdr_r.y + 1.0, pill_w, hdr_r.h - 2.0);
            // Flush-left edge with smoothly rounded right corners
            ui.push_rounded_rect(
                pill_r,
                pill_fill,
                7.0,
                if is_selected_track {
                    theme::hex(0xffffff)
                } else {
                    [0.0; 4]
                },
                if is_selected_track { 1.25 } else { 0.0 },
            );
            ui.push_rect(UiRect::new(pill_r.x, pill_r.y, 7.0, pill_r.h), pill_fill);

            hits.register(
                format!("track:select:{}", tr.id),
                pill_r.intersect(headers_rect),
                10,
            );
            if pointer_in_headers
                && pill_r.contains(input.mouse_pos[0], input.mouse_pos[1])
                && input.mouse_pressed
            {
                if has_kfs && input.double_clicked {
                    toggle_track_expand = Some(tr.id.clone());
                } else {
                    clicked_track_select = Some(tr.id.clone());
                }
            }
            text.draw_label(
                ui,
                pill_r,
                &tr.name,
                TextStyle::ui_bold(
                    12.0,
                    if tr.locked {
                        theme::active_theme().text_secondary
                    } else {
                        theme::hex(0xffffff)
                    },
                )
                .with_align(TextAlign::Center),
            );
            if tr.locked {
                draw_icon(
                    ui,
                    text,
                    Icon::Lock,
                    UiRect::new(pill_r.x + pill_r.w - 11.0, pill_r.y + 2.0, 9.0, 9.0),
                    theme::hex(0xf9e2af),
                );
            } else if has_kfs {
                let chev_r = UiRect::new(pill_r.x + pill_r.w - 11.0, pill_r.y + pill_r.h - 11.0, 9.0, 9.0);
                hits.register(format!("track:kf_expand:{}", tr.id), chev_r, 11);
                draw_icon(
                    ui,
                    text,
                    if is_expanded {
                        Icon::ChevronDown
                    } else {
                        Icon::ChevronRight
                    },
                    chev_r,
                    theme::hex(0xffffff),
                );
                if pointer_in_headers
                    && chev_r.contains(input.mouse_pos[0], input.mouse_pos[1])
                    && input.mouse_pressed
                {
                    toggle_track_expand = Some(tr.id.clone());
                    clicked_track_select = None;
                }
            }

            // Three evenly spaced controls to the right of the colored pill
            let controls_x = pill_r.x + pill_r.w + 8.0;
            let controls_w = (hdr_r.x + hdr_r.w - controls_x - 6.0).max(66.0);
            let btn_s = 28.0_f32.min((controls_w / 3.2).max(20.0));
            let gap = ((controls_w - btn_s * 3.0) * 0.5).clamp(2.0, 12.0);
            let by = hdr_r.y + (hdr_r.h - btn_s) * 0.5;

            // 1. Visibility / Mute rounded pill button
            let vis_icon = match tr.kind {
                TrackKind::Audio => {
                    if tr.muted {
                        Icon::VolumeMute
                    } else {
                        Icon::Volume
                    }
                }
                TrackKind::Caption => {
                    if tr.hidden {
                        Icon::EyeOff
                    } else {
                        Icon::Caption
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
            let vis_r = UiRect::new(controls_x, by, btn_s, btn_s);
            let vis_resp = draw_icon_button(
                ui,
                text,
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

            // 2. Context-aware `+` Add popover trigger
            let add_r = UiRect::new(controls_x + btn_s + gap, by, btn_s, btn_s);
            let add_menu_open_here = state
                .track_add_menu
                .as_ref()
                .is_some_and(|m| m.track_id == tr.id);
            if add_menu_open_here {
                if let Some(m) = state.track_add_menu.as_mut() {
                    m.anchor = add_r;
                }
            }
            let add_resp = draw_icon_button(
                ui,
                text,
                hits,
                input,
                &format!("track:add:{}", tr.id),
                add_r,
                Icon::Plus,
                if add_menu_open_here {
                    ButtonTone::AccentOutline
                } else {
                    ButtonTone::Subtle
                },
                10,
            );
            if pointer_in_headers && add_resp.clicked {
                open_add_menu = Some(TrackAddMenuState {
                    track_id: tr.id.clone(),
                    anchor: add_r,
                });
            }

            // 3. Right track-kind icon button (Video -> Import Media, Audio -> Voiceover, Caption -> Text)
            let kind_icon = match tr.kind {
                TrackKind::Audio => Icon::Mic,
                TrackKind::Caption => Icon::TextLayer,
                _ => Icon::Video,
            };
            let kind_r = UiRect::new(controls_x + (btn_s + gap) * 2.0, by, btn_s, btn_s);
            let kind_resp = draw_icon_button(
                ui,
                text,
                hits,
                input,
                &format!("track:kind_action:{}", tr.id),
                kind_r,
                kind_icon,
                ButtonTone::Subtle,
                10,
            );
            if pointer_in_headers && kind_resp.clicked {
                kind_action = Some((tr.id.clone(), tr.kind));
            }
        }

        // Expanded After Effects keyframe property sub-rows right underneath this track
        if is_expanded {
            for srow in subrows {
                let sub_y = cursor_y;
                let sub_lane_r =
                    UiRect::new(tracks_rect.x, sub_y, tracks_rect.w, TRACK_KEYFRAME_SUBROW_HEIGHT);
                let sub_hdr_r = UiRect::new(
                    headers_rect.x,
                    sub_y,
                    headers_rect.w - 1.0,
                    TRACK_KEYFRAME_SUBROW_HEIGHT,
                );
                if sub_hdr_r.y + sub_hdr_r.h >= headers_rect.y
                    && sub_hdr_r.y <= headers_rect.y + headers_rect.h
                {
                    ui.push_rect(sub_hdr_r, theme::active_theme().bg_timeline_subrow);
                    ui.push_line(
                        [sub_hdr_r.x, sub_hdr_r.y + sub_hdr_r.h],
                        [sub_hdr_r.x + sub_hdr_r.w, sub_hdr_r.y + sub_hdr_r.h],
                        1.0,
                        theme::active_theme().border_subtle,
                    );
                    // Clear mini stopwatch icon beside property name
                    draw_icon(
                        ui,
                        text,
                        Icon::Stopwatch,
                        UiRect::new(sub_hdr_r.x + 14.0, sub_hdr_r.y + 5.0, 12.0, 12.0),
                        theme::active_theme().accent_hover,
                    );
                    text.draw_label(
                        ui,
                        UiRect::new(
                            sub_hdr_r.x + 30.0,
                            sub_hdr_r.y,
                            (sub_hdr_r.w - 58.0).max(40.0),
                            sub_hdr_r.h,
                        ),
                        &srow.label,
                        TextStyle::ui(10.0, theme::active_theme().text_secondary),
                    );
                    // Jump-to-first-keyframe diamond chip
                    let chip_r = UiRect::new(sub_hdr_r.x + sub_hdr_r.w - 22.0, sub_hdr_r.y + 3.0, 16.0, 16.0);
                    hits.register(
                        format!("timeline:kf_row_jump:{}:{}", srow.clip_id, srow.property_path),
                        chip_r,
                        10,
                    );
                    let hov = pointer_in_headers && chip_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
                    draw_ae_diamond(
                        ui,
                        chip_r.x + chip_r.w * 0.5,
                        chip_r.y + chip_r.h * 0.5,
                        4.0,
                        if hov { theme::active_theme().accent_hover } else { theme::active_theme().accent },
                        theme::active_theme().text_primary,
                        0.8,
                    );
                    if hov && input.mouse_pressed {
                        if let Some(first_kf) = srow.keyframes.first() {
                            jump_kf_time = Some((srow.clip_id.clone(), srow.clip_start + first_kf.time));
                        }
                    }
                }
                kf_subrow_layout.push((srow, sub_lane_r));
                cursor_y += TRACK_KEYFRAME_SUBROW_HEIGHT;
            }
        }
    }
    ui.pop_clip();

    if let Some(tid) = clicked_track_select {
        state.select_track(Some(tid));
    }
    if let Some(tid) = toggle_track_expand {
        state.toggle_track_keyframes_expanded(&tid);
    }
    if let Some((cid, target_t)) = jump_kf_time {
        state.select_single_clip(Some(cid));
        state.user_scrub_to(target_t.max(0.0));
    }
    if let Some((tid, kind)) = kind_action {
        match kind {
            TrackKind::Audio => {
                state.begin_track_voiceover(&tid);
            }
            TrackKind::Caption => {
                state.add_text_layer_on_track(&tid);
            }
            _ => {
                state.begin_track_media_import(&tid, TrackKind::Video);
            }
        }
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
    if let Some(menu) = open_add_menu {
        state.track_add_menu = Some(menu);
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
                theme::active_theme().bg_timeline_lane_even
            } else {
                theme::active_theme().bg_timeline_lane_odd
            },
        );
        ui.push_line(
            [lane_r.x, lane_r.y + lane_r.h],
            [lane_r.x + lane_r.w, lane_r.y + lane_r.h],
            1.0,
            theme::active_theme().border_subtle,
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
            TrackKind::Audio => (
                theme::hex(0x284e34),
                theme::hex(0x326141),
                TRACK_AUDIO_BORDER,
            ),
            TrackKind::Caption => (
                TRACK_CAPTION_GOLD_FILL,
                TRACK_CAPTION_GOLD_HOVER,
                TRACK_CAPTION_GOLD_BORDER,
            ),
            TrackKind::Comment => (TRACK_OVERLAY_FILL, TRACK_OVERLAY_FILL, TRACK_OVERLAY_BORDER),
            TrackKind::Video => match clip.strip_type {
                Some(
                    StripType::Effect
                    | StripType::Adjustment
                    | StripType::Color
                    | StripType::Background
                    | StripType::Movie,
                ) => (
                    TRACK_EFFECT_FILL,
                    TRACK_EFFECT_HOVER,
                    TRACK_EFFECT_BORDER,
                ),
                None if clip.source_path.is_some() && clip.motion_scene.is_none() => (
                    TRACK_EFFECT_FILL,
                    TRACK_EFFECT_HOVER,
                    TRACK_EFFECT_BORDER,
                ),
                _ => (
                    TRACK_AE_BLUE_FILL,
                    TRACK_AE_BLUE_HOVER,
                    TRACK_AE_BLUE_BORDER,
                ),
            },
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
            theme::lerp_color(base_border, theme::active_theme().accent_hover, ai_pulse)
        } else if selected {
            theme::active_theme().accent_hover
        } else if is_locked {
            theme::active_theme().border
        } else {
            base_border
        };
        let border_w = if selected || ai_pulse > 0.05 { 1.75 } else { 1.0 };

        if ai_pulse > 0.05 {
            ui.push_shadow(
                clip_r,
                theme::active_theme().radius_clip,
                8.0,
                theme::with_alpha(theme::active_theme().accent_hover, ai_pulse * 0.65),
            );
        }

        ui.push_rounded_rect(clip_r, fill, theme::active_theme().radius_clip, border, border_w);

        // Crisp DAW-style dense vertical-bar GPU waveform strictly inside Audio clips
        // (matching ui_verify.jpg — video clips stay clean without blocky green bars).
        if clip.kind == TrackKind::Audio {
            let title_strip_h = 15.0_f32.min(clip_r.h * 0.42);
            if let Some(peaks) = &clip.waveform_peaks {
                if !peaks.is_empty() {
                    let wf_y = clip_r.y + title_strip_h + 1.0;
                    let wf_h = (clip_r.y + clip_r.h - wf_y - 2.5).max(8.0);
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

        // Translucent diagonal Fade-In / Transition Ramp Triangles drawn UNDERNEATH icon & label
        // so the crisp white clip type icon & title pop cleanly (matching reference image 4!)
        let intro_dur = clip
            .intro_transition
            .as_ref()
            .map(|t| t.duration)
            .or(clip.fade_in)
            .unwrap_or(0.0);
        if intro_dur > 0.02 {
            let iw = ((intro_dur * pps) as f32).clamp(12.0, clip_r.w * 0.55);
            draw_transition_ramp_triangle(ui, clip_r, iw, true);
        }
        let outro_dur = clip
            .outro_transition
            .as_ref()
            .map(|t| t.duration)
            .or(clip.fade_out)
            .unwrap_or(0.0);
        if outro_dur > 0.02 {
            let ow = ((outro_dur * pps) as f32).clamp(12.0, clip_r.w * 0.55);
            draw_transition_ramp_triangle(ui, clip_r, ow, false);
        }

        // Crisp After Effects clip type icon (Video, Image, A Text, Palette Effect, Shapes, Folder)
        let type_icon = clip_type_icon(clip);
        let icon_pad = if clip.kind == TrackKind::Audio {
            0.0
        } else if clip_r.w >= 22.0 {
            let ic_size = 13.5;
            let ix = clip_r.x + if is_locked { 18.0 } else { 7.0 };
            let iy = clip_r.y + (clip_r.h - ic_size) * 0.5;
            if clip_r.y + clip_r.h > tracks_rect.y && clip_r.y < tracks_rect.y + tracks_rect.h {
                draw_icon(
                    ui,
                    text,
                    type_icon,
                    UiRect::new(ix, iy, ic_size, ic_size),
                    if is_locked { theme::active_theme().text_secondary } else { theme::hex_alpha(0xffffff, 0.96) },
                );
            }
            ic_size + 5.0
        } else {
            0.0
        };

        // Clip title label (with small lock badge when track/clip is locked)
        if clip_r.w >= 38.0 {
            let lock_pad = if is_locked { 14.0 } else { 0.0 };
            let lbl_r = UiRect::new(
                clip_r.x + 8.0 + lock_pad + icon_pad,
                clip_r.y + if clip.kind == TrackKind::Audio { 1.0 } else { 3.0 },
                (clip_r.w - 16.0 - lock_pad - icon_pad).max(4.0),
                if clip.kind == TrackKind::Audio { 15.0 } else { (clip_r.h - 6.0).min(18.0) },
            )
            .intersect(tracks_rect);
            if is_locked && clip_r.w >= 24.0 {
                draw_icon(
                    ui,
                    text,
                    Icon::Lock,
                    UiRect::new(clip_r.x + 5.0, clip_r.y + 3.0, 11.0, 11.0),
                    theme::active_theme().text_muted,
                );
            }
            if lbl_r.w > 4.0 && lbl_r.h > 4.0 {
                text.draw_label(
                    ui,
                    lbl_r,
                    &clip.name,
                    TextStyle::ui_bold(
                        10.5,
                        if is_locked {
                            theme::with_alpha(theme::contrast_text_on(base_fill), 0.72)
                        } else if clip.kind == TrackKind::Caption {
                            theme::hex(0x11111b)
                        } else {
                            theme::contrast_text_on(base_fill)
                        },
                    ),
                );
            }
        }

        // Safe corner transition handles: ONLY shown & interactive when clip_r.w >= 44px!
        if !is_locked && clip_r.w >= MIN_TRANSITION_HANDLE_CLIP_W && (hovered || selected) {
            overlay.push_circle(
                clip_r.x + 7.0,
                clip_r.y + 6.0,
                3.0,
                theme::active_theme().accent_hover,
                [0.0; 4],
                0.0,
            );
            overlay.push_circle(
                clip_r.x + clip_r.w - 7.0,
                clip_r.y + 6.0,
                3.0,
                theme::active_theme().accent_hover,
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
                    theme::active_theme().text_primary,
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
                    theme::active_theme().text_primary,
                    2.0,
                    [0.0; 4],
                    0.0,
                );
            }
        }

        // True rotated After Effects diamond keyframes along bottom edge of clip bar
        let has_any_kfs = clip
            .keyframes
            .as_ref()
            .is_some_and(|m| m.values().any(|v| !v.is_empty()))
            || clip
                .visual_modifiers
                .iter()
                .any(|m| m.keyframes.values().any(|v| !v.is_empty()))
            || clip
                .audio_modifiers
                .iter()
                .any(|m| m.keyframes.values().any(|v| !v.is_empty()));
        if state.show_keyframes || (selected && has_any_kfs) {
            if let Some(kfs) = &clip.keyframes {
                for list in kfs.values() {
                    for kf in list {
                        let kx = clip_r.x + (kf.time * pps) as f32;
                        let ky = clip_r.y + clip_r.h - 7.0;
                        if kx >= clip_r.x + 3.0 && kx <= clip_r.x + clip_r.w - 3.0 {
                            draw_ae_diamond(
                                overlay,
                                kx,
                                ky,
                                4.0,
                                TRACK_CAPTION_GOLD_BORDER,
                                theme::hex(0x11111b),
                                0.9,
                            );
                        }
                    }
                }
            }
            for vm in &clip.visual_modifiers {
                for list in vm.keyframes.values() {
                    for kf in list {
                        let kx = clip_r.x + (kf.time * pps) as f32;
                        let ky = clip_r.y + clip_r.h - 7.0;
                        if kx >= clip_r.x + 3.0 && kx <= clip_r.x + clip_r.w - 3.0 {
                            draw_ae_diamond(
                                overlay,
                                kx,
                                ky,
                                4.0,
                                theme::active_theme().accent_hover,
                                theme::hex(0x11111b),
                                0.9,
                            );
                        }
                    }
                }
            }
        }

        visible_clip_entries.push((clip.clone(), clip_r, is_locked));
    }

    // After Effects-style expandable keyframe property sub-lanes & draggable diamonds!
    let mut clicked_kf_diamond = false;
    for (srow, sub_r) in &kf_subrow_layout {
        if sub_r.y + sub_r.h < tracks_rect.y || sub_r.y > tracks_rect.y + tracks_rect.h {
            continue;
        }
        ui.push_rect(*sub_r, theme::active_theme().bg_timeline_subrow);
        ui.push_line(
            [sub_r.x, sub_r.y + sub_r.h],
            [sub_r.x + sub_r.w, sub_r.y + sub_r.h],
            1.0,
            theme::active_theme().border_subtle,
        );
        // Span bar showing the parent clip's duration inside the sub-lane
        let cx0 = tracks_rect.x + ((srow.clip_start - state.scroll_x_sec) * pps) as f32;
        let cw = (srow.clip_duration * pps) as f32;
        let span_r = UiRect::new(cx0, sub_r.y + 3.0, cw.max(6.0), sub_r.h - 6.0);
        ui.push_rounded_rect(
            span_r,
            theme::with_alpha(theme::active_theme().accent, 0.12),
            3.0,
            theme::with_alpha(theme::active_theme().accent, 0.28),
            1.0,
        );

        let mid_y = sub_r.y + sub_r.h * 0.5;
        for kf in &srow.keyframes {
            let kx = tracks_rect.x + ((srow.clip_start + kf.time - state.scroll_x_sec) * pps) as f32;
            if kx < tracks_rect.x - 10.0 || kx > tracks_rect.x + tracks_rect.w + 10.0 {
                continue;
            }
            let hit_r = UiRect::new(kx - 7.0, mid_y - 7.0, 14.0, 14.0);
            hits.register(
                format!("timeline:kf:{}:{}:{}", srow.clip_id, srow.property_path, kf.id),
                hit_r.intersect(tracks_rect),
                20,
            );
            let hov = pointer_in_tracks && hit_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
            let on_playhead = (state.playhead_sec - (srow.clip_start + kf.time)).abs() < 0.04;
            draw_ae_diamond(
                overlay,
                kx,
                mid_y,
                if hov || on_playhead { 5.4 } else { 4.4 },
                if on_playhead {
                    TRACK_CAPTION_GOLD_BORDER
                } else if hov {
                    theme::active_theme().accent_hover
                } else {
                    theme::active_theme().accent
                },
                theme::hex(0x11111b),
                1.0,
            );
            if hov && input.mouse_pressed && state.active_drag.is_none() {
                clicked_kf_diamond = true;
                state.select_single_clip(Some(srow.clip_id.clone()));
                state.user_scrub_to((srow.clip_start + kf.time).max(0.0));
                state.active_drag = Some(ActiveDrag::MoveKeyframe {
                    clip_id: srow.clip_id.clone(),
                    property_path: srow.property_path.clone(),
                    keyframe_id: kf.id.clone(),
                    initial_manifest: state.manifest.clone(),
                });
            }
        }
    }

    // Resolve clip click in REVERSE order so topmost / selected clip ALWAYS wins hit-testing!
    let mut clicked_any_clip = clicked_kf_diamond;
    let mut split_request: Option<(String, f64)> = None;
    if !clicked_kf_diamond && pointer_in_tracks && input.mouse_pressed && state.active_drag.is_none() {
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
                let mut toggled_off = false;
                if input.modifiers.shift {
                    if !selected {
                        state.selected_clip_ids.push(clip.id.clone());
                    } else if state.selected_clip_ids.len() > 1 {
                        state.selected_clip_ids.retain(|id| id != &clip.id);
                        toggled_off = true;
                    }
                } else if !selected {
                    state.select_single_clip(Some(clip.id.clone()));
                }
                if !toggled_off {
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
                        let is_text = clip.text.is_some()
                            || clip.strip_type == Some(StripType::Text)
                            || clip.kind == TrackKind::Caption;
                        state.active_drag = Some(ActiveDrag::MoveClips {
                            anchor_mouse_x: mx,
                            initial_manifest: state.manifest.clone(),
                            clip_ids: state.selected_clip_ids.clone(),
                            dragged_clip_kind: clip.kind,
                            dragged_is_text: is_text,
                            initial_start_sec: clip.timeline_start,
                            initial_duration_sec: clip.duration,
                        });
                    }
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
            theme::active_theme().accent_hover,
        );
        draw_icon(
            overlay,
            text,
            Icon::Cut,
            UiRect::new(input.mouse_pos[0] + 4.0, tracks_rect.y + 4.0, 12.0, 12.0),
            theme::active_theme().accent_hover,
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

    // Empty timeline click starts marquee box-select (only in Pointer mode!)
    if !clicked_any_clip
        && pointer_in_tracks
        && input.mouse_pressed
        && state.active_drag.is_none()
        && state.active_tool == TimelineTool::Pointer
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
                    dragged_is_text,
                    initial_start_sec,
                    initial_duration_sec,
                } => {
                    let raw_delta = (input.mouse_pos[0] - anchor_mouse_x) as f64 / pps;
                    let snapped_start = state.snap_clip_range(
                        (initial_start_sec + raw_delta).max(0.0),
                        initial_duration_sec,
                        &clip_ids,
                    );
                    let delta = snapped_start - initial_start_sec;
                    let target_track = resolve_drag_target_track_for_clip(
                        &track_rects,
                        input.mouse_pos[1],
                        clip_ids.len(),
                        dragged_clip_kind,
                        dragged_is_text,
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
                ActiveDrag::MoveKeyframe {
                    clip_id,
                    property_path,
                    keyframe_id,
                    initial_manifest,
                } => {
                    let raw_t = state.scroll_x_sec + ((input.mouse_pos[0] - tracks_rect.x) as f64 / pps);
                    let mut next = initial_manifest.clone();
                    if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip_id) {
                        let local_t = (raw_t - c.timeline_start).clamp(0.0, c.duration);
                        if let Some(rest) = property_path.strip_prefix("modifier.") {
                            if let Some((mid, pkey)) = rest.split_once('.') {
                                if let Some(vm) = c.visual_modifiers.iter_mut().find(|m| m.id == mid) {
                                    if let Some(list) = vm.keyframes.get_mut(pkey) {
                                        if let Some(kf) = list.iter_mut().find(|k| k.id == keyframe_id) {
                                            kf.time = local_t;
                                        }
                                        list.sort_by(|a, b| a.time.total_cmp(&b.time));
                                    }
                                } else if let Some(am) = c.audio_modifiers.iter_mut().find(|m| m.id == mid) {
                                    if let Some(list) = am.keyframes.get_mut(pkey) {
                                        if let Some(kf) = list.iter_mut().find(|k| k.id == keyframe_id) {
                                            kf.time = local_t;
                                        }
                                        list.sort_by(|a, b| a.time.total_cmp(&b.time));
                                    }
                                }
                            }
                        } else if let Some(list) = c.keyframes.as_mut().and_then(|m| m.get_mut(&property_path)) {
                            if let Some(kf) = list.iter_mut().find(|k| k.id == keyframe_id) {
                                kf.time = local_t;
                            }
                            list.sort_by(|a, b| a.time.total_cmp(&b.time));
                        }
                        state.playhead_sec = (c.timeline_start + local_t).max(0.0);
                    }
                    state.manifest = next;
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
            theme::active_theme().accent_soft,
            3.0,
            theme::active_theme().accent_hover,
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
    ui.push_rect(bar, theme::active_theme().bg_window);
    ui.push_line([bar.x, bar.y + 0.5], [bar.x + bar.w, bar.y + 0.5], 1.0, theme::active_theme().border_subtle);

    let pps = state.pixels_per_sec.max(10.0);
    let visible_sec = (tracks_w.max(60.0) as f64) / pps;
    let total_span = (state.total_duration_sec() + 4.0).max(visible_sec * 1.15);
    let max_scroll = (total_span - visible_sec).max(0.0);
    state.scroll_x_sec = state.scroll_x_sec.clamp(0.0, max_scroll);

    let track_r = UiRect::new(bar.x + 4.0, bar.y + 2.0, (bar.w - 8.0).max(20.0), (bar.h - 4.0).max(4.0));
    hits.register("timeline:hscroll_track", track_r, 12);
    ui.push_rounded_rect(track_r, theme::active_theme().bg_canvas, 4.0, theme::active_theme().border_subtle, 1.0);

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
            theme::active_theme().accent_hover
        } else if thumb_hov {
            theme::active_theme().bg_input_hover
        } else {
            theme::active_theme().bg_input
        },
        3.0,
        if dragging || thumb_hov {
            theme::active_theme().accent
        } else {
            theme::active_theme().border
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

    // Vertical Anakot Surgical Accent playhead beam
    overlay.push_line(
        [px, ruler.y + 11.0],
        [px, tracks.y + tracks.h],
        1.75,
        theme::active_theme().accent,
    );

    // Pentagonal playhead cap at top of ruler
    let head_w = 13.0;
    let top_y = ruler.y + 3.0;
    overlay.push_rounded_rect_radii(
        UiRect::new(px - head_w * 0.5, top_y, head_w, 8.0),
        theme::active_theme().accent_hover,
        [3.0, 3.0, 1.0, 1.0],
        [0.0; 4],
        0.0,
    );
    for i in 0..5 {
        let t = i as f32 / 4.0;
        let half = (head_w * 0.5) * (1.0 - t);
        let y = top_y + 8.0 + t * 5.0;
        overlay.push_line([px - half, y], [px + half, y], 1.6, theme::active_theme().accent_hover);
    }
}

fn render_stereo_meter(
    state: &EditorState,
    meter: UiRect,
    ui: &mut UiBatchRenderer,
    wf: &mut WaveformRenderer,
    text: &mut TextRenderer,
) {
    ui.push_rect(meter, theme::active_theme().bg_window);
    ui.push_line(
        [meter.x + 0.5, meter.y],
        [meter.x + 0.5, meter.y + meter.h],
        1.0,
        theme::active_theme().border_subtle,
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
            TextStyle::mono(8.5, theme::active_theme().text_muted).with_align(TextAlign::Left),
        );
    }
}

/// Resolve the compatible target track during a clip drag:
/// - Multi-clip selection (`selected_count > 1`) preserves each clip's original track (`None`).
/// - Single-clip drag only allows switching to tracks with matching [`TrackKind`].
#[cfg(test)]
pub fn resolve_drag_target_track(
    track_rects: &[(String, TrackKind, UiRect)],
    mouse_y: f32,
    selected_count: usize,
    dragged_kind: TrackKind,
) -> Option<String> {
    resolve_drag_target_track_for_clip(track_rects, mouse_y, selected_count, dragged_kind, false)
}

/// Resolve the compatible target track during a clip drag, allowing text clips
/// to move smoothly between `Video` and `Caption` tracks while keeping video
/// and audio strictly separated.
pub fn resolve_drag_target_track_for_clip(
    track_rects: &[(String, TrackKind, UiRect)],
    mouse_y: f32,
    selected_count: usize,
    dragged_kind: TrackKind,
    is_text: bool,
) -> Option<String> {
    if selected_count > 1 {
        return None;
    }
    track_rects
        .iter()
        .find(|(_, kind, r)| {
            let compat = if is_text {
                matches!(*kind, TrackKind::Video | TrackKind::Caption)
            } else {
                *kind == dragged_kind
            };
            compat && mouse_y >= r.y && mouse_y <= r.y + r.h
        })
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

#[derive(Debug, Clone)]
struct KeyframeTrackRow {
    clip_id: String,
    clip_start: f64,
    clip_duration: f64,
    property_path: String,
    label: String,
    keyframes: Vec<anakot_core::Keyframe>,
}

fn collect_track_keyframe_rows(state: &EditorState, track_id: &str) -> Vec<KeyframeTrackRow> {
    let mut rows = Vec::new();
    for clip in &state.manifest.clips {
        if clip.track_id != track_id {
            continue;
        }
        if let Some(kfs) = &clip.keyframes {
            for (path, list) in kfs {
                if !list.is_empty() {
                    rows.push(KeyframeTrackRow {
                        clip_id: clip.id.clone(),
                        clip_start: clip.timeline_start,
                        clip_duration: clip.duration,
                        property_path: path.clone(),
                        label: friendly_kf_label(path),
                        keyframes: list.clone(),
                    });
                }
            }
        }
        for vm in &clip.visual_modifiers {
            for (pkey, list) in &vm.keyframes {
                if !list.is_empty() {
                    rows.push(KeyframeTrackRow {
                        clip_id: clip.id.clone(),
                        clip_start: clip.timeline_start,
                        clip_duration: clip.duration,
                        property_path: format!("modifier.{}.{pkey}", vm.id),
                        label: format!("{} · {}", vm.effect.label(), pkey),
                        keyframes: list.clone(),
                    });
                }
            }
        }
        for am in &clip.audio_modifiers {
            for (pkey, list) in &am.keyframes {
                if !list.is_empty() {
                    rows.push(KeyframeTrackRow {
                        clip_id: clip.id.clone(),
                        clip_start: clip.timeline_start,
                        clip_duration: clip.duration,
                        property_path: format!("modifier.{}.{pkey}", am.id),
                        label: format!("{} · {}", am.effect.label(), pkey),
                        keyframes: list.clone(),
                    });
                }
            }
        }
    }
    rows
}

fn compute_total_timeline_rows_height(state: &EditorState) -> f32 {
    let mut h = 12.0_f32;
    for tr in &state.manifest.tracks {
        h += TRACK_ROW_HEIGHT + TRACK_ROW_GAP;
        if state.is_track_keyframes_expanded(&tr.id) {
            let sub_count = collect_track_keyframe_rows(state, &tr.id).len();
            h += sub_count as f32 * TRACK_KEYFRAME_SUBROW_HEIGHT;
        }
    }
    h
}

fn friendly_kf_label(path: &str) -> String {
    match path {
        "transform.x" => "Position X".to_string(),
        "transform.y" => "Position Y".to_string(),
        "transform.originX" | "transform.anchorX" => "Anchor X".to_string(),
        "transform.originY" | "transform.anchorY" => "Anchor Y".to_string(),
        "transform.scale" | "transform.scaleX" => "Scale X".to_string(),
        "transform.scaleY" => "Scale Y".to_string(),
        "transform.shearX" => "Shear X".to_string(),
        "transform.shearY" => "Shear Y".to_string(),
        "transform.rotation" => "Rotation".to_string(),
        "transform.opacity" => "Opacity".to_string(),
        "volume" => "Volume".to_string(),
        "pan" => "Pan".to_string(),
        other => other.to_string(),
    }
}

fn clip_type_icon(clip: &anakot_core::Clip) -> Icon {
    match clip.kind {
        TrackKind::Audio => Icon::Volume,
        TrackKind::Caption => Icon::TextLayer,
        TrackKind::Comment => Icon::Info,
        TrackKind::Video => match clip.strip_type {
            Some(StripType::Text) => Icon::TextLayer,
            Some(StripType::Shape) => Icon::Shapes,
            Some(StripType::Paint) => Icon::Palette,
            Some(StripType::Background) => Icon::Wallpaper,
            Some(StripType::Image) => Icon::Image,
            Some(StripType::Effect | StripType::Adjustment | StripType::Color) => Icon::Wallpaper,
            Some(StripType::Motion) => Icon::Shapes,
            Some(StripType::Meta) => Icon::Folder,
            _ if clip.background.is_some() => Icon::Wallpaper,
            _ if clip.shape.is_some() => Icon::Shapes,
            _ => Icon::Video,
        },
    }
}

/// Crisp rotated diamond keyframe (`◆`) matching After Effects.
fn draw_ae_diamond(
    ui: &mut UiBatchRenderer,
    cx: f32,
    cy: f32,
    half: f32,
    fill: [f32; 4],
    border: [f32; 4],
    stroke: f32,
) {
    // Stacked horizontal fill slices for a razor-sharp filled diamond
    let steps = (half * 2.0).ceil().max(4.0) as i32;
    for i in 0..=steps {
        let t = (i as f32 / steps as f32) * 2.0 - 1.0; // -1..1
        let span = half * (1.0 - t.abs());
        let y = cy + t * half;
        if span > 0.25 {
            ui.push_line([cx - span, y], [cx + span, y], 1.35, fill);
        }
    }
    if stroke > 0.1 {
        let top = [cx, cy - half];
        let right = [cx + half, cy];
        let bottom = [cx, cy + half];
        let left = [cx - half, cy];
        ui.push_line(top, right, stroke, border);
        ui.push_line(right, bottom, stroke, border);
        ui.push_line(bottom, left, stroke, border);
        ui.push_line(left, top, stroke, border);
    }
}

/// Translucent diagonal fade/transition ramp triangle anchored at the top-left (intro)
/// or top-right (outro) corner of a clip, matching reference image 4.
fn draw_transition_ramp_triangle(
    overlay: &mut UiBatchRenderer,
    clip_r: UiRect,
    ramp_w: f32,
    is_intro: bool,
) {
    let x0 = if is_intro {
        clip_r.x + 1.0
    } else {
        clip_r.x + clip_r.w - ramp_w - 1.0
    };
    let y0 = clip_r.y + 1.0;
    let h = (clip_r.h - 2.0).max(4.0);
    let slices = (h / 1.5).ceil().clamp(4.0, 28.0) as i32;
    let fill_col = theme::hex_alpha(0xcbe2ff, 0.24);
    for i in 0..slices {
        let frac = i as f32 / slices as f32; // 0 (top) -> 1 (bottom)
        let y = y0 + frac * h;
        let span = ramp_w * (1.0 - frac);
        if span > 0.5 {
            if is_intro {
                overlay.push_line([x0, y], [x0 + span, y], 1.8, fill_col);
            } else {
                overlay.push_line([x0 + ramp_w - span, y], [x0 + ramp_w, y], 1.8, fill_col);
            }
        }
    }
    // Crisp bright diagonal hypotenuse & corner highlight
    let edge_col = theme::hex_alpha(0xffffff, 0.65);
    if is_intro {
        overlay.push_line([x0, y0 + h], [x0 + ramp_w, y0], 1.35, edge_col);
        overlay.push_line([x0, y0], [x0 + ramp_w, y0], 1.0, theme::hex_alpha(0xffffff, 0.45));
    } else {
        overlay.push_line([x0, y0], [x0 + ramp_w, y0 + h], 1.35, edge_col);
        overlay.push_line([x0, y0], [x0 + ramp_w, y0], 1.0, theme::hex_alpha(0xffffff, 0.45));
    }
}
