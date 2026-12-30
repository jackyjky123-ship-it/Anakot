//! Left Scrollable Shrimply-Style Contextual Properties Inspector & Media Bin:
//! - Smooth mouse-wheel vertical scrolling (`inspector_scroll_y`) with scrollbar
//!   indicator and strict clip rects so unlimited stacked modifiers never overflow.
//! - Idle selection tabs: `Project | Info | Performance | Media Bin`.
//! - Track selection view: Visibility, Mute, Solo, Lock, Add Track.
//! - Clip selection contextual tabs:
//!   - Video / Motion / Image / Audio: `Effect | Source | Info`
//!   - Text / Caption: `Text | Effect | Source`
//! - Transform & Compositing with clickable Keyframe diamonds (`◆`), Blend Mode
//!   picker, 29-preset Intro/Outro Transitions with Easing & Linked toggle, and
//!   unlimited stackable Visual (28) & Audio (13) Modifiers with searchable
//!   categorized `+ Add Modifier` popover, Copy/Paste/Replace (`Ctrl+Shift+V`),
//!   enable/collapse/reorder/reset/delete, and live 60fps parameter controls.

use crate::state::{
    ActiveDrag, EditorState, InspectorClipTab, InspectorFloatProp, InspectorIdleTab,
};
use crate::ui_properties;
use anakot_core::{
    add_audio_modifier, audio_modifier_catalog, evaluate_clip_property_at, has_keyframe_at,
    move_audio_modifier, move_visual_modifier, remove_audio_modifier, remove_visual_modifier,
    reset_audio_modifier, reset_visual_modifier, set_clip_transitions, toggle_audio_modifier,
    toggle_property_keyframe, toggle_visual_modifier, update_audio_modifier_param,
    update_visual_modifier_param, visual_modifier_catalog, AudioModifierEffect, BlendMode, Clip,
    ClipTransform, ClipTransitions, EasingType, ModifierCategory, ModifierParamKind,
    ModifierParamSpec, ModifierParamValue, ShapeStripData, ShapeStroke,
    TextAlign as CoreTextAlign, TextOutline, TextShadow, TextStripData, TrackKind,
    TransitionPlacement, TransitionPreset, DEFAULT_SHAPE_STROKE_COLOR, DEFAULT_SHAPE_STROKE_WIDTH,
};
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme::{
    self, ACCENT_MAUVE, ACCENT_LAVENDER, ACCENT_SOFT, BG_ACTIVE_CONTROL,
    BG_CARD, BG_ELEVATED, BG_INPUT, BG_INPUT_HOVER, BG_PANEL, BORDER, BORDER_SUBTLE,
    RADIUS_CLIP, RADIUS_CONTROL, RADIUS_PILL, STATUS_ERR, STATUS_OK, STATUS_WARN, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, TRACK_AUDIO, TRACK_CAPTION, TRACK_OVERLAY, TRACK_VIDEO,
};
use anakot_ui::{
    draw_badge, draw_icon, draw_icon_button, draw_pill_input_row, draw_segmented_tabs,
    draw_slider, draw_text_button, draw_text_input, ButtonTone, HitMap, Icon, InputState,
    TextAlign, TextRenderer, TextStyle,
};

const QUICK_SWATCHES: &[[f32; 4]] = &[
    [0.80, 0.84, 0.96, 1.0], // Text (Mocha #cdd6f4)
    [0.80, 0.65, 0.97, 1.0], // Mauve (#cba6f7)
    [0.54, 0.71, 0.98, 1.0], // Blue (#89b4fa)
    [0.65, 0.89, 0.63, 1.0], // Green (#a6e3a1)
    [0.98, 0.70, 0.53, 1.0], // Peach (#fab387)
    [0.12, 0.12, 0.18, 1.0], // Base (#1e1e2e)
];

#[allow(dead_code)]
pub(crate) const QUICK_HEX_COLORS: &[(&str, [f32; 4])] = &[
    ("#cdd6f4", [0.80, 0.84, 0.96, 1.0]),
    ("#cba6f7", [0.80, 0.65, 0.97, 1.0]),
    ("#89b4fa", [0.54, 0.71, 0.98, 1.0]),
    ("#a6e3a1", [0.65, 0.89, 0.63, 1.0]),
    ("#fab387", [0.98, 0.70, 0.53, 1.0]),
    ("#11111b", [0.07, 0.07, 0.11, 1.0]),
];

const EASING_PRESETS: &[(EasingType, &str)] = &[
    (EasingType::Linear, "Linear"),
    (EasingType::EaseIn, "Ease In"),
    (EasingType::EaseOut, "Ease Out"),
    (EasingType::EaseInOut, "Ease In-Out"),
    (EasingType::Spring, "Spring"),
];

pub(crate) fn easing_label(easing: EasingType) -> &'static str {
    match easing {
        EasingType::Linear => "Linear",
        EasingType::EaseIn => "Ease In",
        EasingType::EaseOut => "Ease Out",
        EasingType::EaseInOut => "Ease In-Out",
        EasingType::Spring => "Spring",
        EasingType::CubicBezier { .. } => "Bezier",
    }
}

/// Exact FPS dropdown trigger rect inside `insp_rect` when on idle Project tab.
pub fn fps_dropdown_trigger_rect(rect: UiRect) -> UiRect {
    let pad = 12.0;
    let x = rect.x + pad;
    let w = (rect.w - pad * 2.0).max(80.0);
    let y = rect.y + 10.0 + 42.0 + 30.0 + 10.0;
    let label_w = (w * 0.36).clamp(74.0, 108.0);
    UiRect::new(x + label_w, y, (w - label_w).max(60.0), 30.0)
}

