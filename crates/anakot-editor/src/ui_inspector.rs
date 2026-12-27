//! Left contextual Inspector & Media Bin panel:
//! - Idle selection: `Project | Info | Media Bin` (horizontal pill-input rows,
//!   FPS dropdown, canvas resolution, Media Bin insert/import, Gemini 3.8 TTS trigger).
//! - Clip selected: `Effect | Source | Text` (transform, opacity, intro/outro
//!   transitions, source trim & volume, text/motion scene properties).

use crate::state::{ActiveDrag, EditorState, InspectorClipTab, InspectorIdleTab};
use anakot_core::{
    set_intro_outro_transition, TextAlign as CoreTextAlign, TextStripData, TrackKind,
    TransitionKind, TransitionPlacement,
};
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme::{
    self, ACCENT_CRIMSON, ACCENT_CRIMSON_BRIGHT, BG_CARD, BG_ELEVATED, BG_INPUT, BG_INPUT_HOVER,
    BG_PANEL, BORDER, BORDER_SUBTLE, RADIUS_CLIP, RADIUS_CONTROL, STATUS_OK, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, TRACK_AUDIO, TRACK_VIDEO,
};
use anakot_ui::{
    draw_icon, draw_pill_input_row, draw_segmented_tabs, draw_slider, draw_text_button,
    draw_text_input, ButtonTone, HitMap, Icon, InputState, TextAlign, TextRenderer, TextStyle,
};

const TRANSITION_CYCLE: [TransitionKind; 6] = [
    TransitionKind::None,
    TransitionKind::Fade,
    TransitionKind::Dissolve,
    TransitionKind::SlideLeft,
    TransitionKind::ZoomIn,
    TransitionKind::WipeLeft,
];

/// Exact FPS dropdown trigger rect inside `insp_rect` when on idle Project tab.
pub fn fps_dropdown_trigger_rect(rect: UiRect) -> UiRect {
    let pad = 12.0;
    let x = rect.x + pad;
    let w = (rect.w - pad * 2.0).max(80.0);
    let y = rect.y + 10.0 + 42.0 + 30.0 + 10.0;
    let label_w = (w * 0.36).clamp(74.0, 108.0);
    UiRect::new(x + label_w, y, (w - label_w).max(60.0), 30.0)
}

