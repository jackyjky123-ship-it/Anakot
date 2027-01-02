//! Top 40px minimal studio header bar:
//! - Left: back-to-Projects brand control + pane visibility toggles
//!   (Inspector Ctrl+1, Timeline Ctrl+2, AI Co-Editor Ctrl+3)
//! - Center: click-to-rename project title
//! - Right: optional `Update vX.Y.Z` pill, Workspace preset selector
//!   (`Edit | Effects | AI | Preview` + Reset Layout), Export (Ctrl+E),
//!   Settings (Ctrl+,), and Menu dropdown.

use crate::project_menu::{self, MenuEntry, ProjectMenuAction, TUNNEL_GRACE_SEC};
use crate::state::EditorState;
use crate::ui_updater;
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme;
use anakot_ui::{
    draw_icon, draw_icon_button, draw_popover_frame, draw_popover_row, draw_text_input,
    draw_tooltip, ButtonTone, HitMap, Icon, InputState, TextAlign, TextRenderer, TextStyle,
    WorkspacePreset,
};

#[allow(clippy::too_many_arguments)]
fn draw_project_menu_row(
    state: &EditorState,
    entry: &MenuEntry,
    rect: UiRect,
    highlighted: bool,
    selected: bool,
    z_order: i32,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
) {
    let hit_id = entry.hit_id();
    hits.register(&hit_id, rect, z_order);

    if entry.enabled {
        if highlighted {
            overlay.push_rounded_rect(rect, theme::active_theme().bg_row_hover, 6.0, [0.0; 4], 0.0);
        } else if selected {
            overlay.push_rounded_rect(rect, theme::active_theme().bg_input_hover, 6.0, [0.0; 4], 0.0);
        }
    }

    let disabled_col = [
        theme::active_theme().text_muted[0],
        theme::active_theme().text_muted[1],
        theme::active_theme().text_muted[2],
        theme::active_theme().text_muted[3] * 0.55,
    ];
    let is_update_available = entry.as_action() == Some(ProjectMenuAction::CheckForUpdates)
        && state.updater.available_badge.is_some();

    let mut label_x = rect.x + 10.0;
    if let Some(ic) = entry.icon {
        let ic_col = if !entry.enabled {
            disabled_col
        } else if is_update_available {
            theme::active_theme().accent_hover
        } else if highlighted || selected {
            theme::active_theme().text_primary
        } else {
            theme::active_theme().text_secondary
        };
        draw_icon(
            overlay,
            text,
            ic,
            UiRect::new(rect.x + 8.0, rect.y + (rect.h - 13.0) * 0.5, 13.0, 13.0),
            ic_col,
        );
        label_x = rect.x + 27.0;
    }

    let update_status = if entry.as_action() == Some(ProjectMenuAction::CheckForUpdates) {
        Some(state.updater.menu_status_label())
    } else {
        None
    };

    let right_reserve = if entry.is_submenu() {
        24.0
    } else if let Some(ref st) = update_status {
        let style = TextStyle::mono(10.5, theme::active_theme().text_muted);
        (text.measure_line(st, style).0 + 14.0).clamp(44.0, 108.0)
    } else if let Some(sc) = entry.shortcut {
        let style = TextStyle::mono(10.5, theme::active_theme().text_muted);
        (text.measure_line(sc, style).0 + 14.0).clamp(28.0, 96.0)
    } else {
        10.0
    };

    let label_col = if entry.enabled {
        theme::active_theme().text_primary
    } else {
        disabled_col
    };
    text.draw_label(
        overlay,
        UiRect::new(
            label_x,
            rect.y,
            (rect.x + rect.w - label_x - right_reserve).max(16.0),
            rect.h,
        ),
        entry.label,
        TextStyle::ui(11.5, label_col),
    );

    if entry.is_submenu() {
        let chev_col = if !entry.enabled {
            disabled_col
        } else if highlighted || selected {
            theme::active_theme().text_primary
        } else {
            theme::active_theme().text_muted
        };
        draw_icon(
            overlay,
            text,
            Icon::ChevronRight,
            UiRect::new(
                rect.x + rect.w - 18.0,
                rect.y + (rect.h - 11.0) * 0.5,
                11.0,
                11.0,
            ),
            chev_col,
        );
    } else if let Some(st) = update_status {
        let st_col = if is_update_available {
            theme::active_theme().accent_hover
        } else {
            theme::active_theme().text_muted
        };
        let rw = right_reserve - 8.0;
        text.draw_label(
            overlay,
            UiRect::new(rect.x + rect.w - rw - 8.0, rect.y, rw, rect.h),
            &st,
            TextStyle::mono(10.5, st_col).with_align(TextAlign::Right),
        );
    } else if let Some(sc) = entry.shortcut {
        let sc_col = if entry.enabled {
            theme::active_theme().text_muted
        } else {
            disabled_col
        };
        let rw = right_reserve - 8.0;
        text.draw_label(
            overlay,
            UiRect::new(rect.x + rect.w - rw - 8.0, rect.y, rw, rect.h),
            sc,
            TextStyle::mono(10.5, sc_col).with_align(TextAlign::Right),
        );
    }
}