/// Render and handle all floating Inspector popovers on `overlay` BEFORE
/// underlying panels process pointer input (zero click-through!).
pub fn render_inspector_popovers(
    state: &mut EditorState,
    insp_rect: UiRect,
    win_rect: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> bool {
    if render_fps_dropdown_popover(state, insp_rect, overlay, text, hits, input) {
        return true;
    }
    if render_add_modifier_popover(state, insp_rect, win_rect, overlay, text, hits, input) {
        return true;
    }
    if render_blend_mode_popover(state, insp_rect, win_rect, overlay, text, hits, input) {
        return true;
    }
    if render_transition_picker_popover(state, insp_rect, win_rect, overlay, text, hits, input) {
        return true;
    }
    if render_easing_picker_popover(state, insp_rect, win_rect, overlay, text, hits, input) {
        return true;
    }
    false
}

/// Render and handle the floating FPS dropdown popover on `overlay` BEFORE
/// underlying panels process pointer input.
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
        || state.selected_track_id.is_some()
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
                    ACCENT_SOFT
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
            TextStyle::ui(
                12.0,
                if is_cur {
                    ACCENT_LAVENDER
                } else {
                    TEXT_PRIMARY
                },
            ),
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

fn render_add_modifier_popover(
    state: &mut EditorState,
    insp_rect: UiRect,
    win_rect: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> bool {
    if !state.show_add_modifier_menu || state.primary_selected_clip().is_none() {
        state.show_add_modifier_menu = false;
        return false;
    }

    let pop_w = 310.0_f32.min(win_rect.w - 24.0);
    let pop_h = 388.0_f32.min(win_rect.h - 72.0);
    let pop_x = (insp_rect.x + insp_rect.w + 8.0).min(win_rect.w - pop_w - 12.0);
    let pop_y = (insp_rect.y + 44.0).min(win_rect.h - pop_h - 16.0).max(48.0);
    let pop_r = UiRect::new(pop_x, pop_y, pop_w, pop_h);

    hits.register("popover:add_modifier", pop_r, 45);
    overlay.push_shadow(pop_r, RADIUS_CONTROL, 16.0, theme::hex_alpha(0x000000, 0.72));
    overlay.push_rounded_rect(pop_r, BG_PANEL, RADIUS_CONTROL, BORDER, 1.0);

    let mut consumed = false;
    // Consume wheel events whenever the pointer hovers over the Add Modifier popover so
    // underlying Inspector / Timeline panels never scroll.
    let pointer_in_pop = pop_r.contains(input.mouse_pos[0], input.mouse_pos[1]);

    let ix = pop_r.x + 12.0;
    let iw = pop_r.w - 24.0;
    let mut y = pop_r.y + 10.0;

    let heading = if state.add_modifier_is_audio {
        "Add Audio Effect"
    } else {
        "Add Visual Modifier"
    };
    text.draw_label(
        overlay,
        UiRect::new(ix, y, iw - 28.0, 22.0),
        heading,
        TextStyle::ui_bold(12.5, TEXT_PRIMARY),
    );
    if draw_icon_button(
        overlay,
        hits,
        input,
        "popover:add_mod_close",
        UiRect::new(pop_r.x + pop_r.w - 30.0, y, 22.0, 22.0),
        Icon::Close,
        ButtonTone::Subtle,
        48,
    )
    .clicked
    {
        state.show_add_modifier_menu = false;
        return true;
    }
    y += 28.0;

    // Search box (auto-focus when freshly opened; resets list scroll when query changes)
    if state.pending_modifier_search_focus {
        state.pending_modifier_search_focus = false;
        input.focus("popover:add_mod_search");
    }
    let search_res = draw_text_input(
        overlay,
        text,
        hits,
        input,
        "popover:add_mod_search",
        UiRect::new(ix, y, iw, 28.0),
        &mut state.modifier_search_edit,
        "Search modifiers…",
        false,
        state.time_sec,
        48,
    );
    if search_res.cancelled {
        state.show_add_modifier_menu = false;
        return true;
    }
    if search_res.changed {
        state.add_modifier_scroll_y = 0.0;
    }
    y += 34.0;

    // Category filter pills (only for visual modifiers)
    if !state.add_modifier_is_audio {
        let cats: [(Option<ModifierCategory>, &str); 6] = [
            (None, "All"),
            (Some(ModifierCategory::ColorTone), "Color"),
            (Some(ModifierCategory::BlurFocus), "Blur"),
            (Some(ModifierCategory::TransformGeometry), "Geom"),
            (Some(ModifierCategory::StylizeEffects), "Stylize"),
            (Some(ModifierCategory::KeyingMasking), "Key/Mask"),
        ];
        let mut cx = ix;
        let row_h = 22.0;
        for (idx, &(cat_opt, label)) in cats.iter().enumerate() {
            let bw = (label.len() as f32 * 6.4 + 14.0).clamp(36.0, 76.0);
            if cx + bw > ix + iw + 1.0 {
                cx = ix;
                y += row_h + 4.0;
            }
            let active = state.modifier_category_filter == cat_opt;
            if draw_text_button(
                overlay,
                text,
                hits,
                input,
                &format!("popover:mod_cat:{idx}"),
                UiRect::new(cx, y, bw, row_h),
                label,
                None,
                if active {
                    ButtonTone::AccentOutline
                } else {
                    ButtonTone::Filled
                },
                6.0,
                48,
            )
            .clicked
            {
                state.modifier_category_filter = cat_opt;
                state.add_modifier_scroll_y = 0.0;
                consumed = true;
            }
            cx += bw + 4.0;
        }
        y += row_h + 8.0;
    }

    // Filtered scrollable catalog list
    let list_r = UiRect::new(ix, y, iw, (pop_r.y + pop_r.h - y - 10.0).max(60.0));
    let query = state.modifier_search_edit.text.trim().to_ascii_lowercase();
    let entries: Vec<_> = if state.add_modifier_is_audio {
        audio_modifier_catalog()
            .filter(|e| {
                query.is_empty()
                    || e.label.to_ascii_lowercase().contains(&query)
                    || e.description.to_ascii_lowercase().contains(&query)
            })
            .collect()
    } else {
        visual_modifier_catalog()
            .filter(|e| {
                let cat_ok = state
                    .modifier_category_filter
                    .is_none_or(|c| c == e.category);
                let q_ok = query.is_empty()
                    || e.label.to_ascii_lowercase().contains(&query)
                    || e.description.to_ascii_lowercase().contains(&query)
                    || e.category.label().to_ascii_lowercase().contains(&query);
                cat_ok && q_ok
            })
            .collect()
    };

    let row_stride = 40.0_f32;
    let total_list_h = entries.len() as f32 * row_stride;
    let max_scroll = (total_list_h - list_r.h + 4.0).max(0.0);
    if pointer_in_pop && input.wheel_delta[1].abs() > 0.01 {
        state.add_modifier_scroll_y =
            (state.add_modifier_scroll_y - input.wheel_delta[1] * 36.0).clamp(0.0, max_scroll);
        input.wheel_delta = [0.0, 0.0];
        consumed = true;
    } else {
        state.add_modifier_scroll_y = state.add_modifier_scroll_y.clamp(0.0, max_scroll);
    }

    let has_scrollbar = max_scroll > 1.0;
    let row_w = if has_scrollbar {
        (list_r.w - 7.0).max(60.0)
    } else {
        list_r.w
    };

    overlay.push_clip(list_r);
    let mut ly = list_r.y - state.add_modifier_scroll_y;
    let mut picked_key: Option<&'static str> = None;
    let pointer_in_list = list_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    for entry in &entries {
        let row_r = UiRect::new(list_r.x, ly, row_w, 38.0);
        if row_r.y + row_r.h > list_r.y && row_r.y < list_r.y + list_r.h {
            let visible_hit = row_r.intersect(list_r);
            hits.register(format!("popover:add_mod_item:{}", entry.key), visible_hit, 48);
            let hov = pointer_in_list && visible_hit.contains(input.mouse_pos[0], input.mouse_pos[1]);
            ui_fill_popover_row(overlay, row_r, hov);
            text.draw_label(
                overlay,
                UiRect::new(row_r.x + 8.0, row_r.y + 3.0, (row_r.w - 78.0).max(40.0), 17.0),
                entry.label,
                TextStyle::ui_bold(11.5, TEXT_PRIMARY),
            );
            text.draw_label(
                overlay,
                UiRect::new(row_r.x + row_r.w - 72.0, row_r.y + 3.0, 66.0, 17.0),
                entry.category.label(),
                TextStyle::ui(9.5, TEXT_MUTED).with_align(TextAlign::Right),
            );
            text.draw_label(
                overlay,
                UiRect::new(row_r.x + 8.0, row_r.y + 19.0, (row_r.w - 16.0).max(40.0), 15.0),
                entry.description,
                TextStyle::ui(10.0, TEXT_SECONDARY),
            );
            if hov && input.mouse_pressed {
                picked_key = Some(entry.key);
            }
        }
        ly += row_stride;
    }
    if entries.is_empty() {
        text.draw_label(
            overlay,
            UiRect::new(list_r.x, list_r.y + 16.0, list_r.w, 24.0),
            "No matching modifiers",
            TextStyle::ui(11.5, TEXT_MUTED).with_align(TextAlign::Center),
        );
    }
    overlay.pop_clip();

    // Draw crisp scrollbar thumb inside popover when list exceeds visible height
    if has_scrollbar && list_r.h > 24.0 {
        let track_r = UiRect::new(list_r.x + list_r.w - 4.0, list_r.y + 2.0, 4.0, list_r.h - 4.0);
        overlay.push_rounded_rect(track_r, theme::hex_alpha(0x45475a, 0.55), 2.0, [0.0; 4], 0.0);
        let frac_vis = (list_r.h / total_list_h.max(1.0)).clamp(0.12, 1.0);
        let thumb_h = (track_r.h * frac_vis).clamp(20.0, track_r.h);
        let scroll_frac = (state.add_modifier_scroll_y / max_scroll).clamp(0.0, 1.0);
        let thumb_y = track_r.y + (track_r.h - thumb_h) * scroll_frac;
        overlay.push_rounded_rect(
            UiRect::new(track_r.x, thumb_y, track_r.w, thumb_h),
            theme::hex_alpha(0x9399b2, 0.78),
            2.0,
            [0.0; 4],
            0.0,
        );
    }

    if let Some(key) = picked_key {
        if let Some(cid) = state.selected_clip_ids.first().cloned() {
            if state.add_modifier_is_audio {
                let mut next = state.manifest.clone();
                if AudioModifierEffect::from_catalog_key(key)
                    .and_then(|eff| add_audio_modifier(&mut next, &cid, eff).ok())
                    .is_some()
                {
                    state.commit_manifest(next);
                    state.show_toast(format!("Added modifier: {key}"));
                }
                state.show_add_modifier_menu = false;
                state.modifier_search_edit.clear();
                state.add_modifier_scroll_y = 0.0;
            } else {
                let _ = state.append_visual_modifier_and_reveal(&cid, key);
                state.show_add_modifier_menu = false;
                state.modifier_search_edit.clear();
                state.add_modifier_scroll_y = 0.0;
            }
        } else {
            state.show_add_modifier_menu = false;
            state.modifier_search_edit.clear();
            state.add_modifier_scroll_y = 0.0;
        }
        return true;
    }

    if input.mouse_pressed && !pointer_in_pop {
        state.show_add_modifier_menu = false;
        return true;
    }
    // Consume clicks or wheel events inside the popover so nothing behind it triggers.
    consumed || (input.mouse_pressed && pointer_in_pop)
}

fn render_blend_mode_popover(
    state: &mut EditorState,
    insp_rect: UiRect,
    win_rect: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> bool {
    if !state.show_blend_menu || state.primary_selected_clip().is_none() {
        state.show_blend_menu = false;
        return false;
    }
    let presets = BlendMode::common_presets();
    let pw = 180.0;
    let ph = presets.len() as f32 * 26.0 + 10.0;
    let px = (insp_rect.x + insp_rect.w + 6.0).min(win_rect.w - pw - 12.0);
    let py = (insp_rect.y + 180.0).min(win_rect.h - ph - 16.0).max(48.0);
    let pr = UiRect::new(px, py, pw, ph);

    hits.register("popover:blend_mode", pr, 45);
    overlay.push_shadow(pr, RADIUS_CONTROL, 12.0, theme::hex_alpha(0x000000, 0.65));
    overlay.push_rounded_rect(pr, BG_PANEL, RADIUS_CONTROL, BORDER, 1.0);

    let cur = state
        .primary_selected_clip()
        .and_then(|c| c.blend_mode)
        .unwrap_or(BlendMode::Normal);
    let mut picked = None;
    for (idx, &mode) in presets.iter().enumerate() {
        let rr = UiRect::new(pr.x + 5.0, pr.y + 5.0 + idx as f32 * 26.0, pr.w - 10.0, 24.0);
        hits.register(format!("popover:blend:{idx}"), rr, 48);
        let hov = rr.contains(input.mouse_pos[0], input.mouse_pos[1]);
        if mode == cur || hov {
            overlay.push_rounded_rect(
                rr,
                if mode == cur {
                    ACCENT_SOFT
                } else {
                    BG_INPUT_HOVER
                },
                5.0,
                [0.0; 4],
                0.0,
            );
        }
        text.draw_label(
            overlay,
            UiRect::new(rr.x + 8.0, rr.y, rr.w - 16.0, rr.h),
            mode.label(),
            TextStyle::ui(
                11.5,
                if mode == cur {
                    ACCENT_LAVENDER
                } else {
                    TEXT_PRIMARY
                },
            ),
        );
        if hov && input.mouse_pressed {
            picked = Some(mode);
        }
    }

    if let Some(mode) = picked {
        if let Some(cid) = state.selected_clip_ids.first().cloned() {
            let mut next = state.manifest.clone();
            if let Some(c) = next.clips.iter_mut().find(|c| c.id == cid) {
                c.blend_mode = Some(mode);
            }
            state.commit_manifest(next);
        }
        state.show_blend_menu = false;
        return true;
    }

    if input.mouse_pressed {
        state.show_blend_menu = false;
        return true;
    }
    false
}

fn render_transition_picker_popover(
    state: &mut EditorState,
    insp_rect: UiRect,
    win_rect: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> bool {
    let Some(placement) = state.open_transition_picker else {
        return false;
    };
    let Some(clip) = state.primary_selected_clip().cloned() else {
        state.open_transition_picker = None;
        return false;
    };

    let presets = TransitionPreset::all();
    let cols = 2usize;
    let rows = presets.len().div_ceil(cols);
    let pw = 292.0_f32.min(win_rect.w - 24.0);
    let ph = (38.0 + rows as f32 * 24.0 + 10.0).min(win_rect.h - 72.0);
    let px = (insp_rect.x + insp_rect.w + 8.0).min(win_rect.w - pw - 12.0);
    let py = (insp_rect.y + 84.0).min(win_rect.h - ph - 16.0).max(48.0);
    let pr = UiRect::new(px, py, pw, ph);

    hits.register("popover:transition_picker", pr, 45);
    overlay.push_shadow(pr, RADIUS_CONTROL, 14.0, theme::hex_alpha(0x000000, 0.7));
    overlay.push_rounded_rect(pr, BG_PANEL, RADIUS_CONTROL, BORDER, 1.0);

    let title = match placement {
        TransitionPlacement::Intro => "Intro Transition Preset (29)",
        TransitionPlacement::Outro => "Outro Transition Preset (29)",
        TransitionPlacement::Cut => "Cut Transition Preset",
    };
    text.draw_label(
        overlay,
        UiRect::new(pr.x + 12.0, pr.y + 8.0, pr.w - 40.0, 22.0),
        title,
        TextStyle::ui_bold(12.0, TEXT_PRIMARY),
    );
    if draw_icon_button(
        overlay,
        hits,
        input,
        "popover:trans_close",
        UiRect::new(pr.x + pr.w - 28.0, pr.y + 7.0, 22.0, 22.0),
        Icon::Close,
        ButtonTone::Subtle,
        48,
    )
    .clicked
    {
        state.open_transition_picker = None;
        return true;
    }

    let tr = ClipTransitions::from_clip(&clip);
    let active_preset = match placement {
        TransitionPlacement::Outro => tr.outro,
        _ => tr.intro,
    };

    let cell_w = (pr.w - 22.0) / cols as f32;
    let mut picked = None;
    for (idx, &preset) in presets.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let cr = UiRect::new(
            pr.x + 8.0 + col as f32 * (cell_w + 6.0),
            pr.y + 34.0 + row as f32 * 24.0,
            cell_w,
            22.0,
        );
        if cr.y + cr.h > pr.y + pr.h - 4.0 {
            continue;
        }
        hits.register(format!("popover:trans:{idx}"), cr, 48);
        let hov = cr.contains(input.mouse_pos[0], input.mouse_pos[1]);
        let is_cur = preset == active_preset;
        if is_cur || hov {
            overlay.push_rounded_rect(
                cr,
                if is_cur {
                    ACCENT_SOFT
                } else {
                    BG_INPUT_HOVER
                },
                5.0,
                if is_cur { ACCENT_MAUVE } else { [0.0; 4] },
                if is_cur { 1.0 } else { 0.0 },
            );
        }
        text.draw_label(
            overlay,
            UiRect::new(cr.x + 8.0, cr.y, cr.w - 14.0, cr.h),
            preset.label(),
            TextStyle::ui(
                11.0,
                if is_cur {
                    ACCENT_LAVENDER
                } else {
                    TEXT_PRIMARY
                },
            ),
        );
        if hov && input.mouse_pressed {
            picked = Some(preset);
        }
    }

    if let Some(preset) = picked {
        let mut updated = tr;
        match placement {
            TransitionPlacement::Outro => {
                updated.outro = preset;
                if preset != TransitionPreset::None && updated.outro_duration < 0.05 {
                    updated.outro_duration = 0.45;
                }
                if updated.linked {
                    updated.intro = updated.outro;
                    updated.intro_duration = updated.outro_duration;
                }
            }
            _ => {
                updated.intro = preset;
                if preset != TransitionPreset::None && updated.intro_duration < 0.05 {
                    updated.intro_duration = 0.45;
                }
            }
        }
        let mut next = state.manifest.clone();
        let _ = set_clip_transitions(&mut next, &clip.id, updated);
        state.commit_manifest(next);
        state.open_transition_picker = None;
        return true;
    }

    if input.mouse_pressed {
        state.open_transition_picker = None;
        return true;
    }
    false
}

fn render_easing_picker_popover(
    state: &mut EditorState,
    insp_rect: UiRect,
    win_rect: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> bool {
    let Some(placement) = state.show_easing_menu else {
        return false;
    };
    let Some(clip) = state.primary_selected_clip().cloned() else {
        state.show_easing_menu = None;
        return false;
    };

    let pw = 166.0;
    let ph = EASING_PRESETS.len() as f32 * 26.0 + 10.0;
    let px = (insp_rect.x + insp_rect.w + 6.0).min(win_rect.w - pw - 12.0);
    let py = (insp_rect.y + 220.0).min(win_rect.h - ph - 16.0).max(48.0);
    let pr = UiRect::new(px, py, pw, ph);

    hits.register("popover:easing_picker", pr, 45);
    overlay.push_shadow(pr, RADIUS_CONTROL, 12.0, theme::hex_alpha(0x000000, 0.65));
    overlay.push_rounded_rect(pr, BG_PANEL, RADIUS_CONTROL, BORDER, 1.0);

    let tr = ClipTransitions::from_clip(&clip);
    let active_easing = match placement {
        TransitionPlacement::Outro => tr.outro_easing,
        _ => tr.intro_easing,
    };

    let mut picked = None;
    for (idx, &(easing, label)) in EASING_PRESETS.iter().enumerate() {
        let rr = UiRect::new(pr.x + 5.0, pr.y + 5.0 + idx as f32 * 26.0, pr.w - 10.0, 24.0);
        hits.register(format!("popover:easing:{idx}"), rr, 48);
        let hov = rr.contains(input.mouse_pos[0], input.mouse_pos[1]);
        let is_cur = easing == active_easing;
        if is_cur || hov {
            overlay.push_rounded_rect(
                rr,
                if is_cur {
                    ACCENT_SOFT
                } else {
                    BG_INPUT_HOVER
                },
                5.0,
                [0.0; 4],
                0.0,
            );
        }
        text.draw_label(
            overlay,
            UiRect::new(rr.x + 8.0, rr.y, rr.w - 16.0, rr.h),
            label,
            TextStyle::ui(
                11.5,
                if is_cur {
                    ACCENT_LAVENDER
                } else {
                    TEXT_PRIMARY
                },
            ),
        );
        if hov && input.mouse_pressed {
            picked = Some(easing);
        }
    }

    if let Some(easing) = picked {
        let mut updated = tr;
        match placement {
            TransitionPlacement::Outro => {
                updated.outro_easing = easing;
                if updated.linked {
                    updated.intro_easing = easing;
                }
            }
            _ => updated.intro_easing = easing,
        }
        let mut next = state.manifest.clone();
        let _ = set_clip_transitions(&mut next, &clip.id, updated);
        state.commit_manifest(next);
        state.show_easing_menu = None;
        return true;
    }

    if input.mouse_pressed {
        state.show_easing_menu = None;
        return true;
    }
    false
}

fn ui_fill_popover_row(overlay: &mut UiBatchRenderer, row: UiRect, hov: bool) {
    overlay.push_rounded_rect(
        row,
        if hov { BG_INPUT_HOVER } else { BG_CARD },
        6.0,
        if hov { ACCENT_MAUVE } else { BORDER_SUBTLE },
        1.0,
    );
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

/// Main entry point rendering the left scrollable Inspector panel.
pub fn render_inspector(
    state: &mut EditorState,
    rect: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    if state.pending_inspector_scroll_top {
        state.inspector_scroll_y = 0.0;
        state.pending_inspector_scroll_top = false;
    }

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
    let mut top_y = rect.y + 10.0;

    let selected_clip = state.primary_selected_clip().cloned();
    let selected_track = if selected_clip.is_none() {
        state.selected_track().cloned()
    } else {
        None
    };
    let is_contextual_props = selected_clip
        .as_ref()
        .is_some_and(ui_properties::uses_contextual_properties);

    if state.pending_effect_reveal.is_some() && !is_contextual_props && selected_clip.is_some() {
        state.clip_tab = InspectorClipTab::Effect;
        state.modifiers_collapsed = false;
        if let Some(ref reveal_id) = state.pending_effect_reveal {
            state.collapsed_modifiers.remove(reveal_id);
        }
    }

    // Header (pinned above the scroll viewport)
    if let Some(clip) = selected_clip.as_ref() {
        if is_contextual_props {
            let Some(next_top_y) = ui_properties::render_properties_header(
                state, clip, rect, inner_x, top_y, inner_w, ui, text, hits, input,
            ) else {
                return;
            };
            top_y = next_top_y;
        } else {
            let active_idx = match state.clip_tab {
                InspectorClipTab::Effect | InspectorClipTab::Text => 0,
                InspectorClipTab::Source => 1,
                InspectorClipTab::Info => 2,
            };
            if let Some(clicked) = draw_segmented_tabs(
                ui,
                text,
                hits,
                input,
                "inspector:clip_tab",
                UiRect::new(inner_x, top_y, inner_w, 30.0),
                &[
                    ("Visual", Some(Icon::VisualLayer)),
                    ("Playback", Some(Icon::Playback)),
                    ("Info", Some(Icon::Info)),
                ],
                active_idx,
                5,
            ) {
                state.clip_tab = match clicked {
                    0 => InspectorClipTab::Effect,
                    1 => InspectorClipTab::Source,
                    _ => InspectorClipTab::Info,
                };
                state.inspector_scroll_y = 0.0;
            }
            top_y += 38.0;

            // Compact pinned selected clip pill header with deselect button
            let hdr_rect = UiRect::new(inner_x, top_y, inner_w, 26.0);
            let badge_col = match clip.kind {
                TrackKind::Audio => TRACK_AUDIO,
                TrackKind::Caption => TRACK_CAPTION,
                TrackKind::Comment => TRACK_OVERLAY,
                TrackKind::Video => TRACK_VIDEO,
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
            top_y += 34.0;
        }
    } else if let Some(track) = selected_track.as_ref() {
        let hdr_rect = UiRect::new(inner_x, top_y, inner_w, 30.0);
        let accent = match track.kind {
            TrackKind::Video => TRACK_VIDEO,
            TrackKind::Audio => TRACK_AUDIO,
            TrackKind::Caption => TRACK_CAPTION,
            TrackKind::Comment => TRACK_OVERLAY,
        };
        ui.push_rounded_rect(hdr_rect, BG_CARD, RADIUS_CLIP, BORDER, 1.0);
        ui.push_rounded_rect(
            UiRect::new(hdr_rect.x + 6.0, hdr_rect.y + 7.0, 4.0, 16.0),
            accent,
            2.0,
            [0.0; 4],
            0.0,
        );
        text.draw_label(
            ui,
            UiRect::new(hdr_rect.x + 16.0, hdr_rect.y, hdr_rect.w - 44.0, hdr_rect.h),
            &format!("Track {} ({:?})", track.name, track.kind),
            TextStyle::ui_bold(12.0, TEXT_PRIMARY),
        );
        let close_r = UiRect::new(hdr_rect.x + hdr_rect.w - 24.0, hdr_rect.y + 6.0, 18.0, 18.0);
        hits.register("inspector:deselect_track", close_r, 6);
        let close_hov = close_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
        draw_icon(
            ui,
            Icon::Close,
            UiRect::new(close_r.x + 3.0, close_r.y + 3.0, 12.0, 12.0),
            if close_hov { TEXT_PRIMARY } else { TEXT_MUTED },
        );
        if close_hov && input.mouse_pressed {
            state.select_track(None);
            return;
        }
        top_y += 40.0;
    } else {
        // Idle tabs: Project | Info | Perf | Media (compact labels on narrow screens!)
        let compact = inner_w < 236.0;
        let active_idx = match state.idle_tab {
            InspectorIdleTab::Project => 0,
            InspectorIdleTab::Info => 1,
            InspectorIdleTab::Performance => 2,
            InspectorIdleTab::MediaBin => 3,
        };
        let tabs: [(&str, Option<Icon>); 4] = if compact {
            [
                ("Proj", None),
                ("Info", None),
                ("Perf", None),
                ("Media", None),
            ]
        } else {
            [
                ("Project", None),
                ("Info", None),
                ("Perf", None),
                ("Media", None),
            ]
        };
        if let Some(clicked) = draw_segmented_tabs(
            ui,
            text,
            hits,
            input,
            "inspector:idle_tab",
            UiRect::new(inner_x, top_y, inner_w, 30.0),
            &tabs,
            active_idx,
            5,
        ) {
            state.idle_tab = match clicked {
                0 => InspectorIdleTab::Project,
                1 => InspectorIdleTab::Info,
                2 => InspectorIdleTab::Performance,
                _ => InspectorIdleTab::MediaBin,
            };
            state.inspector_scroll_y = 0.0;
        }
        top_y += 42.0;
    }

    // Scrollable body viewport + smooth mouse-wheel handling
    let scroll_view = UiRect::new(
        rect.x,
        top_y - 2.0,
        rect.w,
        (rect.y + rect.h - top_y + 2.0).max(1.0),
    );
    let max_scroll = (state.inspector_content_h - scroll_view.h + 18.0).max(0.0);
    if rect.contains(input.mouse_pos[0], input.mouse_pos[1]) && input.wheel_delta[1].abs() > 0.01 {
        state.inspector_scroll_y =
            (state.inspector_scroll_y - input.wheel_delta[1] * 32.0).clamp(0.0, max_scroll);
    } else {
        state.inspector_scroll_y = state.inspector_scroll_y.clamp(0.0, max_scroll);
    }

    // Reserve 5px right margin for scrollbar thumb when scrollable
    let content_w = if max_scroll > 1.0 {
        (inner_w - 6.0).max(70.0)
    } else {
        inner_w
    };
    let start_y = top_y - state.inspector_scroll_y;

    // Mask pointer clicks when the cursor is outside `scroll_view` (e.g., over the Timeline
    // below `insp_rect` or over pinned Inspector tabs above `scroll_view`) so scrolled-off /
    // visually clipped controls can never steal clicks, while keeping `mouse_down` & `mouse_pos`
    // intact for smooth off-pane slider drags.
    let pointer_in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let mut masked_scroll_input = input.clone();
    if !pointer_in_scroll {
        masked_scroll_input.mouse_pressed = false;
        masked_scroll_input.right_pressed = false;
        masked_scroll_input.double_clicked = false;
        masked_scroll_input.wheel_delta = [0.0, 0.0];
    }
    let body_input: &mut InputState = if pointer_in_scroll {
        input
    } else {
        &mut masked_scroll_input
    };

    let mut revealed_card_range: Option<(f32, f32)> = None;
    let has_selected_clip = selected_clip.is_some();

    ui.push_clip(scroll_view);
    let end_y = if let Some(clip) = selected_clip {
        if is_contextual_props {
            ui_properties::render_properties_body(
                state,
                &clip,
                inner_x,
                start_y,
                content_w,
                scroll_view,
                ui,
                text,
                hits,
                body_input,
            )
        } else {
            match state.clip_tab {
                InspectorClipTab::Effect | InspectorClipTab::Text => {
                    if clip.kind == TrackKind::Audio {
                        render_audio_clip_effect_tab(
                            state,
                            &clip,
                            inner_x,
                            start_y,
                            content_w,
                            scroll_view,
                            ui,
                            text,
                            hits,
                            body_input,
                        )
                    } else {
                        render_video_clip_effect_tab(
                            state,
                            &clip,
                            inner_x,
                            start_y,
                            start_y,
                            content_w,
                            scroll_view,
                            &mut revealed_card_range,
                            ui,
                            text,
                            hits,
                            body_input,
                        )
                    }
                }
                InspectorClipTab::Source => render_clip_source_tab(
                    state,
                    &clip,
                    inner_x,
                    start_y,
                    content_w,
                    scroll_view,
                    ui,
                    text,
                    hits,
                    body_input,
                ),
                InspectorClipTab::Info => {
                    render_clip_info_tab(state, &clip, inner_x, start_y, content_w, ui, text)
                }
            }
        }
    } else if let Some(track) = selected_track {
        render_track_inspector(state, &track, inner_x, start_y, content_w, ui, text, hits, body_input)
    } else {
        match state.idle_tab {
            InspectorIdleTab::Project => {
                render_project_tab(state, inner_x, start_y, content_w, ui, text, hits, body_input)
            }
            InspectorIdleTab::Info => render_info_tab(state, inner_x, start_y, content_w, ui, text),
            InspectorIdleTab::Performance => {
                render_performance_tab(state, inner_x, start_y, content_w, ui, text)
            }
            InspectorIdleTab::MediaBin => {
                render_media_bin_tab(state, inner_x, start_y, content_w, ui, text, hits, body_input)
            }
        }
    };
    ui.pop_clip();

    if !pointer_in_scroll {
        input.focused_field = masked_scroll_input.focused_field;
        input.keys_pressed = masked_scroll_input.keys_pressed;
    }

    state.inspector_content_h = (end_y - start_y).max(0.0);

    // Draw sleek scrollbar indicator on right edge when content exceeds viewport
    let new_max_scroll = (state.inspector_content_h - scroll_view.h + 18.0).max(0.0);

    // Complete pending effect-card reveal scrolling now that content height & card offset are known.
    if let Some((card_rel_y, card_h)) = revealed_card_range {
        if card_rel_y + card_h > state.inspector_scroll_y + scroll_view.h - 12.0
            || card_rel_y < state.inspector_scroll_y
        {
            state.inspector_scroll_y = (card_rel_y - 12.0).clamp(0.0, new_max_scroll);
        }
        state.pending_effect_reveal = None;
    } else if state.pending_effect_reveal.is_some() && !has_selected_clip {
        state.pending_effect_reveal = None;
    }
    if new_max_scroll > 2.0 && scroll_view.h > 24.0 {
        let track_r = UiRect::new(
            rect.x + rect.w - 6.0,
            scroll_view.y + 4.0,
            4.0,
            (scroll_view.h - 8.0).max(16.0),
        );
        ui.push_rounded_rect(track_r, theme::hex_alpha(0x45475a, 0.55), 2.0, [0.0; 4], 0.0);
        let frac_visible = (scroll_view.h / (state.inspector_content_h + 18.0)).clamp(0.12, 1.0);
        let thumb_h = (track_r.h * frac_visible).clamp(20.0, track_r.h);
        let scroll_frac = (state.inspector_scroll_y / new_max_scroll).clamp(0.0, 1.0);
        let thumb_y = track_r.y + (track_r.h - thumb_h) * scroll_frac;
        ui.push_rounded_rect(
            UiRect::new(track_r.x, thumb_y, track_r.w, thumb_h),
            theme::hex_alpha(0x9399b2, 0.72),
            2.0,
            [0.0; 4],
            0.0,
        );
    }
}

// ---------------------------------------------------------------------------
// Idle Tabs: Project | Info | Performance | Media Bin
// ---------------------------------------------------------------------------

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
            ACCENT_MAUVE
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
                ButtonTone::AccentOutline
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
    y + 38.0
}

fn render_info_tab(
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
    y + 8.0
}

fn render_performance_tab(
    state: &EditorState,
    x: f32,
    mut y: f32,
    w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
) -> f32 {
    // Top live telemetry card (FPS + Frame Time ms + budget bar)
    let card_r = UiRect::new(x, y, w, 74.0);
    ui.push_rounded_rect(card_r, BG_CARD, RADIUS_CONTROL, BORDER_SUBTLE, 1.0);
    draw_icon(
        ui,
        Icon::Activity,
        UiRect::new(card_r.x + 10.0, card_r.y + 10.0, 15.0, 15.0),
        ACCENT_LAVENDER,
    );
    text.draw_label(
        ui,
        UiRect::new(card_r.x + 30.0, card_r.y + 8.0, card_r.w - 108.0, 18.0),
        "Live GPU Studio Telemetry",
        TextStyle::ui_bold(11.5, TEXT_PRIMARY),
    );
    let fps_col = if state.live_fps >= 50.0 {
        STATUS_OK
    } else if state.live_fps >= 28.0 {
        STATUS_WARN
    } else {
        STATUS_ERR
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
        TextStyle::mono(10.5, TEXT_SECONDARY),
    );
    let bar_r = UiRect::new(card_r.x + 10.0, card_r.y + 54.0, card_r.w - 20.0, 8.0);
    ui.push_rounded_rect(bar_r, BG_INPUT, 4.0, BORDER_SUBTLE, 1.0);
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
        ui.push_rounded_rect(r, BG_CARD, 6.0, BORDER_SUBTLE, 1.0);
        text.draw_label(
            ui,
            UiRect::new(r.x + 8.0, r.y, 108.0, r.h),
            k,
            TextStyle::ui(11.0, TEXT_MUTED),
        );
        text.draw_label(
            ui,
            UiRect::new(r.x + 116.0, r.y, (r.w - 124.0).max(20.0), r.h),
            &v,
            TextStyle::mono(11.0, TEXT_PRIMARY).with_align(TextAlign::Right),
        );
        y += 29.0;
    }
    y + 8.0
}

#[allow(clippy::too_many_arguments)]
fn render_media_bin_tab(
    state: &mut EditorState,
    x: f32,
    mut y: f32,
    w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    // 1. Folder Breadcrumb + `+ Folder` button row
    let add_folder_w = 92.0;
    let active_folder = state
        .active_media_folder_id
        .as_deref()
        .and_then(|fid| state.media_folders.iter().find(|f| f.id == fid))
        .cloned();

    let crumb_w = (w - add_folder_w - 6.0).max(60.0);
    if let Some(folder) = &active_folder {
        // Clickable "All Media" back link + "/ <Folder>"
        let back_r = UiRect::new(x, y, 64.0_f32.min(crumb_w * 0.55), 24.0);
        hits.register("inspector:media_breadcrumb_root", back_r, 6);
        let bhov = back_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
        if bhov {
            ui.push_rounded_rect(back_r, BG_INPUT_HOVER, 5.0, [0.0; 4], 0.0);
        }
        text.draw_label(
            ui,
            UiRect::new(back_r.x + 2.0, back_r.y, back_r.w - 4.0, back_r.h),
            "All Media",
            TextStyle::ui(11.0, if bhov { ACCENT_LAVENDER } else { TEXT_SECONDARY }),
        );
        if bhov && input.mouse_pressed {
            state.active_media_folder_id = None;
            state.moving_media_item_idx = None;
        }
        text.draw_label(
            ui,
            UiRect::new(
                back_r.x + back_r.w,
                y,
                (crumb_w - back_r.w).max(20.0),
                24.0,
            ),
            &format!("/ {}", folder.name),
            TextStyle::ui_bold(11.0, TEXT_PRIMARY),
        );
    } else {
        text.draw_label(
            ui,
            UiRect::new(x, y, crumb_w, 24.0),
            "All Media",
            TextStyle::ui_bold(11.5, TEXT_PRIMARY),
        );
    }

    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:media_add_folder",
        UiRect::new(x + w - add_folder_w, y, add_folder_w, 24.0),
        "New Folder",
        None,
        if state.creating_media_folder {
            ButtonTone::Accent
        } else {
            ButtonTone::AccentOutline
        },
        6.0,
        6,
    )
    .clicked
    {
        state.creating_media_folder = !state.creating_media_folder;
        if state.creating_media_folder {
            state.new_folder_name_edit.clear();
            input.focus("inspector:new_folder_input");
        }
    }
    y += 30.0;

    // 2. Inline new-folder creation row
    if state.creating_media_folder {
        let inp_w = (w - 76.0).max(60.0);
        let res = draw_text_input(
            ui,
            text,
            hits,
            input,
            "inspector:new_folder_input",
            UiRect::new(x, y, inp_w, 26.0),
            &mut state.new_folder_name_edit,
            "New folder name…",
            false,
            state.time_sec,
            6,
        );
        let confirm = draw_text_button(
            ui,
            text,
            hits,
            input,
            "inspector:new_folder_confirm",
            UiRect::new(x + inp_w + 4.0, y, 46.0, 26.0),
            "Add",
            None,
            ButtonTone::Accent,
            6.0,
            6,
        );
        let cancel = draw_icon_button(
            ui,
            hits,
            input,
            "inspector:new_folder_cancel",
            UiRect::new(x + inp_w + 54.0, y, 22.0, 26.0),
            Icon::Close,
            ButtonTone::Subtle,
            6,
        );
        if res.cancelled || cancel.clicked {
            state.creating_media_folder = false;
            state.new_folder_name_edit.clear();
        } else if res.submitted || confirm.clicked {
            let name = state.new_folder_name_edit.text.clone();
            if state.create_media_bin_folder(&name).is_some() {
                state.creating_media_folder = false;
                state.new_folder_name_edit.clear();
            }
        }
        y += 32.0;
    }

    // 3. Native OS file/folder chooser import buttons (imports into active folder if open)
    let import_btn = draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:media_import_btn",
        UiRect::new(x, y, w, 28.0),
        "Import Files…",
        Some(Icon::Video),
        ButtonTone::Accent,
        RADIUS_CONTROL,
        6,
    );
    y += 32.0;
    let folder_btn = draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:media_import_folder_btn",
        UiRect::new(x, y, w, 28.0),
        "Import Folder…",
        Some(Icon::FolderPlus),
        ButtonTone::Filled,
        RADIUS_CONTROL,
        6,
    );
    if import_btn.clicked {
        state.open_file_dialog(crate::state::FileDialogTarget::ImportMediaFiles);
    }
    if folder_btn.clicked {
        state.open_file_dialog(crate::state::FileDialogTarget::ImportMediaFolder);
    }
    y += 36.0;

    // 4. Collapsible Folder List (shown at Root / All Media)
    let folders_snapshot = state.media_folders.clone();
    let items_snapshot = state.media_bin.clone();
    if active_folder.is_none() && !folders_snapshot.is_empty() {
        let mut toggle_collapse_id: Option<String> = None;
        let mut open_folder_id: Option<String> = None;
        let mut start_rename_folder: Option<(String, String)> = None;
        let mut delete_folder_id: Option<String> = None;

        for folder in &folders_snapshot {
            let count = items_snapshot
                .iter()
                .filter(|it| it.folder_id.as_deref() == Some(folder.id.as_str()))
                .count();
            let is_renaming =
                state.renaming_media_folder_id.as_deref() == Some(folder.id.as_str());

            if is_renaming {
                let ren_w = (w - 50.0).max(60.0);
                let res = draw_text_input(
                    ui,
                    text,
                    hits,
                    input,
                    "inspector:rename_folder_input",
                    UiRect::new(x, y, ren_w, 26.0),
                    &mut state.rename_folder_edit,
                    "Folder name…",
                    false,
                    state.time_sec,
                    6,
                );
                let save = draw_icon_button(
                    ui,
                    hits,
                    input,
                    "inspector:rename_folder_save",
                    UiRect::new(x + ren_w + 4.0, y, 22.0, 26.0),
                    Icon::Check,
                    ButtonTone::Accent,
                    6,
                );
                let cancel = draw_icon_button(
                    ui,
                    hits,
                    input,
                    "inspector:rename_folder_cancel",
                    UiRect::new(x + ren_w + 28.0, y, 22.0, 26.0),
                    Icon::Close,
                    ButtonTone::Subtle,
                    6,
                );
                if res.cancelled || cancel.clicked {
                    state.renaming_media_folder_id = None;
                } else if res.submitted || save.clicked {
                    let next_name = state.rename_folder_edit.text.clone();
                    if state.rename_media_bin_folder(&folder.id, &next_name) {
                        state.renaming_media_folder_id = None;
                    }
                }
                y += 30.0;
                continue;
            }

            let row = UiRect::new(x, y, w, 28.0);
            ui.push_rounded_rect(row, BG_ELEVATED, RADIUS_CLIP, BORDER_SUBTLE, 1.0);

            // Collapse chevron
            let chev_r = UiRect::new(row.x + 4.0, row.y + 5.0, 18.0, 18.0);
            hits.register(format!("inspector:folder_toggle:{}", folder.id), chev_r, 6);
            let chev_hov = chev_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
            draw_icon(
                ui,
                if folder.collapsed {
                    Icon::ChevronRight
                } else {
                    Icon::ChevronDown
                },
                UiRect::new(chev_r.x + 3.0, chev_r.y + 3.0, 12.0, 12.0),
                if chev_hov { TEXT_PRIMARY } else { TEXT_SECONDARY },
            );
            if chev_hov && input.mouse_pressed {
                toggle_collapse_id = Some(folder.id.clone());
            }

            // Clickable folder icon + label (opens folder view)
            let open_r = UiRect::new(row.x + 24.0, row.y, (row.w - 72.0).max(40.0), row.h);
            hits.register(format!("inspector:folder_open:{}", folder.id), open_r, 6);
            let open_hov = open_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
            draw_icon(
                ui,
                Icon::Folder,
                UiRect::new(open_r.x + 2.0, open_r.y + 7.0, 14.0, 14.0),
                if open_hov {
                    ACCENT_LAVENDER
                } else {
                    TRACK_OVERLAY
                },
            );
            text.draw_label(
                ui,
                UiRect::new(open_r.x + 20.0, open_r.y, (open_r.w - 22.0).max(20.0), open_r.h),
                &format!("{} ({count})", folder.name),
                TextStyle::ui_bold(11.0, if open_hov { TEXT_PRIMARY } else { TEXT_SECONDARY }),
            );
            if open_hov && input.mouse_pressed {
                open_folder_id = Some(folder.id.clone());
            }

            // Rename & Delete icon buttons
            if draw_icon_button(
                ui,
                hits,
                input,
                &format!("inspector:folder_rename_btn:{}", folder.id),
                UiRect::new(row.x + row.w - 46.0, row.y + 4.0, 20.0, 20.0),
                Icon::Sliders,
                ButtonTone::Subtle,
                6,
            )
            .clicked
            {
                start_rename_folder = Some((folder.id.clone(), folder.name.clone()));
            }
            if draw_icon_button(
                ui,
                hits,
                input,
                &format!("inspector:folder_delete:{}", folder.id),
                UiRect::new(row.x + row.w - 24.0, row.y + 4.0, 20.0, 20.0),
                Icon::Trash,
                ButtonTone::Subtle,
                6,
            )
            .clicked
            {
                delete_folder_id = Some(folder.id.clone());
            }
            y += 32.0;

            // Show nested items indented when folder is expanded
            if !folder.collapsed {
                for (idx, item) in items_snapshot.iter().enumerate() {
                    if item.folder_id.as_deref() != Some(folder.id.as_str()) {
                        continue;
                    }
                    y = render_media_bin_item_row(
                        state,
                        idx,
                        item,
                        &folders_snapshot,
                        x + 12.0,
                        y,
                        (w - 12.0).max(70.0),
                        ui,
                        text,
                        hits,
                        input,
                    );
                }
            }
        }

        if let Some(fid) = toggle_collapse_id {
            if let Some(f) = state.media_folders.iter_mut().find(|f| f.id == fid) {
                f.collapsed = !f.collapsed;
            }
        }
        if let Some(fid) = open_folder_id {
            state.active_media_folder_id = Some(fid);
            state.moving_media_item_idx = None;
        }
        if let Some((fid, cur_name)) = start_rename_folder {
            state.renaming_media_folder_id = Some(fid);
            state.rename_folder_edit.set_text(&cur_name);
            input.focus("inspector:rename_folder_input");
        }
        if let Some(fid) = delete_folder_id {
            state.delete_media_bin_folder(&fid);
        }
        y += 4.0;
    }

    // 5. Media items list (root items in All Media, or items belonging to active folder)
    let mut visible_count = 0usize;
    for (idx, item) in items_snapshot.iter().enumerate() {
        let matches_view = match &state.active_media_folder_id {
            Some(fid) => item.folder_id.as_deref() == Some(fid.as_str()),
            None => item.folder_id.is_none(),
        };
        if !matches_view {
            continue;
        }
        visible_count += 1;
        y = render_media_bin_item_row(
            state,
            idx,
            item,
            &folders_snapshot,
            x,
            y,
            w,
            ui,
            text,
            hits,
            input,
        );
    }
    if visible_count == 0 && (active_folder.is_some() || folders_snapshot.is_empty()) {
        let empty_r = UiRect::new(x, y, w, 34.0);
        ui.push_rounded_rect(empty_r, BG_CARD, RADIUS_CLIP, BORDER_SUBTLE, 1.0);
        text.draw_label(
            ui,
            empty_r,
            if active_folder.is_some() {
                "Folder is empty · Import or move items here"
            } else {
                "No media yet · Import a clip above"
            },
            TextStyle::ui(10.5, TEXT_MUTED).with_align(TextAlign::Center),
        );
        y += 40.0;
    }

    // 6. Gemini 3.8 TTS Voiceover trigger
    y += 6.0;
    ui.push_line([x, y], [x + w, y], 1.0, BORDER_SUBTLE);
    y += 10.0;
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
            ButtonTone::AccentOutline
        },
        RADIUS_CONTROL,
        6,
    )
    .clicked
    {
        state.trigger_tts_voiceover();
    }
    y += 34.0;
    if let Some(status) = &state.tts_status {
        let col = if status.starts_with("TTS error") {
            STATUS_ERR
        } else {
            STATUS_OK
        };
        text.draw_label(ui, UiRect::new(x, y, w, 16.0), status, TextStyle::ui(10.5, col));
        y += 20.0;
    }
    y + 8.0
}

