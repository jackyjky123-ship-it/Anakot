//! Contextual Properties panel for `StripType::Text` and `StripType::Shape` layers.
//!
//! Design goals:
//! - Compact pinned header (layer icon, clip name + type tag, close button) — NO tabs.
//! - Flat scrollable stack of collapsible sections with 28px headers and hairline dividers
//!   (no nested cards or competing accent outlines).
//! - Responsive narrow layout (`210–250px`): labels stack cleanly above controls instead of
//!   squeezing into one line; spacious two-column rows at `316px` and `420px`.
//! - Accent color reserved strictly for active toggles, input focus, and active keyframe state.
//! - Live coalesced Text editing (no "Apply Text" button): live updates while typing,
//!   one undo step on Enter or blur, Escape reverts, selection switch never leaks drafts.
//! - Only renderer-supported Text controls exposed (verified against `ui_preview.rs` & `pipe_export.rs`).
//! - Single-commit numeric drag fields & sliders via `ActiveDrag` `initial_manifest`.

use crate::state::{ActiveDrag, EditorState, InspectorFloatProp};
use crate::ui_inspector::{
    apply_clip_float_prop, commit_blurred_inspector_field, default_text_strip_data,
    draw_inline_keyframe_nav_bar, draw_right_clock_and_expr, draw_scrubbable_pill, easing_label,
    ensure_text_data, property_keyframes, QUICK_HEX_COLORS,
};
use anakot_core::{
    evaluate_clip_property_at, infer_strip_type, set_clip_transitions, BlendMode, Clip,
    ClipTransform, ClipTransitions, ShapeKind, ShapeStripData, ShapeStroke, StripType,
    TextAlign as CoreTextAlign, TextOutline, TextShadow, TextValign as CoreTextValign,
    TransitionPlacement, TransitionPreset, DEFAULT_SHAPE_FILL, DEFAULT_SHAPE_STROKE_COLOR,
    DEFAULT_SHAPE_STROKE_WIDTH,
};
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme::{
    self, ACCENT_LAVENDER, ACCENT_MAUVE, ACCENT_SOFT, BG_ACTIVE_CONTROL, BG_CARD, BG_ELEVATED,
    BG_INPUT, BG_INPUT_HOVER, BORDER, BORDER_SUBTLE, RADIUS_CONTROL, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use anakot_ui::{
    draw_icon, draw_icon_button, draw_slider, draw_text_button, draw_text_input, ButtonTone,
    HitMap, Icon, InputState, TextAlign, TextEditState, TextRenderer, TextStyle,
};

/// Content width below which labels stack cleanly above controls (covers 210–250px inspector).
const STACK_THRESHOLD_W: f32 = 236.0;
/// Standard flat collapsible section header height.
const SECTION_HEADER_H: f32 = 28.0;

/// Returns `true` when `clip` uses the flat Contextual Properties panel (`Text` or `Shape`)
/// rather than the tabbed Video/Image/Motion/Audio inspector.
pub fn uses_contextual_properties(clip: &Clip) -> bool {
    matches!(
        infer_strip_type(clip),
        StripType::Text | StripType::Shape
    )
}

/// Render the compact pinned header (layer icon, name/type summary, close button) above the
/// scrollable body. Returns `Some(next_top_y)`, or `None` if the close button deselected the clip.
#[allow(clippy::too_many_arguments)]
pub fn render_properties_header(
    state: &mut EditorState,
    clip: &Clip,
    rect: UiRect,
    inner_x: f32,
    top_y: f32,
    inner_w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) -> Option<f32> {
    let strip_type = infer_strip_type(clip);
    let (icon, type_label) = match strip_type {
        StripType::Shape => (Icon::Shapes, "Shape"),
        _ => (Icon::TextLayer, "Text"),
    };

    let hdr_h = 30.0;
    let icon_r = UiRect::new(inner_x, top_y + 4.0, 22.0, 22.0);
    ui.push_rounded_rect(icon_r, BG_ELEVATED, 6.0, BORDER_SUBTLE, 1.0);
    draw_icon(
        ui,
        icon,
        UiRect::new(icon_r.x + 4.0, icon_r.y + 4.0, 14.0, 14.0),
        TEXT_SECONDARY,
    );

    let close_size = 20.0;
    let close_r = UiRect::new(
        inner_x + inner_w - close_size,
        top_y + (hdr_h - close_size) * 0.5,
        close_size,
        close_size,
    );
    hits.register("inspector:deselect", close_r, 6);
    let close_hov = close_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if close_hov {
        ui.push_rounded_rect(close_r, BG_INPUT_HOVER, 5.0, BORDER_SUBTLE, 1.0);
    }
    draw_icon(
        ui,
        Icon::Close,
        UiRect::new(close_r.x + 4.0, close_r.y + 4.0, 12.0, 12.0),
        if close_hov { TEXT_PRIMARY } else { TEXT_MUTED },
    );
    if close_hov && input.mouse_pressed {
        state.select_single_clip(None);
        return None;
    }

    let show_tag = inner_w >= 176.0;
    let tag_w = if show_tag { 42.0 } else { 0.0 };
    let tag_gap = if show_tag { 6.0 } else { 0.0 };
    let name_x = icon_r.x + icon_r.w + 8.0;
    let name_w = (close_r.x - name_x - tag_w - tag_gap - 6.0).max(40.0);

    text.draw_label(
        ui,
        UiRect::new(name_x, top_y, name_w, hdr_h),
        &clip.name,
        TextStyle::ui_bold(12.0, TEXT_PRIMARY),
    );

    if show_tag {
        let tag_r = UiRect::new(
            close_r.x - tag_w - 6.0,
            top_y + (hdr_h - 18.0) * 0.5,
            tag_w,
            18.0,
        );
        ui.push_rounded_rect(tag_r, BG_ELEVATED, 4.0, BORDER_SUBTLE, 1.0);
        text.draw_label(
            ui,
            tag_r,
            type_label,
            TextStyle::ui(10.0, TEXT_MUTED).with_align(TextAlign::Center),
        );
    }

    let sep_y = top_y + hdr_h + 6.0;
    ui.push_line([rect.x, sep_y], [rect.x + rect.w, sep_y], 1.0, BORDER_SUBTLE);
    Some(sep_y + 4.0)
}

/// Render the scrollable body of the Contextual Properties panel for `Text` or `Shape`.
#[allow(clippy::too_many_arguments)]
pub fn render_properties_body(
    state: &mut EditorState,
    clip: &Clip,
    x: f32,
    y: f32,
    w: f32,
    scroll_view: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    match infer_strip_type(clip) {
        StripType::Shape => {
            render_shape_properties(state, clip, x, y, w, scroll_view, ui, text, hits, input)
        }
        _ => render_text_properties(state, clip, x, y, w, scroll_view, ui, text, hits, input),
    }
}

/// Normalize a user-typed hex color string into `#rrggbb` (or `#rrggbbaa`), returning `None` if invalid.
pub fn normalize_hex_color(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_start_matches('#');
    if !trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match trimmed.len() {
        3 => {
            let bytes = trimmed.as_bytes();
            let mut out = String::with_capacity(7);
            out.push('#');
            for &b in bytes {
                let c = (b as char).to_ascii_lowercase();
                out.push(c);
                out.push(c);
            }
            Some(out)
        }
        6 | 8 => Some(format!("#{}", trimmed.to_ascii_lowercase())),
        _ => None,
    }
}

/// Parse `#rgb`, `#rrggbb`, or `#rrggbbaa` into RGBA floats, falling back to `fallback`.
pub fn parse_hex_rgba(hex: &str, fallback: [f32; 4]) -> [f32; 4] {
    let Some(norm) = normalize_hex_color(hex) else {
        return fallback;
    };
    let s = norm.trim_start_matches('#');
    let r = u8::from_str_radix(&s[0..2], 16).ok();
    let g = u8::from_str_radix(&s[2..4], 16).ok();
    let b = u8::from_str_radix(&s[4..6], 16).ok();
    let a = if s.len() == 8 {
        u8::from_str_radix(&s[6..8], 16).ok()
    } else {
        Some(255)
    };
    match (r, g, b, a) {
        (Some(r), Some(g), Some(b), Some(a)) => [
            r as f32 / 255.0,
            g as f32 / 255.0,
            b as f32 / 255.0,
            a as f32 / 255.0,
        ],
        _ => fallback,
    }
}

// ---------------------------------------------------------------------------
// Text Properties Panel
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn render_text_properties(
    state: &mut EditorState,
    clip: &Clip,
    x: f32,
    mut y: f32,
    w: f32,
    scroll_view: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    let stacked = w < STACK_THRESHOLD_W;
    let local_t = (state.playhead_sec - clip.timeline_start).clamp(0.0, clip.duration);

    // Consume pending focus request when a Text layer was just quick-added.
    // Guard against re-focusing if the user/test is actively blurring out of this field.
    if state.pending_text_focus_clip_id.as_deref() == Some(clip.id.as_str()) {
        state.pending_text_focus_clip_id = None;
        if state.prev_focused_field.as_deref() != Some("inspector:clip_text_input") {
            input.focus("inspector:clip_text_input");
            state.clip_text_edit.selection_anchor = Some(0);
            state.clip_text_edit.cursor = state.clip_text_edit.text.len();
        }
    }

    // -----------------------------------------------------------------------
    // Section 1: Text (expanded by default on newly added Text)
    // -----------------------------------------------------------------------
    let (next_y, toggled) = draw_section_header(
        ui,
        text,
        hits,
        input,
        scroll_view,
        "inspector:prop_text_toggle",
        x,
        y,
        w,
        "Text",
        state.prop_text_collapsed,
        None,
    );
    if toggled {
        state.prop_text_collapsed = !state.prop_text_collapsed;
    }
    y = next_y;

    if !state.prop_text_collapsed {
        y += 6.0;

        // Content: live text field, NO "Apply Text" button.
        text.draw_label(
            ui,
            UiRect::new(x, y, w, 16.0),
            "Content",
            TextStyle::ui(11.0, TEXT_SECONDARY),
        );
        y += 18.0;
        let content_input_r = UiRect::new(x, y, w, 32.0);
        if input.mouse_pressed
            && input.is_focused("inspector:clip_text_input")
            && !content_input_r.contains(input.mouse_pos[0], input.mouse_pos[1])
        {
            input.blur();
            state.flush_pending_text_draft();
        }
        let txt_res = draw_text_input(
            ui,
            text,
            hits,
            input,
            "inspector:clip_text_input",
            content_input_r,
            &mut state.clip_text_edit,
            "Enter text…",
            false,
            state.time_sec,
            6,
        );
        if txt_res.changed {
            let live_text = state.clip_text_edit.text.clone();
            state.update_text_draft_live(&clip.id, live_text);
        }
        if txt_res.cancelled {
            state.cancel_text_draft();
        } else if txt_res.submitted {
            let _ = state.commit_text_draft();
        }
        y += 40.0;

        let td = clip.text.clone().unwrap_or_else(default_text_strip_data);
        let font_family = td.font_family.as_deref().unwrap_or("Sans-Serif");
        let is_bold = td.bold.unwrap_or(true);
        let is_italic = td.italic.unwrap_or(false);

        // Typography: Font + Bold/Italic
        let (ctrl_x, ctrl_w, row_y) = begin_property_row(ui, text, x, y, w, "Font", stacked);
        let style_btn_w = 28.0;
        let font_w = (ctrl_w - style_btn_w * 2.0 - 8.0).max(64.0);
        let font_label = if stacked || font_w < 104.0 {
            match font_family {
                "Sans-Serif" => "Sans",
                "Monospace" => "Mono",
                other => other,
            }
        } else {
            font_family
        };
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "inspector:text_font",
            UiRect::new(ctrl_x, row_y, font_w, 26.0),
            font_label,
            None,
            ButtonTone::Filled,
            6.0,
            6,
        )
        .clicked
        {
            let next_fam = if font_family.eq_ignore_ascii_case("monospace") {
                "Sans-Serif"
            } else {
                "Monospace"
            };
            let mut next = state.manifest.clone();
            if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                ensure_text_data(c).font_family = Some(next_fam.to_string());
            }
            state.commit_manifest(next);
        }
        if draw_toggle_chip(
            ui,
            text,
            hits,
            input,
            scroll_view,
            "inspector:text_bold",
            UiRect::new(ctrl_x + font_w + 4.0, row_y, style_btn_w, 26.0),
            "B",
            is_bold,
        ) {
            let mut next = state.manifest.clone();
            if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                let t = ensure_text_data(c);
                t.bold = Some(!t.bold.unwrap_or(true));
            }
            state.commit_manifest(next);
        }
        if draw_toggle_chip(
            ui,
            text,
            hits,
            input,
            scroll_view,
            "inspector:text_italic",
            UiRect::new(ctrl_x + font_w + 4.0 + style_btn_w + 4.0, row_y, style_btn_w, 26.0),
            "I",
            is_italic,
        ) {
            let mut next = state.manifest.clone();
            if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                let t = ensure_text_data(c);
                t.italic = Some(!t.italic.unwrap_or(false));
            }
            state.commit_manifest(next);
        }
        y = row_y + 34.0;

        // Size: numeric drag pill + slider (single commit per drag)
        y = draw_numeric_slider_row(
            state,
            clip,
            0.0,
            x,
            y,
            w,
            scroll_view,
            stacked,
            "Size",
            InspectorFloatProp::TextSize,
            td.size as f32,
            12.0,
            140.0,
            0.5,
            &format!("{:.0} px", td.size),
            ui,
            text,
            hits,
            input,
        );

        // Color: swatch + hex field + quick swatches
        let mut color_edit = state.text_color_hex_edit.clone();
        let (next_y, picked_color) = draw_color_hex_row(
            x,
            y,
            w,
            scroll_view,
            stacked,
            "Color",
            "inspector:text_color_hex",
            "inspector:text_color",
            &td.color,
            &mut color_edit,
            state.time_sec,
            ui,
            text,
            hits,
            input,
        );
        state.text_color_hex_edit = color_edit;
        if let Some(new_hex) = picked_color {
            state.text_color_hex_edit.set_text(&new_hex);
            let mut next = state.manifest.clone();
            if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                ensure_text_data(c).color = new_hex;
            }
            state.commit_manifest(next);
        }
        y = next_y;

        // Alignment: Left | Center | Right
        let (ctrl_x, ctrl_w, row_y) = begin_property_row(ui, text, x, y, w, "Align", stacked);
        let align_idx = match td.align {
            CoreTextAlign::Left => 0,
            CoreTextAlign::Center => 1,
            CoreTextAlign::Right => 2,
        };
        if let Some(clicked) = draw_segmented_control(
            ui,
            text,
            hits,
            input,
            scroll_view,
            "inspector:text_align",
            UiRect::new(ctrl_x, row_y, ctrl_w, 26.0),
            &["Left", "Center", "Right"],
            align_idx,
        ) {
            let mut next = state.manifest.clone();
            if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                ensure_text_data(c).align = match clicked {
                    0 => CoreTextAlign::Left,
                    1 => CoreTextAlign::Center,
                    _ => CoreTextAlign::Right,
                };
            }
            state.commit_manifest(next);
        }
        y = row_y + 34.0;

        // Disclosure for renderer-supported extra controls (Line Height, Vertical Align,
        // Outline, Shadow offset/color, Background Box padding/color).
        // Intentionally excludes unsupported fields (`letter_spacing`, `shadow.blur`).
        let disc_r = UiRect::new(x, y, w, 24.0);
        hits.register("inspector:prop_text_extras_toggle", disc_r, 6);
        let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
        let disc_hov = in_scroll && disc_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
        if disc_hov {
            ui.push_rounded_rect(disc_r, theme::with_alpha(BG_INPUT, 0.5), 5.0, [0.0; 4], 0.0);
        }
        draw_icon(
            ui,
            if state.prop_text_extras_expanded {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            },
            UiRect::new(disc_r.x + 2.0, disc_r.y + 6.0, 12.0, 12.0),
            if disc_hov { TEXT_PRIMARY } else { TEXT_MUTED },
        );
        text.draw_label(
            ui,
            UiRect::new(disc_r.x + 18.0, disc_r.y, disc_r.w - 20.0, disc_r.h),
            "More Style",
            TextStyle::ui(11.0, if disc_hov || state.prop_text_extras_expanded { TEXT_PRIMARY } else { TEXT_SECONDARY }),
        );
        if disc_hov && input.mouse_pressed {
            state.prop_text_extras_expanded = !state.prop_text_extras_expanded;
        }
        y += 28.0;

        if state.prop_text_extras_expanded {
            // Vertical Align (rendered by both ui_preview.rs and pipe_export.rs)
            let (ctrl_x, ctrl_w, row_y) =
                begin_property_row(ui, text, x, y, w, "Vertical", stacked);
            let valign_idx = match td.valign {
                Some(CoreTextValign::Top) => 0,
                Some(CoreTextValign::Middle) => 1,
                Some(CoreTextValign::Bottom) | None => 2,
            };
            if let Some(clicked) = draw_segmented_control(
                ui,
                text,
                hits,
                input,
                scroll_view,
                "inspector:text_valign",
                UiRect::new(ctrl_x, row_y, ctrl_w, 24.0),
                &["Top", "Mid", "Bottom"],
                valign_idx,
            ) {
                let mut next = state.manifest.clone();
                if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                    ensure_text_data(c).valign = Some(match clicked {
                        0 => CoreTextValign::Top,
                        1 => CoreTextValign::Middle,
                        _ => CoreTextValign::Bottom,
                    });
                }
                state.commit_manifest(next);
            }
            y = row_y + 32.0;

            // Line Height (rendered live by ui_preview.rs)
            y = draw_numeric_slider_row(
                state,
                clip,
                0.0,
                x,
                y,
                w,
                scroll_view,
                stacked,
                "Line Height",
                InspectorFloatProp::LineHeight,
                state.text_line_height,
                0.8,
                2.4,
                0.01,
                &format!("{:.2} x", state.text_line_height),
                ui,
                text,
                hits,
                input,
            );

            // Outline toggle + width + color (rendered by preview & export)
            let has_outline = td.outline.is_some();
            if draw_toggle_header_row(
                ui,
                text,
                hits,
                input,
                scroll_view,
                "inspector:text_outline_toggle",
                x,
                y,
                w,
                "Outline",
                has_outline,
            ) {
                let mut next = state.manifest.clone();
                if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                    let t = ensure_text_data(c);
                    t.outline = if t.outline.is_some() {
                        None
                    } else {
                        let col = normalize_hex_color(&state.text_outline_color_hex_edit.text)
                            .unwrap_or_else(|| "#11111b".to_string());
                        Some(TextOutline { width: 2.0, color: col })
                    };
                }
                state.commit_manifest(next);
            }
            y += 28.0;

            if let Some(outline) = &td.outline {
                y = draw_numeric_slider_row(
                    state,
                    clip,
                    0.0,
                    x,
                    y,
                    w,
                    scroll_view,
                    stacked,
                    "Width",
                    InspectorFloatProp::OutlineWidth,
                    outline.width as f32,
                    0.5,
                    16.0,
                    0.1,
                    &format!("{:.1} px", outline.width),
                    ui,
                    text,
                    hits,
                    input,
                );
                let mut out_hex = state.text_outline_color_hex_edit.clone();
                let (next_y, picked_out) = draw_color_hex_row(
                    x,
                    y,
                    w,
                    scroll_view,
                    stacked,
                    "Outline Col",
                    "inspector:text_outline_color_hex",
                    "inspector:text_outline_swatch",
                    &outline.color,
                    &mut out_hex,
                    state.time_sec,
                    ui,
                    text,
                    hits,
                    input,
                );
                state.text_outline_color_hex_edit = out_hex;
                if let Some(new_hex) = picked_out {
                    state.text_outline_color_hex_edit.set_text(&new_hex);
                    let mut next = state.manifest.clone();
                    if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                        if let Some(out) = ensure_text_data(c).outline.as_mut() {
                            out.color = new_hex;
                        }
                    }
                    state.commit_manifest(next);
                }
                y = next_y;
            }

            // Shadow toggle + X/Y offset + color (dx/dy/color rendered by preview & export; blur omitted)
            let has_shadow = td.shadow.is_some();
            if draw_toggle_header_row(
                ui,
                text,
                hits,
                input,
                scroll_view,
                "inspector:text_shadow_toggle",
                x,
                y,
                w,
                "Shadow",
                has_shadow,
            ) {
                let mut next = state.manifest.clone();
                if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                    let t = ensure_text_data(c);
                    t.shadow = if t.shadow.is_some() {
                        None
                    } else {
                        let col = normalize_hex_color(&state.text_shadow_color_hex_edit.text)
                            .unwrap_or_else(|| "#000000".to_string());
                        Some(TextShadow {
                            dx: 2.0,
                            dy: 3.0,
                            blur: 6.0,
                            color: col,
                        })
                    };
                }
                state.commit_manifest(next);
            }
            y += 28.0;

            if let Some(shadow) = &td.shadow {
                let (ctrl_x, ctrl_w, row_y) =
                    begin_property_row(ui, text, x, y, w, "Offset", stacked);
                let half = (ctrl_w - 6.0) * 0.5;
                draw_scrubbable_pill(
                    state,
                    clip,
                    0.0,
                    UiRect::new(ctrl_x, row_y, half, 26.0),
                    scroll_view,
                    "X",
                    &format!("{:.0} px", shadow.dx),
                    InspectorFloatProp::TextShadowDx,
                    None,
                    shadow.dx as f32,
                    -24.0,
                    24.0,
                    0.25,
                    None,
                    ui,
                    text,
                    hits,
                    input,
                );
                draw_scrubbable_pill(
                    state,
                    clip,
                    0.0,
                    UiRect::new(ctrl_x + half + 6.0, row_y, half, 26.0),
                    scroll_view,
                    "Y",
                    &format!("{:.0} px", shadow.dy),
                    InspectorFloatProp::TextShadowDy,
                    None,
                    shadow.dy as f32,
                    -24.0,
                    24.0,
                    0.25,
                    None,
                    ui,
                    text,
                    hits,
                    input,
                );
                y = row_y + 32.0;

                let mut sh_hex = state.text_shadow_color_hex_edit.clone();
                let (next_y, picked_sh) = draw_color_hex_row(
                    x,
                    y,
                    w,
                    scroll_view,
                    stacked,
                    "Shadow Col",
                    "inspector:text_shadow_color_hex",
                    "inspector:text_shadow_swatch",
                    &shadow.color,
                    &mut sh_hex,
                    state.time_sec,
                    ui,
                    text,
                    hits,
                    input,
                );
                state.text_shadow_color_hex_edit = sh_hex;
                if let Some(new_hex) = picked_sh {
                    state.text_shadow_color_hex_edit.set_text(&new_hex);
                    let mut next = state.manifest.clone();
                    if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                        if let Some(sh) = ensure_text_data(c).shadow.as_mut() {
                            sh.color = new_hex;
                        }
                    }
                    state.commit_manifest(next);
                }
                y = next_y;
            }

            // Background Box toggle + padding + color (rendered by preview & export)
            let has_box = td.box_enabled.unwrap_or(false);
            if draw_toggle_header_row(
                ui,
                text,
                hits,
                input,
                scroll_view,
                "inspector:text_box_toggle",
                x,
                y,
                w,
                "Background",
                has_box,
            ) {
                let mut next = state.manifest.clone();
                if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                    let t = ensure_text_data(c);
                    let next_on = !t.box_enabled.unwrap_or(false);
                    t.box_enabled = Some(next_on);
                    if next_on && t.box_color.is_none() {
                        t.box_color = Some(
                            normalize_hex_color(&state.text_box_color_hex_edit.text)
                                .unwrap_or_else(|| "#181825".to_string()),
                        );
                    }
                }
                state.commit_manifest(next);
            }
            y += 28.0;

            if has_box {
                let margin = td.box_margin.unwrap_or(10.0) as f32;
                y = draw_numeric_slider_row(
                    state,
                    clip,
                    0.0,
                    x,
                    y,
                    w,
                    scroll_view,
                    stacked,
                    "Padding",
                    InspectorFloatProp::TextBoxMargin,
                    margin,
                    0.0,
                    40.0,
                    0.25,
                    &format!("{:.0} px", margin),
                    ui,
                    text,
                    hits,
                    input,
                );

                let box_col = td.box_color.as_deref().unwrap_or("#181825");
                let mut box_hex = state.text_box_color_hex_edit.clone();
                let (next_y, picked_box) = draw_color_hex_row(
                    x,
                    y,
                    w,
                    scroll_view,
                    stacked,
                    "Box Color",
                    "inspector:text_box_color_hex",
                    "inspector:text_box_swatch",
                    box_col,
                    &mut box_hex,
                    state.time_sec,
                    ui,
                    text,
                    hits,
                    input,
                );
                state.text_box_color_hex_edit = box_hex;
                if let Some(new_hex) = picked_box {
                    state.text_box_color_hex_edit.set_text(&new_hex);
                    let mut next = state.manifest.clone();
                    if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                        ensure_text_data(c).box_color = Some(new_hex);
                    }
                    state.commit_manifest(next);
                }
                y = next_y;
            }
        }
        y += 4.0;
    }

    y = draw_section_separator(ui, x, y, w);

    // -----------------------------------------------------------------------
    // Section 2: Transform (collapsed by default)
    // -----------------------------------------------------------------------
    y = render_flat_transform_section(
        state,
        clip,
        local_t,
        x,
        y,
        w,
        scroll_view,
        stacked,
        ui,
        text,
        hits,
        input,
    );
    y = draw_section_separator(ui, x, y, w);

    // -----------------------------------------------------------------------
    // Section 3: Transitions (collapsed by default)
    // -----------------------------------------------------------------------
    y = render_flat_transitions_section(
        state,
        clip,
        x,
        y,
        w,
        scroll_view,
        stacked,
        ui,
        text,
        hits,
        input,
    );
    y = draw_section_separator(ui, x, y, w);

    // -----------------------------------------------------------------------
    // Section 4: Details (collapsed by default)
    // -----------------------------------------------------------------------
    y = render_flat_details_section(
        state,
        clip,
        x,
        y,
        w,
        scroll_view,
        stacked,
        ui,
        text,
        hits,
        input,
    );

    y + 12.0
}

