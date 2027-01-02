#![allow(clippy::too_many_arguments)]
//! Visual and Audio modifier stack rendering and data-driven parameter controls.

use super::*;

pub(super) fn render_visual_modifier_stack(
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
    // Stacked Visual Modifier cards first, followed by a clean centered `+ Add modifier`
    // button matching reference images 3 & 6.
    if !clip.visual_modifiers.is_empty() || state.modifier_clipboard.is_some() {
        let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
        let hdr_hit = UiRect::new(x, y, (w - 60.0).max(40.0), 24.0);
        hits.register("inspector:vmod_section_toggle", hdr_hit, 6);
        let hdr_hov = in_scroll && hdr_hit.contains(input.mouse_pos[0], input.mouse_pos[1]);
        draw_icon(
            ui,
            text,
            if state.modifiers_collapsed {
                Icon::ChevronRight
            } else {
                Icon::ChevronDown
            },
            UiRect::new(x + 2.0, y + 6.0, 12.0, 12.0),
            if hdr_hov { theme::active_theme().text_primary } else { theme::active_theme().text_secondary },
        );
        text.draw_label(
            ui,
            UiRect::new(x + 17.0, y, (w - 76.0).max(32.0), 24.0),
            &format!("Modifiers ({})", clip.visual_modifiers.len()),
            TextStyle::ui_bold(11.5, theme::active_theme().text_primary),
        );
        if hdr_hov && input.mouse_pressed {
            state.modifiers_collapsed = !state.modifiers_collapsed;
        }

        let copy_r = UiRect::new(x + w - 52.0, y, 24.0, 24.0);
        if draw_icon_button(
            ui,
            text,
            hits,
            input,
            "inspector:mod_copy",
            copy_r,
            Icon::Copy,
            ButtonTone::Subtle,
            6,
        )
        .clicked
        {
            state.copy_selected_modifiers();
        }

        let paste_r = UiRect::new(x + w - 24.0, y, 24.0, 24.0);
        if draw_icon_button(
            ui,
            text,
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
        y += 28.0;
    }

    if !state.modifiers_collapsed && !clip.visual_modifiers.is_empty() {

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
            theme::active_theme().bg_card,
            theme::active_theme().radius_control,
            if vmod.enabled { theme::active_theme().border } else { theme::active_theme().border_subtle },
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
                theme::active_theme().accent_soft
            } else {
                theme::active_theme().bg_input
            },
            5.0,
            if vmod.enabled {
                theme::active_theme().accent
            } else {
                theme::active_theme().border_subtle
            },
            1.0,
        );
        if vmod.enabled {
            draw_icon(
                ui,
                text,
                Icon::Check,
                UiRect::new(en_r.x + 3.0, en_r.y + 3.0, 12.0, 12.0),
                theme::active_theme().accent_hover,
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
            text,
            if collapsed {
                Icon::ChevronRight
            } else {
                Icon::ChevronDown
            },
            UiRect::new(chev_r.x + 3.0, chev_r.y + 3.0, 12.0, 12.0),
            if chev_hov { theme::active_theme().text_primary } else { theme::active_theme().text_secondary },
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
                if vmod.enabled { theme::active_theme().text_primary } else { theme::active_theme().text_muted },
            ),
        );

        let mut ax = x + w - 24.0;
        if draw_icon_button(
            ui,
            text,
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
            text,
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
                text,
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
                text,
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
                theme::active_theme().border_subtle,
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
    }

    // Centered `+ Add modifier` button matching reference images 3 & 6
    let add_w = 132.0_f32.min(w);
    let add_r = UiRect::new(x + (w - add_w) * 0.5, y + 4.0, add_w, 28.0);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    hits.register("inspector:add_visual_modifier", add_r, 6);
    let add_hov = in_scroll && add_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if add_hov {
        ui.push_rounded_rect(add_r, theme::active_theme().bg_input_hover, 6.0, theme::active_theme().border_subtle, 1.0);
    }
    let ic_sz = 13.0;
    let label = "Add modifier";
    let (tw, _) = text.measure_line(label, TextStyle::ui_bold(11.5, theme::active_theme().text_primary));
    let total_w = (ic_sz + 6.0 + tw).min(add_r.w - 8.0);
    let start_x = add_r.x + (add_r.w - total_w) * 0.5;
    let fg = if add_hov { theme::active_theme().text_primary } else { theme::active_theme().text_secondary };
    draw_icon(
        ui,
        text,
        Icon::Plus,
        UiRect::new(start_x, add_r.y + (add_r.h - ic_sz) * 0.5, ic_sz, ic_sz),
        fg,
    );
    text.draw_label(
        ui,
        UiRect::new(start_x + ic_sz + 6.0, add_r.y, (add_r.x + add_r.w - (start_x + ic_sz + 6.0)).max(20.0), add_r.h),
        label,
        TextStyle::ui_bold(11.5, fg),
    );
    if add_hov && input.mouse_pressed {
        state.open_effect_chooser_for_selected();
    }

    y + 38.0
}

