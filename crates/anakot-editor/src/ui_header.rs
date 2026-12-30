//! Top 40px minimal studio header bar:
//! - Left: back-to-Projects brand control + pane visibility toggles
//!   (Inspector Ctrl+1, Timeline Ctrl+2, AI Co-Editor Ctrl+3)
//! - Center: click-to-rename project title
//! - Right: optional `Update vX.Y.Z` pill, Workspace preset selector
//!   (`Edit | Effects | AI | Preview` + Reset Layout), Export (Ctrl+E),
//!   Settings (Ctrl+,), and Menu dropdown.

use crate::state::EditorState;
use crate::ui_updater;
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme::{
    BG_ACTIVE_CONTROL, BG_ELEVATED, BG_INPUT, BG_INPUT_HOVER, BG_WINDOW, BORDER, BORDER_SUBTLE,
    RADIUS_CONTROL, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use anakot_ui::{
    draw_icon, draw_icon_button, draw_popover_frame, draw_popover_row, draw_text_input, ButtonTone,
    HitMap, Icon, InputState, TextAlign, TextRenderer, TextStyle, WorkspacePreset,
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
    draw_popover_frame(overlay, menu_r);

    let mut consumed = false;

    // Row 1: Check for Updates
    let r1 = UiRect::new(menu_r.x + 5.0, menu_r.y + 5.0, menu_r.w - 10.0, 28.0);
    if ui_updater::draw_header_menu_update_row(&mut state.updater, r1, overlay, text, hits, input) {
        state.show_header_menu = false;
        consumed = true;
    }

    // Row 2: Settings
    let r_settings = UiRect::new(menu_r.x + 5.0, menu_r.y + 34.0, menu_r.w - 10.0, 28.0);
    if draw_popover_row(
        overlay,
        text,
        hits,
        input,
        "header_menu:settings",
        r_settings,
        "Settings",
        Some(Icon::Settings),
        Some("Ctrl+,"),
        state.show_settings_modal,
        50,
    )
    .clicked
    {
        state.open_settings();
        consumed = true;
    }

    // Row 3: Connect AI App (MCP)
    let r_mcp = UiRect::new(menu_r.x + 5.0, menu_r.y + 63.0, menu_r.w - 10.0, 28.0);
    if draw_popover_row(
        overlay,
        text,
        hits,
        input,
        "header_menu:mcp",
        r_mcp,
        "Connect AI App (MCP)",
        Some(Icon::Link),
        None,
        state.show_mcp_modal,
        50,
    )
    .clicked
    {
        state.open_mcp_modal();
        consumed = true;
    }

    // Row 4: Keyboard Shortcuts
    let r2 = UiRect::new(menu_r.x + 5.0, menu_r.y + 92.0, menu_r.w - 10.0, 28.0);
    if draw_popover_row(
        overlay,
        text,
        hits,
        input,
        "header_menu:shortcuts",
        r2,
        "Keyboard Shortcuts",
        Some(Icon::Info),
        Some("?"),
        state.show_shortcuts_modal,
        50,
    )
    .clicked
    {
        state.open_shortcuts_modal();
        consumed = true;
    }

    // Row 5: Export Video (Ctrl+E)
    let r3 = UiRect::new(menu_r.x + 5.0, menu_r.y + 121.0, menu_r.w - 10.0, 28.0);
    if draw_popover_row(
        overlay,
        text,
        hits,
        input,
        "header_menu:export",
        r3,
        "Export Video",
        Some(Icon::Export),
        Some("Ctrl+E"),
        state.show_export_modal,
        50,
    )
    .clicked
    {
        state.show_export_modal = true;
        state.show_shortcuts_modal = false;
        state.show_settings_modal = false;
        state.show_mcp_modal = false;
        state.show_header_menu = false;
        state.show_workspace_menu = false;
        consumed = true;
    }

    if input.mouse_pressed && !consumed {
        state.show_header_menu = false;
        consumed = true;
    }

    consumed
}

/// Render and handle the floating Workspace / Layout preset menu on `overlay`
/// BEFORE underlying studio panels handle pointer input (zero click-through!).
pub fn render_workspace_menu_popover(
    state: &mut EditorState,
    header_rect: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> bool {
    if !state.show_workspace_menu {
        return false;
    }

    let mw = 220.0;
    let row_h = 28.0;
    // 4 preset rows + 1 divider (9px) + 1 Reset Layout row + 10px vertical padding
    let mh = 5.0 + 4.0 * row_h + 9.0 + row_h + 5.0;
    // Anchor under the workspace trigger button (just left of Export/Settings/Menu)
    let anchor_right = header_rect.x + header_rect.w - 10.0 - 3.0 * (28.0 + 6.0);
    let min_x = header_rect.x + 8.0;
    let max_x = (header_rect.x + header_rect.w - mw - 8.0).max(min_x);
    let menu_x = (anchor_right - mw).clamp(min_x, max_x);
    let menu_r = UiRect::new(menu_x, header_rect.y + header_rect.h + 4.0, mw, mh);
    draw_popover_frame(overlay, menu_r);

    let mut consumed = false;
    let mut ry = menu_r.y + 5.0;
    let active = state.workspace_prefs.active_preset;

    for preset in WorkspacePreset::ALL {
        let row_r = UiRect::new(menu_r.x + 5.0, ry, menu_r.w - 10.0, row_h);
        let id = match preset {
            WorkspacePreset::Edit => "header:workspace_menu:edit",
            WorkspacePreset::Effects => "header:workspace_menu:effects",
            WorkspacePreset::Ai => "header:workspace_menu:ai",
            WorkspacePreset::Preview => "header:workspace_menu:preview",
        };
        let shortcut = match preset {
            WorkspacePreset::Preview => Some("F"),
            _ => None,
        };
        if draw_popover_row(
            overlay,
            text,
            hits,
            input,
            id,
            row_r,
            preset.label(),
            None,
            shortcut,
            active == preset,
            50,
        )
        .clicked
        {
            state.select_workspace_preset(preset);
            consumed = true;
        }
        ry += row_h;
    }

    // Divider line
    let div_y = ry + 4.5;
    overlay.push_line(
        [menu_r.x + 10.0, div_y],
        [menu_r.x + menu_r.w - 10.0, div_y],
        1.0,
        BORDER_SUBTLE,
    );
    ry += 9.0;

    // Reset Layout row
    let reset_r = UiRect::new(menu_r.x + 5.0, ry, menu_r.w - 10.0, row_h);
    if draw_popover_row(
        overlay,
        text,
        hits,
        input,
        "header:workspace_menu:reset",
        reset_r,
        "Reset Layout",
        Some(Icon::Reset),
        None,
        false,
        50,
    )
    .clicked
    {
        state.reset_workspace_layout();
        consumed = true;
    }

    if input.mouse_pressed && !consumed {
        state.show_workspace_menu = false;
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

    let btn_size = 28.0;
    let btn_y = rect.y + (rect.h - btn_size) * 0.5;
    let compact_header = rect.w < 1040.0;

    // Left: back-to-Projects brand control + pane toggles (Inspector Ctrl+1, Timeline Ctrl+2)
    let brand_w = if compact_header { 34.0 } else { 44.0 };
    let brand_rect = UiRect::new(rect.x + 8.0, btn_y, brand_w, btn_size);
    let brand_hov = brand_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if brand_hov {
        ui.push_rounded_rect(brand_rect, BG_ELEVATED, 7.0, BORDER_SUBTLE, 1.0);
    }
    if !compact_header {
        draw_icon(
            ui,
            text,
            Icon::ChevronLeft,
            UiRect::new(brand_rect.x + 3.0, brand_rect.y + 8.0, 11.0, 12.0),
            if brand_hov { TEXT_PRIMARY } else { TEXT_MUTED },
        );
    }
    let logo_size = 22.0;
    let logo_x = if compact_header {
        brand_rect.x + (brand_rect.w - logo_size) * 0.5
    } else {
        brand_rect.x + 16.0
    };
    let logo_rect = UiRect::new(
        logo_x,
        brand_rect.y + (brand_rect.h - logo_size) * 0.5,
        logo_size,
        logo_size,
    );
    crate::branding::draw_logo(ui, text, logo_rect, brand_logo_uv);
    hits.register("header:brand", brand_rect, 12);
    if brand_hov && input.mouse_pressed {
        state.go_to_welcome();
        return;
    }

    let mut lx = brand_rect.x + brand_rect.w + 8.0;

    let insp_tone = if state.layout_cfg.show_inspector && !state.layout_cfg.fullscreen_preview {
        ButtonTone::Active
    } else {
        ButtonTone::Subtle
    };
    if draw_icon_button(
        ui,
        text,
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
        state.toggle_inspector_pane();
    }
    lx += btn_size + 6.0;

    let tl_tone = if state.layout_cfg.show_timeline && !state.layout_cfg.fullscreen_preview {
        ButtonTone::Active
    } else {
        ButtonTone::Subtle
    };
    if draw_icon_button(
        ui,
        text,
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
        state.toggle_timeline_pane();
    }
    lx += btn_size + 6.0;

    let ai_tone = if state.layout_cfg.show_ai_panel && !state.layout_cfg.fullscreen_preview {
        ButtonTone::Active
    } else {
        ButtonTone::Subtle
    };
    if draw_icon_button(
        ui,
        text,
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
        state.toggle_ai_pane();
    }
    lx += btn_size + 6.0;

    // Right actions (laid out right-to-left so center title can clamp against exact bounds):
    // Menu | Settings | Export | Workspace menu | optional Update badge
    let mut rx = rect.x + rect.w - 10.0;

    rx -= btn_size;
    if draw_icon_button(
        ui,
        text,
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
        state.show_workspace_menu = false;
    }

    rx -= btn_size + 6.0;
    if draw_icon_button(
        ui,
        text,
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
        text,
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
        state.show_workspace_menu = false;
    }

    // Workspace / Layout preset dropdown trigger
    let preset_label = state.workspace_prefs.active_preset.label();
    let ws_w = if compact_header { 74.0 } else { 88.0 };
    rx -= ws_w + 6.0;
    let ws_rect = UiRect::new(rx, btn_y + 1.0, ws_w, btn_size - 2.0);
    hits.register("header:workspace_menu", ws_rect, 10);
    let ws_hov = ws_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let ws_bg = if state.show_workspace_menu {
        BG_ACTIVE_CONTROL
    } else if ws_hov {
        BG_INPUT_HOVER
    } else {
        BG_ELEVATED
    };
    let ws_border = if state.show_workspace_menu || ws_hov {
        BORDER
    } else {
        BORDER_SUBTLE
    };
    ui.push_rounded_rect(ws_rect, ws_bg, 7.0, ws_border, 1.0);
    draw_icon(
        ui,
        text,
        Icon::Layout,
        UiRect::new(ws_rect.x + 7.0, ws_rect.y + 6.5, 13.0, 13.0),
        if state.show_workspace_menu {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        },
    );
    text.draw_label(
        ui,
        UiRect::new(ws_rect.x + 23.0, ws_rect.y, (ws_rect.w - 39.0).max(16.0), ws_rect.h),
        preset_label,
        TextStyle::ui(11.0, TEXT_PRIMARY),
    );
    draw_icon(
        ui,
        text,
        Icon::ChevronDown,
        UiRect::new(ws_rect.x + ws_rect.w - 15.0, ws_rect.y + 8.0, 10.0, 10.0),
        TEXT_MUTED,
    );
    if ws_hov && input.mouse_pressed {
        state.show_workspace_menu = !state.show_workspace_menu;
        state.show_header_menu = false;
    }

    // Center zone: click-to-rename project title, clamped strictly between
    // left pane toggles (`lx`) and right controls (`rx`) so it never overlaps at any width.
    let min_center_x = lx + 10.0;
    let max_center_right = rx - 10.0;
    let avail_center_w = (max_center_right - min_center_x).max(80.0);

    let title_style = TextStyle::ui_bold(13.0, TEXT_PRIMARY).with_align(TextAlign::Center);
    let (measured_title_w, _) = text.measure_line(&state.manifest.name, title_style);
    let desired_title_w = if state.editing_header_title {
        (rect.w * 0.24).clamp(150.0, 260.0)
    } else {
        (measured_title_w + 22.0).clamp(96.0, 260.0)
    };
    let title_w = desired_title_w.min(avail_center_w);
    let group_w = title_w;

    let ideal_group_x = rect.x + (rect.w - group_w) * 0.5;
    let group_x = ideal_group_x.clamp(min_center_x, (max_center_right - group_w).max(min_center_x));

    let title_rect = UiRect::new(group_x, rect.y + 6.0, title_w, rect.h - 12.0);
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
            ui.push_rounded_rect(title_rect, BG_INPUT, RADIUS_CONTROL, BORDER_SUBTLE, 1.0);
        }
        text.draw_label(
            ui,
            title_rect,
            &state.manifest.name,
            TextStyle::ui_bold(13.0, TEXT_PRIMARY).with_align(TextAlign::Center),
        );
        if hovered && input.mouse_pressed {
            state.editing_header_title = true;
            state.header_title_edit.set_text(&state.manifest.name);
            input.focus("header:title_input");
        }
    }

    // Subtle `Update vX.Y.Z` pill when an update is available and user chose Later/Cancel,
    // placed left of the Workspace menu only when it fits without touching the center title.
    if let Some(rel) = state.updater.available_badge.as_ref() {
        let badge_w = (76.0 + rel.version.len() as f32 * 5.5).clamp(92.0, 128.0);
        let group_right = group_x + group_w;
        if rx - badge_w - 8.0 > group_right + 8.0 {
            rx -= badge_w + 8.0;
            let badge_r = UiRect::new(rx, btn_y + 2.0, badge_w, btn_size - 4.0);
            ui_updater::draw_header_update_pill(&mut state.updater, badge_r, ui, text, hits, input);
        }
    }
}