// ---------------------------------------------------------------------------
// Shape Properties Panel
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn render_shape_properties(
    state: &mut EditorState,
    clip: &Clip,
    x: f32,
    mut y: f32,
    w: f32,
    scroll_view: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    let stacked = w < STACK_THRESHOLD_W;
    let local_t = (state.playhead_sec - clip.timeline_start).clamp(0.0, clip.duration);

    let shape = clip.shape.clone().unwrap_or_else(|| {
        ShapeStripData::default_for_canvas(state.manifest.width, state.manifest.height)
    });

    // -----------------------------------------------------------------------
    // Section 1: Shape (expanded by default on newly added Shape)
    // -----------------------------------------------------------------------
    let (next_y, toggled) = draw_section_header(
        ui,
        text,
        hits,
        input,
        scroll_view,
        "inspector:prop_shape_toggle",
        x,
        y,
        w,
        "Shape",
        state.prop_shape_collapsed,
        None,
    );
    if toggled {
        state.prop_shape_collapsed = !state.prop_shape_collapsed;
    }
    y = next_y;

    if !state.prop_shape_collapsed {
        y += 6.0;

        // Shape Kind segmented control (Rectangle | Rounded Rectangle | Ellipse)
        let (ctrl_x, ctrl_w, row_y) = begin_property_row(ui, text, x, y, w, "Kind", stacked);
        let kind_idx = ShapeKind::ALL
            .iter()
            .position(|&k| k == shape.kind)
            .unwrap_or(1);
        let labels: [&str; 3] = if ctrl_w < 200.0 {
            [
                ShapeKind::Rectangle.short_label(),
                ShapeKind::RoundedRectangle.short_label(),
                ShapeKind::Ellipse.short_label(),
            ]
        } else {
            ["Rectangle", "Rounded", "Ellipse"]
        };
        if let Some(clicked) = draw_segmented_control(
            ui,
            text,
            hits,
            input,
            scroll_view,
            "inspector:shape_kind",
            UiRect::new(ctrl_x, row_y, ctrl_w, 26.0),
            &labels,
            kind_idx,
        ) {
            let new_kind = ShapeKind::ALL[clicked.min(ShapeKind::ALL.len() - 1)];
            if new_kind != shape.kind {
                let cw = state.manifest.width;
                let ch = state.manifest.height;
                let mut next = state.manifest.clone();
                if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                    let s = c
                        .shape
                        .get_or_insert_with(|| ShapeStripData::default_for_canvas(cw, ch));
                    s.kind = new_kind;
                }
                state.commit_manifest(next);
            }
        }
        y = row_y + 34.0;

        // Width & Height numeric drag fields (single-commit drag, no keyframes)
        let (ctrl_x, ctrl_w, row_y) = begin_property_row(ui, text, x, y, w, "Size", stacked);
        let half = (ctrl_w - 6.0) * 0.5;
        draw_scrubbable_pill(
            state,
            clip,
            0.0,
            UiRect::new(ctrl_x, row_y, half, 26.0),
            scroll_view,
            "W",
            &format!("{:.0} px", shape.width),
            InspectorFloatProp::ShapeWidth,
            None,
            shape.width,
            4.0,
            3840.0,
            2.0,
            None,
            ui,
            text,
            hits,
            input,
        );
        draw_scrubbable_pill(
            state,
            clip,
            0.0,
            UiRect::new(ctrl_x + half + 6.0, row_y, half, 26.0),
            scroll_view,
            "H",
            &format!("{:.0} px", shape.height),
            InspectorFloatProp::ShapeHeight,
            None,
            shape.height,
            4.0,
            2160.0,
            2.0,
            None,
            ui,
            text,
            hits,
            input,
        );
        y = row_y + 34.0;

        // Corner Radius (only for RoundedRectangle)
        if shape.kind == ShapeKind::RoundedRectangle {
            let max_r = (0.5 * shape.width.min(shape.height)).max(1.0);
            y = draw_numeric_slider_row(
                state,
                clip,
                0.0,
                x,
                y,
                w,
                scroll_view,
                stacked,
                "Radius",
                InspectorFloatProp::ShapeCornerRadius,
                shape.corner_radius.clamp(0.0, max_r),
                0.0,
                max_r,
                0.5,
                &format!("{:.0} px", shape.corner_radius.clamp(0.0, max_r)),
                ui,
                text,
                hits,
                input,
            );
        }

        // Fill toggle + color swatch & hex input
        let fill_on = shape.fill.is_some();
        if draw_toggle_header_row(
            ui,
            text,
            hits,
            input,
            scroll_view,
            "inspector:shape_fill_toggle",
            x,
            y,
            w,
            "Fill",
            fill_on,
        ) {
            let cw = state.manifest.width;
            let ch = state.manifest.height;
            let mut next = state.manifest.clone();
            if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                let s = c
                    .shape
                    .get_or_insert_with(|| ShapeStripData::default_for_canvas(cw, ch));
                if s.fill.is_some() {
                    s.fill = None;
                } else {
                    let col = normalize_hex_color(&state.shape_fill_hex_edit.text)
                        .unwrap_or_else(|| DEFAULT_SHAPE_FILL.to_string());
                    s.fill = Some(col.clone());
                    state.shape_fill_hex_edit.set_text(col);
                }
            }
            state.commit_manifest(next);
        }
        y += 28.0;

        if let Some(fill_hex_cur) = &shape.fill {
            let mut fill_edit = state.shape_fill_hex_edit.clone();
            let (next_y, picked_fill) = draw_color_hex_row(
                x,
                y,
                w,
                scroll_view,
                stacked,
                "Fill Color",
                "inspector:shape_fill_hex",
                "inspector:shape_fill_swatch",
                fill_hex_cur,
                &mut fill_edit,
                state.time_sec,
                ui,
                text,
                hits,
                input,
            );
            state.shape_fill_hex_edit = fill_edit;
            if let Some(new_hex) = picked_fill {
                state.shape_fill_hex_edit.set_text(&new_hex);
                let cw = state.manifest.width;
                let ch = state.manifest.height;
                let mut next = state.manifest.clone();
                if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                    let s = c
                        .shape
                        .get_or_insert_with(|| ShapeStripData::default_for_canvas(cw, ch));
                    s.fill = Some(new_hex);
                }
                state.commit_manifest(next);
            }
            y = next_y;
        }

        // Stroke toggle + color + width
        let stroke_on = shape.stroke.is_some();
        if draw_toggle_header_row(
            ui,
            text,
            hits,
            input,
            scroll_view,
            "inspector:shape_stroke_toggle",
            x,
            y,
            w,
            "Stroke",
            stroke_on,
        ) {
            let cw = state.manifest.width;
            let ch = state.manifest.height;
            let mut next = state.manifest.clone();
            if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                let s = c
                    .shape
                    .get_or_insert_with(|| ShapeStripData::default_for_canvas(cw, ch));
                if s.stroke.is_some() {
                    s.stroke = None;
                } else {
                    let col = normalize_hex_color(&state.shape_stroke_hex_edit.text)
                        .unwrap_or_else(|| DEFAULT_SHAPE_STROKE_COLOR.to_string());
                    s.stroke = Some(ShapeStroke::new(col.clone(), DEFAULT_SHAPE_STROKE_WIDTH));
                    state.shape_stroke_hex_edit.set_text(col);
                }
            }
            state.commit_manifest(next);
        }
        y += 28.0;

        if let Some(stroke) = &shape.stroke {
            let mut stroke_edit = state.shape_stroke_hex_edit.clone();
            let (next_y, picked_stroke) = draw_color_hex_row(
                x,
                y,
                w,
                scroll_view,
                stacked,
                "Stroke Col",
                "inspector:shape_stroke_hex",
                "inspector:shape_stroke_swatch",
                &stroke.color,
                &mut stroke_edit,
                state.time_sec,
                ui,
                text,
                hits,
                input,
            );
            state.shape_stroke_hex_edit = stroke_edit;
            if let Some(new_hex) = picked_stroke {
                state.shape_stroke_hex_edit.set_text(&new_hex);
                let cw = state.manifest.width;
                let ch = state.manifest.height;
                let mut next = state.manifest.clone();
                if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
                    let s = c
                        .shape
                        .get_or_insert_with(|| ShapeStripData::default_for_canvas(cw, ch));
                    if let Some(st) = s.stroke.as_mut() {
                        st.color = new_hex;
                    }
                }
                state.commit_manifest(next);
            }
            y = next_y;

            y = draw_numeric_slider_row(
                state,
                clip,
                0.0,
                x,
                y,
                w,
                scroll_view,
                stacked,
                "Width",
                InspectorFloatProp::ShapeStrokeWidth,
                stroke.width,
                0.5,
                64.0,
                0.25,
                &format!("{:.1} px", stroke.width),
                ui,
                text,
                hits,
                input,
            );
        }

        y += 4.0;
    }

    y = draw_section_separator(ui, x, y, w);

    // -----------------------------------------------------------------------
    // Section 2: Transform (collapsed by default)
    // -----------------------------------------------------------------------
    y = render_flat_transform_section(
        state,
        clip,
        local_t,
        x,
        y,
        w,
        scroll_view,
        stacked,
        ui,
        text,
        hits,
        input,
    );
    y = draw_section_separator(ui, x, y, w);

    // -----------------------------------------------------------------------
    // Section 3: Details (collapsed by default; no Effects/Transitions for Shape)
    // -----------------------------------------------------------------------
    y = render_flat_details_section(
        state,
        clip,
        x,
        y,
        w,
        scroll_view,
        stacked,
        ui,
        text,
        hits,
        input,
    );

    y + 12.0
}

