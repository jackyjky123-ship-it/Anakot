#![allow(clippy::too_many_arguments)]
//! Shared Inspector controls: keyframeable sliders, scrubbable pills, keyframe nav bar, and blur commits.

use super::*;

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
        "inspector:clip_text_input" | "inspector:text_content_edit" => {
            let _ = state.commit_text_draft();
        }
        "inspector:text_color_hex" => {
            if let Some(clip) = state.primary_selected_clip().cloned() {
                let current = clip
                    .text
                    .as_ref()
                    .map(|t| t.color.clone())
                    .unwrap_or_else(|| "#f0f0f5".to_string());
                if let Some(norm) = ui_properties::normalize_hex_color(&state.text_color_hex_edit.text) {
                    state.text_color_hex_edit.set_text(&norm);
                    if !norm.eq_ignore_ascii_case(&current) {
                        let mut next = state.manifest.clone();
                        if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                            ensure_text_data(c).color = norm;
                        }
                        state.commit_manifest(next);
                    }
                } else {
                    state.text_color_hex_edit.set_text(current);
                }
            }
        }
        "inspector:text_outline_color_hex" => {
            if let Some(clip) = state.primary_selected_clip().cloned() {
                let current = clip
                    .text
                    .as_ref()
                    .and_then(|t| t.outline.as_ref())
                    .map(|o| o.color.clone())
                    .unwrap_or_else(|| "#11111b".to_string());
                if let Some(norm) =
                    ui_properties::normalize_hex_color(&state.text_outline_color_hex_edit.text)
                {
                    state.text_outline_color_hex_edit.set_text(&norm);
                    if !norm.eq_ignore_ascii_case(&current) {
                        let mut next = state.manifest.clone();
                        if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                            if let Some(out) = ensure_text_data(c).outline.as_mut() {
                                out.color = norm;
                            }
                        }
                        state.commit_manifest(next);
                    }
                } else {
                    state.text_outline_color_hex_edit.set_text(current);
                }
            }
        }
        "inspector:text_shadow_color_hex" => {
            if let Some(clip) = state.primary_selected_clip().cloned() {
                let current = clip
                    .text
                    .as_ref()
                    .and_then(|t| t.shadow.as_ref())
                    .map(|s| s.color.clone())
                    .unwrap_or_else(|| "#000000".to_string());
                if let Some(norm) =
                    ui_properties::normalize_hex_color(&state.text_shadow_color_hex_edit.text)
                {
                    state.text_shadow_color_hex_edit.set_text(&norm);
                    if !norm.eq_ignore_ascii_case(&current) {
                        let mut next = state.manifest.clone();
                        if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                            if let Some(sh) = ensure_text_data(c).shadow.as_mut() {
                                sh.color = norm;
                            }
                        }
                        state.commit_manifest(next);
                    }
                } else {
                    state.text_shadow_color_hex_edit.set_text(current);
                }
            }
        }
        "inspector:text_box_color_hex" => {
            if let Some(clip) = state.primary_selected_clip().cloned() {
                let current = clip
                    .text
                    .as_ref()
                    .and_then(|t| t.box_color.clone())
                    .unwrap_or_else(|| "#181825".to_string());
                if let Some(norm) =
                    ui_properties::normalize_hex_color(&state.text_box_color_hex_edit.text)
                {
                    state.text_box_color_hex_edit.set_text(&norm);
                    if !norm.eq_ignore_ascii_case(&current) {
                        let mut next = state.manifest.clone();
                        if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                            ensure_text_data(c).box_color = Some(norm);
                        }
                        state.commit_manifest(next);
                    }
                } else {
                    state.text_box_color_hex_edit.set_text(current);
                }
            }
        }
        "inspector:shape_fill_hex" => {
            if let Some(clip) = state.primary_selected_clip().cloned() {
                let current = clip
                    .shape
                    .as_ref()
                    .and_then(|s| s.fill.clone())
                    .unwrap_or_else(|| anakot_core::DEFAULT_SHAPE_FILL.to_string());
                if let Some(norm) =
                    ui_properties::normalize_hex_color(&state.shape_fill_hex_edit.text)
                {
                    state.shape_fill_hex_edit.set_text(&norm);
                    if !norm.eq_ignore_ascii_case(&current) {
                        let cw = state.manifest.width;
                        let ch = state.manifest.height;
                        let mut next = state.manifest.clone();
                        if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                            let s = c
                                .shape
                                .get_or_insert_with(|| ShapeStripData::default_for_canvas(cw, ch));
                            s.fill = Some(norm);
                        }
                        state.commit_manifest(next);
                    }
                } else {
                    state.shape_fill_hex_edit.set_text(current);
                }
            }
        }
        "inspector:shape_stroke_hex" => {
            if let Some(clip) = state.primary_selected_clip().cloned() {
                let current = clip
                    .shape
                    .as_ref()
                    .and_then(|s| s.stroke.as_ref())
                    .map(|st| st.color.clone())
                    .unwrap_or_else(|| DEFAULT_SHAPE_STROKE_COLOR.to_string());
                if let Some(norm) =
                    ui_properties::normalize_hex_color(&state.shape_stroke_hex_edit.text)
                {
                    state.shape_stroke_hex_edit.set_text(&norm);
                    if !norm.eq_ignore_ascii_case(&current) {
                        let cw = state.manifest.width;
                        let ch = state.manifest.height;
                        let mut next = state.manifest.clone();
                        if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                            let s = c
                                .shape
                                .get_or_insert_with(|| ShapeStripData::default_for_canvas(cw, ch));
                            if let Some(st) = s.stroke.as_mut() {
                                st.color = norm;
                            }
                        }
                        state.commit_manifest(next);
                    }
                } else {
                    state.shape_stroke_hex_edit.set_text(current);
                }
            }
        }
        _ => {}
    }
}

