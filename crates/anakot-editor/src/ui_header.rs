//! Top 40px minimal studio header bar:
//! - Left: pane visibility toggles (Inspector Ctrl+1, Timeline Ctrl+2, AI Co-Editor Ctrl+3)
//! - Center: click-to-rename project title
//! - Right: subtle `Update vX.Y.Z` pill (when available), live pulsing mauve AI dot,
//!   Export (Ctrl+E), and Menu dropdown (Check for Updates / Shortcuts / Export).

use crate::state::EditorState;
use crate::ui_updater;
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme::{
    self, ACCENT_MAUVE, ACCENT_LAVENDER, BG_ELEVATED, BG_PANEL, BG_WINDOW, BORDER,
    BORDER_SUBTLE, RADIUS_CONTROL, STATUS_OK, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use anakot_ui::{
    draw_icon, draw_icon_button, draw_text_input, ButtonTone, HitMap, Icon, InputState, TextAlign,
    TextRenderer, TextStyle,
};

/// Render and handle the floating top-right Header Menu dropdown on `overlay`
/// BEFORE underlying studio panels handle pointer input (zero click-through!).
pub fn render_header_menu_popover(
    state: &mut EditorState,
    header_rect: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> bool {
    if !state.show_header_menu {
        return false;
    }

    let mw = 236.0;
    let mh = 155.0;
    let menu_r = UiRect::new(
        (header_rect.x + header_rect.w - mw - 10.0).max(8.0),
        header_rect.y + header_rect.h + 4.0,
        mw,
        mh,
    );
    overlay.push_shadow(menu_r, RADIUS_CONTROL, 12.0, theme::hex_alpha(0x000000, 0.6));
    overlay.push_rounded_rect(menu_r, BG_PANEL, RADIUS_CONTROL, BORDER, 1.0);

    let mut consumed = false;

    // Row 1: Check for Updates
    let r1 = UiRect::new(menu_r.x + 5.0, menu_r.y + 5.0, menu_r.w - 10.0, 28.0);
    if ui_updater::draw_header_menu_update_row(&mut state.updater, r1, overlay, text, hits, input) {
        state.show_header_menu = false;
        consumed = true;
    }

    // Row 2: Settings
    let r_settings = UiRect::new(menu_r.x + 5.0, menu_r.y + 34.0, menu_r.w - 10.0, 28.0);
    hits.register("header_menu:settings", r_settings, 50);
    let r_settings_hov = r_settings.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if r_settings_hov {
        overlay.push_rounded_rect(r_settings, BG_ELEVATED, 6.0, [0.0; 4], 0.0);
    }
    draw_icon(
        overlay,
        Icon::Settings,
        UiRect::new(r_settings.x + 8.0, r_settings.y + 7.5, 13.0, 13.0),
        if state.show_settings_modal {
            ACCENT_LAVENDER
        } else {
            TEXT_SECONDARY
        },
    );
    text.draw_label(
        overlay,
        UiRect::new(r_settings.x + 26.0, r_settings.y, 130.0, r_settings.h),
        "Settings",
        TextStyle::ui(11.5, TEXT_PRIMARY),
    );
    text.draw_label(
        overlay,
        UiRect::new(
            r_settings.x + 148.0,
            r_settings.y,
            r_settings.w - 156.0,
            r_settings.h,
        ),
        "Ctrl+,",
        TextStyle::mono(10.5, TEXT_MUTED).with_align(TextAlign::Right),
    );
    if r_settings_hov && input.mouse_pressed {
        state.open_settings();
        consumed = true;
    }

    // Row 3: Connect AI App (MCP)
    let r_mcp = UiRect::new(menu_r.x + 5.0, menu_r.y + 63.0, menu_r.w - 10.0, 28.0);
    hits.register("header_menu:mcp", r_mcp, 50);
    let r_mcp_hov = r_mcp.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if r_mcp_hov {
        overlay.push_rounded_rect(r_mcp, BG_ELEVATED, 6.0, [0.0; 4], 0.0);
    }
    draw_icon(
        overlay,
        Icon::Link,
        UiRect::new(r_mcp.x + 8.0, r_mcp.y + 7.5, 13.0, 13.0),
        if state.show_mcp_modal {
            ACCENT_LAVENDER
        } else {
            TEXT_SECONDARY
        },
    );
    text.draw_label(
        overlay,
        UiRect::new(r_mcp.x + 26.0, r_mcp.y, r_mcp.w - 34.0, r_mcp.h),
        "Connect AI App (MCP)",
        TextStyle::ui(11.5, TEXT_PRIMARY),
    );
    if r_mcp_hov && input.mouse_pressed {
        state.open_mcp_modal();
        consumed = true;
    }

    // Row 4: Keyboard Shortcuts
    let r2 = UiRect::new(menu_r.x + 5.0, menu_r.y + 92.0, menu_r.w - 10.0, 28.0);
    hits.register("header_menu:shortcuts", r2, 50);
    let r2_hov = r2.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if r2_hov {
        overlay.push_rounded_rect(r2, BG_ELEVATED, 6.0, [0.0; 4], 0.0);
    }
    draw_icon(
        overlay,
        Icon::Info,
        UiRect::new(r2.x + 8.0, r2.y + 7.5, 13.0, 13.0),
        TEXT_SECONDARY,
    );
    text.draw_label(
        overlay,
        UiRect::new(r2.x + 26.0, r2.y, 150.0, r2.h),
        "Keyboard Shortcuts",
        TextStyle::ui(11.5, TEXT_PRIMARY),
    );
    text.draw_label(
        overlay,
        UiRect::new(r2.x + 148.0, r2.y, r2.w - 156.0, r2.h),
        "?",
        TextStyle::mono(10.5, TEXT_MUTED).with_align(TextAlign::Right),
    );
    if r2_hov && input.mouse_pressed {
        state.open_shortcuts_modal();
        consumed = true;
    }

    // Row 5: Export Video (Ctrl+E)
    let r3 = UiRect::new(menu_r.x + 5.0, menu_r.y + 121.0, menu_r.w - 10.0, 28.0);
    hits.register("header_menu:export", r3, 50);
    let r3_hov = r3.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if r3_hov {
        overlay.push_rounded_rect(r3, BG_ELEVATED, 6.0, [0.0; 4], 0.0);
    }
    draw_icon(
        overlay,
        Icon::Export,
        UiRect::new(r3.x + 8.0, r3.y + 7.5, 13.0, 13.0),
        TEXT_SECONDARY,
    );
    text.draw_label(
        overlay,
        UiRect::new(r3.x + 26.0, r3.y, 120.0, r3.h),
        "Export Video",
        TextStyle::ui(11.5, TEXT_PRIMARY),
    );
    text.draw_label(
        overlay,
        UiRect::new(r3.x + 148.0, r3.y, r3.w - 156.0, r3.h),
        "Ctrl+E",
        TextStyle::mono(10.5, TEXT_MUTED).with_align(TextAlign::Right),
    );
    if r3_hov && input.mouse_pressed {
        state.show_export_modal = true;
        state.show_shortcuts_modal = false;
        state.show_settings_modal = false;
        state.show_mcp_modal = false;
        state.show_header_menu = false;
        consumed = true;
    }

    if input.mouse_pressed && !consumed {
        state.show_header_menu = false;
        consumed = true;
    }

    consumed
}

#[allow(clippy::too_many_arguments)]
pub fn render_header(
    state: &mut EditorState,
    rect: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
    brand_logo_uv: Option<[f32; 4]>,
) {
    ui.push_rect(rect, BG_WINDOW);
    ui.push_line(
        [rect.x, rect.y + rect.h - 0.5],
        [rect.x + rect.w, rect.y + rect.h - 0.5],
        1.0,
        BORDER_SUBTLE,
    );

    // Left brand mark + pane toggles: Inspector (Ctrl+1), Timeline (Ctrl+2), AI Co-Editor (Ctrl+3)
    let btn_size = 28.0;
    let btn_y = rect.y + (rect.h - btn_size) * 0.5;
    let logo_size = 24.0;
    let logo_rect = UiRect::new(
        rect.x + 9.0,
        rect.y + (rect.h - logo_size) * 0.5,
        logo_size,
        logo_size,
    );
    let logo_hov = logo_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if logo_hov {
        ui.push_rounded_rect(
            UiRect::new(
                logo_rect.x - 4.0,
                logo_rect.y - 4.0,
                logo_rect.w + 8.0,
                logo_rect.h + 8.0,
            ),
            BG_ELEVATED,
            7.0,
            BORDER_SUBTLE,
            1.0,
        );
    }
    crate::branding::draw_logo(ui, logo_rect, brand_logo_uv);
    hits.register("header:brand", logo_rect, 12);
    if logo_hov && input.mouse_pressed {
        state.go_to_welcome();
        return;
    }
    let mut lx = logo_rect.x + logo_rect.w + 8.0;

    let insp_tone = if state.layout_cfg.show_inspector {
        ButtonTone::Active
    } else {
        ButtonTone::Subtle
    };
    if draw_icon_button(
        ui,
        hits,
        input,
        "header:toggle_inspector",
        UiRect::new(lx, btn_y, btn_size, btn_size),
        Icon::PanelLeft,
        insp_tone,
        10,
    )
    .clicked
    {
        state.layout_cfg.show_inspector = !state.layout_cfg.show_inspector;
    }
    lx += btn_size + 6.0;

    let tl_tone = if state.layout_cfg.show_timeline {
        ButtonTone::Active
    } else {
        ButtonTone::Subtle
    };
    if draw_icon_button(
        ui,
        hits,
        input,
        "header:toggle_timeline",
        UiRect::new(lx, btn_y, btn_size, btn_size),
        Icon::PanelBottom,
        tl_tone,
        10,
    )
    .clicked
    {
        state.layout_cfg.show_timeline = !state.layout_cfg.show_timeline;
    }
    lx += btn_size + 6.0;

    let ai_tone = if state.layout_cfg.show_ai_panel {
        ButtonTone::AccentOutline
    } else {
        ButtonTone::Subtle
    };
    if draw_icon_button(
        ui,
        hits,
        input,
        "header:toggle_ai",
        UiRect::new(lx, btn_y, btn_size, btn_size),
        Icon::PanelRight,
        ai_tone,
        10,
    )
    .clicked
    {
        state.layout_cfg.show_ai_panel = !state.layout_cfg.show_ai_panel;
    }

    // Centered click-to-rename project title
    let title_w = (rect.w * 0.30).clamp(150.0, 290.0);
    let title_rect = UiRect::new(
        rect.x + (rect.w - title_w) * 0.5,
        rect.y + 6.0,
        title_w,
        rect.h - 12.0,
    );
    if state.editing_header_title {
        let res = draw_text_input(
            ui,
            text,
            hits,
            input,
            "header:title_input",
            title_rect,
            &mut state.header_title_edit,
            "Project Name",
            false,
            state.time_sec,
            12,
        );
        if res.cancelled {
            state.header_title_edit.set_text(&state.manifest.name);
            state.editing_header_title = false;
        } else if res.submitted || !input.is_focused("header:title_input") {
            let trimmed = state.header_title_edit.text.trim().to_string();
            if !trimmed.is_empty() && trimmed != state.manifest.name {
                let mut next = state.manifest.clone();
                next.name = trimmed;
                state.commit_manifest(next);
            } else {
                state.header_title_edit.set_text(&state.manifest.name);
            }
            state.editing_header_title = false;
        }
    } else {
        hits.register("header:title", title_rect, 10);
        let hovered = title_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
        if hovered {
            ui.push_rounded_rect(
                title_rect,
                theme::BG_INPUT,
                RADIUS_CONTROL,
                BORDER_SUBTLE,
                1.0,
            );
        }
        text.draw_label(
            ui,
            title_rect,
            &state.manifest.name,
            TextStyle::ui_bold(13.5, TEXT_PRIMARY).with_align(TextAlign::Center),
        );
        if hovered && input.mouse_pressed {
            state.editing_header_title = true;
            state.header_title_edit.set_text(&state.manifest.name);
            input.focus("header:title_input");
        }
    }

    // Right actions: Menu + Export (Ctrl+E) + pulsing AI dot + optional Update vX.Y.Z badge
    let mut rx = rect.x + rect.w - 10.0;

    rx -= btn_size;
    if draw_icon_button(
        ui,
        hits,
        input,
        "header:menu",
        UiRect::new(rx, btn_y, btn_size, btn_size),
        Icon::Menu,
        if state.show_header_menu || state.show_shortcuts_modal {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        10,
    )
    .clicked
    {
        state.show_header_menu = !state.show_header_menu;
    }

    rx -= btn_size + 6.0;
    if draw_icon_button(
        ui,
        hits,
        input,
        "header:settings",
        UiRect::new(rx, btn_y, btn_size, btn_size),
        Icon::Settings,
        if state.show_settings_modal {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        10,
    )
    .clicked
    {
        if state.show_settings_modal {
            state.show_settings_modal = false;
        } else {
            state.open_settings();
        }
    }

    rx -= btn_size + 6.0;
    if draw_icon_button(
        ui,
        hits,
        input,
        "header:export",
        UiRect::new(rx, btn_y, btn_size, btn_size),
        Icon::Export,
        if state.show_export_modal {
            ButtonTone::Accent
        } else {
            ButtonTone::Subtle
        },
        10,
    )
    .clicked
    {
        state.show_export_modal = !state.show_export_modal;
        state.show_shortcuts_modal = false;
        state.show_settings_modal = false;
        state.show_mcp_modal = false;
        state.show_header_menu = false;
    }

    // Live AI status pill with pulsing mauve dot
    let ai_working = state.chat.is_working();
    let status_label = if ai_working { "AI Working" } else { "AI Ready" };
    let pill_w = if ai_working { 92.0 } else { 78.0 };
    rx -= pill_w + 8.0;
    let status_rect = UiRect::new(rx, btn_y + 2.0, pill_w, btn_size - 4.0);
    hits.register("header:ai_status", status_rect, 10);
    let hovered_ai = status_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if hovered_ai && input.mouse_pressed {
        state.layout_cfg.show_ai_panel = true;
    }

    let (pill_bg, pill_border, label_col) = if ai_working {
        (
            theme::ACCENT_SOFT,
            ACCENT_MAUVE,
            ACCENT_LAVENDER,
        )
    } else {
        (BG_ELEVATED, BORDER_SUBTLE, TEXT_SECONDARY)
    };
    ui.push_rounded_rect(status_rect, pill_bg, 12.0, pill_border, 1.0);

    let dot_cx = status_rect.x + 11.0;
    let dot_cy = status_rect.y + status_rect.h * 0.5;
    if ai_working {
        let pulse = 0.5 + 0.5 * (state.time_sec * 5.0).sin();
        ui.push_circle(
            dot_cx,
            dot_cy,
            4.0 + pulse * 3.0,
            theme::with_alpha(ACCENT_LAVENDER, 0.35 * (1.0 - pulse * 0.5)),
            [0.0; 4],
            0.0,
        );
        ui.push_circle(dot_cx, dot_cy, 3.6, ACCENT_LAVENDER, [0.0; 4], 0.0);
    } else {
        ui.push_circle(
            dot_cx,
            dot_cy,
            3.2,
            if state.follow_ai { STATUS_OK } else { TEXT_MUTED },
            [0.0; 4],
            0.0,
        );
    }
    text.draw_label(
        ui,
        UiRect::new(
            status_rect.x + 19.0,
            status_rect.y,
            status_rect.w - 23.0,
            status_rect.h,
        ),
        status_label,
        TextStyle::ui(11.0, label_col),
    );

    // Subtle `Update vX.Y.Z` pill when an update is available and user chose Later/Cancel
    if let Some(rel) = state.updater.available_badge.as_ref() {
        let badge_w = (76.0 + rel.version.len() as f32 * 5.5).clamp(92.0, 128.0);
        if rx - badge_w - 8.0 > title_rect.x + title_rect.w + 8.0 {
            rx -= badge_w + 8.0;
            let badge_r = UiRect::new(rx, btn_y + 2.0, badge_w, btn_size - 4.0);
            ui_updater::draw_header_update_pill(&mut state.updater, badge_r, ui, text, hits, input);
        }
    }
}