/// Render and handle the floating FPS dropdown popover on `overlay` BEFORE
/// underlying panels process pointer input (preventing click-through onto
/// Canvas Width/Height and dismissing cleanly on outside click).
pub fn render_fps_dropdown_popover(
    state: &mut EditorState,
    insp_rect: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> bool {
    if !state.show_fps_dropdown
        || state.primary_selected_clip().is_some()
        || state.idle_tab != InspectorIdleTab::Project
    {
        state.show_fps_dropdown = false;
        return false;
    }

    let fps_rect = fps_dropdown_trigger_rect(insp_rect);
    let options = [24.0_f64, 30.0, 60.0];
    let menu_h = options.len() as f32 * 28.0 + 8.0;
    let menu_rect = UiRect::new(fps_rect.x, fps_rect.y + fps_rect.h + 4.0, fps_rect.w, menu_h);
    overlay.push_shadow(menu_rect, RADIUS_CONTROL, 10.0, theme::hex_alpha(0x000000, 0.55));
    overlay.push_rounded_rect(menu_rect, BG_ELEVATED, RADIUS_CONTROL, BORDER, 1.0);

    let mut consumed = false;
    for (idx, &fps_val) in options.iter().enumerate() {
        let opt_r = UiRect::new(
            menu_rect.x + 4.0,
            menu_rect.y + 4.0 + idx as f32 * 28.0,
            menu_rect.w - 8.0,
            26.0,
        );
        hits.register(format!("inspector:fps_opt:{idx}"), opt_r, 40);
        let hov = opt_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
        let is_cur = (state.manifest.fps - fps_val).abs() < 0.5;
        if hov || is_cur {
            overlay.push_rounded_rect(
                opt_r,
                if is_cur {
                    theme::ACCENT_CRIMSON_SOFT
                } else {
                    BG_INPUT_HOVER
                },
                6.0,
                [0.0; 4],
                0.0,
            );
        }
        text.draw_label(
            overlay,
            UiRect::new(opt_r.x + 10.0, opt_r.y, opt_r.w - 16.0, opt_r.h),
            &format!("{} fps", fps_val as i32),
            TextStyle::ui(12.0, if is_cur { ACCENT_CRIMSON_BRIGHT } else { TEXT_PRIMARY }),
        );
        if hov && input.mouse_pressed {
            let mut next = state.manifest.clone();
            next.fps = fps_val;
            state.commit_manifest(next);
            state.show_fps_dropdown = false;
            consumed = true;
        }
    }

    if input.mouse_pressed && !consumed {
        state.show_fps_dropdown = false;
        consumed = true;
    }

    consumed
}

/// Commit valid edits when an Inspector text field loses focus (blur).
pub fn commit_blurred_inspector_field(state: &mut EditorState, field_id: &str) {
    match field_id {
        "inspector:project_name" => {
            let name = state.project_name_edit.text.trim().to_string();
            if !name.is_empty() && name != state.manifest.name {
                let mut next = state.manifest.clone();
                next.name = name;
                state.commit_manifest(next);
            } else {
                state.project_name_edit.set_text(&state.manifest.name);
            }
        }
        "inspector:canvas_w" => {
            if let Ok(val) = state.width_edit.text.trim().parse::<u32>() {
                let clamped = val.clamp(320, 7680);
                if clamped != state.manifest.width {
                    let mut next = state.manifest.clone();
                    next.width = clamped;
                    state.commit_manifest(next);
                }
            } else {
                state.width_edit.set_text(format!("{}", state.manifest.width));
            }
        }
        "inspector:canvas_h" => {
            if let Ok(val) = state.height_edit.text.trim().parse::<u32>() {
                let clamped = val.clamp(240, 4320);
                if clamped != state.manifest.height {
                    let mut next = state.manifest.clone();
                    next.height = clamped;
                    state.commit_manifest(next);
                }
            } else {
                state.height_edit.set_text(format!("{}", state.manifest.height));
            }
        }
        "inspector:clip_name" => {
            if let Some(clip) = state.primary_selected_clip().cloned() {
                let name = state.clip_name_edit.text.trim().to_string();
                if !name.is_empty() && name != clip.name {
                    let mut next = state.manifest.clone();
                    if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                        c.name = name;
                    }
                    state.commit_manifest(next);
                } else {
                    state.clip_name_edit.set_text(&clip.name);
                }
            }
        }
        _ => {}
    }
}