// ---------------------------------------------------------------------------
// Shared Flat Collapsible Sections: Transform, Transitions, Details
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn render_flat_transform_section(
    state: &mut EditorState,
    clip: &Clip,
    local_t: f64,
    x: f32,
    mut y: f32,
    w: f32,
    scroll_view: UiRect,
    stacked: bool,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    let (next_y, toggled) = draw_section_header(
        ui,
        text,
        hits,
        input,
        scroll_view,
        "inspector:transform_toggle",
        x,
        y,
        w,
        "Transform",
        state.prop_transform_collapsed,
        Some(26.0),
    );
    if draw_icon_button(
        ui,
        hits,
        input,
        "inspector:reset_transform",
        UiRect::new(x + w - 22.0, y + 3.0, 22.0, 22.0),
        Icon::Reset,
        ButtonTone::Subtle,
        6,
    )
    .clicked
    {
        let mut next = state.manifest.clone();
        if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
            c.transform = ClipTransform::default();
            c.blend_mode = Some(BlendMode::Normal);
        }
        state.commit_manifest(next);
    }
    if toggled {
        state.prop_transform_collapsed = !state.prop_transform_collapsed;
    }
    y = next_y;

    if state.prop_transform_collapsed {
        return y;
    }
    y += 6.0;

    let eff_op = evaluate_clip_property_at(clip, "transform.opacity", local_t)
        .unwrap_or(clip.transform.opacity) as f32;
    let eff_x = evaluate_clip_property_at(clip, "transform.x", local_t)
        .unwrap_or(clip.transform.x) as f32;
    let eff_y = evaluate_clip_property_at(clip, "transform.y", local_t)
        .unwrap_or(clip.transform.y) as f32;
    let eff_ax = evaluate_clip_property_at(clip, "transform.originX", local_t)
        .unwrap_or(clip.transform.origin_x.unwrap_or(0.0)) as f32;
    let eff_ay = evaluate_clip_property_at(clip, "transform.originY", local_t)
        .unwrap_or(clip.transform.origin_y.unwrap_or(0.0)) as f32;
    let eff_sx = evaluate_clip_property_at(clip, "transform.scaleX", local_t)
        .unwrap_or(clip.transform.scale_x.unwrap_or(clip.transform.scale)) as f32;
    let eff_sy = evaluate_clip_property_at(clip, "transform.scaleY", local_t)
        .unwrap_or(clip.transform.scale_y.unwrap_or(clip.transform.scale)) as f32;
    let eff_shx = evaluate_clip_property_at(clip, "transform.shearX", local_t)
        .unwrap_or(clip.transform.shear_x.unwrap_or(0.0)) as f32;
    let eff_shy = evaluate_clip_property_at(clip, "transform.shearY", local_t)
        .unwrap_or(clip.transform.shear_y.unwrap_or(0.0)) as f32;
    let eff_rot = evaluate_clip_property_at(clip, "transform.rotation", local_t)
        .unwrap_or(clip.transform.rotation) as f32;

    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let row_h = 26.0;
    let right_ctrl_w = 46.0;
    let label_w = (w * 0.24).clamp(50.0, 66.0);
    let wide_pills_x = x + label_w;
    let wide_pills_w = (w - label_w - right_ctrl_w - 6.0).max(96.0);
    let wide_right_x = wide_pills_x + wide_pills_w + 6.0;

    // 1. Opacity
    let op_exp = state.expanded_kf_props.contains("transform.opacity")
        || property_keyframes(clip, "transform.opacity").is_some_and(|k| !k.is_empty());
    if stacked {
        text.draw_label(
            ui,
            UiRect::new(x, y, w - right_ctrl_w - 4.0, 22.0),
            "Opacity",
            TextStyle::ui(11.0, TEXT_SECONDARY),
        );
        draw_right_clock_and_expr(
            state,
            clip,
            "transform.opacity",
            local_t,
            eff_op as f64,
            x + w - right_ctrl_w,
            y,
            scroll_view,
            ui,
            hits,
            input,
        );
        y += 23.0;
        draw_scrubbable_pill(
            state,
            clip,
            local_t,
            UiRect::new(x, y, w, row_h),
            scroll_view,
            "",
            &format!("{} %", (eff_op * 100.0).round() as i32),
            InspectorFloatProp::Opacity,
            Some("transform.opacity"),
            eff_op,
            0.0,
            1.0,
            0.005,
            None,
            ui,
            text,
            hits,
            input,
        );
        y += 27.0;
    } else {
        text.draw_label(
            ui,
            UiRect::new(x, y, label_w, row_h),
            "Opacity",
            TextStyle::ui(11.0, TEXT_SECONDARY),
        );
        draw_scrubbable_pill(
            state,
            clip,
            local_t,
            UiRect::new(wide_pills_x, y, wide_pills_w, row_h),
            scroll_view,
            "",
            &format!("{} %", (eff_op * 100.0).round() as i32),
            InspectorFloatProp::Opacity,
            Some("transform.opacity"),
            eff_op,
            0.0,
            1.0,
            0.005,
            None,
            ui,
            text,
            hits,
            input,
        );
        draw_right_clock_and_expr(
            state,
            clip,
            "transform.opacity",
            local_t,
            eff_op as f64,
            wide_right_x,
            y + 2.0,
            scroll_view,
            ui,
            hits,
            input,
        );
        y += 27.0;
    }
    let sl_r = UiRect::new(x, y, w, 16.0);
    let op_drag = matches!(
        state.active_drag,
        Some(ActiveDrag::InspectorClipFloat { ref clip_id, prop: InspectorFloatProp::Opacity, .. })
            if clip_id == &clip.id
    );
    let (started, ptr_t) = draw_slider(
        ui,
        hits,
        input,
        "inspector:slider:Opacity",
        sl_r,
        eff_op.clamp(0.0, 1.0),
        op_drag,
        6,
    );
    if started && in_scroll {
        state.active_drag = Some(ActiveDrag::InspectorClipFloat {
            clip_id: clip.id.clone(),
            prop: InspectorFloatProp::Opacity,
            initial_manifest: state.manifest.clone(),
        });
        apply_clip_float_prop(
            state,
            &clip.id,
            InspectorFloatProp::Opacity,
            Some("transform.opacity"),
            local_t,
            ptr_t,
        );
    } else if op_drag && input.mouse_down {
        let t = ((input.mouse_pos[0] - sl_r.x) / sl_r.w.max(1.0)).clamp(0.0, 1.0);
        apply_clip_float_prop(
            state,
            &clip.id,
            InspectorFloatProp::Opacity,
            Some("transform.opacity"),
            local_t,
            t,
        );
    }
    y += 20.0;
    if op_exp {
        y = draw_inline_keyframe_nav_bar(
            state,
            clip,
            "transform.opacity",
            local_t,
            eff_op as f64,
            x,
            y,
            w,
            scroll_view,
            ui,
            text,
            hits,
            input,
        );
    }

    // 2. Position (X, Y)
    y = draw_transform_xy_row(
        state,
        clip,
        local_t,
        x,
        y,
        w,
        scroll_view,
        stacked,
        "Position",
        "transform.x",
        "transform.y",
        InspectorFloatProp::PosX,
        InspectorFloatProp::PosY,
        eff_x,
        eff_y,
        (-1920.0, 1920.0),
        (-1080.0, 1080.0),
        2.0,
        "px",
        0,
        ui,
        text,
        hits,
        input,
    );

    // 3. Anchor (X, Y)
    y = draw_transform_xy_row(
        state,
        clip,
        local_t,
        x,
        y,
        w,
        scroll_view,
        stacked,
        "Anchor",
        "transform.originX",
        "transform.originY",
        InspectorFloatProp::AnchorX,
        InspectorFloatProp::AnchorY,
        eff_ax,
        eff_ay,
        (-960.0, 960.0),
        (-540.0, 540.0),
        2.0,
        "px",
        0,
        ui,
        text,
        hits,
        input,
    );

    // 4. Scale (Lock + X, Y)
    let scl_exp = state.expanded_kf_props.contains("transform.scaleX")
        || property_keyframes(clip, "transform.scaleX").is_some_and(|k| !k.is_empty());
    let lock_w = 22.0;
    if stacked {
        text.draw_label(
            ui,
            UiRect::new(x, y, w - right_ctrl_w - 4.0, 22.0),
            "Scale",
            TextStyle::ui(11.0, TEXT_SECONDARY),
        );
        draw_right_clock_and_expr(
            state,
            clip,
            "transform.scaleX",
            local_t,
            eff_sx as f64,
            x + w - right_ctrl_w,
            y,
            scroll_view,
            ui,
            hits,
            input,
        );
        y += 23.0;
        if draw_icon_button(
            ui,
            hits,
            input,
            "inspector:scale_lock",
            UiRect::new(x, y + 2.0, lock_w, 22.0),
            if state.scale_locked { Icon::Lock } else { Icon::Unlock },
            if state.scale_locked { ButtonTone::Active } else { ButtonTone::Subtle },
            6,
        )
        .clicked
        {
            state.scale_locked = !state.scale_locked;
        }
        let px = x + lock_w + 4.0;
        let half = ((w - lock_w - 9.0) * 0.5).max(46.0);
        draw_scrubbable_pill(
            state, clip, local_t, UiRect::new(px, y, half, row_h), scroll_view,
            "X", &format!("{:.2}", eff_sx), InspectorFloatProp::ScaleX, Some("transform.scaleX"),
            eff_sx, 0.05, 5.0, 0.01, None, ui, text, hits, input,
        );
        draw_scrubbable_pill(
            state, clip, local_t, UiRect::new(px + half + 5.0, y, half, row_h), scroll_view,
            "Y", &format!("{:.2}", eff_sy), InspectorFloatProp::ScaleY, Some("transform.scaleY"),
            eff_sy, 0.05, 5.0, 0.01, None, ui, text, hits, input,
        );
        y += 32.0;
    } else {
        text.draw_label(
            ui,
            UiRect::new(x, y, label_w, row_h),
            "Scale",
            TextStyle::ui(11.0, TEXT_SECONDARY),
        );
        if draw_icon_button(
            ui,
            hits,
            input,
            "inspector:scale_lock",
            UiRect::new(wide_pills_x, y + 2.0, lock_w, 22.0),
            if state.scale_locked { Icon::Lock } else { Icon::Unlock },
            if state.scale_locked { ButtonTone::Active } else { ButtonTone::Subtle },
            6,
        )
        .clicked
        {
            state.scale_locked = !state.scale_locked;
        }
        let px = wide_pills_x + lock_w + 4.0;
        let half = ((wide_pills_w - lock_w - 9.0) * 0.5).max(44.0);
        draw_scrubbable_pill(
            state, clip, local_t, UiRect::new(px, y, half, row_h), scroll_view,
            "X", &format!("{:.2}", eff_sx), InspectorFloatProp::ScaleX, Some("transform.scaleX"),
            eff_sx, 0.05, 5.0, 0.01, None, ui, text, hits, input,
        );
        draw_scrubbable_pill(
            state, clip, local_t, UiRect::new(px + half + 5.0, y, half, row_h), scroll_view,
            "Y", &format!("{:.2}", eff_sy), InspectorFloatProp::ScaleY, Some("transform.scaleY"),
            eff_sy, 0.05, 5.0, 0.01, None, ui, text, hits, input,
        );
        draw_right_clock_and_expr(
            state, clip, "transform.scaleX", local_t, eff_sx as f64,
            wide_right_x, y + 2.0, scroll_view, ui, hits, input,
        );
        y += 32.0;
    }
    if scl_exp {
        y = draw_inline_keyframe_nav_bar(
            state, clip, "transform.scaleX", local_t, eff_sx as f64,
            x, y, w, scroll_view, ui, text, hits, input,
        );
    }

    // 5. Shear (X, Y)
    y = draw_transform_xy_row(
        state,
        clip,
        local_t,
        x,
        y,
        w,
        scroll_view,
        stacked,
        "Shear",
        "transform.shearX",
        "transform.shearY",
        InspectorFloatProp::ShearX,
        InspectorFloatProp::ShearY,
        eff_shx,
        eff_shy,
        (-2.0, 2.0),
        (-2.0, 2.0),
        0.01,
        "",
        2,
        ui,
        text,
        hits,
        input,
    );

    // 6. Rotation
    let rot_exp = state.expanded_kf_props.contains("transform.rotation")
        || property_keyframes(clip, "transform.rotation").is_some_and(|k| !k.is_empty());
    if stacked {
        text.draw_label(
            ui,
            UiRect::new(x, y, w - right_ctrl_w - 4.0, 22.0),
            "Rotation",
            TextStyle::ui(11.0, TEXT_SECONDARY),
        );
        draw_right_clock_and_expr(
            state, clip, "transform.rotation", local_t, eff_rot as f64,
            x + w - right_ctrl_w, y, scroll_view, ui, hits, input,
        );
        y += 23.0;
        draw_scrubbable_pill(
            state, clip, local_t, UiRect::new(x, y, w, row_h), scroll_view,
            "", &format!("{:.1} °", eff_rot), InspectorFloatProp::Rotation, Some("transform.rotation"),
            eff_rot, -360.0, 360.0, 0.5, Some(eff_rot), ui, text, hits, input,
        );
        y += 32.0;
    } else {
        text.draw_label(
            ui,
            UiRect::new(x, y, label_w, row_h),
            "Rotation",
            TextStyle::ui(11.0, TEXT_SECONDARY),
        );
        draw_scrubbable_pill(
            state, clip, local_t, UiRect::new(wide_pills_x, y, wide_pills_w, row_h), scroll_view,
            "", &format!("{:.1} °", eff_rot), InspectorFloatProp::Rotation, Some("transform.rotation"),
            eff_rot, -360.0, 360.0, 0.5, Some(eff_rot), ui, text, hits, input,
        );
        draw_right_clock_and_expr(
            state, clip, "transform.rotation", local_t, eff_rot as f64,
            wide_right_x, y + 2.0, scroll_view, ui, hits, input,
        );
        y += 32.0;
    }
    if rot_exp {
        y = draw_inline_keyframe_nav_bar(
            state, clip, "transform.rotation", local_t, eff_rot as f64,
            x, y, w, scroll_view, ui, text, hits, input,
        );
    }

    y + 2.0
}