#[allow(clippy::too_many_arguments)]
fn render_media_bin_item_row(
    state: &mut EditorState,
    idx: usize,
    item: &crate::state::MediaBinItem,
    folders: &[crate::state::MediaBinFolder],
    x: f32,
    mut y: f32,
    w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    let card = UiRect::new(x, y, w, 34.0);
    let has_folders = !folders.is_empty();
    let move_btn_w = if has_folders { 22.0 } else { 0.0 };
    let insert_r = UiRect::new(card.x, card.y, (card.w - move_btn_w - 4.0).max(40.0), card.h);
    hits.register(format!("inspector:bin:{idx}"), insert_r, 6);
    let hov = insert_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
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
    let label_w = (card.w - 46.0 - move_btn_w).max(40.0);
    text.draw_label(
        ui,
        UiRect::new(card.x + 16.0, card.y + 2.0, label_w, 18.0),
        &item.name,
        TextStyle::ui(11.5, TEXT_PRIMARY),
    );
    text.draw_label(
        ui,
        UiRect::new(card.x + 16.0, card.y + 18.0, label_w, 14.0),
        &format!("{:.1}s · click to insert", item.duration),
        TextStyle::ui(10.0, TEXT_MUTED),
    );
    draw_icon(
        ui,
        Icon::Plus,
        UiRect::new(
            card.x + card.w - 22.0 - move_btn_w,
            card.y + 10.0,
            13.0,
            13.0,
        ),
        if hov {
            ACCENT_LAVENDER
        } else {
            TEXT_SECONDARY
        },
    );
    if hov && input.mouse_pressed {
        state.insert_media_bin_item(item);
    }

    if has_folders {
        let is_moving = state.moving_media_item_idx == Some(idx);
        if draw_icon_button(
            ui,
            hits,
            input,
            &format!("inspector:bin_move:{idx}"),
            UiRect::new(card.x + card.w - 24.0, card.y + 7.0, 20.0, 20.0),
            Icon::Folder,
            if is_moving {
                ButtonTone::AccentOutline
            } else {
                ButtonTone::Subtle
            },
            7,
        )
        .clicked
        {
            state.moving_media_item_idx = if is_moving { None } else { Some(idx) };
        }
    }
    y += 38.0;

    // Inline folder-assignment pill bar when user clicked the move-to-folder icon
    if state.moving_media_item_idx == Some(idx) && has_folders {
        let mut px = x + 4.0;
        let row_h = 22.0;
        let in_root = item.folder_id.is_none();
        let root_w = 46.0;
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            &format!("inspector:bin_assign:{idx}:root"),
            UiRect::new(px, y, root_w, row_h),
            "Root",
            None,
            if in_root {
                ButtonTone::AccentOutline
            } else {
                ButtonTone::Filled
            },
            5.0,
            7,
        )
        .clicked
        {
            state.move_media_bin_item_to_folder(idx, None);
            state.moving_media_item_idx = None;
        }
        px += root_w + 4.0;

        for folder in folders {
            let bw = (folder.name.len() as f32 * 6.5 + 14.0).clamp(44.0, 110.0);
            if px + bw > x + w + 1.0 {
                px = x + 4.0;
                y += row_h + 4.0;
            }
            let active = item.folder_id.as_deref() == Some(folder.id.as_str());
            if draw_text_button(
                ui,
                text,
                hits,
                input,
                &format!("inspector:bin_assign:{idx}:{}", folder.id),
                UiRect::new(px, y, bw, row_h),
                &folder.name,
                None,
                if active {
                    ButtonTone::AccentOutline
                } else {
                    ButtonTone::Filled
                },
                5.0,
                7,
            )
            .clicked
            {
                state.move_media_bin_item_to_folder(idx, Some(folder.id.clone()));
                state.moving_media_item_idx = None;
            }
            px += bw + 4.0;
        }
        y += row_h + 8.0;
    }

    y
}

