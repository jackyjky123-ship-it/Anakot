//! External AI Apps (MCP) modal allowing users to connect Antigravity App,
//! Claude Desktop, ChatGPT Codex, and OpenCode Desktop to Anakot Studio.

use crate::state::EditorState;
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_mcp::clients::{ClientConfigStatus, McpClientApp};
use anakot_ui::theme;
use anakot_ui::{
    draw_icon, draw_icon_button, draw_text_button, ButtonTone, HitMap, Icon, InputState,
    TextAlign, TextRenderer, TextStyle,
};

fn shorten_path(raw: &str, max_chars: usize) -> String {
    let count = raw.chars().count();
    if count <= max_chars {
        return raw.to_string();
    }
    let tail: String = raw
        .chars()
        .skip(count.saturating_sub(max_chars.saturating_sub(1)))
        .collect();
    format!("…{tail}")
}

#[allow(clippy::too_many_arguments)]
fn draw_bridge_toggle_row(
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    rect: UiRect,
    enabled: bool,
    port: Option<u16>,
    call_count: u64,
    last_tool: Option<&str>,
) -> bool {
    hits.register("mcp:toggle_bridge", rect, 66);
    let hov = rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    overlay.push_rounded_rect(rect, theme::active_theme().bg_canvas, theme::active_theme().radius_control, theme::active_theme().border_subtle, 1.0);

    let title_w = (rect.w - 72.0).max(80.0);
    text.draw_label(
        overlay,
        UiRect::new(rect.x + 12.0, rect.y + 8.0, title_w, 16.0),
        "MCP Live Bridge",
        TextStyle::ui_bold(12.0, theme::active_theme().text_primary),
    );
    let status_line = match (enabled, port) {
        (true, Some(p)) if call_count > 0 => {
            if let Some(tool) = last_tool {
                format!("Active · 127.0.0.1:{p} · {call_count} call(s) (last: {tool})")
            } else {
                format!("Active · 127.0.0.1:{p} · {call_count} call(s)")
            }
        }
        (true, Some(p)) => format!("Active · Listening on 127.0.0.1:{p}"),
        (true, None) => "Starting on localhost… (or run `anakot --mcp`)".to_string(),
        (false, _) => "Disabled · External apps can still edit project files".to_string(),
    };
    text.draw_label(
        overlay,
        UiRect::new(rect.x + 12.0, rect.y + 26.0, title_w, 14.0),
        &status_line,
        TextStyle::ui(10.0, if enabled && port.is_some() { theme::active_theme().status_ok } else { theme::active_theme().text_muted }),
    );
    text.draw_label(
        overlay,
        UiRect::new(rect.x + 12.0, rect.y + 42.0, title_w, 13.0),
        "Use your preferred desktop AI app instead of the built-in chat panel.",
        TextStyle::ui(9.5, theme::active_theme().text_secondary),
    );

    let sw_w = 38.0;
    let sw_h = 20.0;
    let sw_r = UiRect::new(
        rect.x + rect.w - sw_w - 12.0,
        rect.y + 14.0,
        sw_w,
        sw_h,
    );
    let (fill, border) = if enabled {
        (
            if hov { theme::active_theme().accent_hover } else { theme::active_theme().accent },
            theme::active_theme().accent_hover,
        )
    } else {
        (theme::active_theme().bg_input, if hov { theme::active_theme().border } else { theme::active_theme().border_subtle })
    };
    overlay.push_rounded_rect(sw_r, fill, sw_h * 0.5, border, 1.0);
    let knob_x = if enabled {
        sw_r.x + sw_w - 10.0
    } else {
        sw_r.x + 10.0
    };
    overlay.push_circle(
        knob_x,
        sw_r.y + sw_h * 0.5,
        6.5,
        if enabled { theme::active_theme().text_primary } else { theme::active_theme().text_secondary },
        [0.0; 4],
        0.0,
    );

    hov && input.mouse_pressed
}

