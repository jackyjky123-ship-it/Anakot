#![allow(clippy::too_many_arguments)]
//! Audio tab (replaces Effect when an Audio clip is selected or when Voiceover /
//! Text-to-Speech is opened from the Audio track menu):
//! - Audio clip view: Playback, Audio Mix, Text to Speech, Audio Modifiers + `+ Add modifier`.
//! - Audio Voiceover / TTS idle view: focused Text to Speech generator card.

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

    // 1. Collapsible Playback Card (Speed, Fade In, Fade Out)
    y = render_playback_card(state, clip, local_t, x, y, w, scroll_view, ui, text, hits, input);
    y += 8.0;

    // 2. Collapsible Audio Mix Card (Volume + Pan with keyframes and per-section Reset)
    let card_top = y;
    let collapsed = state.audio_mix_collapsed;
    let card_h = if collapsed { 36.0 } else { 36.0 + 2.0 * 38.0 + 10.0 };
    ui.push_rounded_rect(
        UiRect::new(x, card_top, w, card_h),
        theme::active_theme().bg_card,
        8.0,
        theme::active_theme().border_subtle,
        1.0,
    );
    let ix = x + 12.0;
    let iw = (w - 24.0).max(60.0);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);

    let hdr_hit = UiRect::new(x + 4.0, card_top + 3.0, w - 38.0, 30.0);
    hits.register("inspector:audio_mix_toggle", hdr_hit, 6);
    draw_icon(
        ui,
        text,
        if collapsed {
            Icon::ChevronRight
        } else {
            Icon::ChevronDown
        },
        UiRect::new(x + 10.0, card_top + 11.0, 14.0, 14.0),
        theme::active_theme().text_secondary,
    );
    text.draw_label(
        ui,
        UiRect::new(x + 30.0, card_top + 6.0, iw - 48.0, 24.0),
        "Audio Mix",
        TextStyle::ui_bold(12.0, theme::active_theme().text_primary),
    );
    if in_scroll && hdr_hit.contains(input.mouse_pos[0], input.mouse_pos[1]) && input.mouse_pressed {
        state.audio_mix_collapsed = !state.audio_mix_collapsed;
    }
    if draw_icon_button(
        ui,
        text,
        hits,
        input,
        "inspector:reset_audio_mix",
        UiRect::new(x + w - 32.0, card_top + 7.0, 22.0, 22.0),
        Icon::Reset,
        ButtonTone::Subtle,
        6,
    )
    .clicked
    {
        state.reset_clip_audio_mix(&clip.id);
    }

    if !collapsed {
        y = card_top + 38.0;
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
    y = card_top + card_h + 8.0;

    // 3. Collapsible Text to Speech Voiceover Card (directly in Audio tab!)
    y = render_tts_voiceover_card(state, x, y, w, scroll_view, ui, text, hits, input);
    y += 10.0;

    // 4. Stackable Audio Modifiers + centered `+ Add modifier`
    if !clip.audio_modifiers.is_empty() || state.modifier_clipboard.is_some() {
        text.draw_label(
            ui,
            UiRect::new(x + 2.0, y, (w - 60.0).max(40.0), 24.0),
            &format!("Audio Modifiers ({})", clip.audio_modifiers.len()),
            TextStyle::ui_bold(11.5, theme::active_theme().text_primary),
        );
        if draw_icon_button(
            ui,
            text,
            hits,
            input,
            "inspector:amod_copy",
            UiRect::new(x + w - 52.0, y, 24.0, 24.0),
            Icon::Copy,
            ButtonTone::Subtle,
            6,
        )
        .clicked
        {
            state.copy_selected_modifiers();
        }
        if draw_icon_button(
            ui,
            text,
            hits,
            input,
            "inspector:amod_paste",
            UiRect::new(x + w - 24.0, y, 24.0, 24.0),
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
        y += 28.0;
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
        let card_h = 34.0 + body_h;
        ui.push_rounded_rect(
            UiRect::new(x, y, w, card_h),
            theme::active_theme().bg_card,
            8.0,
            if amod.enabled { theme::active_theme().border } else { theme::active_theme().border_subtle },
            1.0,
        );

        let hy = y + 6.0;
        let en_r = UiRect::new(x + 7.0, hy + 2.0, 18.0, 18.0);
        hits.register(format!("inspector:amod_en:{}", amod.id), en_r, 6);
        let en_hov = en_r.contains(input.mouse_pos[0], input.mouse_pos[1])
            && scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
        ui.push_rounded_rect(
            en_r,
            if amod.enabled {
                theme::hex_alpha(0xa6e3a1, 0.20)
            } else {
                theme::active_theme().bg_input
            },
            5.0,
            if amod.enabled { TRACK_AUDIO } else { theme::active_theme().border_subtle },
            1.0,
        );
        if amod.enabled {
            draw_icon(
                ui,
                text,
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
                state.collapsed_modifiers.remove(&amod.id);
            } else {
                state.collapsed_modifiers.insert(amod.id.clone());
            }
        }

        text.draw_label(
            ui,
            UiRect::new(x + 48.0, hy, (w - 140.0).max(40.0), 22.0),
            amod.effect.label(),
            TextStyle::ui_bold(11.0, if amod.enabled { theme::active_theme().text_primary } else { theme::active_theme().text_muted }),
        );

        let mut ax = x + w - 24.0;
        if draw_icon_button(
            ui,
            text,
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
            text,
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
                text,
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
                text,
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
                [x + 8.0, y + 32.0],
                [x + w - 8.0, y + 32.0],
                1.0,
                theme::active_theme().border_subtle,
            );
            let mut py = y + 36.0;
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

    // Centered `+ Add modifier` button matching Effect tab
    let add_w = 132.0_f32.min(w);
    let add_r = UiRect::new(x + (w - add_w) * 0.5, y + 4.0, add_w, 28.0);
    hits.register("inspector:add_audio_modifier", add_r, 6);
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
        UiRect::new(
            start_x + ic_sz + 6.0,
            add_r.y,
            (add_r.x + add_r.w - (start_x + ic_sz + 6.0)).max(20.0),
            add_r.h,
        ),
        label,
        TextStyle::ui_bold(11.5, fg),
    );
    if add_hov && input.mouse_pressed {
        state.add_modifier_is_audio = true;
        state.show_add_modifier_menu = true;
        state.add_modifier_scroll_y = 0.0;
        state.modifier_search_edit.clear();
        state.modifier_category_filter = None;
        state.pending_modifier_search_focus = true;
    }

    y + 42.0
}

/// Standalone Audio / Text-to-Speech tab shown when no clip is selected and the
/// user triggered Voiceover / Text to Speech from the Audio track `+` menu or
/// clicked the Audio icon in the left panel.
pub(super) fn render_audio_tts_idle_tab(
    state: &mut EditorState,
    x: f32,
    y: f32,
    w: f32,
    scroll_view: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    let end_y = render_tts_voiceover_card(state, x, y, w, scroll_view, ui, text, hits, input);
    end_y + 12.0
}

/// Collapsible `Text to Speech` card (Gemini 3.8 TTS Voiceover) housed exclusively
/// in the Audio tab (removed from Media / Sequence).
fn render_tts_voiceover_card(
    state: &mut EditorState,
    x: f32,
    y: f32,
    w: f32,
    scroll_view: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    if state.pending_tts_focus {
        state.tts_card_collapsed = false;
        state.pending_tts_focus = false;
        input.focus("inspector:tts_script");
    }

    let card_top = y;
    let collapsed = state.tts_card_collapsed;
    let needs_key = !state.tts_key_status.configured;
    let has_target = state.pending_tts_target_track.is_some();
    let has_status = state.tts_status.is_some();
    let card_h = if collapsed {
        36.0
    } else {
        36.0
            + if needs_key { 56.0 } else { 0.0 }
            + if has_target { 24.0 } else { 0.0 }
            + 34.0
            + 34.0
            + if has_status { 22.0 } else { 0.0 }
            + 8.0
    };
    ui.push_rounded_rect(
        UiRect::new(x, card_top, w, card_h),
        theme::active_theme().bg_card,
        8.0,
        theme::active_theme().border_subtle,
        1.0,
    );

    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let hdr_hit = UiRect::new(x + 4.0, card_top + 3.0, w - 12.0, 30.0);
    hits.register("inspector:tts_card_toggle", hdr_hit, 6);
    draw_icon(
        ui,
        text,
        if collapsed {
            Icon::ChevronRight
        } else {
            Icon::ChevronDown
        },
        UiRect::new(x + 10.0, card_top + 11.0, 14.0, 14.0),
        theme::active_theme().text_secondary,
    );
    text.draw_label(
        ui,
        UiRect::new(x + 30.0, card_top + 6.0, (w - 46.0).max(40.0), 24.0),
        "Text to Speech",
        TextStyle::ui_bold(12.0, theme::active_theme().text_primary),
    );
    if in_scroll && hdr_hit.contains(input.mouse_pos[0], input.mouse_pos[1]) && input.mouse_pressed {
        state.tts_card_collapsed = !state.tts_card_collapsed;
    }

    if collapsed {
        return card_top + card_h;
    }

    let ix = x + 12.0;
    let iw = (w - 24.0).max(60.0);
    let mut cy = card_top + 38.0;

    if needs_key {
        let th = theme::active_theme();
        let warn_r = UiRect::new(ix, cy, iw, 48.0);
        ui.push_rounded_rect(
            warn_r,
            theme::with_alpha(th.status_warn, 0.12),
            6.0,
            theme::with_alpha(th.status_warn, 0.45),
            1.0,
        );
        ui.push_circle(warn_r.x + 10.0, warn_r.y + 12.0, 3.0, th.status_warn, [0.0; 4], 0.0);
        text.draw_label(
            ui,
            UiRect::new(warn_r.x + 18.0, warn_r.y + 4.0, (warn_r.w - 26.0).max(40.0), 16.0),
            "Gemini API key required for TTS",
            TextStyle::ui(10.5, th.status_warn),
        );
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "inspector:tts_set_api_key",
            UiRect::new(warn_r.x + 8.0, warn_r.y + 22.0, (warn_r.w - 16.0).max(60.0), 21.0),
            "Set API Key…",
            Some(Icon::Link),
            ButtonTone::AccentOutline,
            5.0,
            6,
        )
        .clicked
        {
            state.open_gemini_api_key_settings();
        }
        cy += 56.0;
    }

    if let Some((ref tid, playhead)) = state.pending_tts_target_track {
        let track_name = state
            .manifest
            .tracks
            .iter()
            .find(|t| t.id == *tid)
            .map(|t| t.name.as_str())
            .unwrap_or(tid.as_str());
        text.draw_label(
            ui,
            UiRect::new(ix, cy, iw, 18.0),
            &format!("Target: {track_name} @ {}", state.format_timecode(playhead)),
            TextStyle::mono(10.0, theme::active_theme().text_muted),
        );
        cy += 24.0;
    }

    let _ = draw_text_input(
        ui,
        text,
        hits,
        input,
        "inspector:tts_script",
        UiRect::new(ix, cy, iw, 28.0),
        &mut state.tts_script_edit,
        "Voiceover script…",
        false,
        state.time_sec,
        6,
    );
    cy += 34.0;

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
        UiRect::new(ix, cy, iw, 28.0),
        btn_label,
        Some(Icon::Mic),
        if state.tts_loading {
            ButtonTone::Active
        } else {
            ButtonTone::AccentOutline
        },
        theme::active_theme().radius_control,
        6,
    )
    .clicked
    {
        state.trigger_tts_voiceover();
    }
    cy += 34.0;

    if let Some(status) = &state.tts_status {
        let col = if status.starts_with("TTS error") {
            theme::active_theme().status_err
        } else {
            theme::active_theme().status_ok
        };
        text.draw_label(ui, UiRect::new(ix, cy, iw, 16.0), status, TextStyle::ui(10.5, col));
    }

    card_top + card_h
}