#[allow(clippy::too_many_arguments)]
fn draw_transform_xy_row(
    state: &mut EditorState,
    clip: &Clip,
    local_t: f64,
    x: f32,
    mut y: f32,
    w: f32,
    scroll_view: UiRect,
    stacked: bool,
    label: &str,
    path_x: &str,
    path_y: &str,
    prop_x: InspectorFloatProp,
    prop_y: InspectorFloatProp,
    val_x: f32,
    val_y: f32,
    range_x: (f32, f32),
    range_y: (f32, f32),
    sens: f32,
    unit: &str,
    decimals: usize,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) -> f32 {
    let row_h = 26.0;
    let right_ctrl_w = 46.0;
    let fmt_val = |v: f32| {
        if unit.is_empty() {
            format!("{v:.prec$}", prec = decimals)
        } else {
            format!("{v:.prec$} {unit}", prec = decimals)
        }
    };
    let expanded = state.expanded_kf_props.contains(path_x)
        || property_keyframes(clip, path_x).is_some_and(|k| !k.is_empty());

    if stacked {
        text.draw_label(
            ui,
            UiRect::new(x, y, w - right_ctrl_w - 4.0, 22.0),
            label,
            TextStyle::ui(11.0, TEXT_SECONDARY),
        );
        draw_right_clock_and_expr(
            state, clip, path_x, local_t, val_x as f64,
            x + w - right_ctrl_w, y, scroll_view, ui, hits, input,
        );
        y += 23.0;
        let half = (w - 5.0) * 0.5;
        draw_scrubbable_pill(
            state, clip, local_t, UiRect::new(x, y, half, row_h), scroll_view,
            "X", &fmt_val(val_x), prop_x, Some(path_x),
            val_x, range_x.0, range_x.1, sens, None, ui, text, hits, input,
        );
        draw_scrubbable_pill(
            state, clip, local_t, UiRect::new(x + half + 5.0, y, half, row_h), scroll_view,
            "Y", &fmt_val(val_y), prop_y, Some(path_y),
            val_y, range_y.0, range_y.1, sens, None, ui, text, hits, input,
        );
        y += 32.0;
    } else {
        let label_w = (w * 0.24).clamp(50.0, 66.0);
        let pills_x = x + label_w;
        let pills_w = (w - label_w - right_ctrl_w - 6.0).max(96.0);
        let half = (pills_w - 5.0) * 0.5;
        let right_x = pills_x + pills_w + 6.0;

        text.draw_label(
            ui,
            UiRect::new(x, y, label_w, row_h),
            label,
            TextStyle::ui(11.0, TEXT_SECONDARY),
        );
        draw_scrubbable_pill(
            state, clip, local_t, UiRect::new(pills_x, y, half, row_h), scroll_view,
            "X", &fmt_val(val_x), prop_x, Some(path_x),
            val_x, range_x.0, range_x.1, sens, None, ui, text, hits, input,
        );
        draw_scrubbable_pill(
            state, clip, local_t, UiRect::new(pills_x + half + 5.0, y, half, row_h), scroll_view,
            "Y", &fmt_val(val_y), prop_y, Some(path_y),
            val_y, range_y.0, range_y.1, sens, None, ui, text, hits, input,
        );
        draw_right_clock_and_expr(
            state, clip, path_x, local_t, val_x as f64,
            right_x, y + 2.0, scroll_view, ui, hits, input,
        );
        y += 32.0;
    }

    if expanded {
        y = draw_inline_keyframe_nav_bar(
            state, clip, path_x, local_t, val_x as f64,
            x, y, w, scroll_view, ui, text, hits, input,
        );
    }
    y
}

