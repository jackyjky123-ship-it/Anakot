//! Application Settings modal: General preferences (guides, ruler, snapping,
//! Follow-AI) and the Updates section with a direct Check for Updates button.

use crate::state::EditorState;
use crate::ui_updater::UpdaterUiPhase;
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme::{
    self, ACCENT_LAVENDER, ACCENT_MAUVE, BG_CANVAS, BG_INPUT, BG_PANEL, BORDER,
    BORDER_SUBTLE, RADIUS_CARD, RADIUS_CONTROL, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use anakot_ui::{
    draw_icon, draw_icon_button, draw_text_button, ButtonTone, HitMap, Icon, InputState,
    TextAlign, TextRenderer, TextStyle,
};

#[allow(clippy::too_many_arguments)]
fn draw_toggle_row(
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    id: &str,
    rect: UiRect,
    label: &str,
    subtitle: &str,
    value: bool,
) -> bool {
    hits.register(id, rect, 66);
    let hov = rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if hov {
        overlay.push_rounded_rect(rect, BG_INPUT, 6.0, [0.0; 4], 0.0);
    }

    text.draw_label(
        overlay,
        UiRect::new(rect.x + 10.0, rect.y + 3.0, (rect.w - 62.0).max(40.0), 15.0),
        label,
        TextStyle::ui(12.0, TEXT_PRIMARY),
    );
    text.draw_label(
        overlay,
        UiRect::new(rect.x + 10.0, rect.y + 19.0, (rect.w - 62.0).max(40.0), 12.0),
        subtitle,
        TextStyle::ui(10.0, TEXT_MUTED),
    );

    let sw_w = 38.0;
    let sw_h = 20.0;
    let sw_r = UiRect::new(
        rect.x + rect.w - sw_w - 10.0,
        rect.y + (rect.h - sw_h) * 0.5,
        sw_w,
        sw_h,
    );
    let (fill, border) = if value {
        (
            if hov { ACCENT_LAVENDER } else { ACCENT_MAUVE },
            ACCENT_LAVENDER,
        )
    } else {
        (BG_INPUT, if hov { BORDER } else { BORDER_SUBTLE })
    };
    overlay.push_rounded_rect(sw_r, fill, sw_h * 0.5, border, 1.0);
    let knob_x = if value {
        sw_r.x + sw_w - 10.0
    } else {
        sw_r.x + 10.0
    };
    overlay.push_circle(
        knob_x,
        sw_r.y + sw_h * 0.5,
        6.5,
        if value { TEXT_PRIMARY } else { TEXT_SECONDARY },
        [0.0; 4],
        0.0,
    );

    hov && input.mouse_pressed
}

/// Render the Settings modal on `overlay`. Returns `true` if it handled the click.
pub fn render_settings_modal(
    state: &mut EditorState,
    win: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) {
    if !state.show_settings_modal {
        return;
    }

    overlay.push_rect(win, theme::hex_alpha(0x000000, 0.58));
    let mw = 500.0_f32.min(win.w - 28.0);
    let mh = 516.0_f32.min(win.h - 24.0);
    let mr = UiRect::new((win.w - mw) * 0.5, (win.h - mh) * 0.5, mw, mh);
    hits.register("modal:settings_backdrop", win, 55);
    hits.register("modal:settings_card", mr, 58);

    if input.mouse_pressed && !mr.contains(input.mouse_pos[0], input.mouse_pos[1]) {
        state.show_settings_modal = false;
        return;
    }

    overlay.push_shadow(mr, RADIUS_CARD, 20.0, theme::hex_alpha(0x000000, 0.72));
    overlay.push_rounded_rect(mr, BG_PANEL, RADIUS_CARD, BORDER, 1.0);

    // Header
    draw_icon(
        overlay,
        text,
        Icon::Settings,
        UiRect::new(mr.x + 16.0, mr.y + 14.0, 16.0, 16.0),
        ACCENT_LAVENDER,
    );
    text.draw_label(
        overlay,
        UiRect::new(mr.x + 38.0, mr.y + 11.0, mr.w - 84.0, 22.0),
        "Settings",
        TextStyle::ui_bold(14.0, TEXT_PRIMARY),
    );
    if draw_icon_button(
        overlay,
        text,
        hits,
        input,
        "modal:close_settings",
        UiRect::new(mr.x + mr.w - 36.0, mr.y + 10.0, 24.0, 24.0),
        Icon::Close,
        ButtonTone::Subtle,
        70,
    )
    .clicked
    {
        state.show_settings_modal = false;
        return;
    }
    overlay.push_line(
        [mr.x + 14.0, mr.y + 42.0],
        [mr.x + mr.w - 14.0, mr.y + 42.0],
        1.0,
        BORDER_SUBTLE,
    );

    let ix = mr.x + 14.0;
    let iw = mr.w - 28.0;

    // General section
    text.draw_label(
        overlay,
        UiRect::new(ix + 2.0, mr.y + 50.0, iw - 4.0, 14.0),
        "GENERAL",
        TextStyle::ui_bold(10.0, TEXT_SECONDARY),
    );

    let rows: [(&str, &str, &str, bool); 4] = [
        (
            "settings:toggle_guides",
            "Safe-Area Guides",
            "Show title-safe and action-safe guides on the preview stage",
            state.settings.show_guides,
        ),
        (
            "settings:toggle_ruler",
            "Preview Ruler",
            "Enable pixel & angle measurements on the preview stage (R)",
            state.settings.show_ruler,
        ),
        (
            "settings:toggle_magnet",
            "Magnetic Snapping",
            "Snap clips to the playhead, markers, and clip edges (N)",
            state.settings.magnet_snap,
        ),
        (
            "settings:toggle_follow_ai",
            "Follow AI Playhead",
            "Auto-scrub the preview while the AI co-editor builds scenes",
            state.settings.follow_ai,
        ),
    ];

    let mut row_y = mr.y + 68.0;
    let row_h = 36.0;
    let mut toggle_clicks = [false; 4];
    for (idx, (id, label, subtitle, value)) in rows.iter().enumerate() {
        let row = UiRect::new(ix, row_y, iw, row_h);
        toggle_clicks[idx] = draw_toggle_row(
            overlay, text, hits, input, id, row, label, subtitle, *value,
        );
        row_y += row_h + 2.0;
    }

    // External AI (MCP) section
    let mcp_title_y = row_y + 6.0;
    text.draw_label(
        overlay,
        UiRect::new(ix + 2.0, mcp_title_y, iw - 110.0, 14.0),
        "EXTERNAL AI APPS (MCP)",
        TextStyle::ui_bold(10.0, TEXT_SECONDARY),
    );
    let mcp_card_y = mcp_title_y + 18.0;
    let mcp_card_h = 46.0;
    let mcp_card_r = UiRect::new(ix, mcp_card_y, iw, mcp_card_h);
    overlay.push_rounded_rect(mcp_card_r, BG_CANVAS, RADIUS_CONTROL, BORDER_SUBTLE, 1.0);
    let mcp_toggle_r = UiRect::new(
        mcp_card_r.x + 2.0,
        mcp_card_r.y + 4.0,
        (mcp_card_r.w - 118.0).max(120.0),
        38.0,
    );
    let mcp_sub = if let Some(b) = &state.mcp_bridge {
        format!("Live bridge on 127.0.0.1:{}", b.port())
    } else if state.settings.mcp_enabled {
        "Connect Antigravity, Claude, Codex, OpenCode".to_string()
    } else {
        "Bridge disabled — click Configure to enable".to_string()
    };
    let mcp_toggled = draw_toggle_row(
        overlay,
        text,
        hits,
        input,
        "settings:toggle_mcp",
        mcp_toggle_r,
        "External AI Bridge (MCP)",
        &mcp_sub,
        state.settings.mcp_enabled,
    );
    if draw_text_button(
        overlay,
        text,
        hits,
        input,
        "settings:open_mcp",
        UiRect::new(mcp_card_r.x + mcp_card_r.w - 108.0, mcp_card_r.y + 9.0, 98.0, 28.0),
        "Configure…",
        Some(Icon::Link),
        ButtonTone::AccentOutline,
        RADIUS_CONTROL,
        66,
    )
    .clicked
    {
        state.open_mcp_modal();
        return;
    }

    // Updates section
    let updates_title_y = mcp_card_y + mcp_card_h + 10.0;
    text.draw_label(
        overlay,
        UiRect::new(ix + 2.0, updates_title_y, iw - 4.0, 14.0),
        "UPDATES",
        TextStyle::ui_bold(10.0, TEXT_SECONDARY),
    );

    let card_y = updates_title_y + 20.0;
    let footer_y = mr.y + mr.h - 40.0;
    let card_h = (footer_y - 12.0 - card_y).max(100.0);
    let card_r = UiRect::new(ix, card_y, iw, card_h);
    overlay.push_rounded_rect(card_r, BG_CANVAS, RADIUS_CONTROL, BORDER_SUBTLE, 1.0);

    let current = state.updater.current_version.clone();
    let status = match &state.updater.phase {
        UpdaterUiPhase::Idle => {
            if let Some(rel) = &state.updater.available_badge {
                format!("Update v{} available", rel.version)
            } else {
                "Ready to check for updates".to_string()
            }
        }
        _ => state.updater.menu_status_label(),
    };
    text.draw_label(
        overlay,
        UiRect::new(card_r.x + 12.0, card_r.y + 8.0, (card_r.w - 176.0).max(80.0), 16.0),
        "Software Updates",
        TextStyle::ui_bold(12.5, TEXT_PRIMARY),
    );
    text.draw_label(
        overlay,
        UiRect::new(card_r.x + 12.0, card_r.y + 26.0, (card_r.w - 176.0).max(80.0), 14.0),
        &format!("Current version: v{current} · Linux x86_64"),
        TextStyle::ui(10.5, TEXT_SECONDARY),
    );
    text.draw_label(
        overlay,
        UiRect::new(card_r.x + 12.0, card_r.y + 42.0, (card_r.w - 176.0).max(80.0), 14.0),
        &status,
        TextStyle::ui(10.5, ACCENT_LAVENDER),
    );

    let busy = state.updater.is_busy();
    let check_label = if busy { "Checking…" } else { "Check for Updates" };
    if draw_text_button(
        overlay,
        text,
        hits,
        input,
        "settings:check_updates",
        UiRect::new(card_r.x + card_r.w - 154.0, card_r.y + 14.0, 142.0, 30.0),
        check_label,
        Some(Icon::Download),
        if busy { ButtonTone::Filled } else { ButtonTone::Accent },
        RADIUS_CONTROL,
        66,
    )
    .clicked
        && !busy
    {
        state.show_settings_modal = false;
        state.updater.trigger_manual_check();
    }

    overlay.push_line(
        [card_r.x + 10.0, card_r.y + 60.0],
        [card_r.x + card_r.w - 10.0, card_r.y + 60.0],
        1.0,
        BORDER_SUBTLE,
    );
    let auto_row = UiRect::new(
        card_r.x + 4.0,
        card_r.y + 63.0,
        card_r.w - 8.0,
        (card_r.h - 66.0).max(36.0),
    );
    let auto_clicked = draw_toggle_row(
        overlay,
        text,
        hits,
        input,
        "settings:toggle_auto_updates",
        auto_row,
        "Check for updates on launch",
        "Run a quiet background update check when Anakot starts",
        state.settings.auto_check_updates,
    );

    // Footer actions
    if draw_text_button(
        overlay,
        text,
        hits,
        input,
        "settings:reset_defaults",
        UiRect::new(mr.x + 14.0, footer_y, 146.0, 30.0),
        "Reset to Defaults",
        Some(Icon::Reset),
        ButtonTone::Filled,
        RADIUS_CONTROL,
        70,
    )
    .clicked
    {
        state.reset_settings();
    }

    text.draw_label(
        overlay,
        UiRect::new(mr.x + 170.0, footer_y, (mr.w - 270.0).max(20.0), 30.0),
        "Changes save automatically",
        TextStyle::ui(10.0, TEXT_MUTED).with_align(TextAlign::Center),
    );

    if draw_text_button(
        overlay,
        text,
        hits,
        input,
        "settings:done",
        UiRect::new(mr.x + mr.w - 100.0, footer_y, 86.0, 30.0),
        "Done",
        None,
        ButtonTone::Accent,
        RADIUS_CONTROL,
        70,
    )
    .clicked
    {
        state.show_settings_modal = false;
        return;
    }

    // Apply toggles after drawing so every control sees a consistent snapshot.
    if toggle_clicks[0] {
        state.settings.show_guides = !state.settings.show_guides;
    }
    if toggle_clicks[1] {
        state.settings.show_ruler = !state.settings.show_ruler;
    }
    if toggle_clicks[2] {
        state.settings.magnet_snap = !state.settings.magnet_snap;
    }
    if toggle_clicks[3] {
        state.settings.follow_ai = !state.settings.follow_ai;
    }
    if auto_clicked {
        state.settings.auto_check_updates = !state.settings.auto_check_updates;
    }
    if mcp_toggled {
        state.set_mcp_enabled(!state.settings.mcp_enabled);
    }
    if toggle_clicks.iter().any(|v| *v) || auto_clicked {
        state.apply_settings();
        let _ = state.persist_settings();
    }
}