pub fn render_inspector(
    state: &mut EditorState,
    rect: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    ui.push_rect(rect, BG_PANEL);
    ui.push_line(
        [rect.x + rect.w - 0.5, rect.y],
        [rect.x + rect.w - 0.5, rect.y + rect.h],
        1.0,
        BORDER_SUBTLE,
    );

    let pad = 12.0;
    let inner_x = rect.x + pad;
    let inner_w = (rect.w - pad * 2.0).max(80.0);
    let mut y = rect.y + 10.0;

    let has_selection = state.primary_selected_clip().is_some();

    if !has_selection {
        let active_idx = match state.idle_tab {
            InspectorIdleTab::Project => 0,
            InspectorIdleTab::Info => 1,
            InspectorIdleTab::MediaBin => 2,
        };
        if let Some(clicked) = draw_segmented_tabs(
            ui,
            text,
            hits,
            input,
            "inspector:idle_tab",
            UiRect::new(inner_x, y, inner_w, 30.0),
            &[
                ("Project", Some(Icon::Sliders)),
                ("Info", Some(Icon::Info)),
                ("Media Bin", Some(Icon::Folder)),
            ],
            active_idx,
            5,
        ) {
            state.idle_tab = match clicked {
                0 => InspectorIdleTab::Project,
                1 => InspectorIdleTab::Info,
                _ => InspectorIdleTab::MediaBin,
            };
        }
        y += 42.0;

        ui.push_clip(UiRect::new(rect.x, y - 4.0, rect.w, (rect.y + rect.h - y + 4.0).max(1.0)));
        match state.idle_tab {
            InspectorIdleTab::Project => {
                render_project_tab(state, inner_x, y, inner_w, ui, text, hits, input);
            }
            InspectorIdleTab::Info => {
                render_info_tab(state, inner_x, y, inner_w, ui, text);
            }
            InspectorIdleTab::MediaBin => {
                render_media_bin_tab(state, inner_x, y, inner_w, rect.y + rect.h, ui, text, hits, input);
            }
        }
        ui.pop_clip();
    } else {
        let active_idx = match state.clip_tab {
            InspectorClipTab::Effect => 0,
            InspectorClipTab::Source => 1,
            InspectorClipTab::Text => 2,
        };
        if let Some(clicked) = draw_segmented_tabs(
            ui,
            text,
            hits,
            input,
            "inspector:clip_tab",
            UiRect::new(inner_x, y, inner_w, 30.0),
            &[
                ("Effect", Some(Icon::Sparkles)),
                ("Source", Some(Icon::Video)),
                ("Text", Some(Icon::Sliders)),
            ],
            active_idx,
            5,
        ) {
            state.clip_tab = match clicked {
                0 => InspectorClipTab::Effect,
                1 => InspectorClipTab::Source,
                _ => InspectorClipTab::Text,
            };
        }
        y += 40.0;

        // Compact selected clip pill header with deselect button
        if let Some(clip) = state.primary_selected_clip().cloned() {
            let hdr_rect = UiRect::new(inner_x, y, inner_w, 26.0);
            let badge_col = if clip.kind == TrackKind::Audio {
                TRACK_AUDIO
            } else {
                TRACK_VIDEO
            };
            ui.push_rounded_rect(hdr_rect, BG_CARD, RADIUS_CLIP, BORDER_SUBTLE, 1.0);
            ui.push_rounded_rect(
                UiRect::new(hdr_rect.x + 6.0, hdr_rect.y + 7.0, 4.0, 12.0),
                badge_col,
                2.0,
                [0.0; 4],
                0.0,
            );
            text.draw_label(
                ui,
                UiRect::new(hdr_rect.x + 16.0, hdr_rect.y, hdr_rect.w - 42.0, hdr_rect.h),
                &clip.name,
                TextStyle::ui_bold(11.5, TEXT_PRIMARY),
            );
            let close_r = UiRect::new(hdr_rect.x + hdr_rect.w - 22.0, hdr_rect.y + 4.0, 18.0, 18.0);
            hits.register("inspector:deselect", close_r, 6);
            let close_hov = close_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
            draw_icon(
                ui,
                Icon::Close,
                UiRect::new(close_r.x + 3.0, close_r.y + 3.0, 12.0, 12.0),
                if close_hov { TEXT_PRIMARY } else { TEXT_MUTED },
            );
            if close_hov && input.mouse_pressed {
                state.select_single_clip(None);
                return;
            }
            y += 34.0;
        }

        ui.push_clip(UiRect::new(rect.x, y - 4.0, rect.w, (rect.y + rect.h - y + 4.0).max(1.0)));
        match state.clip_tab {
            InspectorClipTab::Effect => {
                render_clip_effect_tab(state, inner_x, y, inner_w, ui, text, hits, input);
            }
            InspectorClipTab::Source => {
                render_clip_source_tab(state, inner_x, y, inner_w, ui, text, hits, input);
            }
            InspectorClipTab::Text => {
                render_clip_text_tab(state, inner_x, y, inner_w, ui, text, hits, input);
            }
        }
        ui.pop_clip();
    }
}

