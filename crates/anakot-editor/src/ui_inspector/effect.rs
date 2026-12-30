#![allow(clippy::too_many_arguments)]
//! Video / Motion / Image clip Effect tab: Playback, Transform, Compositing, and Transitions.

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

    // 1. Collapsible Playback Card (Start / Duration / Source In, Speed, Fade In, Fade Out)
    y = render_playback_card(state, clip, local_t, x, y, w, scroll_view, ui, text, hits, input);
    y += 10.0;

    // 2. Collapsible Transform Card (Position, Anchor, Scale + Lock, Shear, Rotation Dial + Clear Clock Icons!)
    y = render_transform_card(state, clip, local_t, x, y, w, scroll_view, ui, text, hits, input);
    y += 10.0;

    // 3. Collapsible Compositing Card (Opacity + Blend Mode)
    y = render_compositing_card(state, clip, local_t, x, y, w, scroll_view, ui, text, hits, input);
    y += 10.0;

    // 4. Collapsible Transitions Card (29 presets + Easing + Linked toggle + Reset)
    y = render_transitions_card(state, clip, x, y, w, scroll_view, ui, text, hits, input);
    y += 12.0;

    // 5. Stackable Visual Modifier Stack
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

/// Shared collapsible `Playback` card (timing summary, Speed, Fade In, Fade Out)
/// with per-section Reset affecting only Playback properties.
#[allow(clippy::too_many_arguments)]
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
    let card_h = if collapsed {
        34.0
    } else {
        34.0 + 28.0 + 3.0 * 38.0 + 8.0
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

    // Header: [v/>] Playback    [Reset ↩]
    let hdr_hit = UiRect::new(x + 4.0, card_top + 3.0, w - 38.0, 28.0);
    hits.register("inspector:playback_toggle", hdr_hit, 6);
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
        "Playback",
        TextStyle::ui_bold(12.0, TEXT_PRIMARY),
    );
    if in_scroll && hdr_hit.contains(input.mouse_pos[0], input.mouse_pos[1]) && input.mouse_pressed {
        state.playback_collapsed = !state.playback_collapsed;
    }
    if draw_icon_button(
        ui,
        hits,
        input,
        "inspector:reset_playback",
        UiRect::new(x + w - 30.0, card_top + 6.0, 22.0, 22.0),
        Icon::Reset,
        ButtonTone::Subtle,
        6,
    )
    .clicked
    {
        state.reset_clip_playback(&clip.id);
    }

    if collapsed {
        return card_top + card_h;
    }

    y = card_top + 34.0;

    // Compact timing readout chip row (Start · Duration · Source In)
    let timing_r = UiRect::new(ix, y, iw, 22.0);
    ui.push_rounded_rect(timing_r, BG_ELEVATED, 5.0, BORDER_SUBTLE, 1.0);
    let summary = format!(
        "In {} · {:.2}s · Src {:.2}s",
        state.format_timecode(clip.timeline_start),
        clip.duration,
        clip.source_in
    );
    text.draw_label(
        ui,
        UiRect::new(timing_r.x + 8.0, timing_r.y, (timing_r.w - 16.0).max(16.0), timing_r.h),
        &summary,
        TextStyle::mono(10.0, TEXT_SECONDARY),
    );
    y += 28.0;

    let speed = clip
        .effect
        .as_ref()
        .and_then(|e| e.speed)
        .unwrap_or(1.0) as f32;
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

    card_top + card_h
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
        state.reset_clip_compositing(&clip.id);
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

    let hdr_hit = UiRect::new(x + 4.0, card_top + 3.0, w - 108.0, 28.0);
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
        UiRect::new(ix + 18.0, card_top + 5.0, iw - 114.0, 24.0),
        "Transitions",
        TextStyle::ui_bold(12.0, TEXT_PRIMARY),
    );
    if in_scroll && hdr_hit.contains(input.mouse_pos[0], input.mouse_pos[1]) && input.mouse_pressed {
        state.transitions_collapsed = !state.transitions_collapsed;
    }
    if draw_icon_button(
        ui,
        hits,
        input,
        "inspector:reset_transitions",
        UiRect::new(x + w - 30.0, card_top + 6.0, 22.0, 22.0),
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
        UiRect::new(x + w - 102.0, card_top + 6.0, 66.0, 22.0),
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

