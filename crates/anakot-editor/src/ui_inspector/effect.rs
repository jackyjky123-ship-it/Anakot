#![allow(clippy::too_many_arguments)]
//! Video / Motion / Image clip Effect tab modeled after the clean collapsible-card design:
//! `Playback` -> `Stabilization` -> `Compositing` -> `Transform` -> `Motion blur` ->
//! `Transitions` -> stacked visual modifiers + centered `+ Add modifier`.

use super::*;

pub(super) fn render_video_clip_effect_tab(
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

    // 0. Procedural Background Generator Card (when Background / Color strip)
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
        y += 8.0;
    }

    // 0b. Paint Inspector Cards (when Paint strip)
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
        y += 8.0;
    }

    // 1. Playback (Speed, Frame rate, Repeat)
    y = render_playback_card(state, clip, local_t, x, y, w, scroll_view, ui, text, hits, input);
    y += 8.0;

    // 2. Stabilization (Method)
    y = render_stabilization_card(state, clip, x, y, w, scroll_view, ui, text, hits, input);
    y += 8.0;

    // 3. Compositing (Visible, Upsampling, Opacity, Blend mode)
    y = render_compositing_card(state, clip, local_t, x, y, w, scroll_view, ui, text, hits, input);
    y += 8.0;

    // 4. Transform (Position, Anchor, Scale + Lock, Shear, Rotation)
    y = render_transform_card(state, clip, local_t, x, y, w, scroll_view, ui, text, hits, input);
    y += 8.0;

    // 5. Motion blur (Enabled, Angle, Phase, Samples)
    y = render_motion_blur_card(state, clip, local_t, x, y, w, scroll_view, ui, text, hits, input);
    y += 8.0;

    // 6. Transitions (collapsed by default unless user expands or transitions are active)
    y = render_transitions_card(state, clip, x, y, w, scroll_view, ui, text, hits, input);
    y += 10.0;

    // 7. Stacked Visual Modifiers + centered `+ Add modifier`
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

/// Draw the uniform collapsible dark rounded card header used across all Effect cards.
fn draw_effect_card_header(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    scroll_view: UiRect,
    toggle_id: &str,
    reset_id: &str,
    x: f32,
    card_top: f32,
    w: f32,
    title: &str,
    collapsed: bool,
    show_compositing_badge: bool,
) -> (bool, bool) {
    let ix = x + 10.0;
    let iw = (w - 20.0).max(60.0);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let right_reserve = if show_compositing_badge { 62.0 } else { 36.0 };

    let hdr_hit = UiRect::new(x + 4.0, card_top + 3.0, (w - right_reserve - 4.0).max(40.0), 30.0);
    hits.register(toggle_id, hdr_hit, 6);
    let hdr_hov = in_scroll && hdr_hit.contains(input.mouse_pos[0], input.mouse_pos[1]);
    draw_icon(
        ui,
        text,
        if collapsed {
            Icon::ChevronRight
        } else {
            Icon::ChevronDown
        },
        UiRect::new(ix, card_top + 11.0, 14.0, 14.0),
        if hdr_hov { theme::active_theme().text_primary } else { theme::active_theme().text_secondary },
    );
    text.draw_label(
        ui,
        UiRect::new(ix + 20.0, card_top + 6.0, (iw - right_reserve - 16.0).max(32.0), 24.0),
        title,
        TextStyle::ui_bold(12.0, theme::active_theme().text_primary),
    );
    let toggled = hdr_hov && input.mouse_pressed;

    if show_compositing_badge {
        // Subtle 2x2 mask/compositing grid icon matching reference images 1 & 6
        let gx = x + w - 56.0;
        let gy = card_top + 11.0;
        ui.push_rounded_rect(
            UiRect::new(gx, gy, 14.0, 14.0),
            [0.0; 4],
            2.0,
            theme::active_theme().text_secondary,
            1.1,
        );
        ui.push_rect(UiRect::new(gx + 3.0, gy + 3.0, 3.5, 3.5), theme::active_theme().text_secondary);
        ui.push_rect(UiRect::new(gx + 7.5, gy + 7.5, 3.5, 3.5), theme::active_theme().text_secondary);
    }

    let reset_clicked = draw_icon_button(
        ui,
        text,
        hits,
        input,
        reset_id,
        UiRect::new(x + w - 32.0, card_top + 7.0, 22.0, 22.0),
        Icon::Reset,
        ButtonTone::Subtle,
        6,
    )
    .clicked;

    (toggled, reset_clicked)
}