pub(crate) fn draw_scrubbable_pill(
    state: &mut EditorState,
    clip: &Clip,
    local_t: f64,
    rect: UiRect,
    scroll_view: UiRect,
    axis_prefix: &str,
    formatted_val: &str,
    prop: InspectorFloatProp,
    kf_path: Option<&str>,
    value: f32,
    min: f32,
    max: f32,
    sensitivity: f32,
    dial_angle_deg: Option<f32>,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) {
    hits.register(format!("inspector:pill:{prop:?}"), rect, 6);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let hov = in_scroll && rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let dragging = matches!(
        state.active_drag,
        Some(ActiveDrag::InspectorScrubFloat { ref clip_id, prop: p, .. })
            if clip_id == &clip.id && p == prop
    );

    ui.push_rounded_rect(
        rect,
        if dragging || hov { theme::active_theme().bg_input_hover } else { theme::active_theme().bg_input },
        theme::active_theme().radius_control - 1.0,
        if dragging {
            theme::active_theme().accent
        } else if hov {
            theme::active_theme().border
        } else {
            theme::active_theme().border_subtle
        },
        1.0,
    );

    let mut content_x = rect.x + 8.0;
    if let Some(angle) = dial_angle_deg {
        // Live rotating dial indicator (↑) matching Rotation pill in reference image 2
        let dcx = rect.x + 14.0;
        let dcy = rect.y + rect.h * 0.5;
        let dr = 7.0;
        ui.push_circle(dcx, dcy, dr, [0.0; 4], theme::active_theme().text_secondary, 1.25);
        let rad = (angle - 90.0).to_radians();
        let tip = [dcx + rad.cos() * (dr - 2.0), dcy + rad.sin() * (dr - 2.0)];
        ui.push_line([dcx, dcy], tip, 1.4, if dragging { theme::active_theme().accent_hover } else { theme::active_theme().text_primary });
        ui.push_circle(dcx, dcy, 1.4, theme::active_theme().accent, [0.0; 4], 0.0);
        content_x = rect.x + 26.0;
    } else if !axis_prefix.is_empty() {
        text.draw_label(
            ui,
            UiRect::new(rect.x + 7.0, rect.y, 12.0, rect.h),
            axis_prefix,
            TextStyle::ui_bold(10.5, theme::active_theme().text_muted),
        );
        content_x = rect.x + 19.0;
    }

    text.draw_label(
        ui,
        UiRect::new(content_x, rect.y, (rect.x + rect.w - content_x - 7.0).max(16.0), rect.h),
        formatted_val,
        TextStyle::mono(11.0, if dragging { theme::active_theme().accent_hover } else { theme::active_theme().text_primary })
            .with_align(TextAlign::Right),
    );

    if hov && input.mouse_pressed && state.active_drag.is_none() {
        state.active_drag = Some(ActiveDrag::InspectorScrubFloat {
            clip_id: clip.id.clone(),
            prop,
            start_mouse_x: input.mouse_pos[0],
            initial_value: value,
            sensitivity,
            min,
            max,
            kf_path: kf_path.map(str::to_string),
            local_t,
            initial_manifest: state.manifest.clone(),
        });
    } else if dragging && input.mouse_down {
        if let Some(ActiveDrag::InspectorScrubFloat {
            start_mouse_x,
            initial_value,
            sensitivity: sens,
            min: lo,
            max: hi,
            ref kf_path,
            local_t: lt,
            ..
        }) = state.active_drag.clone()
        {
            let dx = input.mouse_pos[0] - start_mouse_x;
            let mult = if input.modifiers.shift { 0.2 } else { 1.0 };
            let next_v = (initial_value + dx * sens * mult).clamp(lo, hi);
            apply_clip_float_prop(state, &clip.id, prop, kf_path.as_deref(), lt, next_v);
        }
    }
}

