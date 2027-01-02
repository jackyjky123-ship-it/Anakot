#![allow(clippy::too_many_arguments)]
//! Floating Inspector popovers (FPS, searchable Add Modifier, Blend Mode, Transitions, Easing).

use super::*;

/// Exact FPS dropdown trigger rect inside `insp_rect` when on idle Project tab.
pub fn fps_dropdown_trigger_rect(rect: UiRect) -> UiRect {
    let pad = 12.0;
    let x = rect.x + pad;
    let w = (rect.w - pad * 2.0).max(80.0);
    let y = rect.y + 10.0 + 30.0 + 10.0;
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
    if render_media_add_popover(state, insp_rect, win_rect, overlay, text, hits, input) {
        return true;
    }
    if render_fps_dropdown_popover(state, insp_rect, overlay, text, hits, input) {
        return true;
    }
    if render_add_modifier_popover(state, insp_rect, win_rect, overlay, text, hits, input) {
        return true;
    }
    if render_frame_rate_popover(state, insp_rect, win_rect, overlay, text, hits, input) {
        return true;
    }
    if render_repeat_mode_popover(state, insp_rect, win_rect, overlay, text, hits, input) {
        return true;
    }
    if render_stabilization_popover(state, insp_rect, win_rect, overlay, text, hits, input) {
        return true;
    }
    if render_upsampling_popover(state, insp_rect, win_rect, overlay, text, hits, input) {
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
    overlay.push_shadow(menu_rect, theme::active_theme().radius_control, 10.0, theme::hex_alpha(0x000000, 0.55));
    overlay.push_rounded_rect(menu_rect, theme::active_theme().bg_elevated, theme::active_theme().radius_control, theme::active_theme().border, 1.0);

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
                    theme::active_theme().accent_soft
                } else {
                    theme::active_theme().bg_input_hover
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
                    theme::active_theme().accent_hover
                } else {
                    theme::active_theme().text_primary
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
    overlay.push_shadow(pop_r, theme::active_theme().radius_control, 16.0, theme::hex_alpha(0x000000, 0.72));
    overlay.push_rounded_rect(pop_r, theme::active_theme().bg_panel, theme::active_theme().radius_control, theme::active_theme().border, 1.0);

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
        TextStyle::ui_bold(12.5, theme::active_theme().text_primary),
    );
    if draw_icon_button(
        overlay,
        text,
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
    // Capture Up/Down arrow navigation BEFORE draw_text_input consumes keys_pressed.
    let mut nav_delta: i32 = 0;
    let mut enter_pressed = false;
    input.keys_pressed.retain(|k| match k {
        anakot_ui::KeyAction::ArrowDown => {
            nav_delta += 1;
            false
        }
        anakot_ui::KeyAction::ArrowUp => {
            nav_delta -= 1;
            false
        }
        _ => true,
    });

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
    if search_res.submitted {
        enter_pressed = true;
    }
    if search_res.changed {
        state.add_modifier_scroll_y = 0.0;
        state.modifier_popover_selected_idx = 0;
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
                    || e.key.to_ascii_lowercase().contains(&query)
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
                    || e.key.to_ascii_lowercase().contains(&query)
                    || e.description.to_ascii_lowercase().contains(&query)
                    || e.category.label().to_ascii_lowercase().contains(&query);
                cat_ok && q_ok
            })
            .collect()
    };

    if entries.is_empty() {
        state.modifier_popover_selected_idx = 0;
    } else {
        let len = entries.len() as i32;
        let cur = (state.modifier_popover_selected_idx as i32).clamp(0, len - 1);
        let next_idx = (cur + nav_delta).clamp(0, len - 1) as usize;
        state.modifier_popover_selected_idx = next_idx;
        if nav_delta != 0 {
            let sel_top = next_idx as f32 * 40.0;
            let sel_bot = sel_top + 38.0;
            if sel_top < state.add_modifier_scroll_y {
                state.add_modifier_scroll_y = sel_top;
            } else if sel_bot > state.add_modifier_scroll_y + list_r.h {
                state.add_modifier_scroll_y = (sel_bot - list_r.h + 4.0).max(0.0);
            }
        }
    }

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
    let mut picked_key: Option<&'static str> = if enter_pressed {
        entries
            .get(state.modifier_popover_selected_idx)
            .map(|e| e.key)
    } else {
        None
    };
    let pointer_in_list = list_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    for (idx, entry) in entries.iter().enumerate() {
        let row_r = UiRect::new(list_r.x, ly, row_w, 38.0);
        if row_r.y + row_r.h > list_r.y && row_r.y < list_r.y + list_r.h {
            let visible_hit = row_r.intersect(list_r);
            hits.register(format!("popover:add_mod_item:{}", entry.key), visible_hit, 48);
            let hov = pointer_in_list && visible_hit.contains(input.mouse_pos[0], input.mouse_pos[1]);
            let kb_sel = idx == state.modifier_popover_selected_idx;
            ui_fill_popover_row(overlay, row_r, hov || kb_sel);
            if kb_sel {
                overlay.push_rounded_rect(
                    UiRect::new(row_r.x, row_r.y + 6.0, 2.5, row_r.h - 12.0),
                    theme::active_theme().accent,
                    1.2,
                    [0.0; 4],
                    0.0,
                );
            }
            text.draw_label(
                overlay,
                UiRect::new(row_r.x + 8.0, row_r.y + 3.0, (row_r.w - 78.0).max(40.0), 17.0),
                entry.label,
                TextStyle::ui_bold(11.5, theme::active_theme().text_primary),
            );
            text.draw_label(
                overlay,
                UiRect::new(row_r.x + row_r.w - 72.0, row_r.y + 3.0, 66.0, 17.0),
                entry.category.label(),
                TextStyle::ui(9.5, theme::active_theme().text_muted).with_align(TextAlign::Right),
            );
            text.draw_label(
                overlay,
                UiRect::new(row_r.x + 8.0, row_r.y + 19.0, (row_r.w - 16.0).max(40.0), 15.0),
                entry.description,
                TextStyle::ui(10.0, theme::active_theme().text_secondary),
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
            TextStyle::ui(11.5, theme::active_theme().text_muted).with_align(TextAlign::Center),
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
    overlay.push_shadow(pr, theme::active_theme().radius_control, 12.0, theme::hex_alpha(0x000000, 0.65));
    overlay.push_rounded_rect(pr, theme::active_theme().bg_panel, theme::active_theme().radius_control, theme::active_theme().border, 1.0);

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
                    theme::active_theme().accent_soft
                } else {
                    theme::active_theme().bg_input_hover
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
                    theme::active_theme().accent_hover
                } else {
                    theme::active_theme().text_primary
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
    overlay.push_shadow(pr, theme::active_theme().radius_control, 14.0, theme::hex_alpha(0x000000, 0.7));
    overlay.push_rounded_rect(pr, theme::active_theme().bg_panel, theme::active_theme().radius_control, theme::active_theme().border, 1.0);

    let title = match placement {
        TransitionPlacement::Intro => "Intro Transition Preset (29)",
        TransitionPlacement::Outro => "Outro Transition Preset (29)",
        TransitionPlacement::Cut => "Cut Transition Preset",
    };
    text.draw_label(
        overlay,
        UiRect::new(pr.x + 12.0, pr.y + 8.0, pr.w - 40.0, 22.0),
        title,
        TextStyle::ui_bold(12.0, theme::active_theme().text_primary),
    );
    if draw_icon_button(
        overlay,
        text,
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
                    theme::active_theme().accent_soft
                } else {
                    theme::active_theme().bg_input_hover
                },
                5.0,
                if is_cur { theme::active_theme().accent } else { [0.0; 4] },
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
                    theme::active_theme().accent_hover
                } else {
                    theme::active_theme().text_primary
                },
            ),
        );
        if hov && input.mouse_pressed {
            picked = Some(preset);
        }
    }

    if let Some(preset) = picked {
        let default_dur = if clip.kind == TrackKind::Audio {
            state.default_audio_crossfade_sec()
        } else {
            0.45
        };
        let mut updated = tr;
        match placement {
            TransitionPlacement::Outro => {
                updated.outro = preset;
                if preset != TransitionPreset::None && updated.outro_duration < 0.05 {
                    updated.outro_duration = default_dur;
                }
                if updated.linked {
                    updated.intro = updated.outro;
                    updated.intro_duration = updated.outro_duration;
                }
            }
            _ => {
                updated.intro = preset;
                if preset != TransitionPreset::None && updated.intro_duration < 0.05 {
                    updated.intro_duration = default_dur;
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
    overlay.push_shadow(pr, theme::active_theme().radius_control, 12.0, theme::hex_alpha(0x000000, 0.65));
    overlay.push_rounded_rect(pr, theme::active_theme().bg_panel, theme::active_theme().radius_control, theme::active_theme().border, 1.0);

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
                    theme::active_theme().accent_soft
                } else {
                    theme::active_theme().bg_input_hover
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
                    theme::active_theme().accent_hover
                } else {
                    theme::active_theme().text_primary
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

fn render_media_add_popover(
    state: &mut EditorState,
    insp_rect: UiRect,
    win_rect: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> bool {
    if !state.show_media_add_menu
        || state.primary_selected_clip().is_some()
        || state.selected_track_id.is_some()
        || state.idle_tab != InspectorIdleTab::MediaBin
    {
        state.show_media_add_menu = false;
        return false;
    }

    let anchor = state
        .media_add_anchor
        .unwrap_or_else(|| UiRect::new(insp_rect.x + insp_rect.w - 38.0, insp_rect.y + 10.0, 26.0, 26.0));
    if input.mouse_pressed && anchor.contains(input.mouse_pos[0], input.mouse_pos[1]) {
        state.show_media_add_menu = false;
        return true;
    }

    let pw = 186.0;
    let row_h = 28.0;
    let ph = 4.0 * row_h + 10.0;
    let px = (anchor.x + anchor.w - pw).clamp(win_rect.x + 8.0, (win_rect.x + win_rect.w - pw - 8.0).max(8.0));
    let py = (anchor.y + anchor.h + 4.0).min((win_rect.y + win_rect.h - ph - 8.0).max(8.0));
    let pr = UiRect::new(px, py, pw, ph);

    hits.register("popover:media_add_menu", pr, 48);
    anakot_ui::draw_popover_frame(overlay, pr);

    let rows: [(&str, &str, Icon); 4] = [
        ("inspector:media_add_sequence", "New Sequence", Icon::VisualLayer),
        ("inspector:media_import_btn", "Import Files…", Icon::Video),
        ("inspector:media_import_folder_btn", "Import Folder…", Icon::FolderPlus),
        ("inspector:media_add_folder", "New Folder", Icon::Folder),
    ];

    let mut ry = pr.y + 5.0;
    for (idx, &(id, label, icon)) in rows.iter().enumerate() {
        let rr = UiRect::new(pr.x + 5.0, ry, pr.w - 10.0, row_h);
        if anakot_ui::draw_popover_row(overlay, text, hits, input, id, rr, label, Some(icon), None, false, 50)
            .clicked
        {
            state.show_media_add_menu = false;
            match idx {
                0 => {
                    state.create_new_sequence();
                }
                1 => {
                    state.open_file_dialog(FileDialogTarget::ImportMediaFiles);
                }
                2 => {
                    state.open_file_dialog(FileDialogTarget::ImportMediaFolder);
                }
                _ => {
                    state.creating_media_folder = true;
                    state.new_folder_name_edit.clear();
                    input.focus("inspector:new_folder_input");
                }
            }
            return true;
        }
        ry += row_h;
    }

    if input.mouse_pressed {
        state.show_media_add_menu = false;
        return true;
    }
    false
}

fn render_frame_rate_popover(
    state: &mut EditorState,
    insp_rect: UiRect,
    win_rect: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> bool {
    if !state.show_frame_rate_menu || state.primary_selected_clip().is_none() {
        state.show_frame_rate_menu = false;
        return false;
    }
    let options: [(Option<f64>, &str); 4] = [
        (None, "Native"),
        (Some(24.0), "24 fps"),
        (Some(30.0), "30 fps"),
        (Some(60.0), "60 fps"),
    ];
    let pw = 160.0;
    let ph = options.len() as f32 * 26.0 + 10.0;
    let px = (insp_rect.x + insp_rect.w + 6.0).min(win_rect.w - pw - 12.0);
    let py = (insp_rect.y + 120.0).min(win_rect.h - ph - 16.0).max(48.0);
    let pr = UiRect::new(px, py, pw, ph);

    hits.register("popover:frame_rate", pr, 45);
    anakot_ui::draw_popover_frame(overlay, pr);

    let cur = state.primary_selected_clip().and_then(|c| c.frame_rate);
    let mut picked = None;
    for (idx, &(fps_opt, label)) in options.iter().enumerate() {
        let rr = UiRect::new(pr.x + 5.0, pr.y + 5.0 + idx as f32 * 26.0, pr.w - 10.0, 24.0);
        let is_cur = match (cur, fps_opt) {
            (None, None) => true,
            (Some(a), Some(b)) => (a - b).abs() < 0.5,
            _ => false,
        };
        if anakot_ui::draw_popover_row(
            overlay,
            text,
            hits,
            input,
            &format!("popover:frame_rate:{idx}"),
            rr,
            label,
            None,
            None,
            is_cur,
            48,
        )
        .clicked
        {
            picked = Some(fps_opt);
        }
    }
    if let Some(fps_opt) = picked {
        if let Some(cid) = state.selected_clip_ids.first().cloned() {
            let mut next = state.manifest.clone();
            if let Some(c) = next.clips.iter_mut().find(|c| c.id == cid) {
                c.frame_rate = fps_opt;
            }
            state.commit_manifest(next);
        }
        state.show_frame_rate_menu = false;
        return true;
    }
    if input.mouse_pressed {
        state.show_frame_rate_menu = false;
        return true;
    }
    false
}

fn render_repeat_mode_popover(
    state: &mut EditorState,
    insp_rect: UiRect,
    win_rect: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> bool {
    if !state.show_repeat_menu || state.primary_selected_clip().is_none() {
        state.show_repeat_menu = false;
        return false;
    }
    let options = anakot_core::ClipRepeatMode::ALL;
    let pw = 160.0;
    let ph = options.len() as f32 * 26.0 + 10.0;
    let px = (insp_rect.x + insp_rect.w + 6.0).min(win_rect.w - pw - 12.0);
    let py = (insp_rect.y + 152.0).min(win_rect.h - ph - 16.0).max(48.0);
    let pr = UiRect::new(px, py, pw, ph);

    hits.register("popover:repeat_mode", pr, 45);
    anakot_ui::draw_popover_frame(overlay, pr);

    let cur = state
        .primary_selected_clip()
        .and_then(|c| c.repeat_mode)
        .unwrap_or_default();
    let mut picked = None;
    for (idx, &mode) in options.iter().enumerate() {
        let rr = UiRect::new(pr.x + 5.0, pr.y + 5.0 + idx as f32 * 26.0, pr.w - 10.0, 24.0);
        if anakot_ui::draw_popover_row(
            overlay,
            text,
            hits,
            input,
            &format!("popover:repeat_mode:{idx}"),
            rr,
            mode.label(),
            None,
            None,
            mode == cur,
            48,
        )
        .clicked
        {
            picked = Some(mode);
        }
    }
    if let Some(mode) = picked {
        if let Some(cid) = state.selected_clip_ids.first().cloned() {
            let mut next = state.manifest.clone();
            if let Some(c) = next.clips.iter_mut().find(|c| c.id == cid) {
                c.repeat_mode = Some(mode);
            }
            state.commit_manifest(next);
        }
        state.show_repeat_menu = false;
        return true;
    }
    if input.mouse_pressed {
        state.show_repeat_menu = false;
        return true;
    }
    false
}

fn render_stabilization_popover(
    state: &mut EditorState,
    insp_rect: UiRect,
    win_rect: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> bool {
    if !state.show_stabilization_menu || state.primary_selected_clip().is_none() {
        state.show_stabilization_menu = false;
        return false;
    }
    let options = anakot_core::ClipStabilizationMethod::ALL;
    let pw = 176.0;
    let ph = options.len() as f32 * 26.0 + 10.0;
    let px = (insp_rect.x + insp_rect.w + 6.0).min(win_rect.w - pw - 12.0);
    let py = (insp_rect.y + 210.0).min(win_rect.h - ph - 16.0).max(48.0);
    let pr = UiRect::new(px, py, pw, ph);

    hits.register("popover:stabilization", pr, 45);
    anakot_ui::draw_popover_frame(overlay, pr);

    let cur = state
        .primary_selected_clip()
        .and_then(|c| c.stabilization)
        .unwrap_or_default();
    let mut picked = None;
    for (idx, &method) in options.iter().enumerate() {
        let rr = UiRect::new(pr.x + 5.0, pr.y + 5.0 + idx as f32 * 26.0, pr.w - 10.0, 24.0);
        if anakot_ui::draw_popover_row(
            overlay,
            text,
            hits,
            input,
            &format!("popover:stabilization:{idx}"),
            rr,
            method.label(),
            None,
            None,
            method == cur,
            48,
        )
        .clicked
        {
            picked = Some(method);
        }
    }
    if let Some(method) = picked {
        if let Some(cid) = state.selected_clip_ids.first().cloned() {
            let mut next = state.manifest.clone();
            if let Some(c) = next.clips.iter_mut().find(|c| c.id == cid) {
                c.stabilization = Some(method);
            }
            state.commit_manifest(next);
        }
        state.show_stabilization_menu = false;
        return true;
    }
    if input.mouse_pressed {
        state.show_stabilization_menu = false;
        return true;
    }
    false
}

fn render_upsampling_popover(
    state: &mut EditorState,
    insp_rect: UiRect,
    win_rect: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> bool {
    if !state.show_upsampling_menu || state.primary_selected_clip().is_none() {
        state.show_upsampling_menu = false;
        return false;
    }
    let options = anakot_core::StripFilter::ALL;
    let pw = 160.0;
    let ph = options.len() as f32 * 26.0 + 10.0;
    let px = (insp_rect.x + insp_rect.w + 6.0).min(win_rect.w - pw - 12.0);
    let py = (insp_rect.y + 260.0).min(win_rect.h - ph - 16.0).max(48.0);
    let pr = UiRect::new(px, py, pw, ph);

    hits.register("popover:upsampling", pr, 45);
    anakot_ui::draw_popover_frame(overlay, pr);

    let cur = state
        .primary_selected_clip()
        .and_then(|c| c.filter)
        .unwrap_or(anakot_core::StripFilter::Bicubic);
    let mut picked = None;
    for (idx, &filter) in options.iter().enumerate() {
        let rr = UiRect::new(pr.x + 5.0, pr.y + 5.0 + idx as f32 * 26.0, pr.w - 10.0, 24.0);
        if anakot_ui::draw_popover_row(
            overlay,
            text,
            hits,
            input,
            &format!("popover:upsampling:{idx}"),
            rr,
            filter.label(),
            None,
            None,
            filter == cur,
            48,
        )
        .clicked
        {
            picked = Some(filter);
        }
    }
    if let Some(filter) = picked {
        if let Some(cid) = state.selected_clip_ids.first().cloned() {
            let mut next = state.manifest.clone();
            if let Some(c) = next.clips.iter_mut().find(|c| c.id == cid) {
                c.filter = Some(filter);
            }
            state.commit_manifest(next);
        }
        state.show_upsampling_menu = false;
        return true;
    }
    if input.mouse_pressed {
        state.show_upsampling_menu = false;
        return true;
    }
    false
}

fn ui_fill_popover_row(overlay: &mut UiBatchRenderer, row: UiRect, hov: bool) {
    overlay.push_rounded_rect(
        row,
        if hov { theme::active_theme().bg_input_hover } else { theme::active_theme().bg_card },
        6.0,
        if hov { theme::active_theme().accent } else { theme::active_theme().border_subtle },
        1.0,
    );
}