#[allow(clippy::too_many_arguments)]
fn render_flat_transitions_section(
    state: &mut EditorState,
    clip: &Clip,
    x: f32,
    mut y: f32,
    w: f32,
    scroll_view: UiRect,
    stacked: bool,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    let tr = ClipTransitions::from_clip(clip);
    let max_d = (clip.duration * 0.5).clamp(0.1, 4.0) as f32;

    let link_w = 56.0;
    let (next_y, toggled) = draw_section_header(
        ui,
        text,
        hits,
        input,
        scroll_view,
        "inspector:transitions_toggle",
        x,
        y,
        w,
        "Transitions",
        state.prop_transitions_collapsed,
        Some(link_w + 4.0),
    );
    if draw_toggle_chip(
        ui,
        text,
        hits,
        input,
        scroll_view,
        "inspector:trans_linked",
        UiRect::new(x + w - link_w, y + 4.0, link_w, 20.0),
        if tr.linked { "Linked" } else { "Link" },
        tr.linked,
    ) {
        let mut updated = tr.clone();
        updated.linked = !updated.linked;
        let mut next = state.manifest.clone();
        let _ = set_clip_transitions(&mut next, &clip.id, updated);
        state.commit_manifest(next);
    }
    if toggled {
        state.prop_transitions_collapsed = !state.prop_transitions_collapsed;
    }
    y = next_y;

    if state.prop_transitions_collapsed {
        return y;
    }
    y += 6.0;

    // Intro preset + easing
    if stacked {
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "inspector:intro_preset",
            UiRect::new(x, y, w, 24.0),
            &format!("In: {}", tr.intro.label()),
            None,
            if tr.intro != TransitionPreset::None {
                ButtonTone::AccentOutline
            } else {
                ButtonTone::Filled
            },
            6.0,
            6,
        )
        .clicked
        {
            state.open_transition_picker = Some(TransitionPlacement::Intro);
        }
        y += 28.0;
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "inspector:intro_easing",
            UiRect::new(x, y, w, 24.0),
            &format!("Easing: {}", easing_label(tr.intro_easing)),
            None,
            ButtonTone::Filled,
            6.0,
            6,
        )
        .clicked
        {
            state.show_easing_menu = Some(TransitionPlacement::Intro);
        }
        y += 28.0;
    } else {
        let half = (w - 6.0) * 0.56;
        let ease_w = (w - half - 6.0).max(58.0);
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "inspector:intro_preset",
            UiRect::new(x, y, half, 24.0),
            &format!("In: {}", tr.intro.label()),
            None,
            if tr.intro != TransitionPreset::None {
                ButtonTone::AccentOutline
            } else {
                ButtonTone::Filled
            },
            6.0,
            6,
        )
        .clicked
        {
            state.open_transition_picker = Some(TransitionPlacement::Intro);
        }
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "inspector:intro_easing",
            UiRect::new(x + half + 6.0, y, ease_w, 24.0),
            easing_label(tr.intro_easing),
            None,
            ButtonTone::Filled,
            6.0,
            6,
        )
        .clicked
        {
            state.show_easing_menu = Some(TransitionPlacement::Intro);
        }
        y += 28.0;
    }

    y = draw_numeric_slider_row(
        state,
        clip,
        0.0,
        x,
        y,
        w,
        scroll_view,
        stacked,
        "Intro Dur",
        InspectorFloatProp::IntroDuration,
        tr.intro_duration as f32,
        0.0,
        max_d,
        0.01,
        &format!("{:.2} s", tr.intro_duration),
        ui,
        text,
        hits,
        input,
    );

    // Outro preset + easing
    if stacked {
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "inspector:outro_preset",
            UiRect::new(x, y, w, 24.0),
            &format!("Out: {}", tr.outro.label()),
            None,
            if tr.outro != TransitionPreset::None {
                ButtonTone::AccentOutline
            } else {
                ButtonTone::Filled
            },
            6.0,
            6,
        )
        .clicked
        {
            state.open_transition_picker = Some(TransitionPlacement::Outro);
        }
        y += 28.0;
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "inspector:outro_easing",
            UiRect::new(x, y, w, 24.0),
            &format!("Easing: {}", easing_label(tr.outro_easing)),
            None,
            ButtonTone::Filled,
            6.0,
            6,
        )
        .clicked
        {
            state.show_easing_menu = Some(TransitionPlacement::Outro);
        }
        y += 28.0;
    } else {
        let half = (w - 6.0) * 0.56;
        let ease_w = (w - half - 6.0).max(58.0);
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "inspector:outro_preset",
            UiRect::new(x, y, half, 24.0),
            &format!("Out: {}", tr.outro.label()),
            None,
            if tr.outro != TransitionPreset::None {
                ButtonTone::AccentOutline
            } else {
                ButtonTone::Filled
            },
            6.0,
            6,
        )
        .clicked
        {
            state.open_transition_picker = Some(TransitionPlacement::Outro);
        }
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "inspector:outro_easing",
            UiRect::new(x + half + 6.0, y, ease_w, 24.0),
            easing_label(tr.outro_easing),
            None,
            ButtonTone::Filled,
            6.0,
            6,
        )
        .clicked
        {
            state.show_easing_menu = Some(TransitionPlacement::Outro);
        }
        y += 28.0;
    }

    y = draw_numeric_slider_row(
        state,
        clip,
        0.0,
        x,
        y,
        w,
        scroll_view,
        stacked,
        "Outro Dur",
        InspectorFloatProp::OutroDuration,
        tr.outro_duration as f32,
        0.0,
        max_d,
        0.01,
        &format!("{:.2} s", tr.outro_duration),
        ui,
        text,
        hits,
        input,
    );

    y + 2.0
}