/// Crystal-clear right-aligned Stopwatch clock icon + `<>` keyframe/expression toggle button
/// matching reference image 2!
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_right_clock_and_expr(
    state: &mut EditorState,
    clip: &Clip,
    path: &str,
    local_t: f64,
    current_value: f64,
    x: f32,
    y: f32,
    scroll_view: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) {
    let kfs = property_keyframes(clip, path).unwrap_or(&[]);
    let track_active = !kfs.is_empty();
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);

    // 1. Clear bright Clock / Stopwatch icon (`22×22` button, `16×16` crisp icon)
    let sw_r = UiRect::new(x, y, 22.0, 22.0);
    hits.register(format!("inspector:stopwatch:{path}"), sw_r, 7);
    let sw_hov = in_scroll && sw_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if track_active {
        ui.push_rounded_rect(sw_r, theme::active_theme().accent_soft, 5.0, theme::active_theme().accent, 1.2);
    } else if sw_hov {
        ui.push_rounded_rect(sw_r, theme::active_theme().bg_input_hover, 5.0, theme::active_theme().border, 1.0);
    }
    draw_icon(
        ui,
        text,
        Icon::Stopwatch,
        UiRect::new(sw_r.x + 3.0, sw_r.y + 3.0, 16.0, 16.0),
        if track_active {
            theme::active_theme().accent_hover
        } else if sw_hov {
            theme::hex(0xffffff)
        } else {
            theme::active_theme().text_primary
        },
    );
    if sw_hov && input.mouse_pressed {
        let paired_prop = match path {
            "transform.x" => Some((
                "transform.y",
                evaluate_clip_property_at(clip, "transform.y", local_t)
                    .unwrap_or(clip.transform.y),
            )),
            "transform.originX" => Some((
                "transform.originY",
                evaluate_clip_property_at(clip, "transform.originY", local_t)
                    .unwrap_or(clip.transform.origin_y.unwrap_or(0.0)),
            )),
            "transform.scaleX" => Some((
                "transform.scaleY",
                evaluate_clip_property_at(clip, "transform.scaleY", local_t)
                    .unwrap_or(clip.transform.scale_y.unwrap_or(clip.transform.scale)),
            )),
            "transform.shearX" => Some((
                "transform.shearY",
                evaluate_clip_property_at(clip, "transform.shearY", local_t)
                    .unwrap_or(clip.transform.shear_y.unwrap_or(0.0)),
            )),
            _ => None,
        };
        let mut next = state.manifest.clone();
        if track_active {
            disable_property_animation(&mut next, &clip.id, path, current_value);
            if let Some((pair_path, pair_val)) = paired_prop {
                disable_property_animation(&mut next, &clip.id, pair_path, pair_val);
            }
        } else {
            let _ = toggle_property_keyframe(
                &mut next,
                &clip.id,
                path,
                local_t,
                current_value,
                EasingType::EaseInOut,
            );
            if let Some((pair_path, pair_val)) = paired_prop {
                let _ = toggle_property_keyframe(
                    &mut next,
                    &clip.id,
                    pair_path,
                    local_t,
                    pair_val,
                    EasingType::EaseInOut,
                );
            }
            state.expanded_kf_props.insert(path.to_string());
        }
        state.commit_manifest(next);
    }

    // 2. `<>` toggle button next to stopwatch (matching reference image 2!)
    let ex_r = UiRect::new(x + 24.0, y, 22.0, 22.0);
    hits.register(format!("inspector:expr_toggle:{path}"), ex_r, 7);
    let ex_hov = in_scroll && ex_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let ex_open = state.expanded_kf_props.contains(path);
    if ex_open || ex_hov {
        ui.push_rounded_rect(
            ex_r,
            if ex_open { theme::active_theme().bg_active_control } else { theme::active_theme().bg_input_hover },
            5.0,
            if ex_open { theme::active_theme().accent } else { theme::active_theme().border_subtle },
            1.0,
        );
    }
    draw_icon(
        ui,
        text,
        Icon::CodeBrackets,
        UiRect::new(ex_r.x + 4.0, ex_r.y + 4.0, 14.0, 14.0),
        if ex_open {
            theme::active_theme().accent_hover
        } else if ex_hov {
            theme::active_theme().text_primary
        } else {
            theme::active_theme().text_secondary
        },
    );
    if ex_hov && input.mouse_pressed && !state.expanded_kf_props.remove(path) {
        state.expanded_kf_props.insert(path.to_string());
    }
}

/// Sleek iOS/Shrimply-style pill toggle switch matching Compositing `Visible` & Motion blur `Enabled`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_toggle_switch(
    ui: &mut UiBatchRenderer,
    hits: &mut HitMap,
    input: &InputState,
    scroll_view: UiRect,
    id: &str,
    rect: UiRect,
    checked: bool,
) -> bool {
    hits.register(id, rect, 7);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let hov = in_scroll && rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let track_r = rect.h * 0.5;
    let fill = if checked {
        if hov {
            theme::active_theme().accent_hover
        } else {
            theme::active_theme().accent
        }
    } else if hov {
        theme::active_theme().bg_input_hover
    } else {
        theme::active_theme().bg_input
    };
    ui.push_rounded_rect(rect, fill, track_r, [0.0; 4], 0.0);
    let thumb_r = (rect.h * 0.5 - 2.5).max(4.0);
    let thumb_x = if checked {
        rect.x + rect.w - thumb_r - 2.5
    } else {
        rect.x + thumb_r + 2.5
    };
    let thumb_y = rect.y + rect.h * 0.5;
    ui.push_circle(
        thumb_x,
        thumb_y,
        thumb_r,
        if checked {
            theme::active_theme().text_on_accent
        } else {
            theme::hex(0xf4f5f8)
        },
        [0.0; 4],
        0.0,
    );
    hov && input.mouse_pressed
}

