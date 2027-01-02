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
use crate::state::{EditorState, FileDialogTarget};
use anakot_agents::{display_name, PROVIDER_ORDER};
use anakot_core::ChatImageAttachment;
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme::{self, TRACK_CAPTION};
use anakot_ui::{
    draw_badge, draw_icon, draw_icon_button, draw_text_button, ButtonTone, HitMap, Icon,
    InputState, KeyAction, TextRenderer, TextStyle,
};

/// Compute the exact Provider, Model, and Thinking selector button rects from the AI panel rect.
pub fn dropdown_trigger_rects(rect: UiRect) -> (UiRect, UiRect, UiRect, f32) {
    let pad = 10.0;
    let ix = rect.x + pad;
    let iw = (rect.w - pad * 2.0).max(120.0);
    let sel_y = rect.y + 8.0 + 28.0;
    let prov_w = (iw * 0.44).clamp(90.0, 145.0);
    let prov_r = UiRect::new(ix, sel_y, prov_w, 26.0);
    let model_r = UiRect::new(ix + prov_w + 6.0, sel_y, (iw - prov_w - 6.0).max(80.0), 26.0);
    let row2_y = sel_y + 31.0;
    let think_w = (iw * 0.50).clamp(108.0, 168.0);
    let think_r = UiRect::new(ix, row2_y, think_w, 24.0);
    (prov_r, model_r, think_r, iw)
}

