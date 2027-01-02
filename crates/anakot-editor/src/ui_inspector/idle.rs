#![allow(clippy::too_many_arguments)]
//! Idle Inspector tabs: Project settings, Project Info, and Performance telemetry.

use super::*;

pub(super) fn render_project_tab(
    state: &mut EditorState,
    x: f32,
    mut y: f32,
    w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    let row_h = 30.0;
    let row_gap = 10.0;

    let name_res = draw_pill_input_row(
        ui,
        text,
        hits,
        input,
        "inspector:project_name",
        UiRect::new(x, y, w, row_h),
        "Name",
        &mut state.project_name_edit,
        false,
        state.time_sec,
        6,
    );
    if name_res.cancelled {
        state.project_name_edit.set_text(&state.manifest.name);
    } else if name_res.submitted {
        commit_blurred_inspector_field(state, "inspector:project_name");
    }
    y += row_h + row_gap;

    // FPS dropdown pill row
    let label_w = (w * 0.36).clamp(74.0, 108.0);
    text.draw_label(
        ui,
        UiRect::new(x, y, label_w - 6.0, row_h),
        "FPS",
        TextStyle::ui(12.0, theme::active_theme().text_secondary),
    );
    let fps_rect = UiRect::new(x + label_w, y, (w - label_w).max(60.0), row_h);
    hits.register("inspector:fps_dropdown", fps_rect, 6);
    let fps_hov = fps_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    ui.push_rounded_rect(
        fps_rect,
        if fps_hov || state.show_fps_dropdown {
            theme::active_theme().bg_input_hover
        } else {
            theme::active_theme().bg_input
        },
        theme::active_theme().radius_control,
        if state.show_fps_dropdown {
            theme::active_theme().accent
        } else {
            theme::active_theme().border_subtle
        },
        1.0,
    );
    text.draw_label(
        ui,
        UiRect::new(fps_rect.x + 10.0, fps_rect.y, fps_rect.w - 30.0, fps_rect.h),
        &format!("{}", state.manifest.fps.round() as i32),
        TextStyle::ui_bold(12.5, theme::active_theme().text_primary),
    );
    draw_icon(
        ui,
        text,
        Icon::ChevronDown,
        UiRect::new(fps_rect.x + fps_rect.w - 22.0, fps_rect.y + 8.0, 14.0, 14.0),
        theme::active_theme().text_secondary,
    );
    if fps_hov && input.mouse_pressed {
        state.show_fps_dropdown = !state.show_fps_dropdown;
    }
    y += row_h + row_gap;

    let w_res = draw_pill_input_row(
        ui,
        text,
        hits,
        input,
        "inspector:canvas_w",
        UiRect::new(x, y, w, row_h),
        "Canvas Width",
        &mut state.width_edit,
        true,
        state.time_sec,
        6,
    );
    if w_res.cancelled {
        state.width_edit.set_text(format!("{}", state.manifest.width));
    } else if w_res.submitted {
        commit_blurred_inspector_field(state, "inspector:canvas_w");
    }
    y += row_h + row_gap;

    let h_res = draw_pill_input_row(
        ui,
        text,
        hits,
        input,
        "inspector:canvas_h",
        UiRect::new(x, y, w, row_h),
        "Canvas Height",
        &mut state.height_edit,
        true,
        state.time_sec,
        6,
    );
    if h_res.cancelled {
        state.height_edit.set_text(format!("{}", state.manifest.height));
    } else if h_res.submitted {
        commit_blurred_inspector_field(state, "inspector:canvas_h");
    }
    y += row_h + 18.0;

    text.draw_label(
        ui,
        UiRect::new(x, y, w, 18.0),
        "Canvas Presets",
        TextStyle::ui(11.0, theme::active_theme().text_muted),
    );
    y += 22.0;

    let presets = [
        ("16:9", 1920u32, 1080u32),
        ("9:16", 1080u32, 1920u32),
        ("1:1", 1080u32, 1080u32),
    ];
    let gap = 6.0;
    let pw = (w - gap * 2.0) / 3.0;
    for (idx, &(label, rw, rh)) in presets.iter().enumerate() {
        let active = state.manifest.width == rw && state.manifest.height == rh;
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            &format!("inspector:preset:{idx}"),
            UiRect::new(x + idx as f32 * (pw + gap), y, pw, 26.0),
            label,
            None,
            if active {
                ButtonTone::AccentOutline
            } else {
                ButtonTone::Filled
            },
            theme::active_theme().radius_control,
            6,
        )
        .clicked
        {
            let mut next = state.manifest.clone();
            next.width = rw;
            next.height = rh;
            state.commit_manifest(next);
        }
    }
    y + 38.0
}