// ---------------------------------------------------------------------------
// Track Inspector View
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn render_track_inspector(
    state: &mut EditorState,
    track: &anakot_core::Track,
    x: f32,
    mut y: f32,
    w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    let half = (w - 6.0) * 0.5;
    let is_solo = state.track_solo_id.as_deref() == Some(track.id.as_str());

    // Visibility & Mute row
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:track_vis",
        UiRect::new(x, y, half, 28.0),
        if track.hidden { "Hidden" } else { "Visible" },
        Some(if track.hidden { Icon::EyeOff } else { Icon::Eye }),
        if track.hidden {
            ButtonTone::Subtle
        } else {
            ButtonTone::Active
        },
        RADIUS_CONTROL,
        6,
    )
    .clicked
    {
        let mut next = state.manifest.clone();
        if let Some(tr) = next.tracks.iter_mut().find(|t| t.id == track.id) {
            tr.hidden = !tr.hidden;
        }
        state.commit_manifest(next);
    }

    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:track_mute",
        UiRect::new(x + half + 6.0, y, half, 28.0),
        if track.muted { "Muted" } else { "Active" },
        Some(if track.muted {
            Icon::VolumeMute
        } else {
            Icon::Volume
        }),
        if track.muted {
            ButtonTone::AccentOutline
        } else {
            ButtonTone::Filled
        },
        RADIUS_CONTROL,
        6,
    )
    .clicked
    {
        let mut next = state.manifest.clone();
        if let Some(tr) = next.tracks.iter_mut().find(|t| t.id == track.id) {
            tr.muted = !tr.muted;
        }
        state.commit_manifest(next);
    }
    y += 34.0;

    // Solo & Lock row
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:track_solo",
        UiRect::new(x, y, half, 28.0),
        if is_solo { "Solo ON" } else { "Solo" },
        None,
        if is_solo {
            ButtonTone::Accent
        } else {
            ButtonTone::Filled
        },
        RADIUS_CONTROL,
        6,
    )
    .clicked
    {
        let mut next = state.manifest.clone();
        if is_solo {
            state.track_solo_id = None;
            for tr in &mut next.tracks {
                tr.muted = false;
            }
        } else {
            state.track_solo_id = Some(track.id.clone());
            for tr in &mut next.tracks {
                tr.muted = tr.id != track.id && tr.kind == track.kind;
            }
        }
        state.commit_manifest(next);
    }

    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:track_lock",
        UiRect::new(x + half + 6.0, y, half, 28.0),
        if track.locked { "Locked" } else { "Unlocked" },
        Some(Icon::Lock),
        if track.locked {
            ButtonTone::AccentOutline
        } else {
            ButtonTone::Filled
        },
        RADIUS_CONTROL,
        6,
    )
    .clicked
    {
        let mut next = state.manifest.clone();
        if let Some(tr) = next.tracks.iter_mut().find(|t| t.id == track.id) {
            tr.locked = !tr.locked;
        }
        state.commit_manifest(next);
    }
    y += 40.0;

    // Track info summary
    let clip_count = state
        .manifest
        .clips
        .iter()
        .filter(|c| c.track_id == track.id)
        .count();
    let info_r = UiRect::new(x, y, w, 26.0);
    ui.push_rounded_rect(info_r, BG_CARD, 6.0, BORDER_SUBTLE, 1.0);
    text.draw_label(
        ui,
        UiRect::new(info_r.x + 8.0, info_r.y, 100.0, info_r.h),
        "Clips on Track",
        TextStyle::ui(11.0, TEXT_MUTED),
    );
    text.draw_label(
        ui,
        UiRect::new(info_r.x + 108.0, info_r.y, (info_r.w - 116.0).max(20.0), info_r.h),
        &format!("{clip_count}"),
        TextStyle::mono(11.5, TEXT_PRIMARY).with_align(TextAlign::Right),
    );
    y += 38.0;

    text.draw_label(
        ui,
        UiRect::new(x, y, w, 18.0),
        "Add Track",
        TextStyle::ui_bold(11.5, TEXT_SECONDARY),
    );
    y += 22.0;

    let third = (w - 10.0) / 3.0;
    for (idx, (label, kind)) in [
        ("+ Video", TrackKind::Video),
        ("+ Audio", TrackKind::Audio),
        ("+ Text", TrackKind::Caption),
    ]
    .iter()
    .enumerate()
    {
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            &format!("inspector:add_track:{idx}"),
            UiRect::new(x + idx as f32 * (third + 5.0), y, third, 26.0),
            label,
            None,
            ButtonTone::Filled,
            RADIUS_CONTROL,
            6,
        )
        .clicked
        {
            state.add_track(*kind);
        }
    }
    y + 38.0
}

// ---------------------------------------------------------------------------
// Video / Motion / Image Clip `Effect` Tab
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn render_video_clip_effect_tab(
    state: &mut EditorState,
    clip: &Clip,
    x: f32,
    mut y: f32,
    content_start_y: f32,
    w: f32,
    scroll_view: UiRect,
    revealed_card: &mut Option<(f32, f32)>,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    let local_t = (state.playhead_sec - clip.timeline_start).clamp(0.0, clip.duration);

    // 0. Procedural Background Generator Card (all 10 Shrimply generators)
    if clip.background.is_some()
        || matches!(
            anakot_core::infer_strip_type(clip),
            anakot_core::StripType::Background | anakot_core::StripType::Color
        )
    {
        y = crate::ui_background::render_background_card(
            state,
            clip,
            local_t,
            x,
            y,
            w,
            scroll_view,
            ui,
            text,
            hits,
            input,
        );
        y += 10.0;
    }

    // 0b. Shrimply Paint Inspector Cards (Palette, Stroke, Stroke Transform)
    if clip.paint.is_some()
        || anakot_core::infer_strip_type(clip) == anakot_core::StripType::Paint
    {
        let mut paint_ui = std::mem::take(&mut state.paint_preview);
        let t_now = state.time_sec;
        y = crate::ui_paint::render_paint_inspector_cards(
            state,
            &mut paint_ui,
            clip,
            local_t,
            x,
            y,
            w,
            scroll_view,
            ui,
            text,
            hits,
            input,
            t_now,
        );
        state.paint_preview = paint_ui;
        y += 10.0;
    }

    // 1. Collapsible Compositing Card (Opacity + Blend Mode — matches reference image 2!)
    y = render_compositing_card(state, clip, local_t, x, y, w, scroll_view, ui, text, hits, input);
    y += 10.0;

    // 2. Collapsible Transform Card (Position, Anchor, Scale + Lock, Shear, Rotation Dial + Clear Clock Icons!)
    y = render_transform_card(state, clip, local_t, x, y, w, scroll_view, ui, text, hits, input);
    y += 10.0;

    // 3. Collapsible Transitions Card (29 presets + Easing + Linked toggle)
    y = render_transitions_card(state, clip, x, y, w, scroll_view, ui, text, hits, input);
    y += 12.0;

    // 4. Stackable Visual Modifier Stack
    y = render_visual_modifier_stack(
        state,
        clip,
        local_t,
        x,
        y,
        content_start_y,
        w,
        scroll_view,
        revealed_card,
        ui,
        text,
        hits,
        input,
    );
    y + 12.0
}

