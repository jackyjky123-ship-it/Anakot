//! Welcome / Recent Projects launcher rendered on interactive startup when no
//! `--project` folder is supplied. Offers New Project, Open Project Folder, and
//! a persisted Recent Projects list; choosing either enters the Studio editor.

use crate::state::EditorState;
use crate::welcome;
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme;
use anakot_ui::{
    draw_icon, draw_icon_button, draw_text_button, ButtonTone, HitMap, Icon, InputState,
    TextAlign, TextRenderer, TextStyle,
};

#[allow(clippy::too_many_arguments)]
pub fn render_welcome(
    state: &mut EditorState,
    win: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
    brand_logo_uv: Option<[f32; 4]>,
    time_sec: f32,
) {
    ui.push_rect(win, theme::active_theme().bg_canvas);

    // Subtle ambient brand glow shapes (kept within the window bounds).
    let glow = UiRect::new(
        win.x + win.w - 360.0,
        win.y - 160.0,
        520.0,
        520.0,
    );
    ui.push_circle(
        glow.x + glow.w * 0.5,
        glow.y + glow.h * 0.5,
        240.0,
        theme::hex_alpha(0xcba6f7, 0.055),
        [0.0; 4],
        0.0,
    );
    let dot_r = 2.0 + 0.6 * (time_sec * 2.0).sin();
    ui.push_circle(
        win.x + 52.0,
        win.y + win.h - 34.0,
        dot_r,
        theme::active_theme().accent_hover,
        [0.0; 4],
        0.0,
    );

    let compact = win.w < 880.0 || win.h < 520.0;
    let pad_x = if compact {
        24.0
    } else {
        (win.w * 0.055).clamp(36.0, 88.0)
    };

    // Top brand header row with the supplied Catppuccin Mocha play-mark logo
    let hdr_y = win.y + 22.0;
    let logo_size = if compact { 44.0 } else { 52.0 };
    let mark_r = UiRect::new(win.x + pad_x, hdr_y, logo_size, logo_size);
    crate::branding::draw_logo(ui, text, mark_r, brand_logo_uv);
    let brand_text_x = mark_r.x + mark_r.w + 14.0;
    let brand_text_y = hdr_y + (logo_size - 34.0) * 0.5;
    text.draw_label(
        ui,
        UiRect::new(brand_text_x, brand_text_y, 240.0, 18.0),
        "ANAKOT STUDIO",
        TextStyle::ui_bold(14.5, theme::active_theme().text_primary),
    );
    text.draw_label(
        ui,
        UiRect::new(brand_text_x, brand_text_y + 19.0, 300.0, 14.0),
        "GPU-native AI video & motion editor",
        TextStyle::ui(10.5, theme::active_theme().text_secondary),
    );
    let right_edge = win.x + win.w - pad_x;
    let gear_size = 28.0;
    let gear_rect = UiRect::new(
        right_edge - gear_size,
        hdr_y + (logo_size - gear_size) * 0.5,
        gear_size,
        gear_size,
    );
    if draw_icon_button(
        ui,
        text,
        hits,
        input,
        "welcome:settings",
        gear_rect,
        Icon::Settings,
        if state.active_modal() == crate::state::ActiveModal::Settings {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        20,
    )
    .clicked
    {
        state.open_settings();
    }

    let mut header_right = gear_rect.x - 8.0;
    if win.w >= 760.0 {
        let mcp_rect = UiRect::new(header_right - 74.0, gear_rect.y + 1.0, 74.0, 26.0);
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "welcome:mcp",
            mcp_rect,
            "MCP",
            Some(Icon::Link),
            if state.active_modal() == crate::state::ActiveModal::Mcp {
                ButtonTone::Active
            } else {
                ButtonTone::Subtle
            },
            theme::active_theme().radius_control,
            20,
        )
        .clicked
        {
            state.open_mcp_modal();
        }
        header_right = mcp_rect.x - 8.0;
    }
    if win.w >= 820.0 {
        let update_rect = UiRect::new(
            header_right - 156.0,
            gear_rect.y + 1.0,
            156.0,
            26.0,
        );
        let busy = state.updater.is_busy();
        let label = if busy { "Checking…" } else { "Check for Updates" };
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            "welcome:check_updates",
            update_rect,
            label,
            Some(Icon::Download),
            ButtonTone::Subtle,
            theme::active_theme().radius_control,
            20,
        )
        .clicked
            && !busy
        {
            state.updater.trigger_manual_check();
        }
        header_right = update_rect.x - 10.0;
    }

    let version_w = 190.0;
    if header_right - version_w > brand_text_x + 250.0 {
        text.draw_label(
            ui,
            UiRect::new(
                header_right - version_w,
                hdr_y + logo_size * 0.5 - 9.0,
                version_w,
                18.0,
            ),
            &format!("v{} · Linux x86_64", env!("CARGO_PKG_VERSION")),
            TextStyle::mono(10.5, theme::active_theme().text_muted).with_align(TextAlign::Right),
        );
    }
    let divider_y = hdr_y + logo_size + 9.0;
    ui.push_line(
        [win.x + pad_x, divider_y],
        [win.x + win.w - pad_x, divider_y],
        1.0,
        theme::active_theme().border_subtle,
    );

    let content_top = divider_y + 20.0;
    let footer_h = 34.0;
    let content_bottom = win.y + win.h - footer_h;

    // Layout columns
    let (left_x, left_w, right_x, right_y, right_w) = if compact {
        let left_w = (win.w - pad_x * 2.0).max(240.0);
        (
            win.x + pad_x,
            left_w,
            win.x + pad_x,
            content_top + 186.0,
            left_w,
        )
    } else {
        let left_w = (win.w * 0.34).clamp(290.0, 380.0);
        let gap = 34.0;
        let right_x = win.x + pad_x + left_w + gap;
        let right_w = (win.x + win.w - pad_x - right_x).max(280.0);
        (win.x + pad_x, left_w, right_x, content_top, right_w)
    };

    // Left column: Hero copy + actions
    text.draw_wrapped(
        ui,
        UiRect::new(left_x, content_top, left_w, 78.0),
        "Create at the\nspeed of thought.",
        TextStyle::ui_bold(if compact { 24.0 } else { 31.0 }, theme::active_theme().text_primary)
            .with_line_height(if compact { 29.0 } else { 37.0 }),
    );
    let sub_y = content_top + if compact { 74.0 } else { 88.0 };
    let sub_text = if compact {
        "Edit on a GPU-native timeline and direct AI scene by scene."
    } else {
        "Edit on a GPU-native timeline, select objects right on the preview,\nand direct AI scene by scene."
    };
    text.draw_wrapped(
        ui,
        UiRect::new(left_x, sub_y, left_w, 56.0),
        sub_text,
        TextStyle::ui(12.0, theme::active_theme().text_secondary),
    );

    let btn_w = left_w.min(if compact { 260.0 } else { 300.0 });
    let mut action_y = if compact { content_top + 118.0 } else { content_top + 166.0 };

    let new_clicked = draw_text_button(
        ui,
        text,
        hits,
        input,
        "welcome:new_project",
        UiRect::new(left_x, action_y, btn_w, 44.0),
        "New Project",
        Some(Icon::Plus),
        ButtonTone::Accent,
        theme::active_theme().radius_control,
        20,
    )
    .clicked;
    action_y += 52.0;

    let open_clicked = draw_text_button(
        ui,
        text,
        hits,
        input,
        "welcome:open_project",
        UiRect::new(left_x, action_y, btn_w, 38.0),
        "Open Project Folder…",
        Some(Icon::Folder),
        ButtonTone::Filled,
        theme::active_theme().radius_control,
        20,
    )
    .clicked;

    if compact {
        action_y += 48.0;
    } else {
        action_y += 54.0;
    }

    if let Some(err) = &state.welcome_error {
        let err_r = UiRect::new(left_x, action_y, btn_w, 34.0);
        ui.push_rounded_rect(
            err_r,
            theme::hex_alpha(0xf38ba8, 0.12),
            theme::active_theme().radius_control,
            theme::active_theme().status_err,
            1.0,
        );
        text.draw_wrapped(
            ui,
            UiRect::new(err_r.x + 8.0, err_r.y + 5.0, err_r.w - 16.0, 26.0),
            err,
            TextStyle::ui(10.5, theme::active_theme().status_err),
        );
    } else if !compact {
        text.draw_wrapped(
            ui,
            UiRect::new(left_x, action_y, btn_w, 54.0),
            "Projects save as plain folders with project.json and motion scenes —\nfully editable by you and your AI agents.",
            TextStyle::ui(10.5, theme::active_theme().text_muted),
        );
    }

    // Right column: Recent Projects
    let recent_hdr_r = UiRect::new(right_x, right_y, right_w, 24.0);
    text.draw_label(
        ui,
        recent_hdr_r,
        "RECENT PROJECTS",
        TextStyle::ui_bold(11.0, theme::active_theme().text_secondary),
    );
    let count = state.welcome_recent.len();
    text.draw_label(
        ui,
        UiRect::new(right_x, right_y, right_w, 24.0),
        &if count == 0 {
            "No recent projects".to_string()
        } else {
            format!("{count} saved")
        },
        TextStyle::mono(10.0, theme::active_theme().text_muted).with_align(TextAlign::Right),
    );

    let list_y = right_y + 32.0;
    let row_h = 58.0;
    let row_gap = 8.0;
    let max_rows = (((content_bottom - list_y - 12.0).max(row_h) + row_gap) / (row_h + row_gap))
        .floor()
        .max(1.0) as usize;

    if state.welcome_recent.is_empty() {
        let empty_r = UiRect::new(right_x, list_y, right_w, 112.0);
        ui.push_rounded_rect(empty_r, theme::active_theme().bg_card, theme::active_theme().radius_card, theme::active_theme().border_subtle, 1.0);
        draw_icon(
            ui,
            text,
            Icon::FolderPlus,
            UiRect::new(empty_r.x + 18.0, empty_r.y + 22.0, 22.0, 22.0),
            theme::active_theme().text_muted,
        );
        text.draw_label(
            ui,
            UiRect::new(empty_r.x + 52.0, empty_r.y + 18.0, empty_r.w - 68.0, 20.0),
            "No recent projects yet",
            TextStyle::ui_bold(13.0, theme::active_theme().text_primary),
        );
        text.draw_wrapped(
            ui,
            UiRect::new(empty_r.x + 52.0, empty_r.y + 42.0, empty_r.w - 68.0, 50.0),
            "Click New Project to create your first edit, or open an existing project folder.",
            TextStyle::ui(11.0, theme::active_theme().text_secondary),
        );
    } else {
        let recent_snapshot = state.welcome_recent.clone();
        for (idx, item) in recent_snapshot.iter().take(max_rows).enumerate() {
            let row = UiRect::new(
                right_x,
                list_y + idx as f32 * (row_h + row_gap),
                right_w,
                row_h,
            );
            let hit_id = format!("welcome:recent:{idx}");
            hits.register(hit_id.clone(), row, 15);
            let hov = row.contains(input.mouse_pos[0], input.mouse_pos[1]);
            let missing = !item.path.join("project.json").is_file();
            ui.push_rounded_rect(
                row,
                if hov { theme::active_theme().bg_input } else { theme::active_theme().bg_card },
                theme::active_theme().radius_card,
                if hov { theme::active_theme().accent } else { theme::active_theme().border_subtle },
                if hov { 1.2 } else { 1.0 },
            );
            // Accent bar on hover
            if hov {
                ui.push_rounded_rect(
                    UiRect::new(row.x, row.y + 10.0, 3.0, row.h - 20.0),
                    theme::active_theme().accent_hover,
                    1.5,
                    [0.0; 4],
                    0.0,
                );
            }
            let name_r = UiRect::new(row.x + 14.0, row.y + 9.0, row.w - 84.0, 18.0);
            text.draw_label(
                ui,
                name_r,
                &item.name,
                TextStyle::ui_bold(13.0, theme::active_theme().text_primary),
            );
            let path_str = item.path.to_string_lossy();
            text.draw_label(
                ui,
                UiRect::new(row.x + 14.0, row.y + 29.0, row.w - 84.0, 16.0),
                &path_str,
                TextStyle::mono(10.0, theme::active_theme().text_muted),
            );
            if missing {
                let badge_r = UiRect::new(row.x + row.w - 72.0, row.y + 9.0, 54.0, 18.0);
                ui.push_rounded_rect(
                    badge_r,
                    theme::hex_alpha(0xf38ba8, 0.14),
                    9.0,
                    theme::active_theme().status_err,
                    1.0,
                );
                text.draw_label(
                    ui,
                    badge_r,
                    "Missing",
                    TextStyle::ui_bold(9.0, theme::active_theme().status_err).with_align(TextAlign::Center),
                );
            } else {
                draw_icon(
                    ui,
                    text,
                    Icon::ChevronRight,
                    UiRect::new(row.x + row.w - 34.0, row.y + 20.0, 15.0, 15.0),
                    if hov { theme::active_theme().accent_hover } else { theme::active_theme().text_muted },
                );
            }
            if hov && input.mouse_pressed {
                let path = item.path.clone();
                if let Err(err) = state.open_welcome_project(&path) {
                    state.welcome_error = Some(err);
                }
            }
        }
    }

    // Footer hints
    let foot_y = win.y + win.h - 28.0;
    text.draw_label(
        ui,
        UiRect::new(win.x + pad_x + 12.0, foot_y, 360.0, 16.0),
        "Studio ready · GPU stage · Native AI co-editor",
        TextStyle::ui(10.0, theme::active_theme().text_muted),
    );
    text.draw_label(
        ui,
        UiRect::new(win.x + win.w - pad_x - 220.0, foot_y, 220.0, 16.0),
        "Projects directory: Anakot Projects",
        TextStyle::mono(9.5, theme::active_theme().text_muted).with_align(TextAlign::Right),
    );

    // Actions are processed after drawing so the UI is consistent for the frame.
    if new_clicked {
        let parent = welcome::default_projects_root();
        if let Err(err) = state.create_welcome_project(&parent, "Untitled Project") {
            state.welcome_error = Some(err);
        }
    }
    if open_clicked {
        state.open_file_dialog(crate::state::FileDialogTarget::OpenWelcomeProject);
    }

}
