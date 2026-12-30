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
    ActiveDrag, EditorState, FileDialogTarget, InspectorClipTab, InspectorFloatProp,
    InspectorIdleTab,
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


mod audio;
mod controls;
mod effect;
mod idle;
mod media;
mod modifiers;
mod popovers;
mod source;
mod track;

pub use controls::commit_blurred_inspector_field;
pub(crate) use controls::{
    apply_clip_float_prop, draw_inline_keyframe_nav_bar, draw_right_clock_and_expr,
    draw_scrubbable_pill, property_keyframes,
};
#[cfg(test)]
pub use popovers::fps_dropdown_trigger_rect;
pub use popovers::render_inspector_popovers;
use audio::render_audio_clip_effect_tab;
use controls::{draw_keyframeable_clip_slider, upsert_keyframe_in_vec, DeferredModAction};
use effect::{render_playback_card, render_video_clip_effect_tab};
use idle::{render_info_tab, render_performance_tab, render_project_tab};
use media::render_media_bin_tab;
use modifiers::{
    estimate_specs_height, render_modifier_param_control, render_visual_modifier_stack,
};
use source::render_clip_source_tab;
use track::render_track_inspector;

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

    // Single clean contextual header (pinned above the scroll viewport — no stacked tab bars!)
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
                InspectorClipTab::Source | InspectorClipTab::Info => 1,
            };
            if let Some(clicked) = draw_segmented_tabs(
                ui,
                text,
                hits,
                input,
                "inspector:clip_tab",
                UiRect::new(inner_x, top_y, inner_w, 30.0),
                &[
                    ("Effect", Some(Icon::Sliders)),
                    ("Source", Some(Icon::Info)),
                ],
                active_idx,
                5,
            ) {
                state.clip_tab = match clicked {
                    0 => InspectorClipTab::Effect,
                    _ => InspectorClipTab::Source,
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
        // Single clean idle tab strip: Project | Info | Perf | Media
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
                InspectorClipTab::Source | InspectorClipTab::Info => render_clip_source_tab(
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