/// Collapsible `Compositing` card (Opacity scrub pill + slider + clear right-aligned clock icon + Blend Mode).
#[allow(clippy::too_many_arguments)]
fn render_compositing_card(
    state: &mut EditorState,
    clip: &Clip,
    local_t: f64,
    x: f32,
    mut y: f32,
    w: f32,
    scroll_view: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    let card_top = y;
    let collapsed = state.compositing_collapsed;
    let eff_op = evaluate_clip_property_at(clip, "transform.opacity", local_t)
        .unwrap_or(clip.transform.opacity) as f32;
    let op_kfs_active = property_keyframes(clip, "transform.opacity").is_some_and(|k| !k.is_empty());
    let op_expanded = op_kfs_active || state.expanded_kf_props.contains("transform.opacity");

    let card_h = if collapsed {
        34.0
    } else {
        34.0 + 48.0 + if op_expanded { 24.0 } else { 0.0 } + 34.0 + 8.0
    };
    ui.push_rounded_rect(
        UiRect::new(x, card_top, w, card_h),
        BG_CARD,
        RADIUS_CONTROL,
        BORDER_SUBTLE,
        1.0,
    );

    let ix = x + 10.0;
    let iw = (w - 20.0).max(60.0);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);

    // Header: [v/>] Compositing    [Reset ↩]
    let hdr_hit = UiRect::new(x + 4.0, card_top + 3.0, w - 38.0, 28.0);
    hits.register("inspector:compositing_toggle", hdr_hit, 6);
    draw_icon(
        ui,
        if collapsed {
            Icon::ChevronRight
        } else {
            Icon::ChevronDown
        },
        UiRect::new(ix, card_top + 10.0, 14.0, 14.0),
        TEXT_SECONDARY,
    );
    text.draw_label(
        ui,
        UiRect::new(ix + 18.0, card_top + 5.0, iw - 48.0, 24.0),
        "Compositing",
        TextStyle::ui_bold(12.0, TEXT_PRIMARY),
    );
    if in_scroll && hdr_hit.contains(input.mouse_pos[0], input.mouse_pos[1]) && input.mouse_pressed {
        state.compositing_collapsed = !state.compositing_collapsed;
    }
    if draw_icon_button(
        ui,
        hits,
        input,
        "inspector:reset_compositing",
        UiRect::new(x + w - 30.0, card_top + 6.0, 22.0, 22.0),
        Icon::Reset,
        ButtonTone::Subtle,
        6,
    )
    .clicked
    {
        let mut next = state.manifest.clone();
        if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
            c.transform.opacity = 1.0;
            c.blend_mode = Some(BlendMode::Normal);
        }
        state.commit_manifest(next);
    }

    if collapsed {
        return card_top + card_h;
    }

    y += 34.0;
    ui.push_line([x + 10.0, y - 2.0], [x + w - 10.0, y - 2.0], 1.0, BORDER_SUBTLE);
    y += 4.0;

    // Opacity Row: label | scrub pill `100 %` | clear clock icon | `<>`
    let label_w = (iw * 0.28).clamp(52.0, 72.0);
    let ctrl_w = 46.0; // clock (22) + gap (2) + <> (22)
    let pill_w = (iw - label_w - ctrl_w - 6.0).max(58.0);
    text.draw_label(
        ui,
        UiRect::new(ix, y, label_w, 26.0),
        "Opacity",
        TextStyle::ui(11.5, TEXT_SECONDARY),
    );
    draw_scrubbable_pill(
        state,
        clip,
        local_t,
        UiRect::new(ix + label_w, y, pill_w, 26.0),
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
        ix + label_w + pill_w + 6.0,
        y + 2.0,
        scroll_view,
        ui,
        hits,
        input,
    );
    y += 27.0;

    // Crisp Opacity slider right beneath the pill (preserves `inspector:slider:Opacity`!)
    let sl_r = UiRect::new(ix, y, iw, 16.0);
    let dragging = matches!(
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
        dragging,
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
    } else if dragging && input.mouse_down {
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
    y += 19.0;

    if op_expanded {
        y = draw_inline_keyframe_nav_bar(
            state,
            clip,
            "transform.opacity",
            local_t,
            eff_op as f64,
            ix,
            y,
            iw,
            scroll_view,
            ui,
            text,
            hits,
            input,
        );
    }

    // Blend Mode picker row
    let blend = clip.blend_mode.unwrap_or(BlendMode::Normal);
    text.draw_label(
        ui,
        UiRect::new(ix, y + 3.0, label_w + 10.0, 26.0),
        "Blend",
        TextStyle::ui(11.5, TEXT_SECONDARY),
    );
    let blend_r = UiRect::new(ix + label_w, y + 3.0, (iw - label_w).max(70.0), 26.0);
    hits.register("inspector:blend_mode_btn", blend_r, 6);
    let bhov = in_scroll && blend_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    ui.push_rounded_rect(
        blend_r,
        if bhov || state.show_blend_menu {
            BG_INPUT_HOVER
        } else {
            BG_INPUT
        },
        RADIUS_CONTROL - 1.0,
        if state.show_blend_menu {
            ACCENT_MAUVE
        } else {
            BORDER_SUBTLE
        },
        1.0,
    );
    text.draw_label(
        ui,
        UiRect::new(blend_r.x + 10.0, blend_r.y, blend_r.w - 28.0, blend_r.h),
        blend.label(),
        TextStyle::ui(11.5, TEXT_PRIMARY),
    );
    draw_icon(
        ui,
        Icon::ChevronDown,
        UiRect::new(blend_r.x + blend_r.w - 20.0, blend_r.y + 7.0, 12.0, 12.0),
        TEXT_SECONDARY,
    );
    if bhov && input.mouse_pressed {
        state.show_blend_menu = !state.show_blend_menu;
    }

    card_top + card_h
}

/// Collapsible `Transform` card modeled directly after reference image 2:
/// Position | Anchor | Scale (with Lock) | Shear | Rotation (with rotating arrow dial)
/// Each row has rounded dark scrubbable pills + crystal-clear right-aligned clock icon + `<>` toggle!
#[allow(clippy::too_many_arguments)]
fn render_transform_card(
    state: &mut EditorState,
    clip: &Clip,
    local_t: f64,
    x: f32,
    mut y: f32,
    w: f32,
    scroll_view: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    let card_top = y;
    let collapsed = state.transform_collapsed;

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

    let pos_exp = state.expanded_kf_props.contains("transform.x")
        || property_keyframes(clip, "transform.x").is_some_and(|k| !k.is_empty());
    let anc_exp = state.expanded_kf_props.contains("transform.originX")
        || property_keyframes(clip, "transform.originX").is_some_and(|k| !k.is_empty());
    let scl_exp = state.expanded_kf_props.contains("transform.scaleX")
        || property_keyframes(clip, "transform.scaleX").is_some_and(|k| !k.is_empty());
    let shr_exp = state.expanded_kf_props.contains("transform.shearX")
        || property_keyframes(clip, "transform.shearX").is_some_and(|k| !k.is_empty());
    let rot_exp = state.expanded_kf_props.contains("transform.rotation")
        || property_keyframes(clip, "transform.rotation").is_some_and(|k| !k.is_empty());

    let extra_h = (if pos_exp { 24.0 } else { 0.0 })
        + (if anc_exp { 24.0 } else { 0.0 })
        + (if scl_exp { 24.0 } else { 0.0 })
        + (if shr_exp { 24.0 } else { 0.0 })
        + (if rot_exp { 24.0 } else { 0.0 });
    let card_h = if collapsed {
        34.0
    } else {
        34.0 + 5.0 * 34.0 + extra_h + 10.0
    };
    ui.push_rounded_rect(
        UiRect::new(x, card_top, w, card_h),
        BG_CARD,
        RADIUS_CONTROL,
        BORDER_SUBTLE,
        1.0,
    );

    let ix = x + 10.0;
    let iw = (w - 20.0).max(60.0);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);

    // Header: [v/>] Transform    [Reset ↩]
    let hdr_hit = UiRect::new(x + 4.0, card_top + 3.0, w - 38.0, 28.0);
    hits.register("inspector:transform_toggle", hdr_hit, 6);
    draw_icon(
        ui,
        if collapsed {
            Icon::ChevronRight
        } else {
            Icon::ChevronDown
        },
        UiRect::new(ix, card_top + 10.0, 14.0, 14.0),
        TEXT_SECONDARY,
    );
    text.draw_label(
        ui,
        UiRect::new(ix + 18.0, card_top + 5.0, iw - 48.0, 24.0),
        "Transform",
        TextStyle::ui_bold(12.0, TEXT_PRIMARY),
    );
    if in_scroll && hdr_hit.contains(input.mouse_pos[0], input.mouse_pos[1]) && input.mouse_pressed {
        state.transform_collapsed = !state.transform_collapsed;
    }
    if draw_icon_button(
        ui,
        hits,
        input,
        "inspector:reset_transform",
        UiRect::new(x + w - 30.0, card_top + 6.0, 22.0, 22.0),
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

    if collapsed {
        return card_top + card_h;
    }

    y += 34.0;
    ui.push_line([x + 10.0, y - 2.0], [x + w - 10.0, y - 2.0], 1.0, BORDER_SUBTLE);
    y += 6.0;

    let label_w = (iw * 0.23).clamp(48.0, 62.0);
    let right_ctrl_w = 46.0; // clear stopwatch (22) + gap (2) + <> (22)
    let pills_x = ix + label_w;
    let pills_avail = (iw - label_w - right_ctrl_w - 6.0).max(96.0);
    let half_w = (pills_avail - 5.0) * 0.5;
    let right_x = pills_x + pills_avail + 6.0;
    let row_h = 26.0;

    // 1. Position: [X 960 px] [Y 540 px] [⏱] [<>]
    text.draw_label(
        ui,
        UiRect::new(ix, y, label_w, row_h),
        "Position",
        TextStyle::ui(11.0, TEXT_SECONDARY),
    );
    draw_scrubbable_pill(
        state, clip, local_t,
        UiRect::new(pills_x, y, half_w, row_h), scroll_view,
        "X", &format!("{:.0} px", eff_x),
        InspectorFloatProp::PosX, Some("transform.x"),
        eff_x, -1920.0, 1920.0, 2.0, None, ui, text, hits, input,
    );
    draw_scrubbable_pill(
        state, clip, local_t,
        UiRect::new(pills_x + half_w + 5.0, y, half_w, row_h), scroll_view,
        "Y", &format!("{:.0} px", eff_y),
        InspectorFloatProp::PosY, Some("transform.y"),
        eff_y, -1080.0, 1080.0, 2.0, None, ui, text, hits, input,
    );
    draw_right_clock_and_expr(state, clip, "transform.x", local_t, eff_x as f64, right_x, y + 2.0, scroll_view, ui, hits, input);
    y += 34.0;
    if pos_exp {
        y = draw_inline_keyframe_nav_bar(state, clip, "transform.x", local_t, eff_x as f64, ix, y - 4.0, iw, scroll_view, ui, text, hits, input);
    }

    // 2. Anchor: [X 0 px] [Y 0 px] [⏱] [<>]
    text.draw_label(
        ui,
        UiRect::new(ix, y, label_w, row_h),
        "Anchor",
        TextStyle::ui(11.0, TEXT_SECONDARY),
    );
    draw_scrubbable_pill(
        state, clip, local_t,
        UiRect::new(pills_x, y, half_w, row_h), scroll_view,
        "X", &format!("{:.0} px", eff_ax),
        InspectorFloatProp::AnchorX, Some("transform.originX"),
        eff_ax, -960.0, 960.0, 2.0, None, ui, text, hits, input,
    );
    draw_scrubbable_pill(
        state, clip, local_t,
        UiRect::new(pills_x + half_w + 5.0, y, half_w, row_h), scroll_view,
        "Y", &format!("{:.0} px", eff_ay),
        InspectorFloatProp::AnchorY, Some("transform.originY"),
        eff_ay, -540.0, 540.0, 2.0, None, ui, text, hits, input,
    );
    draw_right_clock_and_expr(state, clip, "transform.originX", local_t, eff_ax as f64, right_x, y + 2.0, scroll_view, ui, hits, input);
    y += 34.0;
    if anc_exp {
        y = draw_inline_keyframe_nav_bar(state, clip, "transform.originX", local_t, eff_ax as f64, ix, y - 4.0, iw, scroll_view, ui, text, hits, input);
    }

    // 3. Scale: [🔒] [X 1.00 x] [Y 1.00 x] [⏱] [<>]
    text.draw_label(
        ui,
        UiRect::new(ix, y, label_w, row_h),
        "Scale",
        TextStyle::ui(11.0, TEXT_SECONDARY),
    );
    let lock_w = 22.0;
    let lock_r = UiRect::new(pills_x, y + 2.0, lock_w, 22.0);
    if draw_icon_button(
        ui,
        hits,
        input,
        "inspector:scale_lock",
        lock_r,
        if state.scale_locked { Icon::Lock } else { Icon::Unlock },
        if state.scale_locked {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        6,
    )
    .clicked
    {
        state.scale_locked = !state.scale_locked;
    }
    let scale_pills_x = pills_x + lock_w + 4.0;
    let scale_half_w = ((pills_avail - lock_w - 9.0) * 0.5).max(46.0);
    draw_scrubbable_pill(
        state, clip, local_t,
        UiRect::new(scale_pills_x, y, scale_half_w, row_h), scroll_view,
        "X", &format!("{:.2}", eff_sx),
        InspectorFloatProp::ScaleX, Some("transform.scaleX"),
        eff_sx, 0.05, 5.0, 0.01, None, ui, text, hits, input,
    );
    draw_scrubbable_pill(
        state, clip, local_t,
        UiRect::new(scale_pills_x + scale_half_w + 5.0, y, scale_half_w, row_h), scroll_view,
        "Y", &format!("{:.2}", eff_sy),
        InspectorFloatProp::ScaleY, Some("transform.scaleY"),
        eff_sy, 0.05, 5.0, 0.01, None, ui, text, hits, input,
    );
    draw_right_clock_and_expr(state, clip, "transform.scaleX", local_t, eff_sx as f64, right_x, y + 2.0, scroll_view, ui, hits, input);
    y += 34.0;
    if scl_exp {
        y = draw_inline_keyframe_nav_bar(state, clip, "transform.scaleX", local_t, eff_sx as f64, ix, y - 4.0, iw, scroll_view, ui, text, hits, input);
    }

    // 4. Shear: [X 0.00] [Y 0.00] [⏱] [<>]
    text.draw_label(
        ui,
        UiRect::new(ix, y, label_w, row_h),
        "Shear",
        TextStyle::ui(11.0, TEXT_SECONDARY),
    );
    draw_scrubbable_pill(
        state, clip, local_t,
        UiRect::new(pills_x, y, half_w, row_h), scroll_view,
        "X", &format!("{:.2}", eff_shx),
        InspectorFloatProp::ShearX, Some("transform.shearX"),
        eff_shx, -2.0, 2.0, 0.01, None, ui, text, hits, input,
    );
    draw_scrubbable_pill(
        state, clip, local_t,
        UiRect::new(pills_x + half_w + 5.0, y, half_w, row_h), scroll_view,
        "Y", &format!("{:.2}", eff_shy),
        InspectorFloatProp::ShearY, Some("transform.shearY"),
        eff_shy, -2.0, 2.0, 0.01, None, ui, text, hits, input,
    );
    draw_right_clock_and_expr(state, clip, "transform.shearX", local_t, eff_shx as f64, right_x, y + 2.0, scroll_view, ui, hits, input);
    y += 34.0;
    if shr_exp {
        y = draw_inline_keyframe_nav_bar(state, clip, "transform.shearX", local_t, eff_shx as f64, ix, y - 4.0, iw, scroll_view, ui, text, hits, input);
    }

    // 5. Rotation: [(↑)    0.0 °] [⏱] [<>] with live rotating dial indicator!
    text.draw_label(
        ui,
        UiRect::new(ix, y, label_w, row_h),
        "Rotation",
        TextStyle::ui(11.0, TEXT_SECONDARY),
    );
    draw_scrubbable_pill(
        state, clip, local_t,
        UiRect::new(pills_x, y, pills_avail, row_h), scroll_view,
        "", &format!("{:.1} °", eff_rot),
        InspectorFloatProp::Rotation, Some("transform.rotation"),
        eff_rot, -360.0, 360.0, 0.5, Some(eff_rot), ui, text, hits, input,
    );
    draw_right_clock_and_expr(state, clip, "transform.rotation", local_t, eff_rot as f64, right_x, y + 2.0, scroll_view, ui, hits, input);
    y += 34.0;
    if rot_exp {
        let _ = draw_inline_keyframe_nav_bar(state, clip, "transform.rotation", local_t, eff_rot as f64, ix, y - 4.0, iw, scroll_view, ui, text, hits, input);
    }

    card_top + card_h
}

/// Draw a dark rounded scrubbable numeric pill (e.g. `X   960 px`, `1.00 x`, or `(↑) 0.0 °`).
/// Drag horizontally anywhere on the pill to scrub the value live at 60fps!
#[allow(clippy::too_many_arguments)]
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
        if dragging || hov { BG_INPUT_HOVER } else { BG_INPUT },
        RADIUS_CONTROL - 1.0,
        if dragging {
            ACCENT_MAUVE
        } else if hov {
            BORDER
        } else {
            BORDER_SUBTLE
        },
        1.0,
    );

    let mut content_x = rect.x + 8.0;
    if let Some(angle) = dial_angle_deg {
        // Live rotating dial indicator (↑) matching Rotation pill in reference image 2
        let dcx = rect.x + 14.0;
        let dcy = rect.y + rect.h * 0.5;
        let dr = 7.0;
        ui.push_circle(dcx, dcy, dr, [0.0; 4], TEXT_SECONDARY, 1.25);
        let rad = (angle - 90.0).to_radians();
        let tip = [dcx + rad.cos() * (dr - 2.0), dcy + rad.sin() * (dr - 2.0)];
        ui.push_line([dcx, dcy], tip, 1.4, if dragging { ACCENT_LAVENDER } else { TEXT_PRIMARY });
        ui.push_circle(dcx, dcy, 1.4, ACCENT_MAUVE, [0.0; 4], 0.0);
        content_x = rect.x + 26.0;
    } else if !axis_prefix.is_empty() {
        text.draw_label(
            ui,
            UiRect::new(rect.x + 7.0, rect.y, 12.0, rect.h),
            axis_prefix,
            TextStyle::ui_bold(10.5, TEXT_MUTED),
        );
        content_x = rect.x + 19.0;
    }

    text.draw_label(
        ui,
        UiRect::new(content_x, rect.y, (rect.x + rect.w - content_x - 7.0).max(16.0), rect.h),
        formatted_val,
        TextStyle::mono(11.0, if dragging { ACCENT_LAVENDER } else { TEXT_PRIMARY })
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
        ui.push_rounded_rect(sw_r, ACCENT_SOFT, 5.0, ACCENT_MAUVE, 1.2);
    } else if sw_hov {
        ui.push_rounded_rect(sw_r, BG_INPUT_HOVER, 5.0, BORDER, 1.0);
    }
    draw_icon(
        ui,
        Icon::Stopwatch,
        UiRect::new(sw_r.x + 3.0, sw_r.y + 3.0, 16.0, 16.0),
        if track_active {
            ACCENT_LAVENDER
        } else if sw_hov {
            theme::hex(0xffffff)
        } else {
            TEXT_PRIMARY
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
            if ex_open { BG_ACTIVE_CONTROL } else { BG_INPUT_HOVER },
            5.0,
            if ex_open { ACCENT_MAUVE } else { BORDER_SUBTLE },
            1.0,
        );
    }
    draw_icon(
        ui,
        Icon::CodeBrackets,
        UiRect::new(ex_r.x + 4.0, ex_r.y + 4.0, 14.0, 14.0),
        if ex_open {
            ACCENT_LAVENDER
        } else if ex_hov {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        },
    );
    if ex_hov && input.mouse_pressed && !state.expanded_kf_props.remove(path) {
        state.expanded_kf_props.insert(path.to_string());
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
    ui.push_rounded_rect(bar, theme::hex(0x141420), 5.0, BORDER_SUBTLE, 1.0);

    let info = if kfs.is_empty() {
        "No keyframes yet — click ⏱".to_string()
    } else {
        format!("{} keyframe(s) · Ease In-Out", kfs.len())
    };
    text.draw_label(
        ui,
        UiRect::new(bar.x + 8.0, bar.y, (bar.w - 64.0).max(40.0), bar.h),
        &info,
        TextStyle::mono(9.5, TEXT_MUTED),
    );

    let mut cx = bar.x + bar.w - 50.0;
    // `<` previous keyframe
    let prev_r = UiRect::new(cx, bar.y + 2.0, 14.0, 16.0);
    hits.register(format!("inspector:kf_prev:{path}"), prev_r, 7);
    let prev_hov = in_scroll && prev_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    draw_icon(
        ui,
        Icon::ChevronLeft,
        UiRect::new(prev_r.x + 2.0, prev_r.y + 3.0, 10.0, 10.0),
        if prev_t.is_some() {
            if prev_hov { ACCENT_LAVENDER } else { TEXT_PRIMARY }
        } else {
            theme::with_alpha(TEXT_MUTED, 0.35)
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
        Icon::ChevronRight,
        UiRect::new(next_r.x + 2.0, next_r.y + 3.0, 10.0, 10.0),
        if next_t.is_some() {
            if next_hov { ACCENT_LAVENDER } else { TEXT_PRIMARY }
        } else {
            theme::with_alpha(TEXT_MUTED, 0.35)
        },
    );
    if next_hov && input.mouse_pressed {
        if let Some(nt) = next_t {
            state.playhead_sec = (clip.timeline_start + nt).max(0.0);
        }
    }

    y + 24.0
}

#[allow(clippy::too_many_arguments)]
fn render_transitions_card(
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
    let tr = ClipTransitions::from_clip(clip);
    let max_d = (clip.duration * 0.5).clamp(0.1, 4.0) as f32;
    let card_top = y;
    let collapsed = state.transitions_collapsed;
    let card_h = if collapsed { 34.0 } else { 190.0 };
    ui.push_rounded_rect(
        UiRect::new(x, card_top, w, card_h),
        BG_CARD,
        RADIUS_CONTROL,
        BORDER_SUBTLE,
        1.0,
    );

    let ix = x + 10.0;
    let iw = (w - 20.0).max(60.0);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);

    let hdr_hit = UiRect::new(x + 4.0, card_top + 3.0, w - 82.0, 28.0);
    hits.register("inspector:transitions_toggle", hdr_hit, 6);
    draw_icon(
        ui,
        if collapsed {
            Icon::ChevronRight
        } else {
            Icon::ChevronDown
        },
        UiRect::new(ix, card_top + 10.0, 14.0, 14.0),
        TEXT_SECONDARY,
    );
    text.draw_label(
        ui,
        UiRect::new(ix + 18.0, card_top + 5.0, iw - 92.0, 24.0),
        "Transitions",
        TextStyle::ui_bold(12.0, TEXT_PRIMARY),
    );
    if in_scroll && hdr_hit.contains(input.mouse_pos[0], input.mouse_pos[1]) && input.mouse_pressed {
        state.transitions_collapsed = !state.transitions_collapsed;
    }
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:trans_linked",
        UiRect::new(x + w - 76.0, card_top + 6.0, 66.0, 22.0),
        if tr.linked { "Linked" } else { "Link" },
        Some(Icon::Link),
        if tr.linked {
            ButtonTone::AccentOutline
        } else {
            ButtonTone::Filled
        },
        6.0,
        6,
    )
    .clicked
    {
        let mut updated = tr.clone();
        updated.linked = !updated.linked;
        let mut next = state.manifest.clone();
        let _ = set_clip_transitions(&mut next, &clip.id, updated);
        state.commit_manifest(next);
    }
    if collapsed {
        return card_top + card_h;
    }
    y += 34.0;
    ui.push_line([x + 10.0, y - 2.0], [x + w - 10.0, y - 2.0], 1.0, BORDER_SUBTLE);
    y += 4.0;

    // Intro Row: Preset button + Easing button
    let half = (iw - 6.0) * 0.54;
    let ease_w = (iw - half - 6.0).max(52.0);
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:intro_preset",
        UiRect::new(ix, y, half, 24.0),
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
        UiRect::new(ix + half + 6.0, y, ease_w, 24.0),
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

    y = draw_keyframeable_clip_slider(
        state,
        clip,
        0.0,
        ix,
        y,
        iw,
        scroll_view,
        "Intro Duration",
        InspectorFloatProp::IntroDuration,
        None,
        tr.intro_duration as f32,
        0.0,
        max_d,
        &format!("{:.2}s", tr.intro_duration),
        ui,
        text,
        hits,
        input,
    );

    y += 6.0;
    // Outro Row: Preset button + Easing button
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:outro_preset",
        UiRect::new(ix, y, half, 24.0),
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
        UiRect::new(ix + half + 6.0, y, ease_w, 24.0),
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

    let _ = draw_keyframeable_clip_slider(
        state,
        clip,
        0.0,
        ix,
        y,
        iw,
        scroll_view,
        "Outro Duration",
        InspectorFloatProp::OutroDuration,
        None,
        tr.outro_duration as f32,
        0.0,
        max_d,
        &format!("{:.2}s", tr.outro_duration),
        ui,
        text,
        hits,
        input,
    );

    card_top + card_h
}

