//! Projects Hub dashboard — quiet sidebar, searchable local project catalog,
//! built-in Demo Project row, per-row overflow menu (Open / Rename / Reveal /
//! Remove from List), calm empty state, and New Project / Open by Path modals.

use crate::state::{
    EditorState, FileDialogTarget, HubFilter, HUB_FPS_PRESETS, HUB_RESOLUTION_PRESETS,
};
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme;
use anakot_ui::{
    draw_icon, draw_icon_button, draw_popover_frame, draw_popover_row, draw_text_button,
    draw_text_input, ButtonTone, HitMap, Icon, InputState, TextAlign, TextRenderer, TextStyle,
};
use chrono::Utc;

/// Render and handle the floating per-row overflow menu (`⋯`) on `overlay`
/// BEFORE the underlying Projects hub handles pointer input (zero click-through!).
pub fn render_hub_overflow_popover(
    state: &mut EditorState,
    win: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> bool {
    let Some(entry_id) = state.hub.overflow_entry_id.clone() else {
        return false;
    };
    let Some(entry) = state.hub.catalog.find_by_id(&entry_id).cloned() else {
        state.hub.overflow_entry_id = None;
        state.hub.overflow_anchor = None;
        return false;
    };
    let anchor = state
        .hub
        .overflow_anchor
        .unwrap_or(UiRect::new(win.x + win.w - 240.0, win.y + 140.0, 28.0, 28.0));

    let missing = entry.is_missing();
    let mw = 204.0;
    let row_h = 28.0;
    let mh = if missing {
        10.0 + row_h
    } else {
        10.0 + 4.0 * row_h + 9.0
    };
    let min_x = win.x + 8.0;
    let max_x = (win.x + win.w - mw - 8.0).max(min_x);
    let menu_x = (anchor.x + anchor.w - mw).clamp(min_x, max_x);
    let mut menu_y = anchor.y + anchor.h + 4.0;
    if menu_y + mh > win.y + win.h - 8.0 {
        menu_y = (anchor.y - mh - 4.0).max(win.y + 8.0);
    }
    let menu_r = UiRect::new(menu_x, menu_y, mw, mh);
    draw_popover_frame(overlay, menu_r);

    let mut consumed = false;
    let mut ry = menu_r.y + 5.0;

    if !missing {
        let r_open = UiRect::new(menu_r.x + 5.0, ry, menu_r.w - 10.0, row_h);
        if draw_popover_row(
            overlay,
            text,
            hits,
            input,
            "hub:overflow:open",
            r_open,
            "Open",
            Some(Icon::Folder),
            None,
            false,
            60,
        )
        .clicked
        {
            state.hub.overflow_entry_id = None;
            state.hub.overflow_anchor = None;
            if let Err(err) = state.open_welcome_project(&entry.path) {
                state.welcome_error = Some(err);
            }
            return true;
        }
        ry += row_h;

        let r_rename = UiRect::new(menu_r.x + 5.0, ry, menu_r.w - 10.0, row_h);
        if draw_popover_row(
            overlay,
            text,
            hits,
            input,
            "hub:overflow:rename",
            r_rename,
            "Rename",
            Some(Icon::Edit),
            None,
            false,
            60,
        )
        .clicked
        {
            state.hub.overflow_entry_id = None;
            state.hub.overflow_anchor = None;
            state.hub.renaming_entry_id = Some(entry.id.clone());
            state.hub.rename_edit.set_text(&entry.name);
            input.focus("hub:rename_input");
            return true;
        }
        ry += row_h;

        let r_reveal = UiRect::new(menu_r.x + 5.0, ry, menu_r.w - 10.0, row_h);
        if draw_popover_row(
            overlay,
            text,
            hits,
            input,
            "hub:overflow:reveal",
            r_reveal,
            "Reveal in File Manager",
            Some(Icon::Link),
            None,
            false,
            60,
        )
        .clicked
        {
            state.reveal_hub_entry(&entry.id);
            return true;
        }
        ry += row_h;

        let div_y = ry + 4.5;
        overlay.push_line(
            [menu_r.x + 10.0, div_y],
            [menu_r.x + menu_r.w - 10.0, div_y],
            1.0,
            theme::active_theme().border_subtle,
        );
        ry += 9.0;
    }

    let r_remove = UiRect::new(menu_r.x + 5.0, ry, menu_r.w - 10.0, row_h);
    if draw_popover_row(
        overlay,
        text,
        hits,
        input,
        "hub:overflow:remove",
        r_remove,
        "Remove from List",
        Some(Icon::Trash),
        None,
        false,
        60,
    )
    .clicked
    {
        state.remove_hub_entry(&entry.id);
        consumed = true;
    }

    if input.mouse_pressed && !consumed {
        state.hub.overflow_entry_id = None;
        state.hub.overflow_anchor = None;
        consumed = true;
    }

    consumed
}

/// Render and handle hub-specific modals (`New Project` and `Open Project Folder` path fallback).
pub fn render_hub_modals(
    state: &mut EditorState,
    win: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    if state.hub.new_modal.open {
        render_new_project_modal(state, win, overlay, text, hits, input);
    } else if state.hub.open_path_modal_open {
        render_open_path_modal(state, win, overlay, text, hits, input);
    }
}

fn render_new_project_modal(
    state: &mut EditorState,
    win: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    overlay.push_rect(win, theme::active_theme().scrim);

    let mw = (win.w - 48.0).clamp(360.0, 488.0);
    let has_err = state.hub.new_modal.error.is_some();
    let mh = if has_err { 384.0 } else { 344.0 };
    let card = UiRect::new(
        win.x + (win.w - mw) * 0.5,
        win.y + (win.h - mh) * 0.5,
        mw,
        mh,
    );
    overlay.push_shadow(card, theme::active_theme().radius_card, 18.0, theme::active_theme().shadow_popover);
    overlay.push_rounded_rect(card, theme::active_theme().bg_panel, theme::active_theme().radius_card, theme::active_theme().border, 1.0);
    hits.register("modal:new_project_card", card, 70);

    // Header
    text.draw_label(
        overlay,
        UiRect::new(card.x + 20.0, card.y + 16.0, card.w - 64.0, 24.0),
        "New Project",
        TextStyle::ui_bold(15.0, theme::active_theme().text_primary),
    );
    let close_r = UiRect::new(card.x + card.w - 42.0, card.y + 14.0, 26.0, 26.0);
    if draw_icon_button(
        overlay,
        text,
        hits,
        input,
        "hub:new_modal:close",
        close_r,
        Icon::Close,
        ButtonTone::Subtle,
        75,
    )
    .clicked
    {
        state.close_modal();
        return;
    }

    let inner_x = card.x + 20.0;
    let inner_w = card.w - 40.0;
    let mut y = card.y + 54.0;

    // Project Name
    text.draw_label(
        overlay,
        UiRect::new(inner_x, y, inner_w, 16.0),
        "Project Name",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    y += 20.0;
    let name_res = draw_text_input(
        overlay,
        text,
        hits,
        input,
        "hub:new_modal:name",
        UiRect::new(inner_x, y, inner_w, 32.0),
        &mut state.hub.new_modal.name_edit,
        "Untitled Project",
        false,
        state.time_sec,
        75,
    );
    y += 44.0;

    // Location + Browse
    text.draw_label(
        overlay,
        UiRect::new(inner_x, y, inner_w, 16.0),
        "Location",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    y += 20.0;
    let browse_w = 82.0;
    let loc_res = draw_text_input(
        overlay,
        text,
        hits,
        input,
        "hub:new_modal:location",
        UiRect::new(inner_x, y, (inner_w - browse_w - 8.0).max(120.0), 32.0),
        &mut state.hub.new_modal.location_edit,
        "/path/to/projects",
        false,
        state.time_sec,
        75,
    );
    if draw_text_button(
        overlay,
        text,
        hits,
        input,
        "hub:new_modal:browse",
        UiRect::new(inner_x + inner_w - browse_w, y, browse_w, 32.0),
        "Browse",
        None,
        ButtonTone::Filled,
        theme::active_theme().radius_control,
        75,
    )
    .clicked
    {
        state.open_file_dialog(FileDialogTarget::PickNewProjectLocation);
    }
    y += 44.0;

    // Resolution Preset
    text.draw_label(
        overlay,
        UiRect::new(inner_x, y, inner_w, 16.0),
        "Resolution",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    y += 20.0;
    let gap = 6.0;
    let res_w = (inner_w - gap * 3.0) / 4.0;
    for (idx, &(label, _, _)) in HUB_RESOLUTION_PRESETS.iter().enumerate() {
        let r = UiRect::new(inner_x + idx as f32 * (res_w + gap), y, res_w, 28.0);
        let active = state.hub.new_modal.resolution_idx == idx;
        if draw_text_button(
            overlay,
            text,
            hits,
            input,
            &format!("hub:new_modal:res:{idx}"),
            r,
            label,
            None,
            if active {
                ButtonTone::AccentOutline
            } else {
                ButtonTone::Filled
            },
            6.0,
            75,
        )
        .clicked
        {
            state.hub.new_modal.resolution_idx = idx;
        }
    }
    y += 40.0;

    // Frame Rate Preset
    text.draw_label(
        overlay,
        UiRect::new(inner_x, y, inner_w, 16.0),
        "Frame Rate",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    y += 20.0;
    let fps_w = (inner_w - gap * 2.0) / 3.0;
    for (idx, &(label, _)) in HUB_FPS_PRESETS.iter().enumerate() {
        let r = UiRect::new(inner_x + idx as f32 * (fps_w + gap), y, fps_w, 28.0);
        let active = state.hub.new_modal.fps_idx == idx;
        if draw_text_button(
            overlay,
            text,
            hits,
            input,
            &format!("hub:new_modal:fps:{idx}"),
            r,
            label,
            None,
            if active {
                ButtonTone::AccentOutline
            } else {
                ButtonTone::Filled
            },
            6.0,
            75,
        )
        .clicked
        {
            state.hub.new_modal.fps_idx = idx;
        }
    }
    y += 38.0;

    if let Some(err) = state.hub.new_modal.error.clone() {
        let err_r = UiRect::new(inner_x, y, inner_w, 30.0);
        overlay.push_rounded_rect(
            err_r,
            theme::hex_alpha(0xf38ba8, 0.14),
            6.0,
            theme::active_theme().status_err,
            1.0,
        );
        text.draw_label(
            overlay,
            UiRect::new(err_r.x + 10.0, err_r.y, err_r.w - 20.0, err_r.h),
            &err,
            TextStyle::ui(11.0, theme::active_theme().status_err),
        );
    }

    // Footer buttons
    let btn_y = card.y + card.h - 48.0;
    let create_w = 132.0;
    let cancel_w = 84.0;
    let cancel_r = UiRect::new(
        card.x + card.w - 20.0 - create_w - 8.0 - cancel_w,
        btn_y,
        cancel_w,
        32.0,
    );
    let create_r = UiRect::new(card.x + card.w - 20.0 - create_w, btn_y, create_w, 32.0);

    let cancel_clicked = draw_text_button(
        overlay,
        text,
        hits,
        input,
        "hub:new_modal:cancel",
        cancel_r,
        "Cancel",
        None,
        ButtonTone::Filled,
        theme::active_theme().radius_control,
        75,
    )
    .clicked;

    let create_clicked = draw_text_button(
        overlay,
        text,
        hits,
        input,
        "hub:new_modal:create",
        create_r,
        "Create Project",
        Some(Icon::Plus),
        ButtonTone::Accent,
        theme::active_theme().radius_control,
        75,
    )
    .clicked;

    if cancel_clicked || name_res.cancelled || loc_res.cancelled {
        state.close_modal();
        return;
    }
    if create_clicked || name_res.submitted || loc_res.submitted {
        let _ = state.submit_new_project_modal();
        return;
    }

    // Click outside modal card closes it
    if input.mouse_pressed && !card.contains(input.mouse_pos[0], input.mouse_pos[1]) {
        state.close_modal();
    }
}

fn render_open_path_modal(
    state: &mut EditorState,
    win: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    overlay.push_rect(win, theme::active_theme().scrim);

    let mw = (win.w - 48.0).clamp(360.0, 488.0);
    let has_err = state.hub.open_path_error.is_some();
    let mh = if has_err { 216.0 } else { 180.0 };
    let card = UiRect::new(
        win.x + (win.w - mw) * 0.5,
        win.y + (win.h - mh) * 0.5,
        mw,
        mh,
    );
    overlay.push_shadow(card, theme::active_theme().radius_card, 18.0, theme::active_theme().shadow_popover);
    overlay.push_rounded_rect(card, theme::active_theme().bg_panel, theme::active_theme().radius_card, theme::active_theme().border, 1.0);
    hits.register("modal:open_path_card", card, 70);

    text.draw_label(
        overlay,
        UiRect::new(card.x + 20.0, card.y + 16.0, card.w - 64.0, 24.0),
        "Open Project Folder",
        TextStyle::ui_bold(15.0, theme::active_theme().text_primary),
    );
    if draw_icon_button(
        overlay,
        text,
        hits,
        input,
        "hub:open_modal:close",
        UiRect::new(card.x + card.w - 42.0, card.y + 14.0, 26.0, 26.0),
        Icon::Close,
        ButtonTone::Subtle,
        75,
    )
    .clicked
    {
        state.close_modal();
        return;
    }

    let inner_x = card.x + 20.0;
    let inner_w = card.w - 40.0;
    text.draw_label(
        overlay,
        UiRect::new(inner_x, card.y + 52.0, inner_w, 16.0),
        "Folder path containing project.json",
        TextStyle::ui(11.0, theme::active_theme().text_secondary),
    );
    let browse_w = 82.0;
    let path_res = draw_text_input(
        overlay,
        text,
        hits,
        input,
        "hub:open_modal:path",
        UiRect::new(inner_x, card.y + 72.0, (inner_w - browse_w - 8.0).max(120.0), 32.0),
        &mut state.hub.open_path_edit,
        "/path/to/Anakot Project",
        false,
        state.time_sec,
        75,
    );
    if draw_text_button(
        overlay,
        text,
        hits,
        input,
        "hub:open_modal:browse",
        UiRect::new(inner_x + inner_w - browse_w, card.y + 72.0, browse_w, 32.0),
        "Browse",
        None,
        ButtonTone::Filled,
        theme::active_theme().radius_control,
        75,
    )
    .clicked
    {
        state.open_file_dialog(FileDialogTarget::PickNewProjectLocation);
    }

    if let Some(err) = state.hub.open_path_error.clone() {
        let err_r = UiRect::new(inner_x, card.y + 114.0, inner_w, 30.0);
        overlay.push_rounded_rect(
            err_r,
            theme::hex_alpha(0xf38ba8, 0.14),
            6.0,
            theme::active_theme().status_err,
            1.0,
        );
        text.draw_label(
            overlay,
            UiRect::new(err_r.x + 10.0, err_r.y, err_r.w - 20.0, err_r.h),
            &err,
            TextStyle::ui(11.0, theme::active_theme().status_err),
        );
    }

    let btn_y = card.y + card.h - 46.0;
    let open_w = 122.0;
    let cancel_w = 84.0;
    let cancel_clicked = draw_text_button(
        overlay,
        text,
        hits,
        input,
        "hub:open_modal:cancel",
        UiRect::new(card.x + card.w - 20.0 - open_w - 8.0 - cancel_w, btn_y, cancel_w, 32.0),
        "Cancel",
        None,
        ButtonTone::Filled,
        theme::active_theme().radius_control,
        75,
    )
    .clicked;
    let open_clicked = draw_text_button(
        overlay,
        text,
        hits,
        input,
        "hub:open_modal:open",
        UiRect::new(card.x + card.w - 20.0 - open_w, btn_y, open_w, 32.0),
        "Open Project",
        Some(Icon::Folder),
        ButtonTone::Accent,
        theme::active_theme().radius_control,
        75,
    )
    .clicked;

    if cancel_clicked || path_res.cancelled {
        state.close_modal();
        return;
    }
    if open_clicked || path_res.submitted {
        let _ = state.submit_open_path_modal();
        return;
    }
    if input.mouse_pressed && !card.contains(input.mouse_pos[0], input.mouse_pos[1]) {
        state.close_modal();
    }
}

/// Render the full-window Projects hub dashboard.
#[allow(clippy::too_many_arguments)]
pub fn render_hub(
    state: &mut EditorState,
    win: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
    brand_logo_uv: Option<[f32; 4]>,
    _time_sec: f32,
) {
    state.sync_hub_catalog_if_seeded();

    ui.push_rect(win, theme::active_theme().bg_canvas);

    let compact = win.w < 860.0;
    let sidebar_w = if compact { 184.0 } else { 224.0 };
    let sidebar = UiRect::new(win.x, win.y, sidebar_w, win.h);
    let main_area = UiRect::new(win.x + sidebar_w, win.y, (win.w - sidebar_w).max(280.0), win.h);

    // -----------------------------------------------------------------------
    // 1. Quiet Left Sidebar
    // -----------------------------------------------------------------------
    ui.push_rect(sidebar, theme::active_theme().bg_window);
    ui.push_line(
        [sidebar.x + sidebar.w - 0.5, sidebar.y],
        [sidebar.x + sidebar.w - 0.5, sidebar.y + sidebar.h],
        1.0,
        theme::active_theme().border_subtle,
    );

    // Brand mark + app name + version
    let logo_sz = 30.0;
    let logo_r = UiRect::new(sidebar.x + 18.0, sidebar.y + 20.0, logo_sz, logo_sz);
    crate::branding::draw_logo(ui, text, logo_r, brand_logo_uv);
    text.draw_label(
        ui,
        UiRect::new(logo_r.x + logo_r.w + 10.0, sidebar.y + 19.0, sidebar.w - 64.0, 17.0),
        "Anakot",
        TextStyle::ui_bold(14.5, theme::active_theme().text_primary),
    );
    text.draw_label(
        ui,
        UiRect::new(logo_r.x + logo_r.w + 10.0, sidebar.y + 37.0, sidebar.w - 64.0, 14.0),
        &format!("v{}", env!("CARGO_PKG_VERSION")),
        TextStyle::mono(10.0, theme::active_theme().text_muted),
    );

    // Navigation: All / Local
    let total_local = state.hub.catalog.entries.len();
    let nav_x = sidebar.x + 12.0;
    let nav_w = sidebar.w - 24.0;
    let mut nav_y = sidebar.y + 74.0;
    let nav_items = [
        (HubFilter::All, "All", total_local + 1, "hub:nav:all"),
        (HubFilter::Local, "Local", total_local, "hub:nav:local"),
    ];
    for (filter, label, count, id) in nav_items {
        let row_r = UiRect::new(nav_x, nav_y, nav_w, 32.0);
        hits.register(id, row_r, 15);
        let active = state.hub.filter == filter;
        let hov = row_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
        if active {
            ui.push_rounded_rect(row_r, theme::active_theme().accent_soft, 7.0, [0.0; 4], 0.0);
            ui.push_rounded_rect(
                UiRect::new(row_r.x + 1.0, row_r.y + 7.0, 3.0, row_r.h - 14.0),
                theme::active_theme().accent,
                1.5,
                [0.0; 4],
                0.0,
            );
        } else if hov {
            ui.push_rounded_rect(row_r, theme::active_theme().bg_row_hover, 7.0, [0.0; 4], 0.0);
        }
        let fg = if active {
            theme::active_theme().accent_hover
        } else if hov {
            theme::active_theme().text_primary
        } else {
            theme::active_theme().text_secondary
        };
        draw_icon(
            ui,
            text,
            if filter == HubFilter::All {
                Icon::Layout
            } else {
                Icon::Folder
            },
            UiRect::new(row_r.x + 11.0, row_r.y + 9.5, 13.0, 13.0),
            fg,
        );
        text.draw_label(
            ui,
            UiRect::new(row_r.x + 31.0, row_r.y, row_r.w - 64.0, row_r.h),
            label,
            TextStyle::ui(12.0, fg),
        );
        text.draw_label(
            ui,
            UiRect::new(row_r.x + row_r.w - 36.0, row_r.y, 26.0, row_r.h),
            &count.to_string(),
            TextStyle::mono(10.5, if active { theme::active_theme().accent_hover } else { theme::active_theme().text_muted })
                .with_align(TextAlign::Right),
        );
        if hov && input.mouse_pressed {
            state.hub.filter = filter;
            state.hub.scroll_y = 0.0;
        }
        nav_y += 36.0;
    }

    // Sidebar bottom utilities: MCP, Settings, Check for Updates
    let util_h = 30.0;
    let util_gap = 4.0;
    let mut util_y = sidebar.y + sidebar.h - 16.0 - util_h;

    let update_busy = state.updater.is_busy();
    let update_label = if update_busy {
        "Checking…"
    } else {
        "Check for Updates"
    };
    if draw_sidebar_util_row(
        ui,
        text,
        hits,
        input,
        "welcome:check_updates",
        UiRect::new(nav_x, util_y, nav_w, util_h),
        update_label,
        Icon::Download,
        false,
    )
    .clicked
        && !update_busy
    {
        state.updater.trigger_manual_check();
    }
    util_y -= util_h + util_gap;

    if draw_sidebar_util_row(
        ui,
        text,
        hits,
        input,
        "welcome:settings",
        UiRect::new(nav_x, util_y, nav_w, util_h),
        "Settings",
        Icon::Settings,
        state.active_modal() == crate::state::ActiveModal::Settings,
    )
    .clicked
    {
        state.open_settings();
    }
    util_y -= util_h + util_gap;

    if draw_sidebar_util_row(
        ui,
        text,
        hits,
        input,
        "welcome:mcp",
        UiRect::new(nav_x, util_y, nav_w, util_h),
        "Connect AI (MCP)",
        Icon::Link,
        state.active_modal() == crate::state::ActiveModal::Mcp,
    )
    .clicked
    {
        state.open_mcp_modal();
    }

    ui.push_line(
        [nav_x, util_y - 10.0],
        [nav_x + nav_w, util_y - 10.0],
        1.0,
        theme::active_theme().border_subtle,
    );

    // -----------------------------------------------------------------------
    // 2. Main Projects Area (centered comfortable max width)
    // -----------------------------------------------------------------------
    let pad_x = if compact { 20.0 } else { 36.0 };
    let content_w = (main_area.w - pad_x * 2.0).clamp(260.0, 820.0);
    let content_x = main_area.x + (main_area.w - content_w) * 0.5;
    let top_y = main_area.y + 26.0;

    // Header row: "Projects" heading + Search + Open Folder + Path fallback + New Project
    let heading_h = 34.0;
    let new_btn_w = if compact { 40.0 } else { 118.0 };
    let open_btn_w = 34.0;
    let path_btn_w = if compact { 0.0 } else { 52.0 };
    let controls_gap = 8.0;

    let mut rx = content_x + content_w;
    rx -= new_btn_w;
    let new_btn_r = UiRect::new(rx, top_y, new_btn_w, heading_h);
    let new_clicked = if compact {
        draw_icon_button(
            ui,
            text,
            hits,
            input,
            "welcome:new_project",
            new_btn_r,
            Icon::Plus,
            ButtonTone::Accent,
            20,
        )
        .clicked
    } else {
        draw_text_button(
            ui,
            text,
            hits,
            input,
            "welcome:new_project",
            new_btn_r,
            "New Project",
            Some(Icon::Plus),
            ButtonTone::Accent,
            theme::active_theme().radius_control,
            20,
        )
        .clicked
    };
    hits.register("hub:new_project", new_btn_r, 19);

    rx -= open_btn_w + controls_gap;
    let open_btn_r = UiRect::new(rx, top_y, open_btn_w, heading_h);
    let open_clicked = draw_icon_button(
        ui,
        text,
        hits,
        input,
        "welcome:open_project",
        open_btn_r,
        Icon::Folder,
        ButtonTone::Filled,
        20,
    )
    .clicked;
    hits.register("hub:open_project", open_btn_r, 19);

    let mut path_clicked = false;
    if path_btn_w > 0.0 {
        rx -= path_btn_w + controls_gap;
        let path_btn_r = UiRect::new(rx, top_y, path_btn_w, heading_h);
        path_clicked = draw_text_button(
            ui,
            text,
            hits,
            input,
            "hub:open_path",
            path_btn_r,
            "Path…",
            None,
            ButtonTone::Subtle,
            theme::active_theme().radius_control,
            20,
        )
        .clicked;
    }

    let heading_w = 112.0;
    let avail_search_w = (rx - controls_gap - (content_x + heading_w + 12.0)).clamp(120.0, 260.0);
    let search_r = UiRect::new(rx - controls_gap - avail_search_w, top_y + 1.0, avail_search_w, 32.0);

    text.draw_label(
        ui,
        UiRect::new(content_x, top_y, heading_w, heading_h),
        "Projects",
        TextStyle::ui_bold(21.0, theme::active_theme().text_primary),
    );

    let _search_res = draw_text_input(
        ui,
        text,
        hits,
        input,
        "hub:search",
        search_r,
        &mut state.hub.search_edit,
        "Search projects…",
        false,
        state.time_sec,
        20,
    );
    if !state.hub.search_edit.text.is_empty() {
        let clear_r = UiRect::new(search_r.x + search_r.w - 24.0, search_r.y + 6.0, 20.0, 20.0);
        if draw_icon_button(
            ui,
            text,
            hits,
            input,
            "hub:search_clear",
            clear_r,
            Icon::Close,
            ButtonTone::Subtle,
            22,
        )
        .clicked
        {
            state.hub.search_edit.set_text("");
        }
    }

    let mut list_top = top_y + heading_h + 20.0;

    // Optional inline error banner
    if let Some(err) = state.welcome_error.clone() {
        let err_r = UiRect::new(content_x, list_top, content_w, 34.0);
        ui.push_rounded_rect(
            err_r,
            theme::hex_alpha(0xf38ba8, 0.12),
            theme::active_theme().radius_control,
            theme::active_theme().status_err,
            1.0,
        );
        text.draw_label(
            ui,
            UiRect::new(err_r.x + 12.0, err_r.y, err_r.w - 44.0, err_r.h),
            &err,
            TextStyle::ui(11.5, theme::active_theme().status_err),
        );
        if draw_icon_button(
            ui,
            text,
            hits,
            input,
            "hub:error_dismiss",
            UiRect::new(err_r.x + err_r.w - 28.0, err_r.y + 5.0, 24.0, 24.0),
            Icon::Close,
            ButtonTone::Subtle,
            22,
        )
        .clicked
        {
            state.welcome_error = None;
        }
        list_top += 44.0;
    }

    // Filter local entries + decide whether to include built-in Demo Project
    let query = state.hub.search_edit.text.trim().to_string();
    let query_lower = query.to_ascii_lowercase();
    let filtered_entries: Vec<anakot_project::ProjectCatalogEntry> = state
        .hub
        .catalog
        .search(&query)
        .into_iter()
        .cloned()
        .collect();
    let show_demo_row = state.hub.filter == HubFilter::All
        && (query_lower.is_empty()
            || "demo project".contains(&query_lower)
            || "built-in".contains(&query_lower)
            || "sample".contains(&query_lower));

    let list_viewport = UiRect::new(
        content_x,
        list_top,
        content_w,
        (main_area.y + main_area.h - list_top - 22.0).max(120.0),
    );

    let total_rows = filtered_entries.len() + usize::from(show_demo_row);
    let row_h = 60.0;
    let row_gap = 8.0;
    let total_content_h = if total_rows == 0 {
        0.0
    } else {
        total_rows as f32 * row_h + (total_rows.saturating_sub(1)) as f32 * row_gap
    };
    let max_scroll = (total_content_h - list_viewport.h).max(0.0);
    if list_viewport.contains(input.mouse_pos[0], input.mouse_pos[1])
        && input.wheel_delta[1].abs() > 0.001
    {
        state.hub.scroll_y = (state.hub.scroll_y - input.wheel_delta[1] * 36.0).clamp(0.0, max_scroll);
    } else {
        state.hub.scroll_y = state.hub.scroll_y.clamp(0.0, max_scroll);
    }

    let now = Utc::now();
    let mut open_project_path: Option<std::path::PathBuf> = None;
    let mut open_demo = false;
    let mut commit_rename: Option<(String, String)> = None;
    let mut cancel_rename = false;

    if total_rows == 0 {
        let empty_h = 186.0;
        let empty_r = UiRect::new(content_x, list_viewport.y + 12.0, content_w, empty_h);
        ui.push_rounded_rect(empty_r, theme::active_theme().bg_panel, theme::active_theme().radius_card, theme::active_theme().border_subtle, 1.0);

        let icon_badge = UiRect::new(empty_r.x + (empty_r.w - 44.0) * 0.5, empty_r.y + 24.0, 44.0, 44.0);
        ui.push_rounded_rect(icon_badge, theme::active_theme().bg_elevated, 12.0, theme::active_theme().border_subtle, 1.0);
        draw_icon(
            ui,
            text,
            Icon::FolderPlus,
            UiRect::new(icon_badge.x + 11.0, icon_badge.y + 11.0, 22.0, 22.0),
            theme::active_theme().accent_hover,
        );

        let (empty_title, empty_sub) = if !query.is_empty() {
            (
                format!("No projects matching \"{}\"", query),
                "Try a different search term or create a new project.",
            )
        } else {
            (
                "No local projects yet".to_string(),
                "Create your first project folder or open an existing Anakot project.",
            )
        };
        text.draw_label(
            ui,
            UiRect::new(empty_r.x + 24.0, empty_r.y + 78.0, empty_r.w - 48.0, 20.0),
            &empty_title,
            TextStyle::ui_bold(14.0, theme::active_theme().text_primary).with_align(TextAlign::Center),
        );
        text.draw_label(
            ui,
            UiRect::new(empty_r.x + 24.0, empty_r.y + 100.0, empty_r.w - 48.0, 18.0),
            empty_sub,
            TextStyle::ui(11.5, theme::active_theme().text_secondary).with_align(TextAlign::Center),
        );

        let btn_y = empty_r.y + 132.0;
        let b1_w = 128.0;
        let b2_w = 166.0;
        let pair_x = empty_r.x + (empty_r.w - (b1_w + 10.0 + b2_w)) * 0.5;
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "hub:empty:new",
            UiRect::new(pair_x, btn_y, b1_w, 34.0),
            "New Project",
            Some(Icon::Plus),
            ButtonTone::Accent,
            theme::active_theme().radius_control,
            20,
        )
        .clicked
        {
            state.open_new_project_modal();
            return;
        }
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "hub:empty:open",
            UiRect::new(pair_x + b1_w + 10.0, btn_y, b2_w, 34.0),
            "Open Project Folder",
            Some(Icon::Folder),
            ButtonTone::Filled,
            theme::active_theme().radius_control,
            20,
        )
        .clicked
        {
            state.open_file_dialog(FileDialogTarget::OpenWelcomeProject);
            return;
        }
    } else {
        ui.push_clip(list_viewport);
        let mut cursor_y = list_viewport.y - state.hub.scroll_y;

        for (idx, entry) in filtered_entries.iter().enumerate() {
            let row = UiRect::new(content_x, cursor_y, content_w, row_h);
            cursor_y += row_h + row_gap;

            if row.y + row.h < list_viewport.y || row.y > list_viewport.y + list_viewport.h {
                continue;
            }
            let visible_row = intersect_rect(row, list_viewport);
            let missing = entry.is_missing();
            let menu_btn_r = UiRect::new(row.x + row.w - 38.0, row.y + (row.h - 28.0) * 0.5, 28.0, 28.0);
            let body_hit = UiRect::new(
                visible_row.x,
                visible_row.y,
                (menu_btn_r.x - visible_row.x - 6.0).max(40.0),
                visible_row.h,
            );

            let is_renaming = state.hub.renaming_entry_id.as_deref() == Some(entry.id.as_str());
            let is_overflow_open = state.hub.overflow_entry_id.as_deref() == Some(entry.id.as_str());

            hits.register(format!("welcome:recent:{idx}"), body_hit, 15);
            hits.register(format!("hub:row:{}", entry.id), body_hit, 14);
            let row_hov = body_hit.contains(input.mouse_pos[0], input.mouse_pos[1]);

            ui.push_rounded_rect(
                row,
                if row_hov || is_overflow_open { theme::active_theme().bg_input } else { theme::active_theme().bg_card },
                theme::active_theme().radius_card,
                if row_hov || is_overflow_open {
                    theme::active_theme().accent
                } else {
                    theme::active_theme().border_subtle
                },
                if row_hov || is_overflow_open { 1.1 } else { 1.0 },
            );

            // Left folder icon badge
            let badge_r = UiRect::new(row.x + 12.0, row.y + 12.0, 36.0, 36.0);
            ui.push_rounded_rect(
                badge_r,
                if missing {
                    theme::hex_alpha(0xf38ba8, 0.14)
                } else {
                    theme::active_theme().bg_elevated
                },
                8.0,
                if missing {
                    theme::hex_alpha(0xf38ba8, 0.45)
                } else {
                    theme::active_theme().border_subtle
                },
                1.0,
            );
            draw_icon(
                ui,
                text,
                Icon::Folder,
                UiRect::new(badge_r.x + 9.0, badge_r.y + 9.0, 18.0, 18.0),
                if missing {
                    theme::active_theme().status_err
                } else if row_hov {
                    theme::active_theme().accent_hover
                } else {
                    theme::active_theme().text_secondary
                },
            );

            let text_x = badge_r.x + badge_r.w + 12.0;
            let text_w = (menu_btn_r.x - text_x - 10.0).max(80.0);

            if is_renaming {
                let edit_r = UiRect::new(text_x, row.y + 8.0, text_w.min(300.0), 26.0);
                let res = draw_text_input(
                    ui,
                    text,
                    hits,
                    input,
                    "hub:rename_input",
                    edit_r,
                    &mut state.hub.rename_edit,
                    "Project Name",
                    false,
                    state.time_sec,
                    22,
                );
                if res.cancelled {
                    cancel_rename = true;
                } else if res.submitted || !input.is_focused("hub:rename_input") {
                    commit_rename = Some((entry.id.clone(), state.hub.rename_edit.text.clone()));
                }
            } else {
                text.draw_label(
                    ui,
                    UiRect::new(text_x, row.y + 10.0, text_w, 19.0),
                    &entry.name,
                    TextStyle::ui_bold(13.0, if missing { theme::active_theme().text_secondary } else { theme::active_theme().text_primary }),
                );
            }

            // Status ("Last opened …" or "Missing folder") + subtle path
            let status_str = entry.status_label(now);
            if missing {
                let pill_r = UiRect::new(text_x, row.y + 33.0, 92.0, 17.0);
                ui.push_rounded_rect(
                    pill_r,
                    theme::hex_alpha(0xf38ba8, 0.14),
                    theme::active_theme().radius_pill,
                    theme::hex_alpha(0xf38ba8, 0.55),
                    1.0,
                );
                text.draw_label(
                    ui,
                    pill_r,
                    "Missing folder",
                    TextStyle::ui_bold(9.5, theme::active_theme().status_err).with_align(TextAlign::Center),
                );
                let path_x = pill_r.x + pill_r.w + 8.0;
                if text_x + text_w > path_x + 40.0 {
                    text.draw_label(
                        ui,
                        UiRect::new(path_x, row.y + 33.0, text_x + text_w - path_x, 17.0),
                        &entry.path.to_string_lossy(),
                        TextStyle::mono(10.0, theme::active_theme().text_muted),
                    );
                }
            } else {
                let sub = format!("{status_str} · {}", entry.path.to_string_lossy());
                text.draw_label(
                    ui,
                    UiRect::new(text_x, row.y + 33.0, text_w, 17.0),
                    &sub,
                    TextStyle::ui(10.5, theme::active_theme().text_muted),
                );
            }

            // Right overflow `⋯` button (keep existing anchor pinned to row on resize)
            if is_overflow_open && state.hub.overflow_anchor.is_some() {
                state.hub.overflow_anchor = Some(menu_btn_r);
            }
            let menu_vis = intersect_rect(menu_btn_r, list_viewport);
            if menu_vis.h > 4.0
                && draw_icon_button(
                    ui,
                    text,
                    hits,
                    input,
                    &format!("hub:row_menu:{idx}"),
                    menu_btn_r,
                    Icon::MoreHorizontal,
                    if is_overflow_open {
                        ButtonTone::Active
                    } else {
                        ButtonTone::Subtle
                    },
                    20,
                )
                .clicked
            {
                if is_overflow_open {
                    state.hub.overflow_entry_id = None;
                    state.hub.overflow_anchor = None;
                } else {
                    state.hub.overflow_entry_id = Some(entry.id.clone());
                    state.hub.overflow_anchor = Some(menu_btn_r);
                }
            } else if !is_renaming && row_hov && input.mouse_pressed {
                if missing {
                    state.welcome_error = Some(format!(
                        "\"{}\" folder is missing on disk. Use ⋯ → Remove from List to clear it.",
                        entry.name
                    ));
                } else {
                    open_project_path = Some(entry.path.clone());
                }
            }
        }

        // Built-in Demo Project row (only in All view)
        if show_demo_row {
            let row = UiRect::new(content_x, cursor_y, content_w, row_h);
            if row.y + row.h >= list_viewport.y && row.y <= list_viewport.y + list_viewport.h {
                let vis = intersect_rect(row, list_viewport);
                hits.register("hub:demo_project", vis, 15);
                let hov = vis.contains(input.mouse_pos[0], input.mouse_pos[1]);
                ui.push_rounded_rect(
                    row,
                    if hov { theme::active_theme().bg_input } else { theme::active_theme().bg_card },
                    theme::active_theme().radius_card,
                    if hov { theme::active_theme().accent } else { theme::active_theme().border_subtle },
                    if hov { 1.1 } else { 1.0 },
                );

                let badge_r = UiRect::new(row.x + 12.0, row.y + 12.0, 36.0, 36.0);
                ui.push_rounded_rect(badge_r, theme::active_theme().accent_soft, 8.0, theme::hex_alpha(0xcba6f7, 0.45), 1.0);
                draw_icon(
                    ui,
                    text,
                    Icon::Sparkles,
                    UiRect::new(badge_r.x + 9.0, badge_r.y + 9.0, 18.0, 18.0),
                    theme::active_theme().accent_hover,
                );

                let chip_w = 62.0;
                let chip_r = UiRect::new(row.x + row.w - chip_w - 14.0, row.y + 20.0, chip_w, 20.0);
                ui.push_rounded_rect(chip_r, theme::active_theme().bg_elevated, theme::active_theme().radius_pill, theme::active_theme().border_subtle, 1.0);
                text.draw_label(
                    ui,
                    chip_r,
                    "Built-in",
                    TextStyle::ui(10.0, theme::active_theme().text_secondary).with_align(TextAlign::Center),
                );

                let text_x = badge_r.x + badge_r.w + 12.0;
                let text_w = (chip_r.x - text_x - 10.0).max(80.0);
                text.draw_label(
                    ui,
                    UiRect::new(text_x, row.y + 10.0, text_w, 19.0),
                    "Demo Project",
                    TextStyle::ui_bold(13.0, theme::active_theme().text_primary),
                );
                text.draw_label(
                    ui,
                    UiRect::new(text_x, row.y + 33.0, text_w, 17.0),
                    "Built-in interactive sample · Motion scenes, audio & AI co-editor",
                    TextStyle::ui(10.5, theme::active_theme().text_muted),
                );

                if hov && input.mouse_pressed {
                    open_demo = true;
                }
            }
        }

        ui.pop_clip();
    }

    // Apply deferred actions after drawing
    if cancel_rename {
        state.hub.renaming_entry_id = None;
    } else if let Some((id, new_name)) = commit_rename {
        let _ = state.rename_hub_entry(&id, &new_name);
    }

    if new_clicked {
        state.open_new_project_modal();
    } else if open_clicked {
        state.open_file_dialog(FileDialogTarget::OpenWelcomeProject);
    } else if path_clicked {
        state.open_hub_path_modal();
    } else if open_demo {
        state.open_hub_demo_project();
    } else if let Some(path) = open_project_path {
        if let Err(err) = state.open_welcome_project(&path) {
            state.welcome_error = Some(err);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_sidebar_util_row(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    id: &str,
    rect: UiRect,
    label: &str,
    icon: Icon,
    active: bool,
) -> anakot_ui::WidgetResponse {
    hits.register(id, rect, 20);
    let hovered = rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let clicked = hovered && input.mouse_pressed;

    if active {
        ui.push_rounded_rect(rect, theme::active_theme().bg_active_control, 7.0, theme::active_theme().border, 1.0);
    } else if hovered {
        ui.push_rounded_rect(rect, theme::active_theme().bg_input_hover, 7.0, [0.0; 4], 0.0);
    }

    let fg = if active || hovered {
        theme::active_theme().text_primary
    } else {
        theme::active_theme().text_secondary
    };
    draw_icon(
        ui,
        text,
        icon,
        UiRect::new(rect.x + 10.0, rect.y + (rect.h - 13.0) * 0.5, 13.0, 13.0),
        fg,
    );
    text.draw_label(
        ui,
        UiRect::new(rect.x + 30.0, rect.y, (rect.w - 38.0).max(16.0), rect.h),
        label,
        TextStyle::ui(11.5, fg),
    );
    anakot_ui::WidgetResponse {
        hovered,
        clicked,
        active,
    }
}

fn intersect_rect(a: UiRect, b: UiRect) -> UiRect {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.w).min(b.x + b.w);
    let y1 = (a.y + a.h).min(b.y + b.h);
    UiRect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}