/// Clean dark rounded dropdown button matching reference images (`Native v`, `Hold v`, `Off v`, `Bicubic v`, `Normal v`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_dropdown_pill(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    scroll_view: UiRect,
    id: &str,
    rect: UiRect,
    label: &str,
    open: bool,
) -> bool {
    hits.register(id, rect, 6);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let hov = in_scroll && rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    ui.push_rounded_rect(
        rect,
        if hov || open { theme::active_theme().bg_input_hover } else { theme::active_theme().bg_input },
        theme::active_theme().radius_control - 1.0,
        if open { theme::active_theme().accent } else { theme::active_theme().border_subtle },
        1.0,
    );
    text.draw_label(
        ui,
        UiRect::new(rect.x + 10.0, rect.y, (rect.w - 26.0).max(16.0), rect.h),
        label,
        TextStyle::ui(11.5, theme::active_theme().text_primary),
    );
    draw_icon(
        ui,
        text,
        Icon::ChevronDown,
        UiRect::new(rect.x + rect.w - 19.0, rect.y + (rect.h - 12.0) * 0.5, 12.0, 12.0),
        theme::active_theme().text_secondary,
    );
    hov && input.mouse_pressed
}

/// Standalone right-aligned stopwatch button (used on Playback `Speed`, matching reference image 1).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_single_stopwatch(
    state: &mut EditorState,
    clip: &Clip,
    path: &str,
    local_t: f64,
    current_value: f64,
    x: f32,
    y: f32,
    scroll_view: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) {
    let kfs = property_keyframes(clip, path).unwrap_or(&[]);
    let track_active = !kfs.is_empty();
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let sw_r = UiRect::new(x, y, 22.0, 22.0);
    hits.register(format!("inspector:stopwatch:{path}"), sw_r, 7);
    let sw_hov = in_scroll && sw_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if track_active {
        ui.push_rounded_rect(sw_r, theme::active_theme().accent_soft, 5.0, theme::active_theme().accent, 1.2);
    } else if sw_hov {
        ui.push_rounded_rect(sw_r, theme::active_theme().bg_input_hover, 5.0, theme::active_theme().border, 1.0);
    }
    draw_icon(
        ui,
        text,
        Icon::Stopwatch,
        UiRect::new(sw_r.x + 3.0, sw_r.y + 3.0, 16.0, 16.0),
        if track_active {
            theme::active_theme().accent_hover
        } else if sw_hov {
            theme::hex(0xffffff)
        } else {
            theme::active_theme().text_primary
        },
    );
    if sw_hov && input.mouse_pressed {
        let mut next = state.manifest.clone();
        if track_active {
            disable_property_animation(&mut next, &clip.id, path, current_value);
        } else {
            let _ = toggle_property_keyframe(
                &mut next,
                &clip.id,
                path,
                local_t,
                current_value,
                EasingType::EaseInOut,
            );
            state.expanded_kf_props.insert(path.to_string());
        }
        state.commit_manifest(next);
    }
}