/// Render and handle the floating top-right Project options dropdown (and its
/// `New Track` submenu) on `overlay` BEFORE underlying studio panels handle
/// pointer input (zero click-through!).
#[allow(clippy::too_many_arguments)]
pub fn render_header_menu_popover(
    state: &mut EditorState,
    header_rect: UiRect,
    window_bounds: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> bool {
    if !state.show_header_menu {
        return false;
    }

    // Consume any remaining keyboard navigation events (e.g. direct `render_frame` tests
    // that bypass `dispatch_global_shortcuts`).
    if input.focused_field.is_none() && !input.keys_pressed.is_empty() {
        let keys = std::mem::take(&mut input.keys_pressed);
        for key in keys {
            if !state.show_header_menu {
                break;
            }
            state.handle_project_menu_key(&key);
        }
        if !state.show_header_menu {
            return true;
        }
    }

    let sections = state.project_menu_sections();
    let flat = project_menu::flat_entries(&sections);
    if flat.is_empty() {
        state.close_project_menu();
        return false;
    }

    if state
        .project_menu_ui
        .highlighted
        .is_some_and(|i| i >= flat.len())
    {
        state.project_menu_ui.reset();
    }

    let menu_layout = project_menu::layout_menu(
        &sections,
        header_rect.x + header_rect.w - 10.0,
        header_rect.y + header_rect.h + 4.0,
        window_bounds,
    );

    let compute_sub = |state: &EditorState| {
        if !state.project_menu_ui.submenu_open {
            return None;
        }
        let pi = state.project_menu_ui.highlighted?;
        let entry = flat.get(pi)?;
        if !entry.is_submenu() {
            return None;
        }
        Some((
            pi,
            project_menu::layout_submenu(
                menu_layout.rows[pi],
                menu_layout.frame,
                entry.children().len(),
                window_bounds,
            ),
        ))
    };

    let mouse = input.mouse_pos;
    let now = state.time_sec;
    let mouse_moved = state.project_menu_ui.last_mouse_pos != Some(mouse);
    if mouse_moved {
        state.project_menu_ui.last_mouse_pos = Some(mouse);
    }

    let current_sub = compute_sub(state);
    let in_sub_frame = current_sub
        .as_ref()
        .is_some_and(|(_, sl)| sl.frame.contains(mouse[0], mouse[1]));
    let in_main_frame = menu_layout.frame.contains(mouse[0], mouse[1]);

    if mouse_moved || state.project_menu_ui.tunnel_entered_at.is_some() {
        if let Some((parent_idx, ref sl)) = current_sub {
            if in_sub_frame {
                state.project_menu_ui.tunnel_entered_at = None;
                if let Some(ci) = sl.rows.iter().position(|r| r.contains(mouse[0], mouse[1])) {
                    let child = &flat[parent_idx].children()[ci];
                    state.project_menu_ui.submenu_highlighted = child.enabled.then_some(ci);
                }
            } else if in_main_frame {
                if let Some(idx) = menu_layout
                    .rows
                    .iter()
                    .position(|r| r.contains(mouse[0], mouse[1]))
                {
                    let entry = flat[idx];
                    if idx == parent_idx {
                        state.project_menu_ui.submenu_highlighted = None;
                        state.project_menu_ui.tunnel_origin = Some(mouse);
                        state.project_menu_ui.tunnel_entered_at = None;
                    } else if let Some(origin) = state.project_menu_ui.tunnel_origin {
                        if project_menu::in_hover_tunnel(origin, mouse, sl) {
                            let entered =
                                *state.project_menu_ui.tunnel_entered_at.get_or_insert(now);
                            if (now - entered) >= TUNNEL_GRACE_SEC {
                                state.project_menu_ui.close_submenu();
                                state.project_menu_ui.highlighted = entry.enabled.then_some(idx);
                            }
                        } else {
                            state.project_menu_ui.close_submenu();
                            state.project_menu_ui.highlighted = entry.enabled.then_some(idx);
                        }
                    } else {
                        state.project_menu_ui.close_submenu();
                        state.project_menu_ui.highlighted = entry.enabled.then_some(idx);
                    }
                }
            }
        } else if mouse_moved && in_main_frame {
            if let Some(idx) = menu_layout
                .rows
                .iter()
                .position(|r| r.contains(mouse[0], mouse[1]))
            {
                let entry = flat[idx];
                if entry.is_submenu() && entry.enabled {
                    state.project_menu_ui.highlighted = Some(idx);
                    state.project_menu_ui.submenu_open = true;
                    state.project_menu_ui.submenu_highlighted = None;
                    state.project_menu_ui.tunnel_origin = Some(mouse);
                    state.project_menu_ui.tunnel_entered_at = None;
                } else {
                    state.project_menu_ui.close_submenu();
                    state.project_menu_ui.highlighted = entry.enabled.then_some(idx);
                }
            }
        }
    }

    let active_sub = compute_sub(state);

    // Draw main popover frame + section dividers + rows
    draw_popover_frame(overlay, menu_layout.frame);
    for &div_y in &menu_layout.dividers {
        overlay.push_line(
            [menu_layout.frame.x + 10.0, div_y],
            [menu_layout.frame.x + menu_layout.frame.w - 10.0, div_y],
            1.0,
            theme::active_theme().border_subtle,
        );
    }

    for (idx, (&entry, &row_r)) in flat.iter().zip(menu_layout.rows.iter()).enumerate() {
        let highlighted = state.project_menu_ui.highlighted == Some(idx);
        let selected = match entry.as_action() {
            Some(ProjectMenuAction::Settings) => {
                state.active_modal() == crate::state::ActiveModal::Settings
            }
            Some(ProjectMenuAction::ConnectMcp) => {
                state.active_modal() == crate::state::ActiveModal::Mcp
            }
            Some(ProjectMenuAction::Shortcuts) => {
                state.active_modal() == crate::state::ActiveModal::Shortcuts
            }
            None => active_sub.as_ref().is_some_and(|(pi, _)| *pi == idx),
            _ => false,
        };
        draw_project_menu_row(
            state,
            entry,
            row_r,
            highlighted,
            selected,
            50,
            overlay,
            text,
            hits,
        );
    }

    // Draw open submenu popover + child rows
    if let Some((parent_idx, ref sl)) = active_sub {
        draw_popover_frame(overlay, sl.frame);
        let children = flat[parent_idx].children();
        for (ci, (child, &row_r)) in children.iter().zip(sl.rows.iter()).enumerate() {
            let highlighted = state.project_menu_ui.submenu_highlighted == Some(ci);
            draw_project_menu_row(
                state,
                child,
                row_r,
                highlighted,
                false,
                55,
                overlay,
                text,
                hits,
            );
        }
    }

    // Handle pointer clicks & scroll interception (zero click-through!)
    let mut pending_action: Option<ProjectMenuAction> = None;
    let mut consumed = false;

    let in_active_sub = active_sub
        .as_ref()
        .is_some_and(|(_, sl)| sl.frame.contains(mouse[0], mouse[1]));

    if input.mouse_pressed {
        consumed = true;
        if let Some((parent_idx, ref sl)) = active_sub {
            if let Some(ci) = sl.rows.iter().position(|r| r.contains(mouse[0], mouse[1])) {
                let child = &flat[parent_idx].children()[ci];
                if child.enabled {
                    pending_action = child.as_action();
                }
            } else if in_active_sub {
                // Click on submenu padding keeps menu open without click-through.
            } else if let Some(idx) = menu_layout
                .rows
                .iter()
                .position(|r| r.contains(mouse[0], mouse[1]))
            {
                let entry = flat[idx];
                if entry.is_submenu() && entry.enabled {
                    state.project_menu_ui.highlighted = Some(idx);
                    state.project_menu_ui.submenu_open = true;
                    state.project_menu_ui.tunnel_origin = Some(mouse);
                    state.project_menu_ui.tunnel_entered_at = None;
                } else if entry.enabled {
                    pending_action = entry.as_action();
                }
            } else if !in_main_frame {
                state.close_project_menu();
            }
        } else if let Some(idx) = menu_layout
            .rows
            .iter()
            .position(|r| r.contains(mouse[0], mouse[1]))
        {
            let entry = flat[idx];
            if entry.is_submenu() && entry.enabled {
                state.project_menu_ui.highlighted = Some(idx);
                state.project_menu_ui.submenu_open = true;
                state.project_menu_ui.tunnel_origin = Some(mouse);
                state.project_menu_ui.tunnel_entered_at = None;
            } else if entry.enabled {
                pending_action = entry.as_action();
            }
        } else if !in_main_frame {
            state.close_project_menu();
        }
    } else if input.right_pressed {
        consumed = true;
        if !in_main_frame && !in_active_sub {
            state.close_project_menu();
        }
    } else if (input.wheel_delta[0] != 0.0 || input.wheel_delta[1] != 0.0)
        && (in_main_frame || in_active_sub)
    {
        consumed = true;
    }

    if let Some(action) = pending_action {
        state.activate_project_action(action);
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
        theme::active_theme().border_subtle,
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
    window_bounds: UiRect,
    ui: &mut UiBatchRenderer,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
    brand_logo_uv: Option<[f32; 4]>,
) {
    ui.push_rect(rect, theme::active_theme().bg_window);
    ui.push_line(
        [rect.x, rect.y + rect.h - 0.5],
        [rect.x + rect.w, rect.y + rect.h - 0.5],
        1.0,
        theme::active_theme().border_subtle,
    );

    let btn_size = 28.0;
    let btn_y = rect.y + (rect.h - btn_size) * 0.5;
    let compact_header = rect.w < 1040.0;

    // Left: back-to-Projects brand control + pane toggles (Inspector Ctrl+1, Timeline Ctrl+2)
    let brand_w = if compact_header { 34.0 } else { 44.0 };
    let brand_rect = UiRect::new(rect.x + 8.0, btn_y, brand_w, btn_size);
    let brand_hov = brand_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if brand_hov {
        ui.push_rounded_rect(brand_rect, theme::active_theme().bg_elevated, 7.0, theme::active_theme().border_subtle, 1.0);
    }
    if !compact_header {
        draw_icon(
            ui,
            text,
            Icon::ChevronLeft,
            UiRect::new(brand_rect.x + 3.0, brand_rect.y + 8.0, 11.0, 12.0),
            if brand_hov { theme::active_theme().text_primary } else { theme::active_theme().text_muted },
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
    let menu_btn_rect = UiRect::new(rx, btn_y, btn_size, btn_size);
    let menu_resp = draw_icon_button(
        ui,
        text,
        hits,
        input,
        "header:menu",
        menu_btn_rect,
        Icon::Menu,
        if state.show_header_menu {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        10,
    );
    if menu_resp.clicked {
        state.toggle_project_menu();
    } else if menu_resp.hovered && !state.show_header_menu && !state.show_workspace_menu {
        draw_tooltip(overlay, text, menu_btn_rect, window_bounds, "Project options");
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
        if state.active_modal() == crate::state::ActiveModal::Settings {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        10,
    )
    .clicked
    {
        if state.active_modal() == crate::state::ActiveModal::Settings {
            state.close_modal();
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
        if state.active_modal() == crate::state::ActiveModal::Export {
            ButtonTone::Accent
        } else {
            ButtonTone::Subtle
        },
        10,
    )
    .clicked
    {
        if state.active_modal() == crate::state::ActiveModal::Export {
            state.close_modal();
        } else {
            state.open_modal(crate::state::ActiveModal::Export);
        }
    }

    // Workspace / Layout preset dropdown trigger
    let preset_label = state.workspace_prefs.active_preset.label();
    let ws_w = if compact_header { 74.0 } else { 88.0 };
    rx -= ws_w + 6.0;
    let ws_rect = UiRect::new(rx, btn_y + 1.0, ws_w, btn_size - 2.0);
    hits.register("header:workspace_menu", ws_rect, 10);
    let ws_hov = ws_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let ws_bg = if state.show_workspace_menu {
        theme::active_theme().bg_active_control
    } else if ws_hov {
        theme::active_theme().bg_input_hover
    } else {
        theme::active_theme().bg_elevated
    };
    let ws_border = if state.show_workspace_menu || ws_hov {
        theme::active_theme().border
    } else {
        theme::active_theme().border_subtle
    };
    ui.push_rounded_rect(ws_rect, ws_bg, 7.0, ws_border, 1.0);
    draw_icon(
        ui,
        text,
        Icon::Layout,
        UiRect::new(ws_rect.x + 7.0, ws_rect.y + 6.5, 13.0, 13.0),
        if state.show_workspace_menu {
            theme::active_theme().text_primary
        } else {
            theme::active_theme().text_secondary
        },
    );
    text.draw_label(
        ui,
        UiRect::new(ws_rect.x + 23.0, ws_rect.y, (ws_rect.w - 39.0).max(16.0), ws_rect.h),
        preset_label,
        TextStyle::ui(11.0, theme::active_theme().text_primary),
    );
    draw_icon(
        ui,
        text,
        Icon::ChevronDown,
        UiRect::new(ws_rect.x + ws_rect.w - 15.0, ws_rect.y + 8.0, 10.0, 10.0),
        theme::active_theme().text_muted,
    );
    if ws_hov && input.mouse_pressed {
        state.show_workspace_menu = !state.show_workspace_menu;
        state.close_project_menu();
    }

    // Center zone: click-to-rename project title, clamped strictly between
    // left pane toggles (`lx`) and right controls (`rx`) so it never overlaps at any width.
    let min_center_x = lx + 10.0;
    let max_center_right = rx - 10.0;
    let avail_center_w = (max_center_right - min_center_x).max(80.0);

    let display_title = if state.is_dirty() {
        format!("{} •", state.manifest.name)
    } else {
        state.manifest.name.clone()
    };
    let title_style = TextStyle::ui_bold(13.0, theme::active_theme().text_primary).with_align(TextAlign::Center);
    let (measured_title_w, _) = text.measure_line(&display_title, title_style);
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
            ui.push_rounded_rect(title_rect, theme::active_theme().bg_input, theme::active_theme().radius_control, theme::active_theme().border_subtle, 1.0);
        }
        text.draw_label(
            ui,
            title_rect,
            &display_title,
            TextStyle::ui_bold(13.0, theme::active_theme().text_primary).with_align(TextAlign::Center),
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