#[allow(clippy::too_many_arguments)]
fn render_project_tab(
    state: &mut EditorState,
    x: f32,
    mut y: f32,
    w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    let row_h = 30.0;
    let row_gap = 10.0;

    // Name row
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
        TextStyle::ui(12.0, TEXT_SECONDARY),
    );
    let fps_rect = UiRect::new(x + label_w, y, (w - label_w).max(60.0), row_h);
    hits.register("inspector:fps_dropdown", fps_rect, 6);
    let fps_hov = fps_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    ui.push_rounded_rect(
        fps_rect,
        if fps_hov || state.show_fps_dropdown {
            BG_INPUT_HOVER
        } else {
            BG_INPUT
        },
        RADIUS_CONTROL,
        if state.show_fps_dropdown {
            ACCENT_CRIMSON
        } else {
            BORDER_SUBTLE
        },
        1.0,
    );
    text.draw_label(
        ui,
        UiRect::new(fps_rect.x + 10.0, fps_rect.y, fps_rect.w - 30.0, fps_rect.h),
        &format!("{}", state.manifest.fps.round() as i32),
        TextStyle::ui_bold(12.5, TEXT_PRIMARY),
    );
    draw_icon(
        ui,
        Icon::ChevronDown,
        UiRect::new(fps_rect.x + fps_rect.w - 22.0, fps_rect.y + 8.0, 14.0, 14.0),
        TEXT_SECONDARY,
    );
    if fps_hov && input.mouse_pressed {
        state.show_fps_dropdown = !state.show_fps_dropdown;
    }
    y += row_h + row_gap;

    // Canvas Width row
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

    // Canvas Height row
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

    // Quick aspect ratio presets
    text.draw_label(
        ui,
        UiRect::new(x, y, w, 18.0),
        "Canvas Presets",
        TextStyle::ui(11.0, TEXT_MUTED),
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
                ButtonTone::CrimsonOutline
            } else {
                ButtonTone::Filled
            },
            RADIUS_CONTROL,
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
}

fn render_info_tab(
    state: &EditorState,
    x: f32,
    mut y: f32,
    w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
) {
    let rows = [
        ("Project ID", state.manifest.id.clone()),
        (
            "Resolution",
            format!("{} × {} @ {}fps", state.manifest.width, state.manifest.height, state.manifest.fps.round() as i32),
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
            format!("{} undo · {} redo", state.history.undo_len(), state.history.redo_len()),
        ),
    ];

    for (label, value) in rows {
        let row_r = UiRect::new(x, y, w, 26.0);
        ui.push_rounded_rect(row_r, BG_CARD, 6.0, BORDER_SUBTLE, 1.0);
        text.draw_label(
            ui,
            UiRect::new(row_r.x + 8.0, row_r.y, 92.0, row_r.h),
            label,
            TextStyle::ui(11.5, TEXT_MUTED),
        );
        text.draw_label(
            ui,
            UiRect::new(row_r.x + 102.0, row_r.y, (row_r.w - 110.0).max(20.0), row_r.h),
            &value,
            TextStyle::mono(11.5, TEXT_PRIMARY).with_align(TextAlign::Right),
        );
        y += 30.0;
    }
}