/// Compact inline After Effects `< ◆ >` keyframe navigation bar shown when a property's
/// Stopwatch is ON or `<>` is toggled open.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_inline_keyframe_nav_bar(
    state: &mut EditorState,
    clip: &Clip,
    path: &str,
    local_t: f64,
    current_value: f64,
    x: f32,
    y: f32,
    w: f32,
    scroll_view: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) -> f32 {
    const EPS_TIME: f64 = 0.005;
    let kfs = property_keyframes(clip, path).unwrap_or(&[]);
    let on_kf = has_keyframe_at(clip, path, local_t);
    let prev_t = kfs.iter().rev().find(|k| k.time < local_t - EPS_TIME).map(|k| k.time);
    let next_t = kfs.iter().find(|k| k.time > local_t + EPS_TIME).map(|k| k.time);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);

    let bar = UiRect::new(x, y, w, 20.0);
    ui.push_rounded_rect(bar, theme::active_theme().bg_canvas, 5.0, theme::active_theme().border_subtle, 1.0);

    let info = if kfs.is_empty() {
        "No keyframes yet — click ⏱".to_string()
    } else {
        format!("{} keyframe(s) · Ease In-Out", kfs.len())
    };
    text.draw_label(
        ui,
        UiRect::new(bar.x + 8.0, bar.y, (bar.w - 64.0).max(40.0), bar.h),
        &info,
        TextStyle::mono(9.5, theme::active_theme().text_muted),
    );

    let mut cx = bar.x + bar.w - 50.0;
    // `<` previous keyframe
    let prev_r = UiRect::new(cx, bar.y + 2.0, 14.0, 16.0);
    hits.register(format!("inspector:kf_prev:{path}"), prev_r, 7);
    let prev_hov = in_scroll && prev_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    draw_icon(
        ui,
        text,
        Icon::ChevronLeft,
        UiRect::new(prev_r.x + 2.0, prev_r.y + 3.0, 10.0, 10.0),
        if prev_t.is_some() {
            if prev_hov { theme::active_theme().accent_hover } else { theme::active_theme().text_primary }
        } else {
            theme::with_alpha(theme::active_theme().text_muted, 0.35)
        },
    );
    if prev_hov && input.mouse_pressed {
        if let Some(pt) = prev_t {
            state.playhead_sec = (clip.timeline_start + pt).max(0.0);
        }
    }
    cx += 15.0;

    // `◆` add/remove keyframe at current playhead
    let dia_r = UiRect::new(cx, bar.y + 2.0, 16.0, 16.0);
    draw_keyframe_diamond_btn(
        ui,
        text,
        hits,
        input,
        &format!("inspector:kf:{path}"),
        dia_r,
        scroll_view,
        on_kf,
        || {
            let mut next = state.manifest.clone();
            if toggle_property_keyframe(
                &mut next,
                &clip.id,
                path,
                local_t,
                current_value,
                EasingType::EaseInOut,
            )
            .is_ok()
            {
                state.commit_manifest(next);
            }
        },
    );
    cx += 17.0;

    // `>` next keyframe
    let next_r = UiRect::new(cx, bar.y + 2.0, 14.0, 16.0);
    hits.register(format!("inspector:kf_next:{path}"), next_r, 7);
    let next_hov = in_scroll && next_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    draw_icon(
        ui,
        text,
        Icon::ChevronRight,
        UiRect::new(next_r.x + 2.0, next_r.y + 3.0, 10.0, 10.0),
        if next_t.is_some() {
            if next_hov { theme::active_theme().accent_hover } else { theme::active_theme().text_primary }
        } else {
            theme::with_alpha(theme::active_theme().text_muted, 0.35)
        },
    );
    if next_hov && input.mouse_pressed {
        if let Some(nt) = next_t {
            state.playhead_sec = (clip.timeline_start + nt).max(0.0);
        }
    }

    y + 24.0
}