/// Render the External AI Apps (MCP) modal on `overlay`.
pub fn render_mcp_modal(
    state: &mut EditorState,
    win: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) {
    if state.active_modal() != crate::state::ActiveModal::Mcp {
        return;
    }

    if state.mcp_client_reports.is_empty() {
        state.refresh_mcp_clients();
    }

    overlay.push_rect(win, theme::active_theme().scrim);
    let mw = 560.0_f32.min(win.w - 28.0);
    let mh = 510.0_f32.min(win.h - 24.0);
    let mr = UiRect::new((win.w - mw) * 0.5, (win.h - mh) * 0.5, mw, mh);
    hits.register("modal:mcp_backdrop", win, 55);
    hits.register("modal:mcp_card", mr, 58);

    if input.mouse_pressed && !mr.contains(input.mouse_pos[0], input.mouse_pos[1]) {
        state.close_modal();
        return;
    }

    overlay.push_shadow(mr, theme::active_theme().radius_card, theme::active_theme().shadow_modal_blur, theme::active_theme().shadow_modal);
    overlay.push_rounded_rect(mr, theme::active_theme().bg_panel, theme::active_theme().radius_card, theme::active_theme().border, 1.0);

    // Header
    draw_icon(
        overlay,
        text,
        Icon::Link,
        UiRect::new(mr.x + 16.0, mr.y + 14.0, 16.0, 16.0),
        theme::active_theme().accent_hover,
    );
    text.draw_label(
        overlay,
        UiRect::new(mr.x + 38.0, mr.y + 11.0, mr.w - 84.0, 22.0),
        "External AI Apps (MCP)",
        TextStyle::ui_bold(14.0, theme::active_theme().text_primary),
    );
    if draw_icon_button(
        overlay,
        text,
        hits,
        input,
        "modal:close_mcp",
        UiRect::new(mr.x + mr.w - 36.0, mr.y + 10.0, 24.0, 24.0),
        Icon::Close,
        ButtonTone::Subtle,
        70,
    )
    .clicked
    {
        state.close_modal();
        return;
    }
    overlay.push_line(
        [mr.x + 14.0, mr.y + 42.0],
        [mr.x + mr.w - 14.0, mr.y + 42.0],
        1.0,
        theme::active_theme().border_subtle,
    );

    let ix = mr.x + 14.0;
    let iw = mr.w - 28.0;

    // Live Bridge card
    let bridge_r = UiRect::new(ix, mr.y + 52.0, iw, 62.0);
    let port = state.mcp_bridge.as_ref().map(|b| b.port());
    let toggle_bridge = draw_bridge_toggle_row(
        overlay,
        text,
        hits,
        input,
        bridge_r,
        state.settings.mcp_enabled,
        port,
        state.mcp_call_count,
        state.mcp_last_tool.as_deref(),
    );

    // Desktop AI Apps section
    let list_hdr_y = bridge_r.y + bridge_r.h + 12.0;
    text.draw_label(
        overlay,
        UiRect::new(ix + 2.0, list_hdr_y, iw - 100.0, 14.0),
        "DESKTOP AI PROVIDERS",
        TextStyle::ui_bold(10.0, theme::active_theme().text_secondary),
    );
    if draw_text_button(
        overlay,
        text,
        hits,
        input,
        "mcp:refresh",
        UiRect::new(ix + iw - 74.0, list_hdr_y - 4.0, 74.0, 20.0),
        "Refresh",
        Some(Icon::Reset),
        ButtonTone::Subtle,
        5.0,
        68,
    )
    .clicked
    {
        state.refresh_mcp_clients();
    }

    let reports = state.mcp_client_reports.clone();
    let mut connect_req: Option<McpClientApp> = None;
    let mut disconnect_req: Option<McpClientApp> = None;
    let mut copy_req: Option<McpClientApp> = None;

    let mut row_y = list_hdr_y + 20.0;
    let row_h = 54.0;
    let row_gap = 6.0;
    for (idx, report) in reports.iter().enumerate() {
        let rr = UiRect::new(ix, row_y, iw, row_h);
        overlay.push_rounded_rect(rr, theme::active_theme().bg_card, theme::active_theme().radius_control, theme::active_theme().border_subtle, 1.0);

        let (dot_col, status_col) = match &report.status {
            ClientConfigStatus::Connected => (theme::active_theme().status_ok, theme::active_theme().status_ok),
            ClientConfigStatus::OutdatedPath(_) => (theme::active_theme().status_warn, theme::active_theme().status_warn),
            ClientConfigStatus::ConfigError(_) => (theme::active_theme().status_err, theme::active_theme().status_err),
            ClientConfigStatus::NotConfigured => (theme::active_theme().text_muted, theme::active_theme().text_muted),
        };
        overlay.push_circle(rr.x + 14.0, rr.y + 18.0, 3.8, dot_col, [0.0; 4], 0.0);

        let copy_w = 54.0;
        let act_w = 88.0;
        let text_w = (rr.w - copy_w - act_w - 48.0).max(80.0);

        text.draw_label(
            overlay,
            UiRect::new(rr.x + 25.0, rr.y + 8.0, (text_w * 0.62).max(60.0), 17.0),
            &report.display_name,
            TextStyle::ui_bold(12.0, theme::active_theme().text_primary),
        );
        text.draw_label(
            overlay,
            UiRect::new(
                rr.x + 25.0 + (text_w * 0.62).max(60.0),
                rr.y + 9.0,
                (text_w * 0.38).max(50.0),
                15.0,
            ),
            report.status.label(),
            TextStyle::ui(10.0, status_col),
        );

        let path_str = shorten_path(&report.config_path.to_string_lossy(), 48);
        text.draw_label(
            overlay,
            UiRect::new(rr.x + 25.0, rr.y + 28.0, text_w, 16.0),
            &path_str,
            TextStyle::mono(9.5, theme::active_theme().text_muted),
        );

        let copy_r = UiRect::new(
            rr.x + rr.w - copy_w - 10.0,
            rr.y + (rr.h - 26.0) * 0.5,
            copy_w,
            26.0,
        );
        if draw_text_button(
            overlay,
            text,
            hits,
            input,
            &format!("mcp:copy:{idx}"),
            copy_r,
            "Copy",
            None,
            ButtonTone::Subtle,
            6.0,
            68,
        )
        .clicked
        {
            copy_req = Some(report.app);
        }

        let act_r = UiRect::new(copy_r.x - act_w - 6.0, copy_r.y, act_w, 26.0);
        match &report.status {
            ClientConfigStatus::Connected => {
                if draw_text_button(
                    overlay,
                    text,
                    hits,
                    input,
                    &format!("mcp:disconnect:{idx}"),
                    act_r,
                    "Disconnect",
                    None,
                    ButtonTone::Filled,
                    6.0,
                    68,
                )
                .clicked
                {
                    disconnect_req = Some(report.app);
                }
            }
            ClientConfigStatus::OutdatedPath(_) => {
                if draw_text_button(
                    overlay,
                    text,
                    hits,
                    input,
                    &format!("mcp:connect:{idx}"),
                    act_r,
                    "Update",
                    None,
                    ButtonTone::AccentOutline,
                    6.0,
                    68,
                )
                .clicked
                {
                    connect_req = Some(report.app);
                }
            }
            _ => {
                if draw_text_button(
                    overlay,
                    text,
                    hits,
                    input,
                    &format!("mcp:connect:{idx}"),
                    act_r,
                    "Connect",
                    None,
                    ButtonTone::Accent,
                    6.0,
                    68,
                )
                .clicked
                {
                    connect_req = Some(report.app);
                }
            }
        }

        row_y += row_h + row_gap;
    }

    // Status message banner (if any)
    let footer_y = mr.y + mr.h - 42.0;
    if let Some(msg) = &state.mcp_status_message {
        let banner_h = 30.0;
        if row_y + 4.0 + banner_h < footer_y {
            let br = UiRect::new(ix, (row_y + 4.0).min(footer_y - banner_h - 8.0), iw, banner_h);
            overlay.push_rounded_rect(
                br,
                theme::hex_alpha(0xcba6f7, 0.12),
                6.0,
                theme::active_theme().accent,
                1.0,
            );
            text.draw_label(
                overlay,
                UiRect::new(br.x + 10.0, br.y, br.w - 20.0, br.h),
                msg,
                TextStyle::ui(10.0, theme::active_theme().accent_hover),
            );
        }
    }

    // Footer actions
    if draw_text_button(
        overlay,
        text,
        hits,
        input,
        "mcp:copy_cmd",
        UiRect::new(ix, footer_y, 178.0, 30.0),
        "Copy \"anakot --mcp\"",
        Some(Icon::Copy),
        ButtonTone::Filled,
        theme::active_theme().radius_control,
        70,
    )
    .clicked
    {
        state.copy_mcp_command();
    }

    let hint_w = (iw - 278.0).max(40.0);
    text.draw_label(
        overlay,
        UiRect::new(ix + 186.0, footer_y, hint_w, 30.0),
        "Restart AI app after connecting",
        TextStyle::ui(9.5, theme::active_theme().text_muted).with_align(TextAlign::Center),
    );

    if draw_text_button(
        overlay,
        text,
        hits,
        input,
        "mcp:done",
        UiRect::new(mr.x + mr.w - 100.0, footer_y, 86.0, 30.0),
        "Done",
        None,
        ButtonTone::Accent,
        theme::active_theme().radius_control,
        70,
    )
    .clicked
    {
        state.close_modal();
        return;
    }

    // Apply mutations after drawing
    if toggle_bridge {
        state.set_mcp_enabled(!state.settings.mcp_enabled);
    }
    if let Some(app) = connect_req {
        state.connect_mcp_client(app);
    }
    if let Some(app) = disconnect_req {
        state.disconnect_mcp_client(app);
    }
    if let Some(app) = copy_req {
        state.copy_mcp_snippet(app);
    }
}