#[allow(clippy::too_many_arguments)]
fn render_flat_details_section(
    state: &mut EditorState,
    clip: &Clip,
    x: f32,
    mut y: f32,
    w: f32,
    scroll_view: UiRect,
    stacked: bool,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    let (next_y, toggled) = draw_section_header(
        ui,
        text,
        hits,
        input,
        scroll_view,
        "inspector:prop_details_toggle",
        x,
        y,
        w,
        "Details",
        state.prop_details_collapsed,
        None,
    );
    if toggled {
        state.prop_details_collapsed = !state.prop_details_collapsed;
    }
    y = next_y;

    if state.prop_details_collapsed {
        return y;
    }
    y += 6.0;

    // Editable layer name
    let (ctrl_x, ctrl_w, row_y) = begin_property_row(ui, text, x, y, w, "Name", stacked);
    let name_res = draw_text_input(
        ui,
        text,
        hits,
        input,
        "inspector:clip_name",
        UiRect::new(ctrl_x, row_y, ctrl_w, 28.0),
        &mut state.clip_name_edit,
        "Layer name",
        false,
        state.time_sec,
        6,
    );
    if name_res.cancelled {
        state.clip_name_edit.set_text(&clip.name);
    } else if name_res.submitted {
        commit_blurred_inspector_field(state, "inspector:clip_name");
    }
    y = row_y + 36.0;

    // Compact timing & source metadata rows (flat, no nested cards)
    let track_name = state
        .manifest
        .tracks
        .iter()
        .find(|t| t.id == clip.track_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| clip.track_id.clone());

    let mut rows: Vec<(&str, String)> = vec![
        ("Track", track_name),
        ("Start", state.format_timecode(clip.timeline_start)),
        ("Duration", format!("{:.2} s", clip.duration)),
    ];
    if let Some(src) = clip.motion_path().or(clip.source_path.as_deref()) {
        if !src.trim().is_empty() {
            rows.push(("Source", src.to_string()));
        }
    }

    for (k, v) in rows {
        text.draw_label(
            ui,
            UiRect::new(x, y, 64.0, 20.0),
            k,
            TextStyle::ui(11.0, TEXT_MUTED),
        );
        text.draw_label(
            ui,
            UiRect::new(x + 66.0, y, (w - 66.0).max(40.0), 20.0),
            &v,
            TextStyle::mono(11.0, TEXT_SECONDARY).with_align(TextAlign::Right),
        );
        y += 22.0;
    }

    y += 8.0;

    // Duplicate & Delete actions
    if w < 168.0 {
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "inspector:clip_duplicate",
            UiRect::new(x, y, w, 26.0),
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
        y += 30.0;
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "inspector:clip_delete",
            UiRect::new(x, y, w, 26.0),
            "Delete",
            None,
            ButtonTone::Filled,
            RADIUS_CONTROL,
            6,
        )
        .clicked
        {
            state.delete_selected(false);
        }
        y += 32.0;
    } else {
        let half = (w - 6.0) * 0.5;
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "inspector:clip_duplicate",
            UiRect::new(x, y, half, 26.0),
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
            UiRect::new(x + half + 6.0, y, half, 26.0),
            "Delete",
            None,
            ButtonTone::Filled,
            RADIUS_CONTROL,
            6,
        )
        .clicked
        {
            state.delete_selected(false);
        }
        y += 34.0;
    }

    y
}

