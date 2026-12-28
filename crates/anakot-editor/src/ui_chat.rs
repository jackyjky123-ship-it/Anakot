//! Right Native AI Co-Editor Panel implementing all 4 non-negotiable Wave 1 guarantees:
//! 1. Provider/Model selector (`Claude Code`, `Codex`, `Antigravity`, `OpenCode`).
//! 2. Auto-expanded Live Process Card during streaming (elapsed timer, phase pill,
//!    Thinking/Tool/File rows, collapsible Live Code/Manifest Preview, clickable
//!    File & Scene Landed jump chips).
//! 3. Non-blocking Hybrid Chat: instant inline telemetry cards for check-ins
//!    ("you done?", "status?") + visible Queued Follow-ups strip with `×` remove
//!    and one-click `Steer Now` interrupt-and-redirect.
//! 4. Always-unlocked Hybrid Composer (never disabled while AI is working).

use crate::chat::{format_mm_ss, ChatEntry, LandedSceneChip};
use crate::state::EditorState;
use anakot_agents::{display_name, PROVIDER_ORDER};
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme::{
    self, ACCENT_CRIMSON, ACCENT_CRIMSON_BRIGHT, ACCENT_CRIMSON_SOFT, BG_CANVAS, BG_CARD,
    BG_ELEVATED, BG_INPUT, BG_INPUT_HOVER, BG_PANEL, BORDER, BORDER_FOCUS, BORDER_SUBTLE,
    RADIUS_CARD, RADIUS_CLIP, RADIUS_CONTROL, RADIUS_PILL, STATUS_ERR, STATUS_OK, TEXT_MUTED,
    TEXT_ON_ACCENT, TEXT_PRIMARY, TEXT_SECONDARY, TRACK_CAPTION,
};
use anakot_ui::{
    draw_badge, draw_icon, draw_icon_button, draw_text_button, ButtonTone, HitMap, Icon,
    InputState, TextRenderer, TextStyle,
};

/// Compute the exact Provider and Model selector button rects from the AI panel rect.
pub fn dropdown_trigger_rects(rect: UiRect) -> (UiRect, UiRect, f32) {
    let pad = 10.0;
    let ix = rect.x + pad;
    let iw = (rect.w - pad * 2.0).max(120.0);
    let sel_y = rect.y + 8.0 + 28.0;
    let prov_w = (iw * 0.44).clamp(90.0, 145.0);
    let prov_r = UiRect::new(ix, sel_y, prov_w, 26.0);
    let model_r = UiRect::new(ix + prov_w + 6.0, sel_y, (iw - prov_w - 6.0).max(80.0), 26.0);
    (prov_r, model_r, iw)
}

