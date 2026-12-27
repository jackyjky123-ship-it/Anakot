//! Top 40px minimal studio header bar:
//! - Left: pane visibility toggles (Inspector Ctrl+1, Timeline Ctrl+2, AI Co-Editor Ctrl+3)
//! - Center: click-to-rename project title
//! - Right: live pulsing crimson AI status dot, Export (Ctrl+E), Shortcuts/Menu.

use crate::state::EditorState;
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme::{
    self, ACCENT_CRIMSON, ACCENT_CRIMSON_BRIGHT, BG_WINDOW, BORDER_SUBTLE, RADIUS_CONTROL,
    STATUS_OK, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use anakot_ui::{
    draw_icon_button, draw_text_input, ButtonTone, HitMap, Icon, InputState, TextAlign,
    TextRenderer, TextStyle,
};

pub fn render_header(
    state: &mut EditorState,
    rect: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    ui.push_rect(rect, BG_WINDOW);
    ui.push_line(
        [rect.x, rect.y + rect.h - 0.5],
        [rect.x + rect.w, rect.y + rect.h - 0.5],
        1.0,
        BORDER_SUBTLE,
    );

    // Left pane toggles: Inspector (Ctrl+1), Timeline (Ctrl+2), AI Co-Editor (Ctrl+3)
    let btn_size = 28.0;
    let btn_y = rect.y + (rect.h - btn_size) * 0.5;
    let mut lx = rect.x + 10.0;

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
        ButtonTone::CrimsonOutline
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
    let title_w = (rect.w * 0.34).clamp(160.0, 320.0);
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
            // Escape cancels rename cleanly without mutating the project manifest.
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

    // Right actions: live pulsing AI dot + Export (Ctrl+E) + Menu/Shortcuts
    let mut rx = rect.x + rect.w - 10.0;

    rx -= btn_size;
    if draw_icon_button(
        ui,
        hits,
        input,
        "header:menu",
        UiRect::new(rx, btn_y, btn_size, btn_size),
        Icon::Menu,
        if state.show_shortcuts_modal {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        10,
    )
    .clicked
    {
        state.show_shortcuts_modal = !state.show_shortcuts_modal;
        state.show_export_modal = false;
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
            ButtonTone::Crimson
        } else {
            ButtonTone::Subtle
        },
        10,
    )
    .clicked
    {
        state.show_export_modal = !state.show_export_modal;
        state.show_shortcuts_modal = false;
    }

    // Live AI status pill with pulsing crimson dot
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
            theme::ACCENT_CRIMSON_SOFT,
            ACCENT_CRIMSON,
            ACCENT_CRIMSON_BRIGHT,
        )
    } else {
        (theme::BG_ELEVATED, BORDER_SUBTLE, TEXT_SECONDARY)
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
            theme::with_alpha(ACCENT_CRIMSON_BRIGHT, 0.35 * (1.0 - pulse * 0.5)),
            [0.0; 4],
            0.0,
        );
        ui.push_circle(dot_cx, dot_cy, 3.6, ACCENT_CRIMSON_BRIGHT, [0.0; 4], 0.0);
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
}