// ---------------------------------------------------------------------------
// Reusable Flat Property Row Primitives
// ---------------------------------------------------------------------------

/// Flat 28px collapsible section header with chevron, title, and optional right-side reservation.
#[allow(clippy::too_many_arguments)]
fn draw_section_header(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    scroll_view: UiRect,
    id: &str,
    x: f32,
    y: f32,
    w: f32,
    title: &str,
    collapsed: bool,
    right_reserved: Option<f32>,
) -> (f32, bool) {
    let right_pad = right_reserved.unwrap_or(0.0);
    let hit_r = UiRect::new(x, y, (w - right_pad).max(40.0), SECTION_HEADER_H);
    hits.register(id, hit_r, 6);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let hov = in_scroll && hit_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if hov {
        ui.push_rounded_rect(
            UiRect::new(x - 2.0, y + 1.0, (w - right_pad + 2.0).max(40.0), SECTION_HEADER_H - 2.0),
            theme::with_alpha(BG_INPUT, 0.45),
            5.0,
            [0.0; 4],
            0.0,
        );
    }

    draw_icon(
        ui,
        if collapsed {
            Icon::ChevronRight
        } else {
            Icon::ChevronDown
        },
        UiRect::new(x + 2.0, y + 8.0, 12.0, 12.0),
        if hov { TEXT_PRIMARY } else { TEXT_MUTED },
    );
    text.draw_label(
        ui,
        UiRect::new(x + 18.0, y, (w - right_pad - 20.0).max(32.0), SECTION_HEADER_H),
        title,
        TextStyle::ui_bold(
            11.5,
            if !collapsed || hov {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            },
        ),
    );
    let clicked = hov && input.mouse_pressed;
    (y + SECTION_HEADER_H, clicked)
}

fn draw_section_separator(ui: &mut UiBatchRenderer, x: f32, y: f32, w: f32) -> f32 {
    let sy = y + 3.0;
    ui.push_line([x, sy], [x + w, sy], 1.0, BORDER_SUBTLE);
    sy + 4.0
}

/// Lay out a property label either above the control (when `stacked`) or to the left (when wide).
/// Returns `(control_x, control_w, control_y)`.
fn begin_property_row(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    stacked: bool,
) -> (f32, f32, f32) {
    if stacked {
        text.draw_label(
            ui,
            UiRect::new(x, y, w, 16.0),
            label,
            TextStyle::ui(11.0, TEXT_SECONDARY),
        );
        (x, w, y + 18.0)
    } else {
        let label_w = (w * 0.30).clamp(62.0, 88.0);
        text.draw_label(
            ui,
            UiRect::new(x, y, label_w - 6.0, 26.0),
            label,
            TextStyle::ui(11.0, TEXT_SECONDARY),
        );
        (x + label_w, (w - label_w).max(60.0), y)
    }
}

/// Toggle chip using accent strictly when active.
#[allow(clippy::too_many_arguments)]
fn draw_toggle_chip(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    scroll_view: UiRect,
    id: &str,
    rect: UiRect,
    label: &str,
    active: bool,
) -> bool {
    hits.register(id, rect, 6);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let hov = in_scroll && rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let (fill, border, fg) = if active {
        (
            if hov {
                theme::hex_alpha(0xcba6f7, 0.30)
            } else {
                ACCENT_SOFT
            },
            ACCENT_MAUVE,
            ACCENT_LAVENDER,
        )
    } else {
        (
            if hov { BG_INPUT_HOVER } else { BG_INPUT },
            if hov { BORDER } else { BORDER_SUBTLE },
            if hov { TEXT_PRIMARY } else { TEXT_SECONDARY },
        )
    };
    ui.push_rounded_rect(rect, fill, 6.0, border, 1.0);
    text.draw_label(
        ui,
        UiRect::new(rect.x + 4.0, rect.y, (rect.w - 8.0).max(4.0), rect.h),
        label,
        TextStyle::ui_bold(10.5, fg).with_align(TextAlign::Center),
    );
    hov && input.mouse_pressed
}

/// Label on left + right-aligned ON/OFF toggle chip.
#[allow(clippy::too_many_arguments)]
fn draw_toggle_header_row(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    scroll_view: UiRect,
    id: &str,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    active: bool,
) -> bool {
    let chip_w = 46.0;
    text.draw_label(
        ui,
        UiRect::new(x, y, (w - chip_w - 6.0).max(40.0), 22.0),
        label,
        TextStyle::ui(11.0, if active { TEXT_PRIMARY } else { TEXT_SECONDARY }),
    );
    draw_toggle_chip(
        ui,
        text,
        hits,
        input,
        scroll_view,
        id,
        UiRect::new(x + w - chip_w, y + 1.0, chip_w, 20.0),
        if active { "ON" } else { "OFF" },
        active,
    )
}