/// Render and handle floating Provider / Model dropdown popovers on `overlay`
/// BEFORE underlying studio panels handle pointer input (preventing click-through
/// and dismissing cleanly on outside clicks). Returns `true` if a pointer press was consumed.
pub fn render_chat_dropdown_popovers(
    state: &mut EditorState,
    rect: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> bool {
    if !state.chat.show_provider_menu && !state.chat.show_model_menu {
        return false;
    }
    let (prov_r, model_r, iw) = dropdown_trigger_rects(rect);
    let mut consumed = false;

    if state.chat.show_provider_menu {
        let menu_h = PROVIDER_ORDER.len() as f32 * 28.0 + 8.0;
        let menu_r = UiRect::new(
            prov_r.x,
            prov_r.y + prov_r.h + 4.0,
            (prov_r.w + 32.0).min(iw),
            menu_h,
        );
        overlay.push_shadow(menu_r, RADIUS_CONTROL, 10.0, theme::hex_alpha(0x000000, 0.6));
        overlay.push_rounded_rect(menu_r, BG_ELEVATED, RADIUS_CONTROL, BORDER, 1.0);

        for (idx, &pid) in PROVIDER_ORDER.iter().enumerate() {
            let opt = UiRect::new(
                menu_r.x + 4.0,
                menu_r.y + 4.0 + idx as f32 * 28.0,
                menu_r.w - 8.0,
                26.0,
            );
            hits.register(format!("chat:prov_opt:{idx}"), opt, 50);
            let hov = opt.contains(input.mouse_pos[0], input.mouse_pos[1]);
            let cur = state.chat.selected_provider == pid;
            if hov || cur {
                overlay.push_rounded_rect(
                    opt,
                    if cur { ACCENT_CRIMSON_SOFT } else { BG_INPUT_HOVER },
                    6.0,
                    [0.0; 4],
                    0.0,
                );
            }
            let avail = state
                .chat
                .providers
                .iter()
                .find(|p| p.id == pid)
                .is_some_and(|p| p.available);
            overlay.push_circle(
                opt.x + 10.0,
                opt.y + opt.h * 0.5,
                3.0,
                if avail { STATUS_OK } else { TEXT_MUTED },
                [0.0; 4],
                0.0,
            );
            text.draw_label(
                overlay,
                UiRect::new(opt.x + 18.0, opt.y, opt.w - 22.0, opt.h),
                display_name(pid),
                TextStyle::ui(11.5, if cur { ACCENT_CRIMSON_BRIGHT } else { TEXT_PRIMARY }),
            );
            if hov && input.mouse_pressed {
                state.chat.select_provider(pid);
                consumed = true;
            }
        }

        if input.mouse_pressed && !consumed {
            // Clicking outside (or re-clicking the provider toggle) dismisses the dropdown.
            state.chat.show_provider_menu = false;
            if !model_r.contains(input.mouse_pos[0], input.mouse_pos[1]) {
                consumed = true;
            }
        }
    } else if state.chat.show_model_menu && !state.chat.models.is_empty() {
        let count = state.chat.models.len().min(6);
        let menu_h = count as f32 * 28.0 + 8.0;
        let menu_r = UiRect::new(model_r.x, model_r.y + model_r.h + 4.0, model_r.w, menu_h);
        overlay.push_shadow(menu_r, RADIUS_CONTROL, 10.0, theme::hex_alpha(0x000000, 0.6));
        overlay.push_rounded_rect(menu_r, BG_ELEVATED, RADIUS_CONTROL, BORDER, 1.0);
        let models_clone = state.chat.models.clone();
        for (idx, m) in models_clone.iter().take(count).enumerate() {
            let opt = UiRect::new(
                menu_r.x + 4.0,
                menu_r.y + 4.0 + idx as f32 * 28.0,
                menu_r.w - 8.0,
                26.0,
            );
            hits.register(format!("chat:model_opt:{idx}"), opt, 50);
            let hov = opt.contains(input.mouse_pos[0], input.mouse_pos[1]);
            let cur = state.chat.selected_model_idx == idx;
            if hov || cur {
                overlay.push_rounded_rect(
                    opt,
                    if cur { ACCENT_CRIMSON_SOFT } else { BG_INPUT_HOVER },
                    6.0,
                    [0.0; 4],
                    0.0,
                );
            }
            text.draw_label(
                overlay,
                UiRect::new(opt.x + 8.0, opt.y, opt.w - 14.0, opt.h),
                &m.label,
                TextStyle::ui(11.5, if cur { ACCENT_CRIMSON_BRIGHT } else { TEXT_PRIMARY }),
            );
            if hov && input.mouse_pressed {
                state.chat.selected_model_idx = idx;
                state.chat.show_model_menu = false;
                consumed = true;
            }
        }

        if input.mouse_pressed && !consumed {
            state.chat.show_model_menu = false;
            if !prov_r.contains(input.mouse_pos[0], input.mouse_pos[1]) {
                consumed = true;
            }
        }
    }

    consumed
}

#[allow(clippy::too_many_arguments)]
pub fn render_ai_panel(
    state: &mut EditorState,
    rect: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    ui.push_rect(rect, BG_PANEL);
    ui.push_line([rect.x + 0.5, rect.y], [rect.x + 0.5, rect.y + rect.h], 1.0, BORDER_SUBTLE);

    let pad = 10.0;
    let ix = rect.x + pad;
    let iw = (rect.w - pad * 2.0).max(120.0);

    // -----------------------------------------------------------------------
    // 1. Top AI Header + Provider / Model selectors
    // -----------------------------------------------------------------------
    let hdr_y = rect.y + 8.0;
    draw_icon(
        ui,
        Icon::Sparkles,
        UiRect::new(ix, hdr_y + 4.0, 14.0, 14.0),
        ACCENT_CRIMSON_BRIGHT,
    );
    text.draw_label(
        ui,
        UiRect::new(ix + 19.0, hdr_y, 110.0, 22.0),
        "AI Co-Editor",
        TextStyle::ui_bold(12.5, TEXT_PRIMARY),
    );

    if state.chat.is_working() {
        let stop_r = UiRect::new(ix + iw - 54.0, hdr_y + 1.0, 54.0, 22.0);
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "chat:stop_run",
            stop_r,
            "Stop",
            None,
            ButtonTone::CrimsonOutline,
            RADIUS_CLIP,
            10,
        )
        .clicked
        {
            state.chat.stop_active_run();
        }
    }

    let sel_y = hdr_y + 28.0;
    let prov_w = (iw * 0.44).clamp(90.0, 145.0);
    let prov_r = UiRect::new(ix, sel_y, prov_w, 26.0);
    let model_r = UiRect::new(ix + prov_w + 6.0, sel_y, (iw - prov_w - 6.0).max(80.0), 26.0);

    // Provider selector pill
    hits.register("chat:provider_btn", prov_r, 10);
    let prov_hov = prov_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    ui.push_rounded_rect(
        prov_r,
        if prov_hov || state.chat.show_provider_menu {
            BG_INPUT_HOVER
        } else {
            BG_INPUT
        },
        RADIUS_CONTROL,
        if state.chat.show_provider_menu {
            ACCENT_CRIMSON
        } else {
            BORDER_SUBTLE
        },
        1.0,
    );
    let prov_avail = state
        .chat
        .providers
        .iter()
        .find(|p| p.id == state.chat.selected_provider)
        .is_some_and(|p| p.available);
    ui.push_circle(
        prov_r.x + 10.0,
        prov_r.y + prov_r.h * 0.5,
        3.2,
        if prov_avail { STATUS_OK } else { TEXT_MUTED },
        [0.0; 4],
        0.0,
    );
    text.draw_label(
        ui,
        UiRect::new(prov_r.x + 18.0, prov_r.y, prov_r.w - 34.0, prov_r.h),
        display_name(state.chat.selected_provider),
        TextStyle::ui(11.5, TEXT_PRIMARY),
    );
    draw_icon(
        ui,
        Icon::ChevronDown,
        UiRect::new(prov_r.x + prov_r.w - 18.0, prov_r.y + 7.0, 12.0, 12.0),
        TEXT_SECONDARY,
    );
    if prov_hov && input.mouse_pressed {
        state.chat.show_provider_menu = !state.chat.show_provider_menu;
        state.chat.show_model_menu = false;
    }

    // Model selector pill
    hits.register("chat:model_btn", model_r, 10);
    let mod_hov = model_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    ui.push_rounded_rect(
        model_r,
        if mod_hov || state.chat.show_model_menu {
            BG_INPUT_HOVER
        } else {
            BG_INPUT
        },
        RADIUS_CONTROL,
        if state.chat.show_model_menu {
            ACCENT_CRIMSON
        } else {
            BORDER_SUBTLE
        },
        1.0,
    );
    let model_label = state.chat.selected_model_label();
    text.draw_label(
        ui,
        UiRect::new(model_r.x + 9.0, model_r.y, model_r.w - 25.0, model_r.h),
        &model_label,
        TextStyle::ui(11.5, TEXT_SECONDARY),
    );
    draw_icon(
        ui,
        Icon::ChevronDown,
        UiRect::new(model_r.x + model_r.w - 18.0, model_r.y + 7.0, 12.0, 12.0),
        TEXT_SECONDARY,
    );
    if mod_hov && input.mouse_pressed {
        state.chat.show_model_menu = !state.chat.show_model_menu;
        state.chat.show_provider_menu = false;
    }

    let top_divider_y = sel_y + 34.0;
    ui.push_line([rect.x, top_divider_y], [rect.x + rect.w, top_divider_y], 1.0, BORDER_SUBTLE);

    // -----------------------------------------------------------------------
    // 2. Bottom Area: Queued Follow-ups strip + Always-Unlocked Composer
    // -----------------------------------------------------------------------
    let queued = state.chat.queued_prompts();
    let queue_h = if queued.is_empty() {
        0.0
    } else {
        22.0 + (queued.len().min(3) as f32) * 32.0 + 8.0
    };
    let composer_h = 68.0;
    let selected_chip_h = if state.stage_selected_object.is_some() {
        28.0
    } else {
        0.0
    };
    let bottom_h = queue_h + selected_chip_h + composer_h + 14.0;
    let transcript_top = top_divider_y + 6.0;
    let transcript_bottom = (rect.y + rect.h - bottom_h).max(transcript_top + 40.0);
    let transcript_rect = UiRect::new(
        ix,
        transcript_top,
        iw,
        (transcript_bottom - transcript_top).max(20.0),
    );

    // Handle mouse wheel scroll inside transcript
    if transcript_rect.contains(input.mouse_pos[0], input.mouse_pos[1])
        && input.wheel_delta[1].abs() > 0.01
    {
        state.chat.scroll_y = (state.chat.scroll_y - input.wheel_delta[1] * 28.0).max(0.0);
        state.chat.auto_scroll_bottom = false;
    }

    // -----------------------------------------------------------------------
    // 3. Scrollable Transcript + Auto-Expanded Live Process Card
    // -----------------------------------------------------------------------
    let mut jump_request: Option<(f64, String)> = None;
    let mut toggle_code_preview = false;

    ui.push_clip(transcript_rect);
    let mut cursor_y = transcript_rect.y - state.chat.scroll_y;
    let card_gap = 8.0;

    let messages_snapshot = state.chat.messages.clone();
    for (msg_idx, entry) in messages_snapshot.iter().enumerate() {
        match entry {
            ChatEntry::User { text: body, timestamp } => {
                let text_h = text.measure_wrapped_height(body, iw - 22.0, TextStyle::ui(12.0, TEXT_PRIMARY));
                let card_h = text_h + 24.0;
                let card = UiRect::new(ix + 14.0, cursor_y, iw - 14.0, card_h);
                if card.y + card.h >= transcript_rect.y + 2.0 && card.y <= transcript_rect.y + transcript_rect.h - 2.0 {
                    ui.push_rounded_rect(card, BG_ELEVATED, RADIUS_CARD, BORDER, 1.0);
                    let hdr = UiRect::new(card.x + 10.0, card.y + 4.0, card.w - 20.0, 14.0)
                        .intersect(transcript_rect);
                    if hdr.h > 2.0 {
                        text.draw_label(
                            ui,
                            hdr,
                            &format!("You · {timestamp}"),
                            TextStyle::ui(10.0, TEXT_MUTED),
                        );
                    }
                    let body_r = UiRect::new(card.x + 10.0, card.y + 18.0, card.w - 20.0, text_h + 4.0)
                        .intersect(transcript_rect);
                    if body_r.h > 2.0 {
                        text.draw_wrapped(ui, body_r, body, TextStyle::ui(12.0, TEXT_PRIMARY));
                    }
                }
                cursor_y += card_h + card_gap;
            }
            ChatEntry::InstantTelemetry { text: body, timestamp } => {
                let text_h = text.measure_wrapped_height(body, iw - 24.0, TextStyle::ui(11.5, TEXT_PRIMARY));
                let card_h = text_h + 26.0;
                let card = UiRect::new(ix, cursor_y, iw, card_h);
                if card.y + card.h >= transcript_rect.y + 2.0 && card.y <= transcript_rect.y + transcript_rect.h - 2.0 {
                    ui.push_rounded_rect(
                        card,
                        theme::hex_alpha(0xe0315a, 0.12),
                        RADIUS_CARD,
                        ACCENT_CRIMSON,
                        1.0,
                    );
                    let hdr = UiRect::new(card.x + 10.0, card.y + 5.0, card.w - 20.0, 14.0)
                        .intersect(transcript_rect);
                    if hdr.h > 2.0 {
                        text.draw_label(
                            ui,
                            hdr,
                            &format!("Instant Telemetry · {timestamp} (worker uninterrupted)"),
                            TextStyle::ui_bold(10.0, ACCENT_CRIMSON_BRIGHT),
                        );
                    }
                    let body_r = UiRect::new(card.x + 10.0, card.y + 20.0, card.w - 20.0, text_h + 4.0)
                        .intersect(transcript_rect);
                    if body_r.h > 2.0 {
                        text.draw_wrapped(ui, body_r, body, TextStyle::ui(11.5, TEXT_PRIMARY));
                    }
                }
                cursor_y += card_h + card_gap;
            }
            ChatEntry::Assistant {
                provider_id,
                text: body,
                phase_summary,
                edited_files,
                landed_scenes,
                error,
                timestamp,
            } => {
                let body_h = if body.is_empty() {
                    0.0
                } else {
                    text.measure_wrapped_height(body, iw - 20.0, TextStyle::ui(12.0, TEXT_PRIMARY))
                };
                let err_h = error
                    .as_ref()
                    .map(|e| text.measure_wrapped_height(e, iw - 28.0, TextStyle::ui(11.5, STATUS_ERR)) + 12.0)
                    .unwrap_or(0.0);
                let chips_rows = if edited_files.is_empty() && landed_scenes.is_empty() {
                    0.0
                } else {
                    (edited_files.len() + landed_scenes.len()).min(4) as f32 * 24.0 + 6.0
                };
                let card_h = 24.0 + body_h + err_h + chips_rows + 10.0;
                let card = UiRect::new(ix, cursor_y, iw, card_h);

                if card.y + card.h >= transcript_rect.y && card.y <= transcript_rect.y + transcript_rect.h {
                    ui.push_rounded_rect(card, BG_CARD, RADIUS_CARD, BORDER_SUBTLE, 1.0);
                    let mut cy = card.y + 6.0;
                    text.draw_label(
                        ui,
                        UiRect::new(card.x + 10.0, cy, card.w - 90.0, 16.0),
                        &format!("{} · {timestamp}", display_name(*provider_id)),
                        TextStyle::ui_bold(10.5, TEXT_SECONDARY),
                    );
                    if let Some(summary) = phase_summary {
                        draw_badge(
                            ui,
                            text,
                            UiRect::new(card.x + card.w - 92.0, cy - 1.0, 84.0, 17.0),
                            summary,
                            BG_ELEVATED,
                            BORDER_SUBTLE,
                            TEXT_MUTED,
                        );
                    }
                    cy += 20.0;

                    if !body.is_empty() {
                        text.draw_wrapped(
                            ui,
                            UiRect::new(card.x + 10.0, cy, card.w - 20.0, body_h + 4.0),
                            body,
                            TextStyle::ui(12.0, TEXT_PRIMARY),
                        );
                        cy += body_h + 4.0;
                    }

                    if let Some(err) = error {
                        let er = UiRect::new(card.x + 10.0, cy, card.w - 20.0, err_h);
                        ui.push_rounded_rect(
                            er,
                            theme::hex_alpha(0xf2556b, 0.14),
                            RADIUS_CLIP,
                            STATUS_ERR,
                            1.0,
                        );
                        text.draw_wrapped(
                            ui,
                            UiRect::new(er.x + 6.0, er.y + 5.0, er.w - 12.0, er.h - 8.0),
                            err,
                            TextStyle::ui(11.5, STATUS_ERR),
                        );
                        cy += err_h + 4.0;
                    }

                    for (ci, chip) in landed_scenes.iter().take(3).enumerate() {
                        if let Some(req) = render_scene_chip(
                            ui,
                            text,
                            hits,
                            input,
                            &format!("chat:msg{msg_idx}:scene:{ci}"),
                            UiRect::new(card.x + 10.0, cy, card.w - 20.0, 21.0),
                            chip,
                        ) {
                            jump_request = Some(req);
                        }
                        cy += 24.0;
                    }
                    for file in edited_files.iter().take(2) {
                        let fr = UiRect::new(card.x + 10.0, cy, card.w - 20.0, 20.0);
                        ui.push_rounded_rect(fr, BG_ELEVATED, 5.0, BORDER_SUBTLE, 1.0);
                        text.draw_label(
                            ui,
                            UiRect::new(fr.x + 8.0, fr.y, fr.w - 16.0, fr.h),
                            &format!("Edited · {file}"),
                            TextStyle::mono(10.5, TRACK_CAPTION),
                        );
                        cy += 23.0;
                    }
                }
                cursor_y += card_h + card_gap;
            }
        }
    }

    // Auto-expanded Live Process Card when AI run is active!
    if let Some(run) = state.chat.active_run.clone() {
        let elapsed = run.formatted_elapsed();
        let thinking_count = run.thinking_notes.len().min(2);
        let tools_count = run.tool_steps.len().min(3);
        let code_box_h = if let Some(ref code) = run.live_code_preview {
            if run.code_preview_expanded {
                let preview_slice: String = code.lines().take(4).collect::<Vec<_>>().join("\n");
                let text_h = text.measure_wrapped_height(
                    &preview_slice,
                    iw - 36.0,
                    TextStyle::mono(10.5, TEXT_PRIMARY),
                );
                // Add +14px vertical padding so the last line is never clipped.
                (text_h + 14.0).clamp(42.0, 108.0)
            } else {
                0.0
            }
        } else {
            0.0
        };
        let code_lines_h = if run.live_code_preview.is_some() {
            if run.code_preview_expanded {
                code_box_h + 28.0
            } else {
                24.0
            }
        } else {
            0.0
        };
        let chips_h = run.landed_scenes.len().min(3) as f32 * 24.0;
        let card_h = 32.0
            + thinking_count as f32 * 17.0
            + tools_count as f32 * 19.0
            + code_lines_h
            + chips_h
            + 12.0;
        let card = UiRect::new(ix, cursor_y, iw, card_h);

        let visible_in_transcript = |r: UiRect| -> bool {
            let inter = r.intersect(transcript_rect);
            inter.w > 1.0 && inter.h > 1.0
        };

        if visible_in_transcript(card) {
            // Soft pulsing surgical crimson border
            let pulse = 0.55 + 0.45 * (state.time_sec * 4.2).sin();
            ui.push_rounded_rect(
                card,
                BG_CARD,
                RADIUS_CARD,
                theme::with_alpha(ACCENT_CRIMSON, pulse),
                1.25,
            );

            let mut cy = card.y + 8.0;
            // Elapsed timer + active phase pill
            let hdr_r = UiRect::new(card.x + 24.0, cy, card.w - 32.0, 18.0);
            if visible_in_transcript(hdr_r) {
                let dot_x = card.x + 14.0;
                let dot_y = cy + 9.0;
                ui.push_circle(dot_x, dot_y, 3.8, ACCENT_CRIMSON_BRIGHT, [0.0; 4], 0.0);
                let header_line = format!("{} · {}", elapsed, run.phase);
                text.draw_label(
                    ui,
                    hdr_r,
                    &header_line,
                    TextStyle::ui_bold(11.5, ACCENT_CRIMSON_BRIGHT),
                );
            }
            cy += 22.0;

            // Streaming thinking notes
            for note in run.thinking_notes.iter().rev().take(2).rev() {
                let nr = UiRect::new(card.x + 12.0, cy, card.w - 24.0, 16.0);
                if visible_in_transcript(nr) {
                    text.draw_label(
                        ui,
                        nr,
                        &format!("Thinking · {note}"),
                        TextStyle::ui(11.0, TEXT_SECONDARY),
                    );
                }
                cy += 17.0;
            }

            // Tool-call rows
            for step in run.tool_steps.iter().rev().take(3).rev() {
                let row_r = UiRect::new(card.x + 10.0, cy, card.w - 20.0, 17.0);
                if visible_in_transcript(row_r) {
                    ui.push_rounded_rect(row_r, BG_ELEVATED, 4.0, [0.0; 4], 0.0);
                    text.draw_label(
                        ui,
                        UiRect::new(row_r.x + 6.0, row_r.y, row_r.w - 12.0, row_r.h),
                        &format!("{}  {}", step.tool_name, step.summary),
                        TextStyle::mono(10.5, TEXT_PRIMARY),
                    );
                }
                cy += 19.0;
            }

            // Collapsible Live Code / Manifest Preview
            if let Some(ref code) = run.live_code_preview {
                let toggle_r = UiRect::new(card.x + 10.0, cy + 2.0, card.w - 20.0, 20.0);
                if visible_in_transcript(toggle_r) {
                    hits.register("chat:toggle_code_preview", toggle_r, 10);
                    let hov = toggle_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
                    ui.push_rounded_rect(
                        toggle_r,
                        if hov { BG_INPUT_HOVER } else { BG_ELEVATED },
                        5.0,
                        BORDER_SUBTLE,
                        1.0,
                    );
                    draw_icon(
                        ui,
                        if run.code_preview_expanded {
                            Icon::ChevronDown
                        } else {
                            Icon::ChevronRight
                        },
                        UiRect::new(toggle_r.x + 6.0, toggle_r.y + 4.0, 11.0, 11.0),
                        TEXT_SECONDARY,
                    );
                    text.draw_label(
                        ui,
                        UiRect::new(toggle_r.x + 20.0, toggle_r.y, toggle_r.w - 26.0, toggle_r.h),
                        "Live Code / Manifest Preview",
                        TextStyle::ui_bold(10.5, TEXT_SECONDARY),
                    );
                    if hov && input.mouse_pressed {
                        toggle_code_preview = true;
                    }
                }
                cy += 24.0;

                if run.code_preview_expanded {
                    let preview_slice: String = code.lines().take(4).collect::<Vec<_>>().join("\n");
                    let box_h = code_box_h.max(38.0);
                    let code_box = UiRect::new(card.x + 10.0, cy, card.w - 20.0, box_h);
                    if visible_in_transcript(code_box) {
                        ui.push_rounded_rect(code_box, BG_CANVAS, 6.0, BORDER_SUBTLE, 1.0);
                        let inner_code = UiRect::new(
                            code_box.x + 8.0,
                            code_box.y + 6.0,
                            code_box.w - 16.0,
                            (code_box.h - 10.0).max(8.0),
                        )
                        .intersect(transcript_rect);
                        if inner_code.w > 4.0 && inner_code.h > 4.0 {
                            text.draw_wrapped(
                                ui,
                                inner_code,
                                &preview_slice,
                                TextStyle::mono(10.5, theme::TRACK_AUDIO_HIGH),
                            );
                        }
                    }
                    cy += box_h + 4.0;
                }
            }

            // Clickable Scene Landed jump chips
            for (ci, chip) in run.landed_scenes.iter().take(3).enumerate() {
                let chip_r = UiRect::new(card.x + 10.0, cy + 2.0, card.w - 20.0, 21.0);
                if visible_in_transcript(chip_r) {
                    if let Some(req) = render_scene_chip(
                        ui,
                        text,
                        hits,
                        input,
                        &format!("chat:live_scene:{ci}"),
                        chip_r,
                        chip,
                    ) {
                        jump_request = Some(req);
                    }
                }
                cy += 24.0;
            }
        }

        cursor_y += card_h + card_gap;
    }
    ui.pop_clip();

    // Auto-scroll to bottom when new events stream in
    let content_h = (cursor_y + state.chat.scroll_y) - transcript_rect.y;
    let max_scroll = (content_h - transcript_rect.h).max(0.0);
    if state.chat.auto_scroll_bottom {
        state.chat.scroll_y = max_scroll;
    } else {
        state.chat.scroll_y = state.chat.scroll_y.clamp(0.0, max_scroll);
    }

    if toggle_code_preview {
        if let Some(run) = state.chat.active_run.as_mut() {
            run.code_preview_expanded = !run.code_preview_expanded;
        }
    }
    if let Some((t, label)) = jump_request {
        state.jump_to_scene_chip(t, &label);
    }

    // -----------------------------------------------------------------------
    // 4. Queued Follow-ups strip (visible when prompts are queued mid-run)
    // -----------------------------------------------------------------------
    let mut by = transcript_bottom + 4.0;
    if !queued.is_empty() {
        let q_box = UiRect::new(ix, by, iw, queue_h - 4.0);
        ui.push_rounded_rect(q_box, BG_ELEVATED, RADIUS_CONTROL, BORDER, 1.0);
        text.draw_label(
            ui,
            UiRect::new(q_box.x + 8.0, q_box.y + 3.0, q_box.w - 16.0, 16.0),
            &format!("Queued Follow-ups ({})", queued.len()),
            TextStyle::ui_bold(10.5, ACCENT_CRIMSON_BRIGHT),
        );
        let mut qy = q_box.y + 21.0;
        let mut remove_id: Option<String> = None;
        let mut steer_id: Option<String> = None;

        for (qi, item) in queued.iter().take(3).enumerate() {
            let row = UiRect::new(q_box.x + 6.0, qy, q_box.w - 12.0, 28.0);
            ui.push_rounded_rect(row, BG_CARD, 6.0, BORDER_SUBTLE, 1.0);
            let close_r = UiRect::new(row.x + row.w - 22.0, row.y + 5.0, 18.0, 18.0);
            let steer_r = UiRect::new(close_r.x - 80.0, row.y + 4.0, 76.0, 20.0);
            let txt_w = (steer_r.x - row.x - 12.0).max(30.0);
            text.draw_label(
                ui,
                UiRect::new(row.x + 8.0, row.y, txt_w, row.h),
                &item.text,
                TextStyle::ui(11.0, TEXT_PRIMARY),
            );
            if draw_text_button(
                ui,
                text,
                hits,
                input,
                &format!("chat:steer:{qi}"),
                steer_r,
                "Steer Now",
                None,
                ButtonTone::Crimson,
                6.0,
                12,
            )
            .clicked
            {
                steer_id = Some(item.id.clone());
            }
            if draw_icon_button(
                ui,
                hits,
                input,
                &format!("chat:remove_q:{qi}"),
                close_r,
                Icon::Close,
                ButtonTone::Subtle,
                12,
            )
            .clicked
            {
                remove_id = Some(item.id.clone());
            }
            qy += 31.0;
        }

        if let Some(id) = remove_id {
            state.chat.remove_queued(&id);
        }
        if let Some(id) = steer_id {
            let root = state.project_root.clone();
            let manifest = state.manifest.clone();
            let playhead = state.playhead_sec;
            let sel = state.selected_clip_ids.clone();
            state
                .chat
                .steer_now(&id, root.as_deref(), &manifest, playhead, &sel);
        }
        by += queue_h;
    }

    // Selected Object chip (populated by the preview-stage Select Object tool)
    if let Some(sel) = state.stage_selected_object.clone() {
        let chip_r = UiRect::new(ix, by, iw, 24.0);
        hits.register("chat:selected_object_chip", chip_r, 10);
        ui.push_rounded_rect(chip_r, ACCENT_CRIMSON_SOFT, 6.0, ACCENT_CRIMSON, 1.0);
        draw_icon(
            ui,
            Icon::SelectObject,
            UiRect::new(chip_r.x + 7.0, chip_r.y + 5.0, 13.0, 13.0),
            ACCENT_CRIMSON_BRIGHT,
        );
        let close_r = UiRect::new(chip_r.x + chip_r.w - 24.0, chip_r.y + 3.0, 18.0, 18.0);
        let label = format!("Selected · {} · {}", sel.kind_label, sel.name);
        text.draw_label(
            ui,
            UiRect::new(chip_r.x + 25.0, chip_r.y, (chip_r.w - 54.0).max(40.0), chip_r.h),
            &label,
            TextStyle::ui_bold(10.5, ACCENT_CRIMSON_BRIGHT),
        );
        if draw_icon_button(
            ui,
            hits,
            input,
            "chat:selected_object_clear",
            close_r,
            Icon::Close,
            ButtonTone::Subtle,
            12,
        )
        .clicked
        {
            state.clear_stage_selected_object();
        }
        by += selected_chip_h;
    }

    // -----------------------------------------------------------------------
    // 5. Always-Unlocked Hybrid Composer
    // -----------------------------------------------------------------------
    let comp_r = UiRect::new(ix, by, iw, composer_h);
    hits.register("chat:composer", comp_r, 10);
    let comp_hov = comp_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if comp_hov && input.mouse_pressed {
        input.focus("chat:composer");
    }
    let comp_focused = input.is_focused("chat:composer");
    let comp_res = if comp_focused {
        state.chat.composer.handle_keys(input)
    } else {
        anakot_ui::TextEditResult::default()
    };
    let submitted = comp_res.submitted;

    ui.push_rounded_rect(
        comp_r,
        if comp_focused { BG_INPUT_HOVER } else { BG_INPUT },
        RADIUS_CARD,
        if comp_focused { BORDER_FOCUS } else { BORDER },
        1.0,
    );

    let send_r = UiRect::new(comp_r.x + comp_r.w - 38.0, comp_r.y + comp_r.h - 36.0, 30.0, 28.0);
    let text_area = UiRect::new(comp_r.x + 10.0, comp_r.y + 8.0, (comp_r.w - 54.0).max(40.0), comp_r.h - 16.0);
    let comp_style = TextStyle::ui(12.0, TEXT_PRIMARY);
    if state.chat.composer.text.is_empty() {
        let placeholder = if state.chat.is_working() {
            "Type \"status?\" or queue next edit…"
        } else {
            "Describe scenes, animations, or edits…"
        };
        text.draw_wrapped(ui, text_area, placeholder, TextStyle::ui(12.0, TEXT_MUTED));
    } else {
        text.draw_wrapped(ui, text_area, &state.chat.composer.text, comp_style);
    }

    // Draw visible cursor-positioned caret inside multiline composer when focused.
    if comp_focused && ((state.time_sec * 2.0) as i32 % 2 == 0) {
        let mut cur = state.chat.composer.cursor.min(state.chat.composer.text.len());
        while cur > 0 && !state.chat.composer.text.is_char_boundary(cur) {
            cur -= 1;
        }
        let before = &state.chat.composer.text[..cur];
        let line_idx = before.matches('\n').count();
        let current_line = before.rsplit('\n').next().unwrap_or("");
        let (line_w, _) = text.measure_line(current_line, comp_style);
        let caret_x = (text_area.x + line_w + 0.5).clamp(text_area.x, text_area.x + text_area.w - 2.0);
        let caret_y = (text_area.y + line_idx as f32 * comp_style.line_height)
            .min(text_area.y + text_area.h - comp_style.line_height);
        ui.push_line(
            [caret_x, caret_y + 1.0],
            [caret_x, caret_y + comp_style.line_height - 2.0],
            1.5,
            ACCENT_CRIMSON_BRIGHT,
        );
    }

    let send_clicked = draw_icon_button(
        ui,
        hits,
        input,
        "chat:send",
        send_r,
        if state.chat.is_working() { Icon::Bolt } else { Icon::Send },
        ButtonTone::Crimson,
        12,
    )
    .clicked;

    if submitted || send_clicked {
        let root = state.project_root.clone();
        let manifest = state.manifest.clone();
        let playhead = state.playhead_sec;
        let sel = state.selected_clip_ids.clone();
        let _ = state
            .chat
            .submit_composer(root.as_deref(), &manifest, playhead, &sel);
    }
}

fn render_scene_chip(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    id: &str,
    rect: UiRect,
    chip: &LandedSceneChip,
) -> Option<(f64, String)> {
    hits.register(id, rect, 11);
    let hov = rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    ui.push_rounded_rect(
        rect,
        if hov {
            theme::hex_alpha(0xe0315a, 0.30)
        } else {
            ACCENT_CRIMSON_SOFT
        },
        RADIUS_PILL,
        ACCENT_CRIMSON,
        1.0,
    );
    let label = format!("{} · {} → Preview", chip.label, format_mm_ss(chip.time_sec));
    text.draw_label(
        ui,
        UiRect::new(rect.x + 8.0, rect.y, rect.w - 16.0, rect.h),
        &label,
        TextStyle::ui_bold(10.5, if hov { TEXT_ON_ACCENT } else { ACCENT_CRIMSON_BRIGHT }),
    );
    if hov && input.mouse_pressed {
        Some((chip.time_sec, chip.label.clone()))
    } else {
        None
    }
}