#[allow(clippy::too_many_arguments)]
fn render_visual_modifier_stack(
    state: &mut EditorState,
    clip: &Clip,
    local_t: f64,
    x: f32,
    mut y: f32,
    content_start_y: f32,
    w: f32,
    scroll_view: UiRect,
    revealed_card: &mut Option<(f32, f32)>,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    // Collapsible stack header: chevron + title + Copy + Paste + `+ Add Mod`
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let hdr_hit = UiRect::new(x, y, (w - 134.0).max(40.0), 24.0);
    hits.register("inspector:vmod_section_toggle", hdr_hit, 6);
    let hdr_hov = in_scroll && hdr_hit.contains(input.mouse_pos[0], input.mouse_pos[1]);
    draw_icon(
        ui,
        if state.modifiers_collapsed {
            Icon::ChevronRight
        } else {
            Icon::ChevronDown
        },
        UiRect::new(x, y + 6.0, 12.0, 12.0),
        if hdr_hov { TEXT_PRIMARY } else { TEXT_SECONDARY },
    );
    text.draw_label(
        ui,
        UiRect::new(x + 15.0, y, (w - 149.0).max(32.0), 24.0),
        &format!("Visual Modifiers ({})", clip.visual_modifiers.len()),
        TextStyle::ui_bold(11.5, TEXT_PRIMARY),
    );
    if hdr_hov && input.mouse_pressed {
        state.modifiers_collapsed = !state.modifiers_collapsed;
    }

    let copy_r = UiRect::new(x + w - 132.0, y, 24.0, 24.0);
    if draw_icon_button(
        ui,
        hits,
        input,
        "inspector:mod_copy",
        copy_r,
        Icon::Copy,
        ButtonTone::Filled,
        6,
    )
    .clicked
    {
        state.copy_selected_modifiers();
    }

    let paste_r = UiRect::new(x + w - 104.0, y, 24.0, 24.0);
    if draw_icon_button(
        ui,
        hits,
        input,
        "inspector:mod_paste",
        paste_r,
        Icon::Paste,
        if state.modifier_clipboard.is_some() {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        6,
    )
    .clicked
    {
        if input.modifiers.shift {
            state.replace_selected_clip_properties();
        } else {
            state.paste_selected_modifiers();
        }
    }

    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:add_visual_modifier",
        UiRect::new(x + w - 76.0, y, 76.0, 24.0),
        "Add Mod",
        Some(Icon::Plus),
        ButtonTone::AccentOutline,
        6.0,
        6,
    )
    .clicked
    {
        state.open_effect_chooser_for_selected();
    }
    y += 30.0;

    if state.modifiers_collapsed {
        return y;
    }

    if clip.visual_modifiers.is_empty() {
        let empty_r = UiRect::new(x, y, w, 40.0);
        ui.push_rounded_rect(empty_r, BG_CARD, RADIUS_CONTROL, BORDER_SUBTLE, 1.0);
        text.draw_label(
            ui,
            UiRect::new(empty_r.x + 8.0, empty_r.y, empty_r.w - 16.0, empty_r.h),
            "No GPU modifiers · Click + Add Mod",
            TextStyle::ui(11.0, TEXT_MUTED).with_align(TextAlign::Center),
        );
        return y + 46.0;
    }

    let total_mods = clip.visual_modifiers.len();
    let mut pending_action: Option<DeferredModAction> = None;
    for (idx, vmod) in clip.visual_modifiers.iter().enumerate() {
        let collapsed = state.collapsed_modifiers.contains(&vmod.id);
        let specs = vmod.effect.param_specs();
        let body_h = if collapsed {
            0.0
        } else {
            estimate_specs_height(state, clip, &vmod.id, &specs)
        };
        let card_h = 32.0 + body_h;
        let card_r = UiRect::new(x, y, w, card_h);
        if state.pending_effect_reveal.as_deref() == Some(vmod.id.as_str()) {
            *revealed_card = Some((y - content_start_y, card_h));
        }

        ui.push_rounded_rect(
            card_r,
            BG_CARD,
            RADIUS_CONTROL,
            if vmod.enabled { BORDER } else { BORDER_SUBTLE },
            1.0,
        );

        // Header row: [Enable dot] [Collapse chevron] [Title] [↑] [↓] [Reset] [×]
        let hy = y + 5.0;
        let en_r = UiRect::new(x + 7.0, hy + 2.0, 18.0, 18.0);
        hits.register(format!("inspector:vmod_en:{}", vmod.id), en_r, 6);
        let en_hov = en_r.contains(input.mouse_pos[0], input.mouse_pos[1])
            && scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
        ui.push_rounded_rect(
            en_r,
            if vmod.enabled {
                ACCENT_SOFT
            } else {
                BG_INPUT
            },
            5.0,
            if vmod.enabled {
                ACCENT_MAUVE
            } else {
                BORDER_SUBTLE
            },
            1.0,
        );
        if vmod.enabled {
            draw_icon(
                ui,
                Icon::Check,
                UiRect::new(en_r.x + 3.0, en_r.y + 3.0, 12.0, 12.0),
                ACCENT_LAVENDER,
            );
        }
        if en_hov && input.mouse_pressed {
            pending_action = Some(DeferredModAction::Toggle(vmod.id.clone()));
        }

        let chev_r = UiRect::new(x + 28.0, hy + 2.0, 18.0, 18.0);
        hits.register(format!("inspector:vmod_col:{}", vmod.id), chev_r, 6);
        let chev_hov = chev_r.contains(input.mouse_pos[0], input.mouse_pos[1])
            && scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
        draw_icon(
            ui,
            if collapsed {
                Icon::ChevronRight
            } else {
                Icon::ChevronDown
            },
            UiRect::new(chev_r.x + 3.0, chev_r.y + 3.0, 12.0, 12.0),
            if chev_hov { TEXT_PRIMARY } else { TEXT_SECONDARY },
        );
        if chev_hov && input.mouse_pressed {
            if collapsed {
                state.collapsed_modifiers.remove(&vmod.id);
            } else {
                state.collapsed_modifiers.insert(vmod.id.clone());
            }
        }

        let actions_w = 88.0;
        text.draw_label(
            ui,
            UiRect::new(x + 48.0, hy, (w - 52.0 - actions_w).max(40.0), 22.0),
            vmod.effect.label(),
            TextStyle::ui_bold(
                11.0,
                if vmod.enabled { TEXT_PRIMARY } else { TEXT_MUTED },
            ),
        );

        let mut ax = x + w - 24.0;
        if draw_icon_button(
            ui,
            hits,
            input,
            &format!("inspector:vmod_del:{}", vmod.id),
            UiRect::new(ax, hy + 1.0, 20.0, 20.0),
            Icon::Trash,
            ButtonTone::Subtle,
            6,
        )
        .clicked
        {
            pending_action = Some(DeferredModAction::Remove(vmod.id.clone()));
        }
        ax -= 21.0;
        if draw_icon_button(
            ui,
            hits,
            input,
            &format!("inspector:vmod_rst:{}", vmod.id),
            UiRect::new(ax, hy + 1.0, 20.0, 20.0),
            Icon::Reset,
            ButtonTone::Subtle,
            6,
        )
        .clicked
        {
            pending_action = Some(DeferredModAction::Reset(vmod.id.clone()));
        }
        ax -= 21.0;
        if idx + 1 < total_mods
            && draw_icon_button(
                ui,
                hits,
                input,
                &format!("inspector:vmod_down:{}", vmod.id),
                UiRect::new(ax, hy + 1.0, 20.0, 20.0),
                Icon::ArrowDown,
                ButtonTone::Subtle,
                6,
            )
            .clicked
        {
            pending_action = Some(DeferredModAction::Move(vmod.id.clone(), 1));
        }
        ax -= 21.0;
        if idx > 0
            && draw_icon_button(
                ui,
                hits,
                input,
                &format!("inspector:vmod_up:{}", vmod.id),
                UiRect::new(ax, hy + 1.0, 20.0, 20.0),
                Icon::ArrowUp,
                ButtonTone::Subtle,
                6,
            )
            .clicked
        {
            pending_action = Some(DeferredModAction::Move(vmod.id.clone(), -1));
        }

        if !collapsed {
            ui.push_line(
                [x + 8.0, y + 30.0],
                [x + w - 8.0, y + 30.0],
                1.0,
                BORDER_SUBTLE,
            );
            let mut py = y + 34.0;
            let px = x + 10.0;
            let pw = (w - 20.0).max(50.0);
            for spec in &specs {
                py = render_modifier_param_control(
                    state,
                    clip,
                    &vmod.id,
                    false,
                    local_t,
                    spec,
                    px,
                    py,
                    pw,
                    scroll_view,
                    ui,
                    text,
                    hits,
                    input,
                );
            }
        }

        y += card_h + 8.0;
    }

    if let Some(action) = pending_action {
        let mut next = state.manifest.clone();
        match action {
            DeferredModAction::Toggle(id) => {
                let _ = toggle_visual_modifier(&mut next, &clip.id, &id);
            }
            DeferredModAction::Remove(id) => {
                let _ = remove_visual_modifier(&mut next, &clip.id, &id);
            }
            DeferredModAction::Reset(id) => {
                let _ = reset_visual_modifier(&mut next, &clip.id, &id);
            }
            DeferredModAction::Move(id, delta) => {
                let _ = move_visual_modifier(&mut next, &clip.id, &id, delta);
            }
        }
        state.commit_manifest(next);
    }

    y
}