pub(super) fn draw_keyframeable_clip_slider(
    state: &mut EditorState,
    clip: &Clip,
    local_t: f64,
    x: f32,
    y: f32,
    w: f32,
    scroll_view: UiRect,
    label: &str,
    prop: InspectorFloatProp,
    kf_path: Option<&str>,
    value: f32,
    min: f32,
    max: f32,
    formatted: &str,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    let right_ctrl_w = if kf_path.is_some() { 46.0 } else { 0.0 };
    let val_w = 56.0;
    let kf_expanded = kf_path.is_some_and(|p| {
        property_keyframes(clip, p).is_some_and(|k| !k.is_empty())
            || state.expanded_kf_props.contains(p)
    });
    text.draw_label(
        ui,
        UiRect::new(x, y, (w - val_w - right_ctrl_w - 8.0).max(32.0), 22.0),
        label,
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    let val_pill = UiRect::new(x + w - right_ctrl_w - val_w - 4.0, y + 1.0, val_w, 20.0);
    ui.push_rounded_rect(val_pill, theme::active_theme().bg_input, 5.0, theme::active_theme().border_subtle, 1.0);
    text.draw_label(
        ui,
        UiRect::new(val_pill.x + 4.0, val_pill.y, val_pill.w - 8.0, val_pill.h),
        formatted,
        TextStyle::mono(10.0, theme::active_theme().text_primary).with_align(TextAlign::Right),
    );
    if let Some(path) = kf_path {
        draw_right_clock_and_expr(
            state,
            clip,
            path,
            local_t,
            value as f64,
            x + w - right_ctrl_w,
            y,
            scroll_view,
            ui,
            text,
            hits,
            input,
        );
    }

    let sl_rect = UiRect::new(x, y + 22.0, w, 16.0);
    let norm = ((value - min) / (max - min).max(1e-5)).clamp(0.0, 1.0);
    let dragging = matches!(
        state.active_drag,
        Some(ActiveDrag::InspectorClipFloat { ref clip_id, prop: p, .. })
            if clip_id == &clip.id && p == prop
    );
    let (started, ptr_t) = draw_slider(
        ui,
        hits,
        input,
        &format!("inspector:slider:{prop:?}"),
        sl_rect,
        norm,
        dragging,
        6,
    );
    let inside_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if started && inside_scroll {
        state.active_drag = Some(ActiveDrag::InspectorClipFloat {
            clip_id: clip.id.clone(),
            prop,
            initial_manifest: state.manifest.clone(),
        });
        let next_v = min + ptr_t * (max - min);
        apply_clip_float_prop(state, &clip.id, prop, kf_path, local_t, next_v);
    } else if dragging && input.mouse_down {
        let t = ((input.mouse_pos[0] - sl_rect.x) / sl_rect.w.max(1.0)).clamp(0.0, 1.0);
        let next_v = min + t * (max - min);
        apply_clip_float_prop(state, &clip.id, prop, kf_path, local_t, next_v);
    }

    let mut next_y = y + 38.0;
    if let Some(path) = kf_path {
        if kf_expanded {
            next_y = draw_inline_keyframe_nav_bar(
                state,
                clip,
                path,
                local_t,
                value as f64,
                x,
                next_y,
                w,
                scroll_view,
                ui,
                text,
                hits,
                input,
            );
        }
    }
    next_y
}

pub(super) enum DeferredModAction {
    Toggle(String),
    Remove(String),
    Reset(String),
    Move(String, i32),
}

pub(super) fn upsert_keyframe_in_vec(
    list: &mut Vec<anakot_core::Keyframe>,
    key_prefix: &str,
    time_sec: f64,
    value: f64,
    easing: EasingType,
) {
    const EPS_TIME: f64 = 0.005;
    if let Some(existing) = list.iter_mut().find(|k| (k.time - time_sec).abs() <= EPS_TIME) {
        existing.value = value;
        return;
    }
    let existing_ids: std::collections::HashSet<&str> =
        list.iter().map(|k| k.id.as_str()).collect();
    let mut n = list.len() + 1;
    let id = loop {
        let cand = format!("kf-{key_prefix}-{n}");
        if !existing_ids.contains(cand.as_str()) {
            break cand;
        }
        n += 1;
    };
    list.push(anakot_core::Keyframe {
        id,
        time: time_sec,
        value,
        easing,
    });
    list.sort_by(|a, b| a.time.total_cmp(&b.time));
}

pub(crate) fn apply_clip_float_prop(
    state: &mut EditorState,
    clip_id: &str,
    prop: InspectorFloatProp,
    kf_path: Option<&str>,
    local_t: f64,
    val: f32,
) {
    match prop {
        InspectorFloatProp::LetterSpacing => {
            state.text_letter_spacing = val;
            return;
        }
        InspectorFloatProp::LineHeight => {
            state.text_line_height = val;
            return;
        }
        _ => {}
    }

    if let Some(c) = state.manifest.clips.iter_mut().find(|c| c.id == clip_id) {
        let mut effective_val = val as f64;
        match prop {
            InspectorFloatProp::PosX => c.transform.x = effective_val,
            InspectorFloatProp::PosY => c.transform.y = effective_val,
            InspectorFloatProp::AnchorX => c.transform.origin_x = Some(effective_val),
            InspectorFloatProp::AnchorY => c.transform.origin_y = Some(effective_val),
            InspectorFloatProp::ScaleX => {
                let prev_x = c.transform.scale_x.unwrap_or(c.transform.scale).max(0.05);
                let prev_y = c.transform.scale_y.unwrap_or(c.transform.scale);
                c.transform.scale_x = Some(effective_val);
                c.transform.scale = effective_val;
                if state.scale_locked {
                    let ratio = effective_val / prev_x;
                    c.transform.scale_y = Some((prev_y * ratio).clamp(0.05, 5.0));
                }
            }
            InspectorFloatProp::ScaleY => {
                let prev_x = c.transform.scale_x.unwrap_or(c.transform.scale);
                let prev_y = c.transform.scale_y.unwrap_or(c.transform.scale).max(0.05);
                c.transform.scale_y = Some(effective_val);
                if state.scale_locked {
                    let ratio = effective_val / prev_y;
                    let nx = (prev_x * ratio).clamp(0.05, 5.0);
                    c.transform.scale_x = Some(nx);
                    c.transform.scale = nx;
                }
            }
            InspectorFloatProp::ShearX => c.transform.shear_x = Some(effective_val),
            InspectorFloatProp::ShearY => c.transform.shear_y = Some(effective_val),
            InspectorFloatProp::Rotation => c.transform.rotation = effective_val,
            InspectorFloatProp::Opacity => {
                effective_val = effective_val.clamp(0.0, 1.0);
                c.transform.opacity = effective_val;
            }
            InspectorFloatProp::Volume => {
                effective_val = effective_val.clamp(0.0, 2.0);
                c.volume = effective_val;
            }
            InspectorFloatProp::Pan => {
                effective_val = effective_val.clamp(-1.0, 1.0);
                c.pan = Some(effective_val);
            }
            InspectorFloatProp::FadeIn => c.fade_in = Some(effective_val.max(0.0)),
            InspectorFloatProp::FadeOut => c.fade_out = Some(effective_val.max(0.0)),
            InspectorFloatProp::Speed => {
                if let Some(eff) = c.effect.as_mut() {
                    eff.speed = Some(effective_val);
                } else {
                    c.effect = Some(anakot_core::StripEffect {
                        effect_type: anakot_core::EffectStripType::Speed,
                        power: None,
                        angle: None,
                        transition: None,
                        blur: None,
                        speed: Some(effective_val),
                        input1: None,
                        input2: None,
                    });
                }
            }
            InspectorFloatProp::IntroDuration => {
                let mut tr = ClipTransitions::from_clip(c);
                tr.intro_duration = effective_val;
                let mut tmp = state.manifest.clone();
                let _ = set_clip_transitions(&mut tmp, clip_id, tr);
                state.manifest = tmp;
                return;
            }
            InspectorFloatProp::OutroDuration => {
                let mut tr = ClipTransitions::from_clip(c);
                tr.outro_duration = effective_val;
                if tr.linked {
                    tr.intro_duration = effective_val;
                }
                let mut tmp = state.manifest.clone();
                let _ = set_clip_transitions(&mut tmp, clip_id, tr);
                state.manifest = tmp;
                return;
            }
            InspectorFloatProp::TextSize => {
                ensure_text_data(c).size = effective_val;
            }
            InspectorFloatProp::OutlineWidth => {
                let t = ensure_text_data(c);
                let col = t
                    .outline
                    .as_ref()
                    .map(|o| o.color.clone())
                    .unwrap_or_else(|| "#0f0f12".to_string());
                t.outline = Some(TextOutline {
                    width: effective_val,
                    color: col,
                });
            }
            InspectorFloatProp::ShadowBlur => {
                let t = ensure_text_data(c);
                let mut sh = t.shadow.clone().unwrap_or(TextShadow {
                    dx: 2.0,
                    dy: 3.0,
                    blur: 6.0,
                    color: "#000000".to_string(),
                });
                sh.blur = effective_val;
                t.shadow = Some(sh);
            }
            InspectorFloatProp::TextShadowDx => {
                let t = ensure_text_data(c);
                let mut sh = t.shadow.clone().unwrap_or(TextShadow {
                    dx: 2.0,
                    dy: 3.0,
                    blur: 6.0,
                    color: "#000000".to_string(),
                });
                sh.dx = effective_val.clamp(-32.0, 32.0);
                t.shadow = Some(sh);
            }
            InspectorFloatProp::TextShadowDy => {
                let t = ensure_text_data(c);
                let mut sh = t.shadow.clone().unwrap_or(TextShadow {
                    dx: 2.0,
                    dy: 3.0,
                    blur: 6.0,
                    color: "#000000".to_string(),
                });
                sh.dy = effective_val.clamp(-32.0, 32.0);
                t.shadow = Some(sh);
            }
            InspectorFloatProp::TextBoxMargin => {
                ensure_text_data(c).box_margin = Some(effective_val.clamp(0.0, 48.0));
            }
            InspectorFloatProp::ShapeWidth => {
                let cw = state.manifest.width;
                let ch = state.manifest.height;
                let s = c
                    .shape
                    .get_or_insert_with(|| ShapeStripData::default_for_canvas(cw, ch));
                s.width = val.clamp(4.0, 3840.0);
                let max_r = 0.5 * s.width.min(s.height);
                s.corner_radius = s.corner_radius.clamp(0.0, max_r);
            }
            InspectorFloatProp::ShapeHeight => {
                let cw = state.manifest.width;
                let ch = state.manifest.height;
                let s = c
                    .shape
                    .get_or_insert_with(|| ShapeStripData::default_for_canvas(cw, ch));
                s.height = val.clamp(4.0, 2160.0);
                let max_r = 0.5 * s.width.min(s.height);
                s.corner_radius = s.corner_radius.clamp(0.0, max_r);
            }
            InspectorFloatProp::ShapeCornerRadius => {
                let cw = state.manifest.width;
                let ch = state.manifest.height;
                let s = c
                    .shape
                    .get_or_insert_with(|| ShapeStripData::default_for_canvas(cw, ch));
                let max_r = 0.5 * s.width.min(s.height);
                s.corner_radius = val.clamp(0.0, max_r);
            }
            InspectorFloatProp::ShapeStrokeWidth => {
                let cw = state.manifest.width;
                let ch = state.manifest.height;
                let s = c
                    .shape
                    .get_or_insert_with(|| ShapeStripData::default_for_canvas(cw, ch));
                let st = s.stroke.get_or_insert_with(|| {
                    ShapeStroke::new(DEFAULT_SHAPE_STROKE_COLOR, DEFAULT_SHAPE_STROKE_WIDTH)
                });
                st.width = val.clamp(0.5, 64.0);
            }
            InspectorFloatProp::MotionBlurAngle => {
                let mb = c.motion_blur.get_or_insert_with(anakot_core::ClipMotionBlur::default);
                mb.shutter_angle = effective_val.clamp(0.0, 360.0);
            }
            InspectorFloatProp::MotionBlurPhase => {
                let mb = c.motion_blur.get_or_insert_with(anakot_core::ClipMotionBlur::default);
                mb.shutter_phase = effective_val.clamp(-180.0, 180.0);
            }
            InspectorFloatProp::MotionBlurSamples => {
                let mb = c.motion_blur.get_or_insert_with(anakot_core::ClipMotionBlur::default);
                mb.samples = effective_val.round().clamp(2.0, 32.0) as u32;
            }
            InspectorFloatProp::LetterSpacing | InspectorFloatProp::LineHeight => {}
        }

        // If this property already has a keyframe track, upsert the keyframe at `local_t`
        // so dragging updates or auto-keys animation smoothly instead of snapping back!
        if let Some(path) = kf_path {
            let clamped_t = local_t.clamp(0.0, c.duration.max(0.0));
            if let Some(list) = c.keyframes.as_mut().and_then(|map| map.get_mut(path)) {
                if !list.is_empty() {
                    upsert_keyframe_in_vec(
                        list,
                        path,
                        clamped_t,
                        effective_val,
                        EasingType::EaseInOut,
                    );
                }
            }
        }
    }
}

pub(crate) fn property_keyframes<'a>(clip: &'a Clip, path: &str) -> Option<&'a [anakot_core::Keyframe]> {
    if let Some(rest) = path.strip_prefix("modifier.") {
        if let Some((mod_id, param_key)) = rest.split_once('.') {
            if let Some(vm) = clip.visual_modifiers.iter().find(|m| m.id == mod_id) {
                return vm.keyframes.get(param_key).map(Vec::as_slice);
            }
            if let Some(am) = clip.audio_modifiers.iter().find(|m| m.id == mod_id) {
                return am.keyframes.get(param_key).map(Vec::as_slice);
            }
            return None;
        }
    }
    clip.keyframes
        .as_ref()
        .and_then(|map| map.get(path))
        .map(Vec::as_slice)
}

