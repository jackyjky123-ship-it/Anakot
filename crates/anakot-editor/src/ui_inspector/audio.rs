#![allow(clippy::too_many_arguments)]
//! Audio clip Effect tab: Playback, Audio Mix, and Audio Effects modifier stack.

use super::*;

pub(super) fn render_audio_clip_effect_tab(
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

    // 1. Collapsible Playback Card (Start/Duration/Source In, Speed, Fade In, Fade Out)
    y = render_playback_card(state, clip, local_t, x, y, w, scroll_view, ui, text, hits, input);
    y += 10.0;

    // 2. Collapsible Audio Mix Card (Volume + Pan with keyframes and per-section Reset)
    let card_top = y;
    let collapsed = state.audio_mix_collapsed;
    let card_h = if collapsed { 34.0 } else { 34.0 + 2.0 * 38.0 + 8.0 };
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

    let hdr_hit = UiRect::new(x + 4.0, card_top + 3.0, w - 38.0, 28.0);
    hits.register("inspector:audio_mix_toggle", hdr_hit, 6);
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
        "Audio Mix",
        TextStyle::ui_bold(12.0, TEXT_PRIMARY),
    );
    if in_scroll && hdr_hit.contains(input.mouse_pos[0], input.mouse_pos[1]) && input.mouse_pressed {
        state.audio_mix_collapsed = !state.audio_mix_collapsed;
    }
    if draw_icon_button(
        ui,
        hits,
        input,
        "inspector:reset_audio_mix",
        UiRect::new(x + w - 30.0, card_top + 6.0, 22.0, 22.0),
        Icon::Reset,
        ButtonTone::Subtle,
        6,
    )
    .clicked
    {
        state.reset_clip_audio_mix(&clip.id);
    }

    if !collapsed {
        y = card_top + 34.0;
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
        let _ = draw_keyframeable_clip_slider(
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
    }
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