/// Render and handle floating Provider / Model / Thinking dropdown popovers on `overlay`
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
    if !state.chat.show_provider_menu
        && !state.chat.show_model_menu
        && !state.chat.show_thinking_menu
    {
        return false;
    }
    let (prov_r, model_r, think_r, iw) = dropdown_trigger_rects(rect);
    let mut consumed = false;

    if state.chat.show_provider_menu {
        let menu_h = PROVIDER_ORDER.len() as f32 * 28.0 + 8.0;
        let menu_r = UiRect::new(
            prov_r.x,
            prov_r.y + prov_r.h + 4.0,
            (prov_r.w + 32.0).min(iw),
            menu_h,
        );
        overlay.push_shadow(menu_r, theme::active_theme().radius_control, 10.0, theme::hex_alpha(0x000000, 0.6));
        overlay.push_rounded_rect(menu_r, theme::active_theme().bg_elevated, theme::active_theme().radius_control, theme::active_theme().border, 1.0);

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
                    if cur { theme::active_theme().accent_soft } else { theme::active_theme().bg_input_hover },
                    6.0,
                    [0.0; 4],
                    0.0,
                );
            }
            let pinfo = state.chat.providers.iter().find(|p| p.id == pid);
            let avail = pinfo.is_some_and(|p| p.available);
            let auth = pinfo.and_then(|p| p.authenticated);
            let dot_col = if !avail {
                theme::active_theme().text_muted
            } else if auth == Some(false) {
                theme::active_theme().status_warn
            } else {
                theme::active_theme().status_ok
            };
            overlay.push_circle(
                opt.x + 10.0,
                opt.y + opt.h * 0.5,
                3.0,
                dot_col,
                [0.0; 4],
                0.0,
            );
            text.draw_label(
                overlay,
                UiRect::new(opt.x + 18.0, opt.y, opt.w - 22.0, opt.h),
                display_name(pid),
                TextStyle::ui(11.5, if cur { theme::active_theme().accent_hover } else { theme::active_theme().text_primary }),
            );
            if hov && input.mouse_pressed {
                state.chat.select_provider(pid);
                consumed = true;
            }
        }

        if input.mouse_pressed && !consumed {
            state.chat.show_provider_menu = false;
            if !model_r.contains(input.mouse_pos[0], input.mouse_pos[1])
                && !think_r.contains(input.mouse_pos[0], input.mouse_pos[1])
            {
                consumed = true;
            }
        }
    } else if state.chat.show_model_menu && !state.chat.models.is_empty() {
        let total = state.chat.models.len();
        let max_vis = 10usize;
        let vis_count = total.min(max_vis);
        let max_scroll = total.saturating_sub(max_vis);
        state.chat.model_menu_scroll = state.chat.model_menu_scroll.min(max_scroll);

        let menu_w = model_r.w.max(196.0).min(iw);
        let menu_x = (model_r.x + model_r.w - menu_w).max(rect.x + 10.0);
        let menu_h = vis_count as f32 * 28.0 + 8.0;
        let menu_r = UiRect::new(menu_x, model_r.y + model_r.h + 4.0, menu_w, menu_h);

        if menu_r.contains(input.mouse_pos[0], input.mouse_pos[1])
            && input.wheel_delta[1].abs() > 0.01
            && max_scroll > 0
        {
            if input.wheel_delta[1] < 0.0 {
                state.chat.model_menu_scroll = (state.chat.model_menu_scroll + 1).min(max_scroll);
            } else {
                state.chat.model_menu_scroll = state.chat.model_menu_scroll.saturating_sub(1);
            }
        }

        overlay.push_shadow(menu_r, theme::active_theme().radius_control, 10.0, theme::hex_alpha(0x000000, 0.6));
        overlay.push_rounded_rect(menu_r, theme::active_theme().bg_elevated, theme::active_theme().radius_control, theme::active_theme().border, 1.0);

        let start = state.chat.model_menu_scroll;
        let models_clone = state.chat.models.clone();
        for (row_idx, m) in models_clone.iter().skip(start).take(vis_count).enumerate() {
            let real_idx = start + row_idx;
            let opt = UiRect::new(
                menu_r.x + 4.0,
                menu_r.y + 4.0 + row_idx as f32 * 28.0,
                menu_r.w - 8.0,
                26.0,
            );
            hits.register(format!("chat:model_opt:{real_idx}"), opt, 50);
            let hov = opt.contains(input.mouse_pos[0], input.mouse_pos[1]);
            let cur = state.chat.selected_model_idx == real_idx;
            if hov || cur {
                overlay.push_rounded_rect(
                    opt,
                    if cur { theme::active_theme().accent_soft } else { theme::active_theme().bg_input_hover },
                    6.0,
                    [0.0; 4],
                    0.0,
                );
            }
            text.draw_label(
                overlay,
                UiRect::new(opt.x + 8.0, opt.y, opt.w - 14.0, opt.h),
                &m.label,
                TextStyle::ui(11.5, if cur { theme::active_theme().accent_hover } else { theme::active_theme().text_primary }),
            );
            if hov && input.mouse_pressed {
                state.chat.select_model(real_idx);
                consumed = true;
            }
        }

        if input.mouse_pressed && !consumed {
            state.chat.show_model_menu = false;
            if !prov_r.contains(input.mouse_pos[0], input.mouse_pos[1])
                && !think_r.contains(input.mouse_pos[0], input.mouse_pos[1])
            {
                consumed = true;
            }
        }
    } else if state.chat.show_thinking_menu && !state.chat.thinking_levels.is_empty() {
        let levels = state.chat.thinking_levels.clone();
        let menu_w = think_r.w.max(190.0).min(iw);
        let menu_h = levels.len() as f32 * 30.0 + 8.0;
        let menu_r = UiRect::new(think_r.x, think_r.y + think_r.h + 4.0, menu_w, menu_h);
        overlay.push_shadow(menu_r, theme::active_theme().radius_control, 10.0, theme::hex_alpha(0x000000, 0.6));
        overlay.push_rounded_rect(menu_r, theme::active_theme().bg_elevated, theme::active_theme().radius_control, theme::active_theme().border, 1.0);

        for (idx, lvl) in levels.iter().enumerate() {
            let opt = UiRect::new(
                menu_r.x + 4.0,
                menu_r.y + 4.0 + idx as f32 * 30.0,
                menu_r.w - 8.0,
                28.0,
            );
            hits.register(format!("chat:thinking_opt:{idx}"), opt, 50);
            let hov = opt.contains(input.mouse_pos[0], input.mouse_pos[1]);
            let cur = state.chat.selected_thinking_idx == idx;
            if hov || cur {
                overlay.push_rounded_rect(
                    opt,
                    if cur { theme::active_theme().accent_soft } else { theme::active_theme().bg_input_hover },
                    6.0,
                    [0.0; 4],
                    0.0,
                );
            }
            text.draw_label(
                overlay,
                UiRect::new(opt.x + 8.0, opt.y + 1.0, opt.w - 16.0, 15.0),
                &lvl.label,
                TextStyle::ui_bold(11.0, if cur { theme::active_theme().accent_hover } else { theme::active_theme().text_primary }),
            );
            if let Some(hint) = &lvl.hint {
                text.draw_label(
                    overlay,
                    UiRect::new(opt.x + 8.0, opt.y + 15.0, opt.w - 16.0, 12.0),
                    hint,
                    TextStyle::ui(9.0, theme::active_theme().text_muted),
                );
            }
            if hov && input.mouse_pressed {
                state.chat.select_thinking_level(idx);
                consumed = true;
            }
        }

        if input.mouse_pressed && !consumed {
            state.chat.show_thinking_menu = false;
            if !prov_r.contains(input.mouse_pos[0], input.mouse_pos[1])
                && !model_r.contains(input.mouse_pos[0], input.mouse_pos[1])
            {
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
    ui.push_rect(rect, theme::active_theme().bg_panel);
    ui.push_line([rect.x + 0.5, rect.y], [rect.x + 0.5, rect.y + rect.h], 1.0, theme::active_theme().border_subtle);

    let pad = 10.0;
    let ix = rect.x + pad;
    let iw = (rect.w - pad * 2.0).max(120.0);

    // -----------------------------------------------------------------------
    // 1. Top AI Header + Provider / Model selectors
    // -----------------------------------------------------------------------
    let hdr_y = rect.y + 8.0;
    draw_icon(
        ui,
        text,
        Icon::Sparkles,
        UiRect::new(ix, hdr_y + 4.0, 14.0, 14.0),
        theme::active_theme().accent_hover,
    );
    text.draw_label(
        ui,
        UiRect::new(ix + 19.0, hdr_y, 110.0, 22.0),
        "AI Co-Editor",
        TextStyle::ui_bold(12.5, theme::active_theme().text_primary),
    );

    let mcp_w = 56.0;
    let mcp_x = if state.chat.is_working() {
        ix + iw - 54.0 - 6.0 - mcp_w
    } else {
        ix + iw - mcp_w
    };
    let mcp_r = UiRect::new(mcp_x, hdr_y + 1.0, mcp_w, 22.0);
    hits.register("chat:mcp_connect", mcp_r, 10);
    let mcp_hov = mcp_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let mcp_on = state.settings.mcp_enabled;
    let mcp_active = state.mcp_recently_active();
    ui.push_rounded_rect(
        mcp_r,
        if mcp_hov || state.active_modal() == crate::state::ActiveModal::Mcp {
            theme::active_theme().bg_input_hover
        } else if mcp_active {
            theme::active_theme().accent_soft
        } else {
            theme::active_theme().bg_input
        },
        theme::active_theme().radius_clip,
        if mcp_active || state.active_modal() == crate::state::ActiveModal::Mcp {
            theme::active_theme().accent
        } else {
            theme::active_theme().border_subtle
        },
        1.0,
    );
    ui.push_circle(
        mcp_r.x + 10.0,
        mcp_r.y + mcp_r.h * 0.5,
        3.0,
        if mcp_active {
            theme::active_theme().accent_hover
        } else if mcp_on {
            theme::active_theme().status_ok
        } else {
            theme::active_theme().text_muted
        },
        [0.0; 4],
        0.0,
    );
    text.draw_label(
        ui,
        UiRect::new(mcp_r.x + 17.0, mcp_r.y, mcp_r.w - 20.0, mcp_r.h),
        "MCP",
        TextStyle::ui_bold(10.0, if mcp_active { theme::active_theme().accent_hover } else { theme::active_theme().text_secondary }),
    );
    if mcp_hov && input.mouse_pressed {
        state.open_mcp_modal();
    }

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
            ButtonTone::AccentOutline,
            theme::active_theme().radius_clip,
            10,
        )
        .clicked
        {
            state.chat.stop_active_run();
        }
    }

    let (prov_r, model_r, think_r, _) = dropdown_trigger_rects(rect);

    // Provider selector pill
    hits.register("chat:provider_btn", prov_r, 10);
    let prov_hov = prov_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    ui.push_rounded_rect(
        prov_r,
        if prov_hov || state.chat.show_provider_menu {
            theme::active_theme().bg_input_hover
        } else {
            theme::active_theme().bg_input
        },
        theme::active_theme().radius_control,
        if state.chat.show_provider_menu {
            theme::active_theme().accent
        } else {
            theme::active_theme().border_subtle
        },
        1.0,
    );
    let sel_prov_info = state.chat.selected_provider_info().cloned();
    let prov_avail = sel_prov_info.as_ref().is_some_and(|p| p.available);
    let prov_auth = sel_prov_info.as_ref().and_then(|p| p.authenticated);
    let prov_dot_col = if !prov_avail {
        theme::active_theme().text_muted
    } else if prov_auth == Some(false) {
        theme::active_theme().status_warn
    } else {
        theme::active_theme().status_ok
    };
    ui.push_circle(
        prov_r.x + 10.0,
        prov_r.y + prov_r.h * 0.5,
        3.2,
        prov_dot_col,
        [0.0; 4],
        0.0,
    );
    text.draw_label(
        ui,
        UiRect::new(prov_r.x + 18.0, prov_r.y, prov_r.w - 34.0, prov_r.h),
        display_name(state.chat.selected_provider),
        TextStyle::ui(11.5, theme::active_theme().text_primary),
    );
    draw_icon(
        ui,
        text,
        Icon::ChevronDown,
        UiRect::new(prov_r.x + prov_r.w - 18.0, prov_r.y + 7.0, 12.0, 12.0),
        theme::active_theme().text_secondary,
    );
    if prov_hov && input.mouse_pressed {
        state.chat.show_provider_menu = !state.chat.show_provider_menu;
        state.chat.show_model_menu = false;
        state.chat.show_thinking_menu = false;
    }

    // Model selector pill
    hits.register("chat:model_btn", model_r, 10);
    let mod_hov = model_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    ui.push_rounded_rect(
        model_r,
        if mod_hov || state.chat.show_model_menu {
            theme::active_theme().bg_input_hover
        } else {
            theme::active_theme().bg_input
        },
        theme::active_theme().radius_control,
        if state.chat.show_model_menu {
            theme::active_theme().accent
        } else {
            theme::active_theme().border_subtle
        },
        1.0,
    );
    let model_label = if state.chat.models_loading {
        format!("{}…", state.chat.selected_model_label())
    } else {
        state.chat.selected_model_label()
    };
    text.draw_label(
        ui,
        UiRect::new(model_r.x + 9.0, model_r.y, model_r.w - 25.0, model_r.h),
        &model_label,
        TextStyle::ui(11.5, theme::active_theme().text_secondary),
    );
    draw_icon(
        ui,
        text,
        Icon::ChevronDown,
        UiRect::new(model_r.x + model_r.w - 18.0, model_r.y + 7.0, 12.0, 12.0),
        theme::active_theme().text_secondary,
    );
    if mod_hov && input.mouse_pressed {
        state.chat.show_model_menu = !state.chat.show_model_menu;
        state.chat.show_provider_menu = false;
        state.chat.show_thinking_menu = false;
    }

    // Row 2: Per-Provider Thinking Level selector + Login/Logout controls
    hits.register("chat:thinking_btn", think_r, 10);
    let think_hov = think_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    ui.push_rounded_rect(
        think_r,
        if think_hov || state.chat.show_thinking_menu {
            theme::active_theme().bg_input_hover
        } else {
            theme::active_theme().bg_input
        },
        theme::active_theme().radius_control,
        if state.chat.show_thinking_menu {
            theme::active_theme().accent
        } else {
            theme::active_theme().border_subtle
        },
        1.0,
    );
    draw_icon(
        ui,
        text,
        Icon::Sparkles,
        UiRect::new(think_r.x + 7.0, think_r.y + 6.0, 11.5, 11.5),
        theme::active_theme().accent_hover,
    );
    let think_label = format!("Think: {}", state.chat.selected_thinking_label());
    text.draw_label(
        ui,
        UiRect::new(think_r.x + 21.0, think_r.y, (think_r.w - 37.0).max(30.0), think_r.h),
        &think_label,
        TextStyle::ui(10.5, theme::active_theme().text_primary),
    );
    draw_icon(
        ui,
        text,
        Icon::ChevronDown,
        UiRect::new(think_r.x + think_r.w - 16.0, think_r.y + 6.0, 11.0, 11.0),
        theme::active_theme().text_secondary,
    );
    if think_hov && input.mouse_pressed {
        state.chat.show_thinking_menu = !state.chat.show_thinking_menu;
        state.chat.show_provider_menu = false;
        state.chat.show_model_menu = false;
    }

    // Right side of Row 2: Login / Logout button according to provider auth state
    let auth_area_x = think_r.x + think_r.w + 6.0;
    let auth_area_w = (ix + iw - auth_area_x).max(40.0);
    if state.chat.auth_action_busy {
        draw_badge(
            ui,
            text,
            UiRect::new(auth_area_x, think_r.y + 1.0, auth_area_w, 22.0),
            "Working…",
            theme::active_theme().bg_elevated,
            theme::active_theme().accent,
            theme::active_theme().accent_hover,
        );
    } else if !prov_avail {
        draw_badge(
            ui,
            text,
            UiRect::new(auth_area_x, think_r.y + 1.0, auth_area_w, 22.0),
            "CLI Missing",
            theme::active_theme().bg_elevated,
            theme::active_theme().border_subtle,
            theme::active_theme().text_muted,
        );
    } else if prov_auth == Some(false) {
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "chat:auth_login",
            UiRect::new(auth_area_x, think_r.y, auth_area_w, 24.0),
            "Login",
            None,
            ButtonTone::Accent,
            theme::active_theme().radius_control,
            10,
        )
        .clicked
        {
            state.chat.trigger_login();
        }
    } else if prov_auth == Some(true) {
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "chat:auth_logout",
            UiRect::new(auth_area_x, think_r.y, auth_area_w, 24.0),
            "Logout",
            None,
            ButtonTone::Filled,
            theme::active_theme().radius_control,
            10,
        )
        .clicked
        {
            state.chat.trigger_logout();
        }
    } else {
        // Auth status unknown/probing: offer both compact Login and Logout controls
        let half = ((auth_area_w - 4.0) * 0.5).max(34.0);
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "chat:auth_login",
            UiRect::new(auth_area_x, think_r.y, half, 24.0),
            "Login",
            None,
            ButtonTone::AccentOutline,
            theme::active_theme().radius_control,
            10,
        )
        .clicked
        {
            state.chat.trigger_login();
        }
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "chat:auth_logout",
            UiRect::new(auth_area_x + half + 4.0, think_r.y, (auth_area_w - half - 4.0).max(34.0), 24.0),
            "Logout",
            None,
            ButtonTone::Subtle,
            theme::active_theme().radius_control,
            10,
        )
        .clicked
        {
            state.chat.trigger_logout();
        }
    }

    let mut top_divider_y = think_r.y + think_r.h + 8.0;
    ui.push_line([rect.x, top_divider_y], [rect.x + rect.w, top_divider_y], 1.0, theme::active_theme().border_subtle);

    // Clear Login-Required banner inside chat when selected provider is not logged in!
    if prov_avail && prov_auth == Some(false) {
        let banner_h = 62.0;
        let banner = UiRect::new(ix, top_divider_y + 6.0, iw, banner_h);
        ui.push_rounded_rect(
            banner,
            theme::hex_alpha(0xf9e2af, 0.11),
            theme::active_theme().radius_card,
            theme::active_theme().status_warn,
            1.0,
        );
        text.draw_label(
            ui,
            UiRect::new(banner.x + 10.0, banner.y + 6.0, banner.w - 20.0, 16.0),
            &format!("Not logged in to {}", display_name(state.chat.selected_provider)),
            TextStyle::ui_bold(11.0, theme::active_theme().status_warn),
        );
        text.draw_label(
            ui,
            UiRect::new(banner.x + 10.0, banner.y + 21.0, banner.w - 20.0, 14.0),
            "Please login to start chatting with this provider.",
            TextStyle::ui(10.0, theme::active_theme().text_secondary),
        );
        let login_btn_w = ((banner.w - 26.0) * 0.62).max(70.0);
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "chat:banner_login",
            UiRect::new(banner.x + 10.0, banner.y + 37.0, login_btn_w, 20.0),
            &format!("Login to {}", display_name(state.chat.selected_provider)),
            None,
            ButtonTone::Accent,
            5.0,
            10,
        )
        .clicked
        {
            state.chat.trigger_login();
        }
        let recheck_x = banner.x + 10.0 + login_btn_w + 6.0;
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "chat:banner_recheck",
            UiRect::new(recheck_x, banner.y + 37.0, (banner.x + banner.w - 10.0 - recheck_x).max(46.0), 20.0),
            "Recheck",
            None,
            ButtonTone::Filled,
            5.0,
            10,
        )
        .clicked
        {
            state.chat.refresh_providers_async();
        }
        top_divider_y = banner.y + banner.h + 4.0;
    }

    // -----------------------------------------------------------------------
    // 2. Bottom Area: Queued Follow-ups + Pending Images + Always-Unlocked Composer
    // -----------------------------------------------------------------------
    let queued = state.chat.queued_prompts();
    let queue_h = if queued.is_empty() {
        0.0
    } else {
        22.0 + (queued.len().min(3) as f32) * 32.0 + 8.0
    };
    let pending_img_h = if state.chat.pending_images.is_empty() {
        0.0
    } else {
        52.0
    };
    let composer_h = 74.0;
    let selected_chip_h = if state.stage_selected_object.is_some() {
        28.0
    } else {
        0.0
    };
    let trust_banner_h = if !state.is_active_project_trusted() {
        42.0
    } else {
        0.0
    };
    let bottom_h = queue_h + selected_chip_h + pending_img_h + trust_banner_h + composer_h + 14.0;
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
    let mut copy_image_req: Option<ChatImageAttachment> = None;

    ui.push_clip(transcript_rect);
    let mut cursor_y = transcript_rect.y - state.chat.scroll_y;
    let card_gap = 8.0;

    let messages_snapshot = state.chat.messages.clone();
    for (msg_idx, entry) in messages_snapshot.iter().enumerate() {
        match entry {
            ChatEntry::User { text: body, images, timestamp } => {
                let text_h = text.measure_wrapped_height(body, iw - 22.0, TextStyle::ui(12.0, theme::active_theme().text_primary));
                let imgs_h = if images.is_empty() {
                    0.0
                } else {
                    images.len().min(4) as f32 * 22.0 + 4.0
                };
                let card_h = text_h + imgs_h + 24.0;
                let card = UiRect::new(ix + 14.0, cursor_y, iw - 14.0, card_h);
                if card.y + card.h >= transcript_rect.y + 2.0 && card.y <= transcript_rect.y + transcript_rect.h - 2.0 {
                    ui.push_rounded_rect(card, theme::active_theme().bg_elevated, theme::active_theme().radius_card, theme::active_theme().border, 1.0);
                    let hdr = UiRect::new(card.x + 10.0, card.y + 4.0, card.w - 20.0, 14.0)
                        .intersect(transcript_rect);
                    if hdr.h > 2.0 {
                        text.draw_label(
                            ui,
                            hdr,
                            &format!("You · {timestamp}"),
                            TextStyle::ui(10.0, theme::active_theme().text_muted),
                        );
                    }
                    let body_r = UiRect::new(card.x + 10.0, card.y + 18.0, card.w - 20.0, text_h + 4.0)
                        .intersect(transcript_rect);
                    if body_r.h > 2.0 {
                        text.draw_wrapped(ui, body_r, body, TextStyle::ui(12.0, theme::active_theme().text_primary));
                    }
                    let mut iy = card.y + 22.0 + text_h;
                    for (ii, img) in images.iter().take(4).enumerate() {
                        let chip_r = UiRect::new(card.x + 10.0, iy, card.w - 20.0, 19.0);
                        if chip_r.y + chip_r.h >= transcript_rect.y
                            && chip_r.y <= transcript_rect.y + transcript_rect.h
                        {
                            ui.push_rounded_rect(chip_r, theme::active_theme().bg_card, 5.0, theme::active_theme().border_subtle, 1.0);
                            draw_icon(
                                ui,
                                text,
                                Icon::Image,
                                UiRect::new(chip_r.x + 5.0, chip_r.y + 4.0, 11.0, 11.0),
                                theme::active_theme().accent_hover,
                            );
                            text.draw_label(
                                ui,
                                UiRect::new(chip_r.x + 20.0, chip_r.y, (chip_r.w - 44.0).max(20.0), chip_r.h),
                                &img.file_name,
                                TextStyle::ui(10.0, theme::active_theme().text_secondary),
                            );
                            let copy_r = UiRect::new(chip_r.x + chip_r.w - 20.0, chip_r.y + 1.0, 18.0, 17.0);
                            if draw_icon_button(
                                ui,
                                text,
                                hits,
                                input,
                                &format!("chat:msg{msg_idx}:copy_img:{ii}"),
                                copy_r,
                                Icon::Copy,
                                ButtonTone::Subtle,
                                12,
                            )
                            .clicked
                            {
                                copy_image_req = Some(img.clone());
                            }
                        }
                        iy += 22.0;
                    }
                }
                cursor_y += card_h + card_gap;
            }
            ChatEntry::InstantTelemetry { text: body, timestamp } => {
                let text_h = text.measure_wrapped_height(body, iw - 24.0, TextStyle::ui(11.5, theme::active_theme().text_primary));
                let card_h = text_h + 26.0;
                let card = UiRect::new(ix, cursor_y, iw, card_h);
                if card.y + card.h >= transcript_rect.y + 2.0 && card.y <= transcript_rect.y + transcript_rect.h - 2.0 {
                    ui.push_rounded_rect(
                        card,
                        theme::hex_alpha(0xcba6f7, 0.12),
                        theme::active_theme().radius_card,
                        theme::active_theme().accent,
                        1.0,
                    );
                    let hdr = UiRect::new(card.x + 10.0, card.y + 5.0, card.w - 20.0, 14.0)
                        .intersect(transcript_rect);
                    if hdr.h > 2.0 {
                        text.draw_label(
                            ui,
                            hdr,
                            &format!("Instant Telemetry · {timestamp} (worker uninterrupted)"),
                            TextStyle::ui_bold(10.0, theme::active_theme().accent_hover),
                        );
                    }
                    let body_r = UiRect::new(card.x + 10.0, card.y + 20.0, card.w - 20.0, text_h + 4.0)
                        .intersect(transcript_rect);
                    if body_r.h > 2.0 {
                        text.draw_wrapped(ui, body_r, body, TextStyle::ui(11.5, theme::active_theme().text_primary));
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
                    text.measure_wrapped_height(body, iw - 20.0, TextStyle::ui(12.0, theme::active_theme().text_primary))
                };
                let err_h = error
                    .as_ref()
                    .map(|e| text.measure_wrapped_height(e, iw - 28.0, TextStyle::ui(11.5, theme::active_theme().status_err)) + 12.0)
                    .unwrap_or(0.0);
                let chips_rows = if edited_files.is_empty() && landed_scenes.is_empty() {
                    0.0
                } else {
                    (edited_files.len() + landed_scenes.len()).min(4) as f32 * 24.0 + 6.0
                };
                let card_h = 24.0 + body_h + err_h + chips_rows + 10.0;
                let card = UiRect::new(ix, cursor_y, iw, card_h);

                if card.y + card.h >= transcript_rect.y && card.y <= transcript_rect.y + transcript_rect.h {
                    ui.push_rounded_rect(card, theme::active_theme().bg_card, theme::active_theme().radius_card, theme::active_theme().border_subtle, 1.0);
                    let mut cy = card.y + 6.0;
                    text.draw_label(
                        ui,
                        UiRect::new(card.x + 10.0, cy, card.w - 90.0, 16.0),
                        &format!("{} · {timestamp}", display_name(*provider_id)),
                        TextStyle::ui_bold(10.5, theme::active_theme().text_secondary),
                    );
                    if let Some(summary) = phase_summary {
                        draw_badge(
                            ui,
                            text,
                            UiRect::new(card.x + card.w - 92.0, cy - 1.0, 84.0, 17.0),
                            summary,
                            theme::active_theme().bg_elevated,
                            theme::active_theme().border_subtle,
                            theme::active_theme().text_muted,
                        );
                    }
                    cy += 20.0;

                    if !body.is_empty() {
                        text.draw_wrapped(
                            ui,
                            UiRect::new(card.x + 10.0, cy, card.w - 20.0, body_h + 4.0),
                            body,
                            TextStyle::ui(12.0, theme::active_theme().text_primary),
                        );
                        cy += body_h + 4.0;
                    }

                    if let Some(err) = error {
                        let er = UiRect::new(card.x + 10.0, cy, card.w - 20.0, err_h);
                        ui.push_rounded_rect(
                            er,
                            theme::hex_alpha(0xf38ba8, 0.14),
                            theme::active_theme().radius_clip,
                            theme::active_theme().status_err,
                            1.0,
                        );
                        text.draw_wrapped(
                            ui,
                            UiRect::new(er.x + 6.0, er.y + 5.0, er.w - 12.0, er.h - 8.0),
                            err,
                            TextStyle::ui(11.5, theme::active_theme().status_err),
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
                        ui.push_rounded_rect(fr, theme::active_theme().bg_elevated, 5.0, theme::active_theme().border_subtle, 1.0);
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
                let line_count = code.lines().take(4).count().max(1);
                (line_count as f32 * 15.5 + 14.0).clamp(42.0, 108.0)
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
            // Soft pulsing mauve accent border
            let pulse = 0.55 + 0.45 * (state.time_sec * 4.2).sin();
            ui.push_rounded_rect(
                card,
                theme::active_theme().bg_card,
                theme::active_theme().radius_card,
                theme::with_alpha(theme::active_theme().accent, pulse),
                1.25,
            );

            let mut cy = card.y + 8.0;
            // Elapsed timer + active phase pill
            let hdr_r = UiRect::new(card.x + 24.0, cy, card.w - 32.0, 18.0);
            if visible_in_transcript(hdr_r) {
                let dot_x = card.x + 14.0;
                let dot_y = cy + 9.0;
                ui.push_circle(dot_x, dot_y, 3.8, theme::active_theme().accent_hover, [0.0; 4], 0.0);
                let header_line = format!("{} · {}", elapsed, run.phase);
                text.draw_label(
                    ui,
                    hdr_r,
                    &header_line,
                    TextStyle::ui_bold(11.5, theme::active_theme().accent_hover),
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
                        TextStyle::ui(11.0, theme::active_theme().text_secondary),
                    );
                }
                cy += 17.0;
            }

            // Tool-call rows
            for step in run.tool_steps.iter().rev().take(3).rev() {
                let row_r = UiRect::new(card.x + 10.0, cy, card.w - 20.0, 17.0);
                if visible_in_transcript(row_r) {
                    ui.push_rounded_rect(row_r, theme::active_theme().bg_elevated, 4.0, [0.0; 4], 0.0);
                    text.draw_label(
                        ui,
                        UiRect::new(row_r.x + 6.0, row_r.y, row_r.w - 12.0, row_r.h),
                        &format!("{}  {}", step.tool_name, step.summary),
                        TextStyle::mono(10.5, theme::active_theme().text_primary),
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
                        if hov { theme::active_theme().bg_input_hover } else { theme::active_theme().bg_elevated },
                        5.0,
                        theme::active_theme().border_subtle,
                        1.0,
                    );
                    draw_icon(
                        ui,
                        text,
                        if run.code_preview_expanded {
                            Icon::ChevronDown
                        } else {
                            Icon::ChevronRight
                        },
                        UiRect::new(toggle_r.x + 6.0, toggle_r.y + 4.0, 11.0, 11.0),
                        theme::active_theme().text_secondary,
                    );
                    text.draw_label(
                        ui,
                        UiRect::new(toggle_r.x + 20.0, toggle_r.y, toggle_r.w - 26.0, toggle_r.h),
                        "Live Code / Manifest Preview",
                        TextStyle::ui_bold(10.5, theme::active_theme().text_secondary),
                    );
                    if hov && input.mouse_pressed {
                        toggle_code_preview = true;
                    }
                }
                cy += 24.0;

                if run.code_preview_expanded {
                    let preview_slice: String = code.lines().take(4).collect::<Vec<_>>().join("\n");
                    let box_h = code_box_h.max(42.0);
                    let code_box = UiRect::new(card.x + 10.0, cy, card.w - 20.0, box_h);
                    if visible_in_transcript(code_box) {
                        let clipped_box = code_box.intersect(transcript_rect);
                        if clipped_box.w > 8.0 && clipped_box.h > 8.0 {
                            crate::code_highlight::draw_highlighted_code_block(
                                ui,
                                text,
                                code_box,
                                &preview_slice,
                                4,
                                10.5,
                                state.code_theme(),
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
    if let Some(att) = copy_image_req {
        match state.chat.copy_attachment_to_clipboard(&att) {
            Ok(name) => state.show_toast(format!("Copied image: {name}")),
            Err(err) => state.show_toast(err),
        }
    }

    // -----------------------------------------------------------------------
    // 4. Queued Follow-ups strip (visible when prompts are queued mid-run)
    // -----------------------------------------------------------------------
    let mut by = transcript_bottom + 4.0;
    if !queued.is_empty() {
        let q_box = UiRect::new(ix, by, iw, queue_h - 4.0);
        ui.push_rounded_rect(q_box, theme::active_theme().bg_elevated, theme::active_theme().radius_control, theme::active_theme().border, 1.0);
        text.draw_label(
            ui,
            UiRect::new(q_box.x + 8.0, q_box.y + 3.0, q_box.w - 16.0, 16.0),
            &format!("Queued Follow-ups ({})", queued.len()),
            TextStyle::ui_bold(10.5, theme::active_theme().accent_hover),
        );
        let mut qy = q_box.y + 21.0;
        let mut remove_id: Option<String> = None;
        let mut steer_id: Option<String> = None;

        for (qi, item) in queued.iter().take(3).enumerate() {
            let row = UiRect::new(q_box.x + 6.0, qy, q_box.w - 12.0, 28.0);
            ui.push_rounded_rect(row, theme::active_theme().bg_card, 6.0, theme::active_theme().border_subtle, 1.0);
            let close_r = UiRect::new(row.x + row.w - 22.0, row.y + 5.0, 18.0, 18.0);
            let steer_r = UiRect::new(close_r.x - 80.0, row.y + 4.0, 76.0, 20.0);
            let txt_w = (steer_r.x - row.x - 12.0).max(30.0);
            text.draw_label(
                ui,
                UiRect::new(row.x + 8.0, row.y, txt_w, row.h),
                &item.text,
                TextStyle::ui(11.0, theme::active_theme().text_primary),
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
                ButtonTone::Accent,
                6.0,
                12,
            )
            .clicked
            {
                steer_id = Some(item.id.clone());
            }
            if draw_icon_button(
                ui,
                text,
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
            let _ = state.steer_ai_prompt(&id);
        }
        by += queue_h;
    }

    // Selected Object chip (populated by the preview-stage Select Object tool)
    if let Some(sel) = state.stage_selected_object.clone() {
        let chip_r = UiRect::new(ix, by, iw, 24.0);
        hits.register("chat:selected_object_chip", chip_r, 10);
        ui.push_rounded_rect(chip_r, theme::active_theme().accent_soft, 6.0, theme::active_theme().accent, 1.0);
        draw_icon(
            ui,
            text,
            Icon::SelectObject,
            UiRect::new(chip_r.x + 7.0, chip_r.y + 5.0, 13.0, 13.0),
            theme::active_theme().accent_hover,
        );
        let close_r = UiRect::new(chip_r.x + chip_r.w - 24.0, chip_r.y + 3.0, 18.0, 18.0);
        let label = format!("Selected · {} · {}", sel.kind_label, sel.name);
        text.draw_label(
            ui,
            UiRect::new(chip_r.x + 25.0, chip_r.y, (chip_r.w - 54.0).max(40.0), chip_r.h),
            &label,
            TextStyle::ui_bold(10.5, theme::active_theme().accent_hover),
        );
        if draw_icon_button(
            ui,
            text,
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

    // Pending attached / pasted image thumbnails strip above composer
    if !state.chat.pending_images.is_empty() {
        let strip_r = UiRect::new(ix, by, iw, 46.0);
        ui.push_rounded_rect(strip_r, theme::active_theme().bg_elevated, theme::active_theme().radius_control, theme::active_theme().border_subtle, 1.0);
        let pending_snap = state.chat.pending_images.clone();
        let mut remove_idx: Option<usize> = None;
        let mut copy_pending: Option<ChatImageAttachment> = None;
        let chip_gap = 6.0;
        let max_chips = pending_snap.len().min(4);
        let chip_w = ((strip_r.w - 10.0 - chip_gap * (max_chips.saturating_sub(1) as f32))
            / max_chips.max(1) as f32)
            .clamp(58.0, 148.0);
        for (idx, item) in pending_snap.iter().take(4).enumerate() {
            let cx = strip_r.x + 5.0 + idx as f32 * (chip_w + chip_gap);
            let cr = UiRect::new(cx, strip_r.y + 4.0, chip_w, 38.0);
            ui.push_rounded_rect(cr, theme::active_theme().bg_card, 6.0, theme::active_theme().border, 1.0);

            let thumb_r = UiRect::new(cr.x + 4.0, cr.y + 4.0, 30.0, 30.0);
            let thumb_uv = item.thumb_rgba.as_ref().and_then(|rgba| {
                text.register_rgba_image(&item.thumb_key, item.thumb_w, item.thumb_h, rgba)
            });
            if let Some(uv) = thumb_uv {
                ui.push_textured_quad(thumb_r, uv, [1.0, 1.0, 1.0, 1.0], 4.0);
            } else {
                ui.push_rounded_rect(thumb_r, theme::active_theme().bg_input, 4.0, theme::active_theme().border_subtle, 1.0);
                draw_icon(
                    ui,
                    text,
                    Icon::Image,
                    UiRect::new(thumb_r.x + 7.0, thumb_r.y + 7.0, 16.0, 16.0),
                    theme::active_theme().accent_hover,
                );
            }

            let rm_r = UiRect::new(cr.x + cr.w - 18.0, cr.y + 2.0, 16.0, 16.0);
            if draw_icon_button(
                ui,
                text,
                hits,
                input,
                &format!("chat:remove_img:{idx}"),
                rm_r,
                Icon::Close,
                ButtonTone::Subtle,
                14,
            )
            .clicked
            {
                remove_idx = Some(idx);
            }

            let cp_r = UiRect::new(cr.x + cr.w - 18.0, cr.y + 20.0, 16.0, 16.0);
            if draw_icon_button(
                ui,
                text,
                hits,
                input,
                &format!("chat:copy_pending_img:{idx}"),
                cp_r,
                Icon::Copy,
                ButtonTone::Subtle,
                14,
            )
            .clicked
            {
                copy_pending = Some(item.attachment.clone());
            }

            let name_w = (cr.w - 58.0).max(12.0);
            if name_w >= 18.0 {
                text.draw_label(
                    ui,
                    UiRect::new(cr.x + 38.0, cr.y + 4.0, name_w, 30.0),
                    &item.attachment.file_name,
                    TextStyle::ui(9.5, theme::active_theme().text_secondary),
                );
            }
        }
        if let Some(idx) = remove_idx {
            state.chat.remove_pending_image(idx);
        }
        if let Some(att) = copy_pending {
            match state.chat.copy_attachment_to_clipboard(&att) {
                Ok(name) => state.show_toast(format!("Copied image: {name}")),
                Err(err) => state.show_toast(err),
            }
        }
        by += pending_img_h;
    }

    // Project Trust gate banner above composer when folder is untrusted
    if !state.is_active_project_trusted() {
        let th = theme::active_theme();
        let bar_r = UiRect::new(ix, by, iw, 36.0);
        ui.push_rounded_rect(
            bar_r,
            theme::with_alpha(th.status_warn, 0.14),
            th.radius_control,
            th.status_warn,
            1.0,
        );
        draw_icon(
            ui,
            text,
            Icon::Lock,
            UiRect::new(bar_r.x + 8.0, bar_r.y + 11.0, 14.0, 14.0),
            th.status_warn,
        );
        let settings_w = 56.0;
        let trust_w = 88.0;
        let settings_r = UiRect::new(bar_r.x + bar_r.w - 6.0 - settings_w, bar_r.y + 6.0, settings_w, 24.0);
        let trust_r = UiRect::new(settings_r.x - 4.0 - trust_w, bar_r.y + 6.0, trust_w, 24.0);
        let label_w = (trust_r.x - bar_r.x - 30.0).max(20.0);
        text.draw_label(
            ui,
            UiRect::new(bar_r.x + 26.0, bar_r.y, label_w, bar_r.h),
            "Untrusted folder — AI edits locked",
            TextStyle::ui_bold(10.0, th.text_primary),
        );
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "chat:trust_project",
            trust_r,
            "Trust Folder",
            None,
            ButtonTone::Accent,
            6.0,
            12,
        )
        .clicked
        {
            state.trust_current_project();
        }
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "chat:open_trust_settings",
            settings_r,
            "Trust…",
            None,
            ButtonTone::Subtle,
            6.0,
            12,
        )
        .clicked
        {
            state.open_settings_at(anakot_settings::PreferenceCategory::Trust);
        }
        by += trust_banner_h;
    }

    // -----------------------------------------------------------------------
    // 5. Always-Unlocked Hybrid Composer (with Ctrl+V Image Paste & Attach)
    // -----------------------------------------------------------------------
    let comp_r = UiRect::new(ix, by, iw, composer_h);
    hits.register("chat:composer", comp_r, 10);
    let comp_hov = comp_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if comp_hov && input.mouse_pressed {
        input.focus("chat:composer");
    }
    let comp_focused = input.is_focused("chat:composer");

    // Intercept Ctrl+V when composer is focused: if clipboard contains an image,
    // paste & attach it directly instead of silently ignoring!
    if comp_focused && input.modifiers.primary() {
        let paste_pos = input.keys_pressed.iter().position(|k| {
            matches!(k, KeyAction::Character(ch) if ch.eq_ignore_ascii_case("v"))
        });
        if let Some(pos) = paste_pos {
            let root = state.project_root.clone().unwrap_or_else(|| {
                anakot_project::workspace::resolve_project_workspace(&state.manifest.root_dir)
            });
            match state.chat.paste_clipboard_image(&root) {
                Ok(Some(name)) => {
                    input.keys_pressed.remove(pos);
                    state.show_toast(format!("Pasted image: {name}"));
                }
                Ok(None) => {
                    // Clipboard holds text -> let TextEditState handle normal text paste.
                }
                Err(err) => {
                    input.keys_pressed.remove(pos);
                    state.show_toast(err);
                }
            }
        }
    }

    let comp_res = if comp_focused {
        state.chat.composer.handle_keys(input)
    } else {
        anakot_ui::TextEditResult::default()
    };
    let submitted = comp_res.submitted;

    ui.push_rounded_rect(
        comp_r,
        if comp_focused { theme::active_theme().bg_input_hover } else { theme::active_theme().bg_input },
        theme::active_theme().radius_card,
        if comp_focused { theme::active_theme().border_focus } else { theme::active_theme().border },
        1.0,
    );

    let send_r = UiRect::new(comp_r.x + comp_r.w - 36.0, comp_r.y + comp_r.h - 32.0, 28.0, 26.0);
    let paste_img_r = UiRect::new(send_r.x - 30.0, send_r.y, 26.0, 26.0);
    let attach_img_r = UiRect::new(paste_img_r.x - 30.0, send_r.y, 26.0, 26.0);
    let text_area = UiRect::new(
        comp_r.x + 10.0,
        comp_r.y + 8.0,
        (comp_r.w - 20.0).max(40.0),
        (comp_r.h - 40.0).max(20.0),
    );
    let comp_style = TextStyle::ui(12.0, theme::active_theme().text_primary);
    if state.chat.composer.text.is_empty() {
        let placeholder = if state.chat.is_working() {
            "Type \"status?\" or queue next edit…"
        } else if !state.chat.pending_images.is_empty() {
            "Add a note about the image(s) or press Enter…"
        } else {
            "Describe edits or paste image (Ctrl+V)…"
        };
        text.draw_wrapped(ui, text_area, placeholder, TextStyle::ui(12.0, theme::active_theme().text_muted));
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
            theme::active_theme().accent_hover,
        );
    }

    // Subtle hint on bottom-left of composer
    text.draw_label(
        ui,
        UiRect::new(comp_r.x + 10.0, send_r.y, (attach_img_r.x - comp_r.x - 14.0).max(20.0), 26.0),
        if state.chat.pending_images.is_empty() {
            "Ctrl+V image"
        } else {
            "Image attached"
        },
        TextStyle::ui(9.5, theme::active_theme().text_muted),
    );

    if draw_icon_button(
        ui,
        text,
        hits,
        input,
        "chat:attach_image",
        attach_img_r,
        Icon::Image,
        ButtonTone::Subtle,
        12,
    )
    .clicked
    {
        state.open_file_dialog(FileDialogTarget::AttachChatImage);
    }

    if draw_icon_button(
        ui,
        text,
        hits,
        input,
        "chat:paste_image",
        paste_img_r,
        Icon::Paste,
        ButtonTone::Subtle,
        12,
    )
    .clicked
    {
        let root = state.project_root.clone().unwrap_or_else(|| {
            anakot_project::workspace::resolve_project_workspace(&state.manifest.root_dir)
        });
        match state.chat.paste_clipboard_image(&root) {
            Ok(Some(name)) => state.show_toast(format!("Pasted image: {name}")),
            Ok(None) => state.show_toast("No image found in clipboard"),
            Err(err) => state.show_toast(err),
        }
    }

    let send_clicked = draw_icon_button(
        ui,
        text,
        hits,
        input,
        "chat:send",
        send_r,
        if state.chat.is_working() { Icon::Bolt } else { Icon::Send },
        ButtonTone::Accent,
        12,
    )
    .clicked;

    if submitted || send_clicked {
        let _ = state.submit_ai_composer();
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
            theme::hex_alpha(0xcba6f7, 0.30)
        } else {
            theme::active_theme().accent_soft
        },
        theme::active_theme().radius_pill,
        theme::active_theme().accent,
        1.0,
    );
    let label = format!("{} · {} → Preview", chip.label, format_mm_ss(chip.time_sec));
    text.draw_label(
        ui,
        UiRect::new(rect.x + 8.0, rect.y, rect.w - 16.0, rect.h),
        &label,
        TextStyle::ui_bold(10.5, if hov { theme::active_theme().text_on_accent } else { theme::active_theme().accent_hover }),
    );
    if hov && input.mouse_pressed {
        Some((chip.time_sec, chip.label.clone()))
    } else {
        None
    }
}