pub(super) fn estimate_specs_height(state: &EditorState, clip: &Clip, mod_id: &str, specs: &[ModifierParamSpec]) -> f32 {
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
pub(super) fn render_modifier_param_control(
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
                TextStyle::ui(11.0, theme::active_theme().text_secondary),
            );
            let val_str = if spec.unit.is_empty() {
                format!("{:.2}", eff_val)
            } else {
                format!("{:.1}{}", eff_val, spec.unit)
            };
            let val_pill = UiRect::new(x + w - right_ctrl_w - val_w - 4.0, y + 1.0, val_w, 20.0);
            ui.push_rounded_rect(val_pill, theme::active_theme().bg_input, 5.0, theme::active_theme().border_subtle, 1.0);
            text.draw_label(
                ui,
                UiRect::new(val_pill.x + 4.0, val_pill.y, val_pill.w - 8.0, val_pill.h),
                &val_str,
                TextStyle::mono(10.0, theme::active_theme().text_primary).with_align(TextAlign::Right),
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
                text,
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
                TextStyle::ui(11.0, theme::active_theme().text_secondary),
            );
            let pill_r = UiRect::new(x + w - 50.0, y + 1.0, 50.0, 20.0);
            hits.register(format!("inspector:mod_tog:{mod_id}:{}", spec.key), pill_r, 6);
            let hov = pill_r.contains(input.mouse_pos[0], input.mouse_pos[1])
                && scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
            ui.push_rounded_rect(
                pill_r,
                if cur { theme::active_theme().accent_soft } else { theme::active_theme().bg_input },
                theme::active_theme().radius_pill,
                if cur { theme::active_theme().accent } else { theme::active_theme().border_subtle },
                1.0,
            );
            text.draw_label(
                ui,
                pill_r,
                if cur { "ON" } else { "OFF" },
                TextStyle::ui_bold(10.0, if cur { theme::active_theme().accent_hover } else { theme::active_theme().text_muted })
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
                TextStyle::ui(10.5, theme::active_theme().text_secondary),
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
                    if same { theme::active_theme().accent_hover } else { theme::active_theme().border },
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
                TextStyle::ui(10.5, theme::active_theme().text_secondary),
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
                        theme::active_theme().bg_active_control
                    } else if hov {
                        theme::active_theme().bg_input_hover
                    } else {
                        theme::active_theme().bg_input
                    },
                    5.0,
                    if active { theme::active_theme().accent } else { theme::active_theme().border_subtle },
                    1.0,
                );
                text.draw_label(
                    ui,
                    br,
                    opt,
                    TextStyle::ui(10.0, if active { theme::active_theme().text_primary } else { theme::active_theme().text_secondary })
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

pub(super) fn apply_modifier_float_param(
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