/// Flat segmented control using neutral active surface (no competing accent outline).
#[allow(clippy::too_many_arguments)]
fn draw_segmented_control(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    scroll_view: UiRect,
    id_prefix: &str,
    rect: UiRect,
    labels: &[&str],
    active_index: usize,
) -> Option<usize> {
    if labels.is_empty() {
        return None;
    }
    ui.push_rounded_rect(rect, BG_CARD, 6.0, BORDER_SUBTLE, 1.0);
    let pad = 2.0;
    let seg_w = (rect.w - pad * 2.0) / labels.len() as f32;
    let seg_h = (rect.h - pad * 2.0).max(16.0);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let mut clicked = None;

    for (idx, &label) in labels.iter().enumerate() {
        let seg_r = UiRect::new(rect.x + pad + idx as f32 * seg_w, rect.y + pad, seg_w, seg_h);
        hits.register(format!("{id_prefix}:{idx}"), seg_r, 6);
        let hov = in_scroll && seg_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
        if hov && input.mouse_pressed {
            clicked = Some(idx);
        }
        let selected = idx == active_index;
        if selected {
            ui.push_rounded_rect(seg_r, BG_ACTIVE_CONTROL, 4.5, BORDER, 1.0);
        } else if hov {
            ui.push_rounded_rect(seg_r, BG_INPUT, 4.5, [0.0; 4], 0.0);
        }
        let fg = if selected || hov {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        };
        text.draw_label(
            ui,
            UiRect::new(seg_r.x + 2.0, seg_r.y, (seg_r.w - 4.0).max(4.0), seg_r.h),
            label,
            TextStyle::ui(11.0, fg).with_align(TextAlign::Center),
        );
    }

    clicked
}

/// Numeric drag pill + slider row that commits ONCE per drag via `ActiveDrag`.
#[allow(clippy::too_many_arguments)]
fn draw_numeric_slider_row(
    state: &mut EditorState,
    clip: &Clip,
    local_t: f64,
    x: f32,
    mut y: f32,
    w: f32,
    scroll_view: UiRect,
    stacked: bool,
    label: &str,
    prop: InspectorFloatProp,
    value: f32,
    min: f32,
    max: f32,
    drag_sens: f32,
    formatted: &str,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) -> f32 {
    if stacked {
        text.draw_label(
            ui,
            UiRect::new(x, y, w, 16.0),
            label,
            TextStyle::ui(11.0, TEXT_SECONDARY),
        );
        y += 18.0;
        draw_scrubbable_pill(
            state,
            clip,
            local_t,
            UiRect::new(x, y, w, 24.0),
            scroll_view,
            "",
            formatted,
            prop,
            None,
            value,
            min,
            max,
            drag_sens,
            None,
            ui,
            text,
            hits,
            input,
        );
        y += 26.0;
    } else {
        let val_w = 78.0;
        text.draw_label(
            ui,
            UiRect::new(x, y, (w - val_w - 6.0).max(40.0), 22.0),
            label,
            TextStyle::ui(11.0, TEXT_SECONDARY),
        );
        draw_scrubbable_pill(
            state,
            clip,
            local_t,
            UiRect::new(x + w - val_w, y, val_w, 22.0),
            scroll_view,
            "",
            formatted,
            prop,
            None,
            value,
            min,
            max,
            drag_sens,
            None,
            ui,
            text,
            hits,
            input,
        );
        y += 24.0;
    }

    let sl_rect = UiRect::new(x, y, w, 16.0);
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
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if started && in_scroll {
        state.active_drag = Some(ActiveDrag::InspectorClipFloat {
            clip_id: clip.id.clone(),
            prop,
            initial_manifest: state.manifest.clone(),
        });
        let next_v = min + ptr_t * (max - min);
        apply_clip_float_prop(state, &clip.id, prop, None, local_t, next_v);
    } else if dragging && input.mouse_down {
        let t = ((input.mouse_pos[0] - sl_rect.x) / sl_rect.w.max(1.0)).clamp(0.0, 1.0);
        let next_v = min + t * (max - min);
        apply_clip_float_prop(state, &clip.id, prop, None, local_t, next_v);
    }

    y + 22.0
}

/// Color swatch preview + hex text input + compact quick-color swatches row.
/// Returns `(next_y, Option<new_normalized_hex>)`.
#[allow(clippy::too_many_arguments)]
fn draw_color_hex_row(
    x: f32,
    y: f32,
    w: f32,
    scroll_view: UiRect,
    stacked: bool,
    label: &str,
    hex_field_id: &str,
    swatch_prefix: &str,
    current_hex: &str,
    hex_edit: &mut TextEditState,
    time_sec: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> (f32, Option<String>) {
    let (ctrl_x, ctrl_w, row_y) = begin_property_row(ui, text, x, y, w, label, stacked);
    let swatch_size = 24.0;
    let swatch_r = UiRect::new(ctrl_x, row_y + 1.0, swatch_size, swatch_size);
    let parsed_rgba = parse_hex_rgba(current_hex, TEXT_PRIMARY);
    ui.push_rounded_rect(swatch_r, parsed_rgba, 5.0, BORDER, 1.0);

    let hex_r = UiRect::new(
        ctrl_x + swatch_size + 6.0,
        row_y,
        (ctrl_w - swatch_size - 6.0).max(58.0),
        26.0,
    );
    if input.mouse_pressed
        && input.is_focused(hex_field_id)
        && !hex_r.contains(input.mouse_pos[0], input.mouse_pos[1])
    {
        input.blur();
    }
    let hex_res = draw_text_input(
        ui,
        text,
        hits,
        input,
        hex_field_id,
        hex_r,
        hex_edit,
        "#rrggbb",
        false,
        time_sec,
        6,
    );

    let mut picked = None;
    if hex_res.cancelled {
        hex_edit.set_text(current_hex);
    } else if hex_res.submitted {
        if let Some(norm) = normalize_hex_color(&hex_edit.text) {
            if !norm.eq_ignore_ascii_case(current_hex) {
                picked = Some(norm);
            } else {
                hex_edit.set_text(norm);
            }
        } else {
            hex_edit.set_text(current_hex);
        }
    }

    // Compact quick-swatch palette strip aligned below the hex control.
    let mut sy = row_y + 30.0;
    let mut sx = ctrl_x;
    let sw_sz = 16.0;
    let sw_gap = 5.0;
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    for (idx, &(hex_str, rgba)) in QUICK_HEX_COLORS.iter().enumerate() {
        if sx + sw_sz > ctrl_x + ctrl_w + 0.5 {
            sx = ctrl_x;
            sy += sw_sz + sw_gap;
        }
        let sw = UiRect::new(sx, sy, sw_sz, sw_sz);
        hits.register(format!("{swatch_prefix}:{idx}"), sw, 6);
        let active = current_hex.eq_ignore_ascii_case(hex_str);
        ui.push_rounded_rect(
            sw,
            rgba,
            4.0,
            if active { ACCENT_LAVENDER } else { BORDER_SUBTLE },
            if active { 1.5 } else { 1.0 },
        );
        if in_scroll && sw.contains(input.mouse_pos[0], input.mouse_pos[1]) && input.mouse_pressed {
            picked = Some(hex_str.to_string());
        }
        sx += sw_sz + sw_gap;
    }

    (sy + sw_sz + 8.0, picked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use anakot_core::{Clip, ShapeStripData, TextStripData, TrackKind};

    #[test]
    fn hex_color_normalization_and_parsing() {
        assert_eq!(normalize_hex_color("#ABC"), Some("#aabbcc".to_string()));
        assert_eq!(normalize_hex_color("3584E4"), Some("#3584e4".to_string()));
        assert_eq!(normalize_hex_color("#11223344"), Some("#11223344".to_string()));
        assert_eq!(normalize_hex_color("not-a-color"), None);
        assert_eq!(normalize_hex_color("#12345"), None);

        let rgba = parse_hex_rgba("#ff8000", [0.0; 4]);
        assert!((rgba[0] - 1.0).abs() < 1e-4);
        assert!((rgba[1] - 128.0 / 255.0).abs() < 1e-3);
        assert!((rgba[2] - 0.0).abs() < 1e-4);
        assert!((rgba[3] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn contextual_properties_routing_matches_only_text_and_shape() {
        let mut text_clip = Clip::new("c-txt", "t1", TrackKind::Video, "Text", 0.0, 4.0);
        text_clip.strip_type = Some(StripType::Text);
        text_clip.text = Some(TextStripData {
            text: "Hello".into(),
            size: 48.0,
            color: "#ffffff".into(),
            align: CoreTextAlign::Center,
            valign: None,
            wrap_width: None,
            outline: None,
            shadow: None,
            font_family: None,
            bold: None,
            italic: None,
            box_enabled: None,
            box_color: None,
            box_margin: None,
        });
        assert!(uses_contextual_properties(&text_clip));

        let mut shape_clip = Clip::new("c-shp", "t1", TrackKind::Video, "Shape", 0.0, 4.0);
        shape_clip.shape = Some(ShapeStripData::default_for_canvas(1920, 1080));
        assert!(uses_contextual_properties(&shape_clip));

        let mut video_clip = Clip::new("c-vid", "t1", TrackKind::Video, "Video", 0.0, 4.0);
        video_clip.strip_type = Some(StripType::Movie);
        assert!(!uses_contextual_properties(&video_clip));

        let mut img_clip = Clip::new("c-img", "t1", TrackKind::Video, "Image", 0.0, 4.0);
        img_clip.strip_type = Some(StripType::Image);
        assert!(!uses_contextual_properties(&img_clip));

        let audio_clip = Clip::new("c-aud", "a1", TrackKind::Audio, "Audio", 0.0, 4.0);
        assert!(!uses_contextual_properties(&audio_clip));
    }
}