pub(super) fn render_info_tab(
    state: &EditorState,
    x: f32,
    mut y: f32,
    w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
) -> f32 {
    let rows = [
        ("Project ID", state.manifest.id.clone()),
        (
            "Resolution",
            format!(
                "{} × {} @ {}fps",
                state.manifest.width,
                state.manifest.height,
                state.manifest.fps.round() as i32
            ),
        ),
        ("Duration", state.format_timecode(state.total_duration_sec())),
        ("Tracks", format!("{} lanes", state.manifest.tracks.len())),
        ("Clips", format!("{} clips", state.manifest.clips.len())),
        (
            "Motion Scenes",
            format!("{} JSON scenes", state.motion_scenes.len()),
        ),
        (
            "Follow AI",
            if state.follow_ai {
                "Active (auto-preview)".to_string()
            } else if state.follow_ai_paused_by_user {
                "Paused by manual scrub".to_string()
            } else {
                "Off".to_string()
            },
        ),
        (
            "Undo Stack",
            format!(
                "{} undo · {} redo",
                state.history.undo_len(),
                state.history.redo_len()
            ),
        ),
    ];

    for (label, value) in rows {
        let row_r = UiRect::new(x, y, w, 26.0);
        ui.push_rounded_rect(row_r, theme::active_theme().bg_card, 6.0, theme::active_theme().border_subtle, 1.0);
        text.draw_label(
            ui,
            UiRect::new(row_r.x + 8.0, row_r.y, 92.0, row_r.h),
            label,
            TextStyle::ui(11.5, theme::active_theme().text_muted),
        );
        text.draw_label(
            ui,
            UiRect::new(row_r.x + 102.0, row_r.y, (row_r.w - 110.0).max(20.0), row_r.h),
            &value,
            TextStyle::mono(11.5, theme::active_theme().text_primary).with_align(TextAlign::Right),
        );
        y += 30.0;
    }
    y + 8.0
}

pub(super) fn render_performance_tab(
    state: &EditorState,
    x: f32,
    mut y: f32,
    w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
) -> f32 {
    // Top live telemetry card (FPS + Frame Time ms + budget bar)
    let card_r = UiRect::new(x, y, w, 74.0);
    ui.push_rounded_rect(card_r, theme::active_theme().bg_card, theme::active_theme().radius_control, theme::active_theme().border_subtle, 1.0);
    draw_icon(
        ui,
        text,
        Icon::Activity,
        UiRect::new(card_r.x + 10.0, card_r.y + 10.0, 15.0, 15.0),
        theme::active_theme().accent_hover,
    );
    text.draw_label(
        ui,
        UiRect::new(card_r.x + 30.0, card_r.y + 8.0, card_r.w - 108.0, 18.0),
        "Live GPU Studio Telemetry",
        TextStyle::ui_bold(11.5, theme::active_theme().text_primary),
    );
    let fps_col = if state.live_fps >= 50.0 {
        theme::active_theme().status_ok
    } else if state.live_fps >= 28.0 {
        theme::active_theme().status_warn
    } else {
        theme::active_theme().status_err
    };
    draw_badge(
        ui,
        text,
        UiRect::new(card_r.x + card_r.w - 72.0, card_r.y + 7.0, 62.0, 20.0),
        &format!("{} FPS", state.live_fps.round() as i32),
        theme::with_alpha(fps_col, 0.16),
        fps_col,
        fps_col,
    );

    text.draw_label(
        ui,
        UiRect::new(card_r.x + 10.0, card_r.y + 32.0, card_r.w - 20.0, 16.0),
        &format!(
            "Frame time: {:.2} ms  (budget 16.67 ms @ 60Hz)",
            state.frame_time_ms
        ),
        TextStyle::mono(10.5, theme::active_theme().text_secondary),
    );
    let bar_r = UiRect::new(card_r.x + 10.0, card_r.y + 54.0, card_r.w - 20.0, 8.0);
    ui.push_rounded_rect(bar_r, theme::active_theme().bg_input, 4.0, theme::active_theme().border_subtle, 1.0);
    let budget_frac = (state.frame_time_ms / 16.67).clamp(0.05, 1.0);
    ui.push_rounded_rect(
        UiRect::new(bar_r.x, bar_r.y, (bar_r.w * budget_frac).max(6.0), bar_r.h),
        fps_col,
        4.0,
        [0.0; 4],
        0.0,
    );
    y += 84.0;

    let enabled_vmods: usize = state
        .manifest
        .clips
        .iter()
        .map(|c| c.visual_modifiers.iter().filter(|m| m.enabled).count())
        .sum();
    let enabled_amods: usize = state
        .manifest
        .clips
        .iter()
        .map(|c| c.audio_modifiers.iter().filter(|m| m.enabled).count())
        .sum();

    let metrics = [
        ("UI Primitives", format!("{}", state.last_draw_primitives)),
        ("Timeline Clips", format!("{}", state.manifest.clips.len())),
        ("Tracks", format!("{}", state.manifest.tracks.len())),
        ("GPU Visual Mods", format!("{enabled_vmods} active")),
        ("Audio Effects", format!("{enabled_amods} active")),
        ("Motion Scenes", format!("{} loaded", state.motion_scenes.len())),
        (
            "Stage Target",
            format!("{} × {}", state.manifest.width, state.manifest.height),
        ),
        (
            "Text Atlas",
            "2048×2048 Nearest HiDPI".to_string(),
        ),
    ];
    for (k, v) in metrics {
        let r = UiRect::new(x, y, w, 25.0);
        ui.push_rounded_rect(r, theme::active_theme().bg_card, 6.0, theme::active_theme().border_subtle, 1.0);
        text.draw_label(
            ui,
            UiRect::new(r.x + 8.0, r.y, 108.0, r.h),
            k,
            TextStyle::ui(11.0, theme::active_theme().text_muted),
        );
        text.draw_label(
            ui,
            UiRect::new(r.x + 116.0, r.y, (r.w - 124.0).max(20.0), r.h),
            &v,
            TextStyle::mono(11.0, theme::active_theme().text_primary).with_align(TextAlign::Right),
        );
        y += 29.0;
    }
    y + 8.0
}