// ---------------------------------------------------------------------------
// Audio Clip `Effect` Tab
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn render_audio_clip_effect_tab(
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
    let local_t = (state.playhead_sec - clip.timeline_start).clamp(0.0, clip.duration);

    // 1. Audio Mix Card (Volume, Pan, Fade In, Fade Out, Speed)
    let card_top = y;
    let card_h = 30.0 + 5.0 * 38.0 + 8.0;
    ui.push_rounded_rect(
        UiRect::new(x, card_top, w, card_h),
        BG_CARD,
        RADIUS_CONTROL,
        BORDER_SUBTLE,
        1.0,
    );
    let ix = x + 10.0;
    let iw = (w - 20.0).max(60.0);
    y += 6.0;

    text.draw_label(
        ui,
        UiRect::new(ix, y, iw, 20.0),
        "Audio Mix & Fades",
        TextStyle::ui_bold(11.5, TEXT_PRIMARY),
    );
    y += 24.0;

    let vol = evaluate_clip_property_at(clip, "volume", local_t).unwrap_or(clip.volume) as f32;
    let vol_db = if vol <= 0.001 {
        "-∞ dB".to_string()
    } else {
        format!("{:+.1} dB", 20.0 * vol.log10())
    };
    let pan = evaluate_clip_property_at(clip, "pan", local_t)
        .unwrap_or(clip.pan.unwrap_or(0.0)) as f32;
    let pan_label = if pan.abs() < 0.03 {
        "Center".to_string()
    } else if pan < 0.0 {
        format!("L {:.0}%", -pan * 100.0)
    } else {
        format!("R {:.0}%", pan * 100.0)
    };
    let fade_in = clip.fade_in.unwrap_or(0.0) as f32;
    let fade_out = clip.fade_out.unwrap_or(0.0) as f32;
    let max_fade = (clip.duration * 0.5).clamp(0.1, 5.0) as f32;
    let speed = clip
        .effect
        .as_ref()
        .and_then(|e| e.speed)
        .unwrap_or(1.0) as f32;

    y = draw_keyframeable_clip_slider(
        state,
        clip,
        local_t,
        ix,
        y,
        iw,
        scroll_view,
        "Volume",
        InspectorFloatProp::Volume,
        Some("volume"),
        vol,
        0.0,
        2.0,
        &vol_db,
        ui,
        text,
        hits,
        input,
    );
    y = draw_keyframeable_clip_slider(
        state,
        clip,
        local_t,
        ix,
        y,
        iw,
        scroll_view,
        "Pan",
        InspectorFloatProp::Pan,
        Some("pan"),
        pan,
        -1.0,
        1.0,
        &pan_label,
        ui,
        text,
        hits,
        input,
    );
    y = draw_keyframeable_clip_slider(
        state,
        clip,
        local_t,
        ix,
        y,
        iw,
        scroll_view,
        "Fade In",
        InspectorFloatProp::FadeIn,
        None,
        fade_in,
        0.0,
        max_fade,
        &format!("{:.2}s", fade_in),
        ui,
        text,
        hits,
        input,
    );
    y = draw_keyframeable_clip_slider(
        state,
        clip,
        local_t,
        ix,
        y,
        iw,
        scroll_view,
        "Fade Out",
        InspectorFloatProp::FadeOut,
        None,
        fade_out,
        0.0,
        max_fade,
        &format!("{:.2}s", fade_out),
        ui,
        text,
        hits,
        input,
    );
    let _ = draw_keyframeable_clip_slider(
        state,
        clip,
        local_t,
        ix,
        y,
        iw,
        scroll_view,
        "Speed / Pitch",
        InspectorFloatProp::Speed,
        None,
        speed,
        0.25,
        3.0,
        &format!("{:.2}x", speed),
        ui,
        text,
        hits,
        input,
    );
    y = card_top + card_h + 12.0;

    // 2. Stackable Audio Modifier Stack
    text.draw_label(
        ui,
        UiRect::new(x, y, w - 144.0, 24.0),
        &format!("Audio Effects ({})", clip.audio_modifiers.len()),
        TextStyle::ui_bold(11.5, TEXT_PRIMARY),
    );
    if draw_icon_button(
        ui,
        hits,
        input,
        "inspector:amod_copy",
        UiRect::new(x + w - 142.0, y, 24.0, 24.0),
        Icon::Copy,
        ButtonTone::Filled,
        6,
    )
    .clicked
    {
        state.copy_selected_modifiers();
    }
    if draw_icon_button(
        ui,
        hits,
        input,
        "inspector:amod_paste",
        UiRect::new(x + w - 114.0, y, 24.0, 24.0),
        Icon::Paste,
        if state.modifier_clipboard.is_some() {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        6,
    )
    .clicked
    {
        state.paste_selected_modifiers();
    }
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:add_audio_modifier",
        UiRect::new(x + w - 86.0, y, 86.0, 24.0),
        "Add FX",
        Some(Icon::Plus),
        ButtonTone::AccentOutline,
        6.0,
        6,
    )
    .clicked
    {
        state.add_modifier_is_audio = true;
        state.show_add_modifier_menu = true;
        state.add_modifier_scroll_y = 0.0;
        state.modifier_search_edit.clear();
        state.modifier_category_filter = None;
    }
    y += 30.0;

    if clip.audio_modifiers.is_empty() {
        let empty_r = UiRect::new(x, y, w, 40.0);
        ui.push_rounded_rect(empty_r, BG_CARD, RADIUS_CONTROL, BORDER_SUBTLE, 1.0);
        text.draw_label(
            ui,
            UiRect::new(empty_r.x + 8.0, empty_r.y, empty_r.w - 16.0, empty_r.h),
            "No audio effects · Click + Add FX",
            TextStyle::ui(11.0, TEXT_MUTED).with_align(TextAlign::Center),
        );
        return y + 48.0;
    }

    let total_mods = clip.audio_modifiers.len();
    let mut pending_action: Option<DeferredModAction> = None;
    for (idx, amod) in clip.audio_modifiers.iter().enumerate() {
        let collapsed = state.collapsed_modifiers.contains(&amod.id);
        let specs = amod.effect.param_specs();
        let body_h = if collapsed {
            0.0
        } else {
            estimate_specs_height(state, clip, &amod.id, &specs)
        };
        let card_h = 32.0 + body_h;
        ui.push_rounded_rect(
            UiRect::new(x, y, w, card_h),
            BG_CARD,
            RADIUS_CONTROL,
            if amod.enabled { BORDER } else { BORDER_SUBTLE },
            1.0,
        );

        let hy = y + 5.0;
        let en_r = UiRect::new(x + 7.0, hy + 2.0, 18.0, 18.0);
        hits.register(format!("inspector:amod_en:{}", amod.id), en_r, 6);
        let en_hov = en_r.contains(input.mouse_pos[0], input.mouse_pos[1])
            && scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
        ui.push_rounded_rect(
            en_r,
            if amod.enabled {
                theme::hex_alpha(0xa6e3a1, 0.20)
            } else {
                BG_INPUT
            },
            5.0,
            if amod.enabled { TRACK_AUDIO } else { BORDER_SUBTLE },
            1.0,
        );
        if amod.enabled {
            draw_icon(
                ui,
                Icon::Check,
                UiRect::new(en_r.x + 3.0, en_r.y + 3.0, 12.0, 12.0),
                TRACK_AUDIO,
            );
        }
        if en_hov && input.mouse_pressed {
            pending_action = Some(DeferredModAction::Toggle(amod.id.clone()));
        }

        let chev_r = UiRect::new(x + 28.0, hy + 2.0, 18.0, 18.0);
        hits.register(format!("inspector:amod_col:{}", amod.id), chev_r, 6);
        let chev_hov = chev_r.contains(input.mouse_pos[0], input.mouse_pos[1])
            && scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
        draw_icon(
            ui,
            if collapsed {
                Icon::ChevronRight
            } else {
                Icon::ChevronDown
            },
            UiRect::new(chev_r.x + 3.0, chev_r.y + 3.0, 12.0, 12.0),
            if chev_hov { TEXT_PRIMARY } else { TEXT_SECONDARY },
        );
        if chev_hov && input.mouse_pressed {
            if collapsed {
                state.collapsed_modifiers.remove(&amod.id);
            } else {
                state.collapsed_modifiers.insert(amod.id.clone());
            }
        }

        text.draw_label(
            ui,
            UiRect::new(x + 48.0, hy, (w - 140.0).max(40.0), 22.0),
            amod.effect.label(),
            TextStyle::ui_bold(11.0, if amod.enabled { TEXT_PRIMARY } else { TEXT_MUTED }),
        );

        let mut ax = x + w - 24.0;
        if draw_icon_button(
            ui,
            hits,
            input,
            &format!("inspector:amod_del:{}", amod.id),
            UiRect::new(ax, hy + 1.0, 20.0, 20.0),
            Icon::Trash,
            ButtonTone::Subtle,
            6,
        )
        .clicked
        {
            pending_action = Some(DeferredModAction::Remove(amod.id.clone()));
        }
        ax -= 21.0;
        if draw_icon_button(
            ui,
            hits,
            input,
            &format!("inspector:amod_rst:{}", amod.id),
            UiRect::new(ax, hy + 1.0, 20.0, 20.0),
            Icon::Reset,
            ButtonTone::Subtle,
            6,
        )
        .clicked
        {
            pending_action = Some(DeferredModAction::Reset(amod.id.clone()));
        }
        ax -= 21.0;
        if idx + 1 < total_mods
            && draw_icon_button(
                ui,
                hits,
                input,
                &format!("inspector:amod_down:{}", amod.id),
                UiRect::new(ax, hy + 1.0, 20.0, 20.0),
                Icon::ArrowDown,
                ButtonTone::Subtle,
                6,
            )
            .clicked
        {
            pending_action = Some(DeferredModAction::Move(amod.id.clone(), 1));
        }
        ax -= 21.0;
        if idx > 0
            && draw_icon_button(
                ui,
                hits,
                input,
                &format!("inspector:amod_up:{}", amod.id),
                UiRect::new(ax, hy + 1.0, 20.0, 20.0),
                Icon::ArrowUp,
                ButtonTone::Subtle,
                6,
            )
            .clicked
        {
            pending_action = Some(DeferredModAction::Move(amod.id.clone(), -1));
        }

        if !collapsed {
            ui.push_line(
                [x + 8.0, y + 30.0],
                [x + w - 8.0, y + 30.0],
                1.0,
                BORDER_SUBTLE,
            );
            let mut py = y + 34.0;
            let px = x + 10.0;
            let pw = (w - 20.0).max(50.0);
            for spec in &specs {
                py = render_modifier_param_control(
                    state,
                    clip,
                    &amod.id,
                    true,
                    local_t,
                    spec,
                    px,
                    py,
                    pw,
                    scroll_view,
                    ui,
                    text,
                    hits,
                    input,
                );
            }
        }
        y += card_h + 8.0;
    }

    if let Some(action) = pending_action {
        let mut next = state.manifest.clone();
        match action {
            DeferredModAction::Toggle(id) => {
                let _ = toggle_audio_modifier(&mut next, &clip.id, &id);
            }
            DeferredModAction::Remove(id) => {
                let _ = remove_audio_modifier(&mut next, &clip.id, &id);
            }
            DeferredModAction::Reset(id) => {
                let _ = reset_audio_modifier(&mut next, &clip.id, &id);
            }
            DeferredModAction::Move(id, delta) => {
                let _ = move_audio_modifier(&mut next, &clip.id, &id, delta);
            }
        }
        state.commit_manifest(next);
    }

    y + 8.0
}

// ---------------------------------------------------------------------------
// Clip `Source` & `Info` & `Text` Tabs
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn render_clip_source_tab(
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

    let source_label = clip
        .motion_path()
        .or(clip.source_path.as_deref())
        .unwrap_or("Procedural / Built-in");
    let metrics = [
        ("Start", state.format_timecode(clip.timeline_start)),
        ("Duration", format!("{:.2}s", clip.duration)),
        ("Source In", format!("{:.2}s", clip.source_in)),
        ("Source", source_label.to_string()),
    ];
    for (k, v) in metrics {
        let r = UiRect::new(x, y, w, 24.0);
        ui.push_rounded_rect(r, BG_CARD, 6.0, BORDER_SUBTLE, 1.0);
        text.draw_label(
            ui,
            UiRect::new(r.x + 8.0, r.y, 76.0, r.h),
            k,
            TextStyle::ui(11.0, TEXT_MUTED),
        );
        text.draw_label(
            ui,
            UiRect::new(r.x + 86.0, r.y, (r.w - 94.0).max(20.0), r.h),
            &v,
            TextStyle::mono(11.0, TEXT_PRIMARY).with_align(TextAlign::Right),
        );
        y += 28.0;
    }

    y += 6.0;
    y = draw_keyframeable_clip_slider(
        state,
        clip,
        (state.playhead_sec - clip.timeline_start).clamp(0.0, clip.duration),
        x,
        y,
        w,
        scroll_view,
        "Volume",
        InspectorFloatProp::Volume,
        Some("volume"),
        clip.volume as f32,
        0.0,
        1.5,
        &format!("{}%", (clip.volume * 100.0).round() as i32),
        ui,
        text,
        hits,
        input,
    );
    y += 6.0;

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
        ButtonTone::AccentOutline,
        RADIUS_CONTROL,
        6,
    )
    .clicked
    {
        state.delete_selected(false);
    }
    y + 38.0
}