#[allow(clippy::too_many_arguments)]
fn render_media_bin_tab(
    state: &mut EditorState,
    x: f32,
    mut y: f32,
    w: f32,
    bottom_y: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    // Quick media file path import row
    let imp_w = (w - 64.0).max(60.0);
    let imp_res = draw_text_input(
        ui,
        text,
        hits,
        input,
        "inspector:media_import_input",
        UiRect::new(x, y, imp_w, 28.0),
        &mut state.media_path_edit,
        "Path to video/audio…",
        false,
        state.time_sec,
        6,
    );
    let import_btn = draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:media_import_btn",
        UiRect::new(x + imp_w + 6.0, y, 58.0, 28.0),
        "Import",
        None,
        ButtonTone::Filled,
        RADIUS_CONTROL,
        6,
    );
    if imp_res.submitted || import_btn.clicked {
        let p = state.media_path_edit.text.clone();
        state.import_media_path(&p);
    }
    y += 36.0;

    // Bin items list
    let items = state.media_bin.clone();
    for (idx, item) in items.iter().enumerate() {
        if y + 36.0 > bottom_y - 110.0 {
            break;
        }
        let card = UiRect::new(x, y, w, 34.0);
        hits.register(format!("inspector:bin:{idx}"), card, 6);
        let hov = card.contains(input.mouse_pos[0], input.mouse_pos[1]);
        ui.push_rounded_rect(
            card,
            if hov { BG_INPUT_HOVER } else { BG_CARD },
            RADIUS_CLIP,
            if hov { BORDER } else { BORDER_SUBTLE },
            1.0,
        );
        let accent = if item.kind == TrackKind::Audio {
            TRACK_AUDIO
        } else {
            TRACK_VIDEO
        };
        ui.push_rounded_rect(
            UiRect::new(card.x + 6.0, card.y + 8.0, 4.0, 18.0),
            accent,
            2.0,
            [0.0; 4],
            0.0,
        );
        text.draw_label(
            ui,
            UiRect::new(card.x + 16.0, card.y + 2.0, card.w - 64.0, 18.0),
            &item.name,
            TextStyle::ui(11.5, TEXT_PRIMARY),
        );
        text.draw_label(
            ui,
            UiRect::new(card.x + 16.0, card.y + 18.0, card.w - 64.0, 14.0),
            &format!("{:.1}s · click to insert", item.duration),
            TextStyle::ui(10.0, TEXT_MUTED),
        );
        draw_icon(
            ui,
            Icon::Plus,
            UiRect::new(card.x + card.w - 24.0, card.y + 10.0, 14.0, 14.0),
            if hov { ACCENT_CRIMSON_BRIGHT } else { TEXT_SECONDARY },
        );
        if hov && input.mouse_pressed {
            state.insert_media_bin_item(item);
        }
        y += 38.0;
    }

    // Gemini 3.8 TTS Voiceover trigger
    if y + 96.0 <= bottom_y {
        y += 6.0;
        ui.push_line([x, y], [x + w, y], 1.0, BORDER_SUBTLE);
        y += 8.0;
        text.draw_label(
            ui,
            UiRect::new(x, y, w, 18.0),
            "Gemini 3.8 TTS Voiceover",
            TextStyle::ui_bold(11.5, TEXT_PRIMARY),
        );
        y += 22.0;
        let _ = draw_text_input(
            ui,
            text,
            hits,
            input,
            "inspector:tts_script",
            UiRect::new(x, y, w, 28.0),
            &mut state.tts_script_edit,
            "Voiceover script…",
            false,
            state.time_sec,
            6,
        );
        y += 34.0;
        let btn_label = if state.tts_loading {
            "Synthesizing…"
        } else {
            "Generate Voiceover"
        };
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "inspector:tts_generate",
            UiRect::new(x, y, w, 28.0),
            btn_label,
            Some(Icon::Mic),
            if state.tts_loading {
                ButtonTone::Active
            } else {
                ButtonTone::CrimsonOutline
            },
            RADIUS_CONTROL,
            6,
        )
        .clicked
        {
            state.trigger_tts_voiceover();
        }
        y += 32.0;
        if let Some(status) = &state.tts_status {
            let col = if status.starts_with("TTS error") {
                theme::STATUS_ERR
            } else {
                STATUS_OK
            };
            text.draw_label(ui, UiRect::new(x, y, w, 16.0), status, TextStyle::ui(10.5, col));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_clip_effect_tab(
    state: &mut EditorState,
    x: f32,
    mut y: f32,
    w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    let Some(clip) = state.primary_selected_clip().cloned() else {
        return;
    };

    // Opacity slider (with smooth ActiveDrag capture)
    text.draw_label(
        ui,
        UiRect::new(x, y, w * 0.5, 20.0),
        "Opacity",
        TextStyle::ui(12.0, TEXT_SECONDARY),
    );
    text.draw_label(
        ui,
        UiRect::new(x + w * 0.5, y, w * 0.5, 20.0),
        &format!("{}%", (clip.transform.opacity * 100.0).round() as i32),
        TextStyle::mono(12.0, TEXT_PRIMARY).with_align(TextAlign::Right),
    );
    y += 22.0;
    let op_rect = UiRect::new(x, y, w, 20.0);
    let op_dragging = matches!(
        state.active_drag,
        Some(ActiveDrag::InspectorOpacity { ref clip_id, .. }) if clip_id == &clip.id
    );
    let (op_started, op_t) = draw_slider(
        ui,
        hits,
        input,
        "inspector:opacity_slider",
        op_rect,
        clip.transform.opacity as f32,
        op_dragging,
        6,
    );
    if op_started {
        state.active_drag = Some(ActiveDrag::InspectorOpacity {
            clip_id: clip.id.clone(),
            initial_manifest: state.manifest.clone(),
        });
        if let Some(c) = state.manifest.clips.iter_mut().find(|c| c.id == clip.id) {
            c.transform.opacity = op_t as f64;
        }
    } else if op_dragging && input.mouse_down {
        let t = ((input.mouse_pos[0] - op_rect.x) / op_rect.w.max(1.0)).clamp(0.0, 1.0);
        if let Some(c) = state.manifest.clips.iter_mut().find(|c| c.id == clip.id) {
            c.transform.opacity = t as f64;
        }
    }
    y += 28.0;

    // Scale slider (0.25x..2.0x, with smooth ActiveDrag capture)
    text.draw_label(
        ui,
        UiRect::new(x, y, w * 0.5, 20.0),
        "Scale",
        TextStyle::ui(12.0, TEXT_SECONDARY),
    );
    text.draw_label(
        ui,
        UiRect::new(x + w * 0.5, y, w * 0.5, 20.0),
        &format!("{:.2}x", clip.transform.scale),
        TextStyle::mono(12.0, TEXT_PRIMARY).with_align(TextAlign::Right),
    );
    y += 22.0;
    let sc_rect = UiRect::new(x, y, w, 20.0);
    let scale_norm = ((clip.transform.scale - 0.25) / 1.75).clamp(0.0, 1.0) as f32;
    let sc_dragging = matches!(
        state.active_drag,
        Some(ActiveDrag::InspectorScale { ref clip_id, .. }) if clip_id == &clip.id
    );
    let (s_started, s_t) = draw_slider(
        ui,
        hits,
        input,
        "inspector:scale_slider",
        sc_rect,
        scale_norm,
        sc_dragging,
        6,
    );
    if s_started {
        state.active_drag = Some(ActiveDrag::InspectorScale {
            clip_id: clip.id.clone(),
            initial_manifest: state.manifest.clone(),
        });
        if let Some(c) = state.manifest.clips.iter_mut().find(|c| c.id == clip.id) {
            c.transform.scale = 0.25 + (s_t as f64) * 1.75;
        }
    } else if sc_dragging && input.mouse_down {
        let t = ((input.mouse_pos[0] - sc_rect.x) / sc_rect.w.max(1.0)).clamp(0.0, 1.0);
        if let Some(c) = state.manifest.clips.iter_mut().find(|c| c.id == clip.id) {
            c.transform.scale = 0.25 + (t as f64) * 1.75;
        }
    }
    y += 30.0;

    // Intro Transition row
    let intro_kind = clip
        .intro_transition
        .as_ref()
        .map(|t| t.kind)
        .unwrap_or(TransitionKind::None);
    let intro_dur = clip.intro_transition.as_ref().map(|t| t.duration).unwrap_or(0.0);
    text.draw_label(
        ui,
        UiRect::new(x, y, w, 18.0),
        "Intro Transition",
        TextStyle::ui(11.5, TEXT_SECONDARY),
    );
    y += 22.0;
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:intro_kind",
        UiRect::new(x, y, w, 28.0),
        &format!("{:?} · {:.2}s (click to cycle)", intro_kind, intro_dur),
        None,
        if intro_kind != TransitionKind::None {
            ButtonTone::CrimsonOutline
        } else {
            ButtonTone::Filled
        },
        RADIUS_CONTROL,
        6,
    )
    .clicked
    {
        let next_kind = cycle_transition(intro_kind);
        let dur = if next_kind == TransitionKind::None {
            0.0
        } else if intro_dur <= 0.05 {
            0.45
        } else {
            intro_dur
        };
        let mut next = state.manifest.clone();
        let _ = set_intro_outro_transition(
            &mut next,
            &clip.id,
            TransitionPlacement::Intro,
            next_kind,
            dur,
        );
        state.commit_manifest(next);
    }
    y += 38.0;

    // Outro Transition row
    let outro_kind = clip
        .outro_transition
        .as_ref()
        .map(|t| t.kind)
        .unwrap_or(TransitionKind::None);
    let outro_dur = clip.outro_transition.as_ref().map(|t| t.duration).unwrap_or(0.0);
    text.draw_label(
        ui,
        UiRect::new(x, y, w, 18.0),
        "Outro Transition",
        TextStyle::ui(11.5, TEXT_SECONDARY),
    );
    y += 22.0;
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:outro_kind",
        UiRect::new(x, y, w, 28.0),
        &format!("{:?} · {:.2}s (click to cycle)", outro_kind, outro_dur),
        None,
        if outro_kind != TransitionKind::None {
            ButtonTone::CrimsonOutline
        } else {
            ButtonTone::Filled
        },
        RADIUS_CONTROL,
        6,
    )
    .clicked
    {
        let next_kind = cycle_transition(outro_kind);
        let dur = if next_kind == TransitionKind::None {
            0.0
        } else if outro_dur <= 0.05 {
            0.45
        } else {
            outro_dur
        };
        let mut next = state.manifest.clone();
        let _ = set_intro_outro_transition(
            &mut next,
            &clip.id,
            TransitionPlacement::Outro,
            next_kind,
            dur,
        );
        state.commit_manifest(next);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_clip_source_tab(
    state: &mut EditorState,
    x: f32,
    mut y: f32,
    w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    let Some(clip) = state.primary_selected_clip().cloned() else {
        return;
    };

    let name_res = draw_pill_input_row(
        ui,
        text,
        hits,
        input,
        "inspector:clip_name",
        UiRect::new(x, y, w, 30.0),
        "Label",
        &mut state.clip_name_edit,
        false,
        state.time_sec,
        6,
    );
    if name_res.cancelled {
        state.clip_name_edit.set_text(&clip.name);
    } else if name_res.submitted {
        commit_blurred_inspector_field(state, "inspector:clip_name");
    }
    y += 38.0;

    let metrics = [
        ("Start", state.format_timecode(clip.timeline_start)),
        ("Duration", format!("{:.2}s", clip.duration)),
        ("Source In", format!("{:.2}s", clip.source_in)),
    ];
    for (k, v) in metrics {
        let r = UiRect::new(x, y, w, 24.0);
        ui.push_rounded_rect(r, BG_CARD, 6.0, BORDER_SUBTLE, 1.0);
        text.draw_label(ui, UiRect::new(r.x + 8.0, r.y, 84.0, r.h), k, TextStyle::ui(11.5, TEXT_MUTED));
        text.draw_label(
            ui,
            UiRect::new(r.x + 92.0, r.y, (r.w - 100.0).max(20.0), r.h),
            &v,
            TextStyle::mono(11.5, TEXT_PRIMARY).with_align(TextAlign::Right),
        );
        y += 28.0;
    }

    y += 4.0;
    text.draw_label(
        ui,
        UiRect::new(x, y, w * 0.5, 18.0),
        "Volume",
        TextStyle::ui(11.5, TEXT_SECONDARY),
    );
    text.draw_label(
        ui,
        UiRect::new(x + w * 0.5, y, w * 0.5, 18.0),
        &format!("{}%", (clip.volume * 100.0).round() as i32),
        TextStyle::mono(11.5, TEXT_PRIMARY).with_align(TextAlign::Right),
    );
    y += 20.0;
    let vol_rect = UiRect::new(x, y, w, 20.0);
    let vol_dragging = matches!(
        state.active_drag,
        Some(ActiveDrag::InspectorVolume { ref clip_id, .. }) if clip_id == &clip.id
    );
    let (v_started, v_t) = draw_slider(
        ui,
        hits,
        input,
        "inspector:volume_slider",
        vol_rect,
        (clip.volume / 1.5).clamp(0.0, 1.0) as f32,
        vol_dragging,
        6,
    );
    if v_started {
        state.active_drag = Some(ActiveDrag::InspectorVolume {
            clip_id: clip.id.clone(),
            initial_manifest: state.manifest.clone(),
        });
        if let Some(c) = state.manifest.clips.iter_mut().find(|c| c.id == clip.id) {
            c.volume = v_t as f64 * 1.5;
        }
    } else if vol_dragging && input.mouse_down {
        let t = ((input.mouse_pos[0] - vol_rect.x) / vol_rect.w.max(1.0)).clamp(0.0, 1.0);
        if let Some(c) = state.manifest.clips.iter_mut().find(|c| c.id == clip.id) {
            c.volume = t as f64 * 1.5;
        }
    }
    y += 28.0;

    let half = (w - 8.0) * 0.5;
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:clip_duplicate",
        UiRect::new(x, y, half, 28.0),
        "Duplicate",
        None,
        ButtonTone::Filled,
        RADIUS_CONTROL,
        6,
    )
    .clicked
    {
        state.duplicate_selected();
    }
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:clip_delete",
        UiRect::new(x + half + 8.0, y, half, 28.0),
        "Delete",
        None,
        ButtonTone::CrimsonOutline,
        RADIUS_CONTROL,
        6,
    )
    .clicked
    {
        state.delete_selected(false);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_clip_text_tab(
    state: &mut EditorState,
    x: f32,
    mut y: f32,
    w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    let Some(clip) = state.primary_selected_clip().cloned() else {
        return;
    };

    if let Some(scene_path) = clip.motion_path() {
        let layer_count = state
            .motion_scenes
            .get(scene_path)
            .map(|s| s.layers.len())
            .unwrap_or(0);
        let card = UiRect::new(x, y, w, 48.0);
        ui.push_rounded_rect(card, BG_CARD, RADIUS_CONTROL, BORDER_SUBTLE, 1.0);
        text.draw_label(
            ui,
            UiRect::new(card.x + 10.0, card.y + 6.0, card.w - 20.0, 18.0),
            scene_path,
            TextStyle::mono(11.0, ACCENT_CRIMSON_BRIGHT),
        );
        text.draw_label(
            ui,
            UiRect::new(card.x + 10.0, card.y + 24.0, card.w - 20.0, 18.0),
            &format!("{layer_count} JSON motion layers · live GPU stage"),
            TextStyle::ui(11.0, TEXT_SECONDARY),
        );
        y += 58.0;
    }

    text.draw_label(
        ui,
        UiRect::new(x, y, w, 18.0),
        "Caption / Overlay Text",
        TextStyle::ui(11.5, TEXT_SECONDARY),
    );
    y += 22.0;
    let txt_res = draw_text_input(
        ui,
        text,
        hits,
        input,
        "inspector:clip_text_input",
        UiRect::new(x, y, w, 30.0),
        &mut state.clip_text_edit,
        "Overlay text…",
        false,
        state.time_sec,
        6,
    );
    y += 38.0;
    let apply = draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:clip_text_apply",
        UiRect::new(x, y, w, 28.0),
        "Apply Text Overlay",
        None,
        ButtonTone::Filled,
        RADIUS_CONTROL,
        6,
    );
    if txt_res.submitted || apply.clicked {
        let content = state.clip_text_edit.text.trim().to_string();
        let mut next = state.manifest.clone();
        if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
            if content.is_empty() {
                c.text = None;
            } else {
                c.text = Some(TextStripData {
                    text: content,
                    size: 48.0,
                    color: "#f0f0f5".to_string(),
                    align: CoreTextAlign::Center,
                    valign: None,
                    wrap_width: None,
                    outline: None,
                    shadow: None,
                    font_family: None,
                    bold: Some(true),
                    italic: None,
                    box_enabled: None,
                    box_color: None,
                    box_margin: None,
                });
            }
        }
        state.commit_manifest(next);
    }
}

fn cycle_transition(current: TransitionKind) -> TransitionKind {
    let idx = TRANSITION_CYCLE
        .iter()
        .position(|k| *k == current)
        .unwrap_or(0);
    TRANSITION_CYCLE[(idx + 1) % TRANSITION_CYCLE.len()]
}