/// Shared collapsible `Playback` card:
/// - Video/Motion/Image clips: `Speed` (`1.00 x` + stopwatch), `Frame rate` (`Native v`), `Repeat` (`Hold v`)
/// - Audio clips: `Speed`, `Fade In`, `Fade Out`
pub(super) fn render_playback_card(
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
    let collapsed = state.playback_collapsed;
    let is_audio = clip.kind == TrackKind::Audio;

    let speed_kf_exp = !is_audio
        && (state.expanded_kf_props.contains("effect.speed")
            || property_keyframes(clip, "effect.speed").is_some_and(|k| !k.is_empty()));

    let card_h = if collapsed {
        36.0
    } else if is_audio {
        36.0 + 3.0 * 38.0 + 10.0
    } else {
        36.0 + 50.0 + if speed_kf_exp { 24.0 } else { 0.0 } + 34.0 + 34.0 + 8.0
    };
    ui.push_rounded_rect(
        UiRect::new(x, card_top, w, card_h),
        theme::active_theme().bg_card,
        8.0,
        theme::active_theme().border_subtle,
        1.0,
    );

    let (toggled, reset) = draw_effect_card_header(
        ui,
        text,
        hits,
        input,
        scroll_view,
        "inspector:playback_toggle",
        "inspector:reset_playback",
        x,
        card_top,
        w,
        "Playback",
        collapsed,
        false,
    );
    if toggled {
        state.playback_collapsed = !state.playback_collapsed;
    }
    if reset {
        state.reset_clip_playback(&clip.id);
    }
    if collapsed {
        return card_top + card_h;
    }

    let ix = x + 12.0;
    let iw = (w - 24.0).max(60.0);
    y = card_top + 38.0;

    let speed = clip
        .effect
        .as_ref()
        .and_then(|e| e.speed)
        .unwrap_or(1.0) as f32;

    if is_audio {
        let fade_in = clip.fade_in.unwrap_or(0.0) as f32;
        let fade_out = clip.fade_out.unwrap_or(0.0) as f32;
        let max_fade = (clip.duration * 0.5).clamp(0.1, 5.0) as f32;
        y = draw_keyframeable_clip_slider(
            state,
            clip,
            local_t,
            ix,
            y,
            iw,
            scroll_view,
            "Speed",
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
        let _ = draw_keyframeable_clip_slider(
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
        return card_top + card_h;
    }

    // Video/Motion/Image Playback layout matching reference image 1:
    // 1. Speed (label above full-width scrubbable pill + stopwatch icon)
    text.draw_label(
        ui,
        UiRect::new(ix, y, iw, 18.0),
        "Speed",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    y += 20.0;
    let sw_w = 24.0;
    let speed_pill_w = (iw - sw_w - 6.0).max(60.0);
    draw_scrubbable_pill(
        state,
        clip,
        local_t,
        UiRect::new(ix, y, speed_pill_w, 26.0),
        scroll_view,
        "",
        &format!("{:.2} x", speed),
        InspectorFloatProp::Speed,
        Some("effect.speed"),
        speed,
        0.1,
        8.0,
        0.01,
        None,
        ui,
        text,
        hits,
        input,
    );
    draw_single_stopwatch(
        state,
        clip,
        "effect.speed",
        local_t,
        speed as f64,
        ix + speed_pill_w + 6.0,
        y + 2.0,
        scroll_view,
        ui,
        text,
        hits,
        input,
    );
    y += 32.0;
    if speed_kf_exp {
        y = draw_inline_keyframe_nav_bar(
            state,
            clip,
            "effect.speed",
            local_t,
            speed as f64,
            ix,
            y - 2.0,
            iw,
            scroll_view,
            ui,
            text,
            hits,
            input,
        );
    }

    // 2. Frame rate: [Frame rate] [Native v]
    let label_w = (iw * 0.36).clamp(64.0, 88.0);
    let drop_w = (iw - label_w).max(80.0);
    text.draw_label(
        ui,
        UiRect::new(ix, y, label_w, 26.0),
        "Frame rate",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    let fps_label = match clip.frame_rate {
        Some(f) if f.is_finite() && f > 0.0 => format!("{} fps", f.round() as i32),
        _ => "Native".to_string(),
    };
    if draw_dropdown_pill(
        ui,
        text,
        hits,
        input,
        scroll_view,
        "inspector:frame_rate_btn",
        UiRect::new(ix + label_w, y, drop_w, 26.0),
        &fps_label,
        state.show_frame_rate_menu,
    ) {
        state.show_frame_rate_menu = !state.show_frame_rate_menu;
        state.show_repeat_menu = false;
        state.show_stabilization_menu = false;
        state.show_upsampling_menu = false;
        state.show_blend_menu = false;
    }
    y += 34.0;

    // 3. Repeat: [Repeat] [Hold v]
    text.draw_label(
        ui,
        UiRect::new(ix, y, label_w, 26.0),
        "Repeat",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    let repeat_label = clip.repeat_mode.unwrap_or_default().label();
    if draw_dropdown_pill(
        ui,
        text,
        hits,
        input,
        scroll_view,
        "inspector:repeat_mode_btn",
        UiRect::new(ix + label_w, y, drop_w, 26.0),
        repeat_label,
        state.show_repeat_menu,
    ) {
        state.show_repeat_menu = !state.show_repeat_menu;
        state.show_frame_rate_menu = false;
        state.show_stabilization_menu = false;
        state.show_upsampling_menu = false;
        state.show_blend_menu = false;
    }

    card_top + card_h
}

/// Collapsible `Stabilization` card matching reference images 1 & 6 (`Method: Off v`).
fn render_stabilization_card(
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
    let card_top = y;
    let collapsed = state.stabilization_collapsed;
    let card_h = if collapsed { 36.0 } else { 36.0 + 36.0 + 4.0 };
    ui.push_rounded_rect(
        UiRect::new(x, card_top, w, card_h),
        theme::active_theme().bg_card,
        8.0,
        theme::active_theme().border_subtle,
        1.0,
    );

    let (toggled, reset) = draw_effect_card_header(
        ui,
        text,
        hits,
        input,
        scroll_view,
        "inspector:stabilization_toggle",
        "inspector:reset_stabilization",
        x,
        card_top,
        w,
        "Stabilization",
        collapsed,
        false,
    );
    if toggled {
        state.stabilization_collapsed = !state.stabilization_collapsed;
    }
    if reset {
        state.reset_clip_stabilization(&clip.id);
    }
    if collapsed {
        return card_top + card_h;
    }

    let ix = x + 12.0;
    let iw = (w - 24.0).max(60.0);
    let ry = card_top + 40.0;
    let label_w = (iw * 0.36).clamp(64.0, 88.0);
    let drop_w = (iw - label_w).max(80.0);

    text.draw_label(
        ui,
        UiRect::new(ix, ry, label_w, 26.0),
        "Method",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    let method_label = clip.stabilization.unwrap_or_default().label();
    if draw_dropdown_pill(
        ui,
        text,
        hits,
        input,
        scroll_view,
        "inspector:stabilization_method_btn",
        UiRect::new(ix + label_w, ry, drop_w, 26.0),
        method_label,
        state.show_stabilization_menu,
    ) {
        state.show_stabilization_menu = !state.show_stabilization_menu;
        state.show_frame_rate_menu = false;
        state.show_repeat_menu = false;
        state.show_upsampling_menu = false;
        state.show_blend_menu = false;
    }

    card_top + card_h
}

/// Collapsible `Compositing` card matching reference image 1:
/// `Visible` toggle, `Upsampling` dropdown, `Opacity` scrub bar, `Blend mode` dropdown.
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
        36.0
    } else {
        36.0 + 34.0 + 34.0 + 52.0 + if op_expanded { 24.0 } else { 0.0 } + 34.0 + 6.0
    };
    ui.push_rounded_rect(
        UiRect::new(x, card_top, w, card_h),
        theme::active_theme().bg_card,
        8.0,
        theme::active_theme().border_subtle,
        1.0,
    );

    let (toggled, reset) = draw_effect_card_header(
        ui,
        text,
        hits,
        input,
        scroll_view,
        "inspector:compositing_toggle",
        "inspector:reset_compositing",
        x,
        card_top,
        w,
        "Compositing",
        collapsed,
        true,
    );
    if toggled {
        state.compositing_collapsed = !state.compositing_collapsed;
    }
    if reset {
        state.reset_clip_compositing(&clip.id);
    }
    if collapsed {
        return card_top + card_h;
    }

    let ix = x + 12.0;
    let iw = (w - 24.0).max(60.0);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let right_ctrl_w = 46.0;
    let right_x = ix + iw - right_ctrl_w;
    let main_w = (iw - right_ctrl_w - 6.0).max(80.0);
    y = card_top + 40.0;

    // 1. Visible: [Visible]   [Toggle] [⏱] [</>]
    let visible = clip.muted != Some(true);
    text.draw_label(
        ui,
        UiRect::new(ix, y, (main_w - 42.0).max(40.0), 26.0),
        "Visible",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    let sw_r = UiRect::new(ix + main_w - 36.0, y + 3.0, 36.0, 20.0);
    if draw_toggle_switch(
        ui,
        hits,
        input,
        scroll_view,
        "inspector:compositing_visible",
        sw_r,
        visible,
    ) {
        let mut next = state.manifest.clone();
        if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
            c.muted = Some(visible);
        }
        state.commit_manifest(next);
    }
    draw_right_clock_and_expr(
        state,
        clip,
        "transform.visible",
        local_t,
        if visible { 1.0 } else { 0.0 },
        right_x,
        y + 2.0,
        scroll_view,
        ui,
        text,
        hits,
        input,
    );
    y += 34.0;

    // 2. Upsampling: [Upsampling] [Bicubic v] [⏱] [</>]
    let label_w = (main_w * 0.45).clamp(62.0, 82.0);
    let drop_w = (main_w - label_w).max(60.0);
    text.draw_label(
        ui,
        UiRect::new(ix, y, label_w, 26.0),
        "Upsampling",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    let filter_label = clip
        .filter
        .unwrap_or(anakot_core::StripFilter::Bicubic)
        .label();
    if draw_dropdown_pill(
        ui,
        text,
        hits,
        input,
        scroll_view,
        "inspector:upsampling_btn",
        UiRect::new(ix + label_w, y, drop_w, 26.0),
        filter_label,
        state.show_upsampling_menu,
    ) {
        state.show_upsampling_menu = !state.show_upsampling_menu;
        state.show_blend_menu = false;
        state.show_frame_rate_menu = false;
        state.show_repeat_menu = false;
        state.show_stabilization_menu = false;
    }
    draw_right_clock_and_expr(
        state,
        clip,
        "compositing.upsampling",
        local_t,
        0.0,
        right_x,
        y + 2.0,
        scroll_view,
        ui,
        text,
        hits,
        input,
    );
    y += 34.0;

    // 3. Opacity: label above full-width interactive fill-bar pill (`100 %`) + [⏱] [</>]
    text.draw_label(
        ui,
        UiRect::new(ix, y, main_w, 18.0),
        "Opacity",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    y += 20.0;
    let op_r = UiRect::new(ix, y, main_w, 26.0);
    hits.register("inspector:slider:Opacity", op_r, 6);
    let op_hov = in_scroll && op_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let dragging = matches!(
        state.active_drag,
        Some(ActiveDrag::InspectorClipFloat { ref clip_id, prop: InspectorFloatProp::Opacity, .. })
            if clip_id == &clip.id
    );
    ui.push_rounded_rect(
        op_r,
        if dragging || op_hov { theme::active_theme().bg_input_hover } else { theme::active_theme().bg_input },
        theme::active_theme().radius_control - 1.0,
        if dragging {
            theme::active_theme().accent
        } else if op_hov {
            theme::active_theme().border
        } else {
            theme::active_theme().border_subtle
        },
        1.0,
    );
    let fill_frac = eff_op.clamp(0.0, 1.0);
    if fill_frac > 0.005 {
        ui.push_rounded_rect(
            UiRect::new(op_r.x + 1.0, op_r.y + 1.0, (op_r.w - 2.0) * fill_frac, op_r.h - 2.0),
            theme::hex_alpha(0x7f849c, 0.24),
            theme::active_theme().radius_control - 2.0,
            [0.0; 4],
            0.0,
        );
    }
    text.draw_label(
        ui,
        UiRect::new(op_r.x + 8.0, op_r.y, (op_r.w - 16.0).max(16.0), op_r.h),
        &format!("{} %", (eff_op * 100.0).round() as i32),
        TextStyle::mono(11.0, if dragging { theme::active_theme().accent_hover } else { theme::active_theme().text_primary })
            .with_align(TextAlign::Right),
    );
    if op_hov && input.mouse_pressed && state.active_drag.is_none() {
        let ptr_t = ((input.mouse_pos[0] - op_r.x) / op_r.w.max(1.0)).clamp(0.0, 1.0);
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
        let t = ((input.mouse_pos[0] - op_r.x) / op_r.w.max(1.0)).clamp(0.0, 1.0);
        apply_clip_float_prop(
            state,
            &clip.id,
            InspectorFloatProp::Opacity,
            Some("transform.opacity"),
            local_t,
            t,
        );
    }
    draw_right_clock_and_expr(
        state,
        clip,
        "transform.opacity",
        local_t,
        eff_op as f64,
        right_x,
        y + 2.0,
        scroll_view,
        ui,
        text,
        hits,
        input,
    );
    y += 32.0;

    if op_expanded {
        y = draw_inline_keyframe_nav_bar(
            state,
            clip,
            "transform.opacity",
            local_t,
            eff_op as f64,
            ix,
            y - 2.0,
            iw,
            scroll_view,
            ui,
            text,
            hits,
            input,
        );
    }

    // 4. Blend mode: [Blend mode] [Normal v] [⏱] [</>]
    let blend = clip.blend_mode.unwrap_or(BlendMode::Normal);
    text.draw_label(
        ui,
        UiRect::new(ix, y, label_w, 26.0),
        "Blend mode",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    if draw_dropdown_pill(
        ui,
        text,
        hits,
        input,
        scroll_view,
        "inspector:blend_mode_btn",
        UiRect::new(ix + label_w, y, drop_w, 26.0),
        blend.label(),
        state.show_blend_menu,
    ) {
        state.show_blend_menu = !state.show_blend_menu;
        state.show_upsampling_menu = false;
        state.show_frame_rate_menu = false;
        state.show_repeat_menu = false;
        state.show_stabilization_menu = false;
    }
    draw_right_clock_and_expr(
        state,
        clip,
        "compositing.blend_mode",
        local_t,
        0.0,
        right_x,
        y + 2.0,
        scroll_view,
        ui,
        text,
        hits,
        input,
    );

    card_top + card_h
}

/// Collapsible `Transform` card modeled directly after reference image 2:
/// Each property label sits cleanly ABOVE its `[X ...] [Y ...]` pills + `[⏱] [</>]`!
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
        36.0
    } else {
        36.0 + 5.0 * 50.0 + extra_h + 10.0
    };
    ui.push_rounded_rect(
        UiRect::new(x, card_top, w, card_h),
        theme::active_theme().bg_card,
        8.0,
        theme::active_theme().border_subtle,
        1.0,
    );

    let (toggled, reset) = draw_effect_card_header(
        ui,
        text,
        hits,
        input,
        scroll_view,
        "inspector:transform_toggle",
        "inspector:reset_transform",
        x,
        card_top,
        w,
        "Transform",
        collapsed,
        false,
    );
    if toggled {
        state.transform_collapsed = !state.transform_collapsed;
    }
    if reset {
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

    let ix = x + 12.0;
    let iw = (w - 24.0).max(60.0);
    y = card_top + 38.0;

    let right_ctrl_w = 46.0;
    let pills_avail = (iw - right_ctrl_w - 6.0).max(96.0);
    let half_w = (pills_avail - 5.0) * 0.5;
    let right_x = ix + pills_avail + 6.0;
    let row_h = 26.0;

    // 1. Position
    text.draw_label(
        ui,
        UiRect::new(ix, y, iw, 18.0),
        "Position",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    y += 20.0;
    draw_scrubbable_pill(
        state, clip, local_t,
        UiRect::new(ix, y, half_w, row_h), scroll_view,
        "X", &format!("{:.0} px", eff_x),
        InspectorFloatProp::PosX, Some("transform.x"),
        eff_x, -1920.0, 1920.0, 2.0, None, ui, text, hits, input,
    );
    draw_scrubbable_pill(
        state, clip, local_t,
        UiRect::new(ix + half_w + 5.0, y, half_w, row_h), scroll_view,
        "Y", &format!("{:.0} px", eff_y),
        InspectorFloatProp::PosY, Some("transform.y"),
        eff_y, -1080.0, 1080.0, 2.0, None, ui, text, hits, input,
    );
    draw_right_clock_and_expr(state, clip, "transform.x", local_t, eff_x as f64, right_x, y + 2.0, scroll_view, ui, text, hits, input);
    y += 30.0;
    if pos_exp {
        y = draw_inline_keyframe_nav_bar(state, clip, "transform.x", local_t, eff_x as f64, ix, y, iw, scroll_view, ui, text, hits, input);
    }

    // 2. Anchor
    text.draw_label(
        ui,
        UiRect::new(ix, y, iw, 18.0),
        "Anchor",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    y += 20.0;
    draw_scrubbable_pill(
        state, clip, local_t,
        UiRect::new(ix, y, half_w, row_h), scroll_view,
        "X", &format!("{:.0} px", eff_ax),
        InspectorFloatProp::AnchorX, Some("transform.originX"),
        eff_ax, -960.0, 960.0, 2.0, None, ui, text, hits, input,
    );
    draw_scrubbable_pill(
        state, clip, local_t,
        UiRect::new(ix + half_w + 5.0, y, half_w, row_h), scroll_view,
        "Y", &format!("{:.0} px", eff_ay),
        InspectorFloatProp::AnchorY, Some("transform.originY"),
        eff_ay, -540.0, 540.0, 2.0, None, ui, text, hits, input,
    );
    draw_right_clock_and_expr(state, clip, "transform.originX", local_t, eff_ax as f64, right_x, y + 2.0, scroll_view, ui, text, hits, input);
    y += 30.0;
    if anc_exp {
        y = draw_inline_keyframe_nav_bar(state, clip, "transform.originX", local_t, eff_ax as f64, ix, y, iw, scroll_view, ui, text, hits, input);
    }

    // 3. Scale
    text.draw_label(
        ui,
        UiRect::new(ix, y, iw, 18.0),
        "Scale",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    y += 20.0;
    let lock_w = 24.0;
    if draw_icon_button(
        ui,
        text,
        hits,
        input,
        "inspector:scale_lock",
        UiRect::new(ix, y + 1.0, lock_w, 24.0),
        if state.scale_locked { Icon::Lock } else { Icon::Unlock },
        if state.scale_locked {
            ButtonTone::Active
        } else {
            ButtonTone::Filled
        },
        6,
    )
    .clicked
    {
        state.scale_locked = !state.scale_locked;
    }
    let scale_pills_x = ix + lock_w + 4.0;
    let scale_half_w = ((pills_avail - lock_w - 9.0) * 0.5).max(46.0);
    draw_scrubbable_pill(
        state, clip, local_t,
        UiRect::new(scale_pills_x, y, scale_half_w, row_h), scroll_view,
        "X", &format!("{:.2} x", eff_sx),
        InspectorFloatProp::ScaleX, Some("transform.scaleX"),
        eff_sx, 0.05, 5.0, 0.01, None, ui, text, hits, input,
    );
    draw_scrubbable_pill(
        state, clip, local_t,
        UiRect::new(scale_pills_x + scale_half_w + 5.0, y, scale_half_w, row_h), scroll_view,
        "Y", &format!("{:.2} x", eff_sy),
        InspectorFloatProp::ScaleY, Some("transform.scaleY"),
        eff_sy, 0.05, 5.0, 0.01, None, ui, text, hits, input,
    );
    draw_right_clock_and_expr(state, clip, "transform.scaleX", local_t, eff_sx as f64, right_x, y + 2.0, scroll_view, ui, text, hits, input);
    y += 30.0;
    if scl_exp {
        y = draw_inline_keyframe_nav_bar(state, clip, "transform.scaleX", local_t, eff_sx as f64, ix, y, iw, scroll_view, ui, text, hits, input);
    }

    // 4. Shear
    text.draw_label(
        ui,
        UiRect::new(ix, y, iw, 18.0),
        "Shear",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    y += 20.0;
    draw_scrubbable_pill(
        state, clip, local_t,
        UiRect::new(ix, y, half_w, row_h), scroll_view,
        "X", &format!("{:.2}", eff_shx),
        InspectorFloatProp::ShearX, Some("transform.shearX"),
        eff_shx, -2.0, 2.0, 0.01, None, ui, text, hits, input,
    );
    draw_scrubbable_pill(
        state, clip, local_t,
        UiRect::new(ix + half_w + 5.0, y, half_w, row_h), scroll_view,
        "Y", &format!("{:.2}", eff_shy),
        InspectorFloatProp::ShearY, Some("transform.shearY"),
        eff_shy, -2.0, 2.0, 0.01, None, ui, text, hits, input,
    );
    draw_right_clock_and_expr(state, clip, "transform.shearX", local_t, eff_shx as f64, right_x, y + 2.0, scroll_view, ui, text, hits, input);
    y += 30.0;
    if shr_exp {
        y = draw_inline_keyframe_nav_bar(state, clip, "transform.shearX", local_t, eff_shx as f64, ix, y, iw, scroll_view, ui, text, hits, input);
    }

    // 5. Rotation
    text.draw_label(
        ui,
        UiRect::new(ix, y, iw, 18.0),
        "Rotation",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    y += 20.0;
    draw_scrubbable_pill(
        state, clip, local_t,
        UiRect::new(ix, y, pills_avail, row_h), scroll_view,
        "", &format!("{:.1} °", eff_rot),
        InspectorFloatProp::Rotation, Some("transform.rotation"),
        eff_rot, -360.0, 360.0, 0.5, Some(eff_rot), ui, text, hits, input,
    );
    draw_right_clock_and_expr(state, clip, "transform.rotation", local_t, eff_rot as f64, right_x, y + 2.0, scroll_view, ui, text, hits, input);
    y += 30.0;
    if rot_exp {
        let _ = draw_inline_keyframe_nav_bar(state, clip, "transform.rotation", local_t, eff_rot as f64, ix, y, iw, scroll_view, ui, text, hits, input);
    }

    card_top + card_h
}

/// Collapsible `Motion blur` card matching reference images 2, 3, 6:
/// `Enabled` toggle, `Angle` (`180 °`), `Phase` (`-90 °`), `Samples` (`8`).
fn render_motion_blur_card(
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
    let collapsed = state.motion_blur_collapsed;
    let card_h = if collapsed { 36.0 } else { 36.0 + 4.0 * 32.0 + 10.0 };
    ui.push_rounded_rect(
        UiRect::new(x, card_top, w, card_h),
        theme::active_theme().bg_card,
        8.0,
        theme::active_theme().border_subtle,
        1.0,
    );

    let (toggled, reset) = draw_effect_card_header(
        ui,
        text,
        hits,
        input,
        scroll_view,
        "inspector:motion_blur_toggle",
        "inspector:reset_motion_blur",
        x,
        card_top,
        w,
        "Motion blur",
        collapsed,
        false,
    );
    if toggled {
        state.motion_blur_collapsed = !state.motion_blur_collapsed;
    }
    if reset {
        state.reset_clip_motion_blur(&clip.id);
    }
    if collapsed {
        return card_top + card_h;
    }

    let ix = x + 12.0;
    let iw = (w - 24.0).max(60.0);
    y = card_top + 40.0;

    let mb = clip
        .motion_blur
        .as_ref()
        .map(anakot_core::ClipMotionBlur::sanitized)
        .unwrap_or_default();

    // 1. Enabled toggle
    text.draw_label(
        ui,
        UiRect::new(ix, y, (iw - 44.0).max(40.0), 26.0),
        "Enabled",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    if draw_toggle_switch(
        ui,
        hits,
        input,
        scroll_view,
        "inspector:motion_blur_enabled",
        UiRect::new(ix + iw - 36.0, y + 3.0, 36.0, 20.0),
        mb.enabled,
    ) {
        let mut next = state.manifest.clone();
        if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip.id) {
            let entry = c.motion_blur.get_or_insert_with(anakot_core::ClipMotionBlur::default);
            entry.enabled = !entry.enabled;
        }
        state.commit_manifest(next);
    }
    y += 32.0;

    let label_w = (iw * 0.36).clamp(58.0, 84.0);
    let pill_w = (iw - label_w).max(80.0);
    let field_label_col = if mb.enabled { theme::active_theme().text_secondary } else { theme::active_theme().text_muted };

    // 2. Angle (`180 °`)
    text.draw_label(
        ui,
        UiRect::new(ix, y, label_w, 26.0),
        "Angle",
        TextStyle::ui(11.0, field_label_col),
    );
    if mb.enabled {
        draw_scrubbable_pill(
            state,
            clip,
            local_t,
            UiRect::new(ix + label_w, y, pill_w, 26.0),
            scroll_view,
            "",
            &format!("{:.0} °", mb.shutter_angle),
            InspectorFloatProp::MotionBlurAngle,
            None,
            mb.shutter_angle as f32,
            0.0,
            360.0,
            1.5,
            None,
            ui,
            text,
            hits,
            input,
        );
    } else {
        let r = UiRect::new(ix + label_w, y, pill_w, 26.0);
        ui.push_rounded_rect(r, theme::with_alpha(theme::active_theme().bg_input, 0.55), theme::active_theme().radius_control - 1.0, theme::active_theme().border_subtle, 1.0);
        text.draw_label(
            ui,
            UiRect::new(r.x + 8.0, r.y, (r.w - 16.0).max(16.0), r.h),
            &format!("{:.0} °", mb.shutter_angle),
            TextStyle::mono(11.0, theme::active_theme().text_muted).with_align(TextAlign::Right),
        );
    }
    y += 32.0;

    // 3. Phase (`-90 °`)
    text.draw_label(
        ui,
        UiRect::new(ix, y, label_w, 26.0),
        "Phase",
        TextStyle::ui(11.0, field_label_col),
    );
    if mb.enabled {
        draw_scrubbable_pill(
            state,
            clip,
            local_t,
            UiRect::new(ix + label_w, y, pill_w, 26.0),
            scroll_view,
            "",
            &format!("{:.0} °", mb.shutter_phase),
            InspectorFloatProp::MotionBlurPhase,
            None,
            mb.shutter_phase as f32,
            -180.0,
            180.0,
            1.5,
            None,
            ui,
            text,
            hits,
            input,
        );
    } else {
        let r = UiRect::new(ix + label_w, y, pill_w, 26.0);
        ui.push_rounded_rect(r, theme::with_alpha(theme::active_theme().bg_input, 0.55), theme::active_theme().radius_control - 1.0, theme::active_theme().border_subtle, 1.0);
        text.draw_label(
            ui,
            UiRect::new(r.x + 8.0, r.y, (r.w - 16.0).max(16.0), r.h),
            &format!("{:.0} °", mb.shutter_phase),
            TextStyle::mono(11.0, theme::active_theme().text_muted).with_align(TextAlign::Right),
        );
    }
    y += 32.0;

    // 4. Samples (`8`)
    text.draw_label(
        ui,
        UiRect::new(ix, y, label_w, 26.0),
        "Samples",
        TextStyle::ui(11.0, field_label_col),
    );
    if mb.enabled {
        draw_scrubbable_pill(
            state,
            clip,
            local_t,
            UiRect::new(ix + label_w, y, pill_w, 26.0),
            scroll_view,
            "",
            &format!("{}", mb.samples),
            InspectorFloatProp::MotionBlurSamples,
            None,
            mb.samples as f32,
            2.0,
            32.0,
            0.15,
            None,
            ui,
            text,
            hits,
            input,
        );
    } else {
        let r = UiRect::new(ix + label_w, y, pill_w, 26.0);
        ui.push_rounded_rect(r, theme::with_alpha(theme::active_theme().bg_input, 0.55), theme::active_theme().radius_control - 1.0, theme::active_theme().border_subtle, 1.0);
        text.draw_label(
            ui,
            UiRect::new(r.x + 8.0, r.y, (r.w - 16.0).max(16.0), r.h),
            &format!("{}", mb.samples),
            TextStyle::mono(11.0, theme::active_theme().text_muted).with_align(TextAlign::Right),
        );
    }

    card_top + card_h
}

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
    let card_h = if collapsed { 36.0 } else { 194.0 };
    ui.push_rounded_rect(
        UiRect::new(x, card_top, w, card_h),
        theme::active_theme().bg_card,
        8.0,
        theme::active_theme().border_subtle,
        1.0,
    );

    let ix = x + 10.0;
    let iw = (w - 20.0).max(60.0);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);

    let hdr_hit = UiRect::new(x + 4.0, card_top + 3.0, (w - 108.0).max(40.0), 30.0);
    hits.register("inspector:transitions_toggle", hdr_hit, 6);
    draw_icon(
        ui,
        text,
        if collapsed {
            Icon::ChevronRight
        } else {
            Icon::ChevronDown
        },
        UiRect::new(ix, card_top + 11.0, 14.0, 14.0),
        theme::active_theme().text_secondary,
    );
    text.draw_label(
        ui,
        UiRect::new(ix + 20.0, card_top + 6.0, (iw - 114.0).max(32.0), 24.0),
        "Transitions",
        TextStyle::ui_bold(12.0, theme::active_theme().text_primary),
    );
    if in_scroll && hdr_hit.contains(input.mouse_pos[0], input.mouse_pos[1]) && input.mouse_pressed {
        state.transitions_collapsed = !state.transitions_collapsed;
    }
    if draw_icon_button(
        ui,
        text,
        hits,
        input,
        "inspector:reset_transitions",
        UiRect::new(x + w - 32.0, card_top + 7.0, 22.0, 22.0),
        Icon::Reset,
        ButtonTone::Subtle,
        6,
    )
    .clicked
    {
        state.reset_clip_transitions(&clip.id);
    }
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:trans_linked",
        UiRect::new(x + w - 102.0, card_top + 7.0, 64.0, 22.0),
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
    y += 40.0;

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