fn render_clip_info_tab(
    state: &EditorState,
    clip: &Clip,
    x: f32,
    mut y: f32,
    w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
) -> f32 {
    let track_name = state
        .manifest
        .tracks
        .iter()
        .find(|t| t.id == clip.track_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| clip.track_id.clone());
    let kf_count: usize = clip
        .keyframes
        .as_ref()
        .map(|m| m.values().map(Vec::len).sum())
        .unwrap_or(0)
        + clip
            .visual_modifiers
            .iter()
            .map(|m| m.keyframes.values().map(Vec::len).sum::<usize>())
            .sum::<usize>();

    let rows = [
        ("Clip ID", clip.id.clone()),
        ("Track", format!("{track_name} ({:?})", clip.kind)),
        ("In / Out", format!(
            "{} → {}",
            state.format_timecode(clip.timeline_start),
            state.format_timecode(clip.timeline_end())
        )),
        ("Duration", format!("{:.2}s", clip.duration)),
        ("Blend Mode", clip.blend_mode.unwrap_or(BlendMode::Normal).label().to_string()),
        ("Visual Mods", format!("{} stacked", clip.visual_modifiers.len())),
        ("Audio FX", format!("{} stacked", clip.audio_modifiers.len())),
        ("Keyframes", format!("{kf_count} points")),
    ];

    for (label, val) in rows {
        let r = UiRect::new(x, y, w, 25.0);
        ui.push_rounded_rect(r, BG_CARD, 6.0, BORDER_SUBTLE, 1.0);
        text.draw_label(
            ui,
            UiRect::new(r.x + 8.0, r.y, 88.0, r.h),
            label,
            TextStyle::ui(11.0, TEXT_MUTED),
        );
        text.draw_label(
            ui,
            UiRect::new(r.x + 98.0, r.y, (r.w - 106.0).max(20.0), r.h),
            &val,
            TextStyle::mono(11.0, TEXT_PRIMARY).with_align(TextAlign::Right),
        );
        y += 29.0;
    }
    y + 8.0
}

// ---------------------------------------------------------------------------
// Reusable Keyframeable Sliders & Data-Driven Modifier Controls
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn draw_keyframeable_clip_slider(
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
        TextStyle::ui(11.0, TEXT_SECONDARY),
    );
    let val_pill = UiRect::new(x + w - right_ctrl_w - val_w - 4.0, y + 1.0, val_w, 20.0);
    ui.push_rounded_rect(val_pill, BG_INPUT, 5.0, BORDER_SUBTLE, 1.0);
    text.draw_label(
        ui,
        UiRect::new(val_pill.x + 4.0, val_pill.y, val_pill.w - 8.0, val_pill.h),
        formatted,
        TextStyle::mono(10.0, TEXT_PRIMARY).with_align(TextAlign::Right),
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

enum DeferredModAction {
    Toggle(String),
    Remove(String),
    Reset(String),
    Move(String, i32),
}

fn upsert_keyframe_in_vec(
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

fn disable_property_animation(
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
fn draw_keyframe_diamond_btn<F: FnOnce()>(
    ui: &mut UiBatchRenderer,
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
        ACCENT_LAVENDER
    } else if hov {
        TEXT_PRIMARY
    } else {
        TEXT_MUTED
    };
    let cx = rect.x + rect.w * 0.5;
    let cy = rect.y + rect.h * 0.5;
    let d = 4.6;
    if active {
        ui.push_circle(cx, cy, 3.6, ACCENT_MAUVE, [0.0; 4], 0.0);
    }
    ui.push_line([cx, cy - d], [cx + d, cy], 1.25, col);
    ui.push_line([cx + d, cy], [cx, cy + d], 1.25, col);
    ui.push_line([cx, cy + d], [cx - d, cy], 1.25, col);
    ui.push_line([cx - d, cy], [cx, cy - d], 1.25, col);

    if hov && input.mouse_pressed {
        on_click();
    }
}

fn estimate_specs_height(state: &EditorState, clip: &Clip, mod_id: &str, specs: &[ModifierParamSpec]) -> f32 {
    let mut h = 8.0;
    for s in specs {
        h += match s.kind {
            ModifierParamKind::Slider { .. } => {
                let kf_path = format!("modifier.{mod_id}.{}", s.key);
                let expanded = state.expanded_kf_props.contains(&kf_path)
                    || property_keyframes(clip, &kf_path).is_some_and(|k| !k.is_empty());
                40.0 + if expanded { 24.0 } else { 0.0 }
            }
            ModifierParamKind::Toggle => 26.0,
            ModifierParamKind::Color => 28.0,
            ModifierParamKind::Choice { .. } => 28.0,
        };
    }
    h
}

#[allow(clippy::too_many_arguments)]
fn render_modifier_param_control(
    state: &mut EditorState,
    clip: &Clip,
    mod_id: &str,
    is_audio: bool,
    local_t: f64,
    spec: &ModifierParamSpec,
    x: f32,
    y: f32,
    w: f32,
    scroll_view: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    match spec.kind {
        ModifierParamKind::Slider { min, max, .. } => {
            let kf_path = format!("modifier.{mod_id}.{}", spec.key);
            let eff_val = evaluate_clip_property_at(clip, &kf_path, local_t)
                .map(|v| v as f32)
                .unwrap_or(spec.value);
            let kfs_active = property_keyframes(clip, &kf_path).is_some_and(|k| !k.is_empty());
            let kf_expanded = kfs_active || state.expanded_kf_props.contains(&kf_path);

            // Clean Image-2-inspired row header: [Label]   [Value Pill] [Clear Clock ⏱] [<>]
            let right_ctrl_w = 46.0;
            let val_w = 54.0;
            text.draw_label(
                ui,
                UiRect::new(x, y, (w - val_w - right_ctrl_w - 8.0).max(32.0), 22.0),
                spec.label,
                TextStyle::ui(11.0, TEXT_SECONDARY),
            );
            let val_str = if spec.unit.is_empty() {
                format!("{:.2}", eff_val)
            } else {
                format!("{:.1}{}", eff_val, spec.unit)
            };
            let val_pill = UiRect::new(x + w - right_ctrl_w - val_w - 4.0, y + 1.0, val_w, 20.0);
            ui.push_rounded_rect(val_pill, BG_INPUT, 5.0, BORDER_SUBTLE, 1.0);
            text.draw_label(
                ui,
                UiRect::new(val_pill.x + 4.0, val_pill.y, val_pill.w - 8.0, val_pill.h),
                &val_str,
                TextStyle::mono(10.0, TEXT_PRIMARY).with_align(TextAlign::Right),
            );
            draw_right_clock_and_expr(
                state,
                clip,
                &kf_path,
                local_t,
                eff_val as f64,
                x + w - right_ctrl_w,
                y,
                scroll_view,
                ui,
                hits,
                input,
            );

            let sl_rect = UiRect::new(x, y + 22.0, w, 16.0);
            let norm = ((eff_val - min) / (max - min).max(1e-5)).clamp(0.0, 1.0);
            let dragging = if is_audio {
                matches!(
                    state.active_drag,
                    Some(ActiveDrag::InspectorAudioModParam { ref clip_id, mod_id: ref mid, param_key, .. })
                        if clip_id == &clip.id && mid == mod_id && param_key == spec.key
                )
            } else {
                matches!(
                    state.active_drag,
                    Some(ActiveDrag::InspectorVisualModParam { ref clip_id, mod_id: ref mid, param_key, .. })
                        if clip_id == &clip.id && mid == mod_id && param_key == spec.key
                )
            };
            let (started, ptr_t) = draw_slider(
                ui,
                hits,
                input,
                &format!("inspector:mod_sl:{mod_id}:{}", spec.key),
                sl_rect,
                norm,
                dragging,
                6,
            );
            let inside = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
            if started && inside {
                let next_v = min + ptr_t * (max - min);
                state.active_drag = Some(if is_audio {
                    ActiveDrag::InspectorAudioModParam {
                        clip_id: clip.id.clone(),
                        mod_id: mod_id.to_string(),
                        param_key: spec.key,
                        initial_manifest: state.manifest.clone(),
                    }
                } else {
                    ActiveDrag::InspectorVisualModParam {
                        clip_id: clip.id.clone(),
                        mod_id: mod_id.to_string(),
                        param_key: spec.key,
                        initial_manifest: state.manifest.clone(),
                    }
                });
                apply_modifier_float_param(
                    &mut state.manifest,
                    &clip.id,
                    mod_id,
                    is_audio,
                    spec.key,
                    local_t,
                    next_v,
                );
            } else if dragging && input.mouse_down {
                let t = ((input.mouse_pos[0] - sl_rect.x) / sl_rect.w.max(1.0)).clamp(0.0, 1.0);
                let next_v = min + t * (max - min);
                apply_modifier_float_param(
                    &mut state.manifest,
                    &clip.id,
                    mod_id,
                    is_audio,
                    spec.key,
                    local_t,
                    next_v,
                );
            }
            let mut next_y = y + 40.0;
            if kf_expanded {
                next_y = draw_inline_keyframe_nav_bar(
                    state,
                    clip,
                    &kf_path,
                    local_t,
                    eff_val as f64,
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
            next_y
        }
        ModifierParamKind::Toggle => {
            let cur = matches!(spec.param_value, ModifierParamValue::Bool(true));
            text.draw_label(
                ui,
                UiRect::new(x, y, w - 58.0, 22.0),
                spec.label,
                TextStyle::ui(11.0, TEXT_SECONDARY),
            );
            let pill_r = UiRect::new(x + w - 50.0, y + 1.0, 50.0, 20.0);
            hits.register(format!("inspector:mod_tog:{mod_id}:{}", spec.key), pill_r, 6);
            let hov = pill_r.contains(input.mouse_pos[0], input.mouse_pos[1])
                && scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
            ui.push_rounded_rect(
                pill_r,
                if cur { ACCENT_SOFT } else { BG_INPUT },
                RADIUS_PILL,
                if cur { ACCENT_MAUVE } else { BORDER_SUBTLE },
                1.0,
            );
            text.draw_label(
                ui,
                pill_r,
                if cur { "ON" } else { "OFF" },
                TextStyle::ui_bold(10.0, if cur { ACCENT_LAVENDER } else { TEXT_MUTED })
                    .with_align(TextAlign::Center),
            );
            if hov && input.mouse_pressed {
                let mut next = state.manifest.clone();
                if is_audio {
                    let _ = update_audio_modifier_param(
                        &mut next,
                        &clip.id,
                        mod_id,
                        spec.key,
                        ModifierParamValue::Bool(!cur),
                    );
                } else {
                    let _ = update_visual_modifier_param(
                        &mut next,
                        &clip.id,
                        mod_id,
                        spec.key,
                        ModifierParamValue::Bool(!cur),
                    );
                }
                state.commit_manifest(next);
            }
            y + 26.0
        }
        ModifierParamKind::Color => {
            let cur_col = match spec.param_value {
                ModifierParamValue::Color(c) => c,
                _ => [1.0, 1.0, 1.0, 1.0],
            };
            text.draw_label(
                ui,
                UiRect::new(x, y, 74.0, 22.0),
                spec.label,
                TextStyle::ui(10.5, TEXT_SECONDARY),
            );
            // Current color preview + curated quick swatches
            let mut sx = x + 76.0;
            for (idx, &sw_col) in QUICK_SWATCHES.iter().enumerate() {
                if sx + 17.0 > x + w {
                    break;
                }
                let sw_r = UiRect::new(sx, y + 3.0, 16.0, 16.0);
                hits.register(
                    format!("inspector:mod_col:{mod_id}:{}:{idx}", spec.key),
                    sw_r,
                    6,
                );
                let same = (cur_col[0] - sw_col[0]).abs() < 0.08
                    && (cur_col[1] - sw_col[1]).abs() < 0.08
                    && (cur_col[2] - sw_col[2]).abs() < 0.08;
                ui.push_rounded_rect(
                    sw_r,
                    sw_col,
                    4.0,
                    if same { ACCENT_LAVENDER } else { BORDER },
                    if same { 2.0 } else { 1.0 },
                );
                if sw_r.contains(input.mouse_pos[0], input.mouse_pos[1])
                    && scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1])
                    && input.mouse_pressed
                {
                    let mut next = state.manifest.clone();
                    let _ = update_visual_modifier_param(
                        &mut next,
                        &clip.id,
                        mod_id,
                        spec.key,
                        ModifierParamValue::Color(sw_col),
                    );
                    state.commit_manifest(next);
                }
                sx += 20.0;
            }
            y + 28.0
        }
        ModifierParamKind::Choice { options } => {
            let cur_idx = match spec.param_value {
                ModifierParamValue::Choice(i) => i,
                _ => 0,
            };
            text.draw_label(
                ui,
                UiRect::new(x, y, 54.0, 22.0),
                spec.label,
                TextStyle::ui(10.5, TEXT_SECONDARY),
            );
            let avail = (w - 56.0).max(60.0);
            let btn_w = (avail - (options.len().saturating_sub(1) as f32) * 4.0)
                / options.len().max(1) as f32;
            for (idx, &opt) in options.iter().enumerate() {
                let br = UiRect::new(x + 56.0 + idx as f32 * (btn_w + 4.0), y + 1.0, btn_w, 20.0);
                hits.register(
                    format!("inspector:mod_ch:{mod_id}:{}:{idx}", spec.key),
                    br,
                    6,
                );
                let hov = br.contains(input.mouse_pos[0], input.mouse_pos[1])
                    && scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
                let active = idx == cur_idx;
                ui.push_rounded_rect(
                    br,
                    if active {
                        BG_ACTIVE_CONTROL
                    } else if hov {
                        BG_INPUT_HOVER
                    } else {
                        BG_INPUT
                    },
                    5.0,
                    if active { ACCENT_MAUVE } else { BORDER_SUBTLE },
                    1.0,
                );
                text.draw_label(
                    ui,
                    br,
                    opt,
                    TextStyle::ui(10.0, if active { TEXT_PRIMARY } else { TEXT_SECONDARY })
                        .with_align(TextAlign::Center),
                );
                if hov && input.mouse_pressed {
                    let mut next = state.manifest.clone();
                    if is_audio {
                        let _ = update_audio_modifier_param(
                            &mut next,
                            &clip.id,
                            mod_id,
                            spec.key,
                            ModifierParamValue::Choice(idx),
                        );
                    } else {
                        let _ = update_visual_modifier_param(
                            &mut next,
                            &clip.id,
                            mod_id,
                            spec.key,
                            ModifierParamValue::Choice(idx),
                        );
                    }
                    state.commit_manifest(next);
                }
            }
            y + 28.0
        }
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

fn apply_modifier_float_param(
    manifest: &mut anakot_core::ProjectManifest,
    clip_id: &str,
    mod_id: &str,
    is_audio: bool,
    param_key: &str,
    local_t: f64,
    next_v: f32,
) {
    if is_audio {
        let _ = update_audio_modifier_param(
            manifest,
            clip_id,
            mod_id,
            param_key,
            ModifierParamValue::Float(next_v),
        );
    } else {
        let _ = update_visual_modifier_param(
            manifest,
            clip_id,
            mod_id,
            param_key,
            ModifierParamValue::Float(next_v),
        );
    }

    // If this modifier parameter already has a keyframe track, upsert the keyframe at
    // `local_t` so dragging updates or auto-keys animation smoothly instead of snapping back!
    if let Some(c) = manifest.clips.iter_mut().find(|c| c.id == clip_id) {
        let clamped_t = local_t.clamp(0.0, c.duration.max(0.0));
        if is_audio {
            if let Some(am) = c.audio_modifiers.iter_mut().find(|m| m.id == mod_id) {
                if let Some(list) = am.keyframes.get_mut(param_key) {
                    if !list.is_empty() {
                        upsert_keyframe_in_vec(
                            list,
                            param_key,
                            clamped_t,
                            next_v as f64,
                            EasingType::EaseInOut,
                        );
                    }
                }
            }
        } else if let Some(vm) = c.visual_modifiers.iter_mut().find(|m| m.id == mod_id) {
            if let Some(list) = vm.keyframes.get_mut(param_key) {
                if !list.is_empty() {
                    upsert_keyframe_in_vec(
                        list,
                        param_key,
                        clamped_t,
                        next_v as f64,
                        EasingType::EaseInOut,
                    );
                }
            }
        }
    }
}

pub(crate) fn ensure_text_data(clip: &mut Clip) -> &mut TextStripData {
    clip.text.get_or_insert_with(default_text_strip_data)
}