pub(super) fn disable_property_animation(
    manifest: &mut anakot_core::ProjectManifest,
    clip_id: &str,
    path: &str,
    preserved_value: f64,
) {
    let Some(c) = manifest.clips.iter_mut().find(|c| c.id == clip_id) else {
        return;
    };
    if let Some(rest) = path.strip_prefix("modifier.") {
        if let Some((mod_id, param_key)) = rest.split_once('.') {
            if let Some(vm) = c.visual_modifiers.iter_mut().find(|m| m.id == mod_id) {
                vm.effect.set_param_f32(param_key, preserved_value as f32);
                vm.keyframes.remove(param_key);
                return;
            }
            if let Some(am) = c.audio_modifiers.iter_mut().find(|m| m.id == mod_id) {
                am.effect.set_param_f32(param_key, preserved_value as f32);
                am.keyframes.remove(param_key);
                return;
            }
        }
    }
    // Preserve current evaluated value into static base property before clearing keyframes.
    match path {
        "transform.x" => c.transform.x = preserved_value,
        "transform.y" => c.transform.y = preserved_value,
        "transform.originX" | "transform.anchorX" | "transform.origin_x" => {
            c.transform.origin_x = Some(preserved_value);
        }
        "transform.originY" | "transform.anchorY" | "transform.origin_y" => {
            c.transform.origin_y = Some(preserved_value);
        }
        "transform.scale" => c.transform.scale = preserved_value,
        "transform.scaleX" | "transform.scale_x" => {
            c.transform.scale_x = Some(preserved_value);
            c.transform.scale = preserved_value;
        }
        "transform.scaleY" | "transform.scale_y" => {
            c.transform.scale_y = Some(preserved_value);
        }
        "transform.shearX" | "transform.shear_x" => {
            c.transform.shear_x = Some(preserved_value);
        }
        "transform.shearY" | "transform.shear_y" => {
            c.transform.shear_y = Some(preserved_value);
        }
        "transform.rotation" => c.transform.rotation = preserved_value,
        "transform.opacity" => c.transform.opacity = preserved_value.clamp(0.0, 1.0),
        "volume" => c.volume = preserved_value.clamp(0.0, 2.0),
        "pan" => c.pan = Some(preserved_value.clamp(-1.0, 1.0)),
        _ => {}
    }
    if let Some(map) = c.keyframes.as_mut() {
        map.remove(path);
        if map.is_empty() {
            c.keyframes = None;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_keyframe_diamond_btn<F: FnOnce()>(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    id: &str,
    rect: UiRect,
    scroll_view: UiRect,
    active: bool,
    on_click: F,
) {
    hits.register(id, rect, 7);
    let hov = rect.contains(input.mouse_pos[0], input.mouse_pos[1])
        && scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let col = if active {
        theme::active_theme().accent_hover
    } else if hov {
        theme::active_theme().text_primary
    } else {
        theme::active_theme().text_muted
    };
    let cx = rect.x + rect.w * 0.5;
    let cy = rect.y + rect.h * 0.5;
    if active {
        ui.push_circle(cx, cy, 3.2, theme::active_theme().accent, [0.0; 4], 0.0);
    }
    let ic = rect.w.min(rect.h).clamp(11.0, 14.0);
    draw_icon(
        ui,
        text,
        Icon::Keyframes,
        UiRect::new(cx - ic * 0.5, cy - ic * 0.5, ic, ic),
        col,
    );

    if hov && input.mouse_pressed {
        on_click();
    }
}



pub(crate) fn default_text_strip_data() -> TextStripData {
    TextStripData {
        text: String::new(),
        size: 48.0,
        color: "#f0f0f5".to_string(),
        align: CoreTextAlign::Center,
        valign: None,
        wrap_width: None,
        outline: None,
        shadow: None,
        font_family: Some("Sans-Serif".to_string()),
        bold: Some(true),
        italic: Some(false),
        box_enabled: Some(false),
        box_color: None,
        box_margin: None,
        ..TextStripData::default()
    }
}



pub(crate) fn ensure_text_data(clip: &mut Clip) -> &mut TextStripData {
    clip.text.get_or_insert_with(default_text_strip_data)
}

