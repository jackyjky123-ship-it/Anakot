//! About Anakot modal dialog showing brand identity, version, platform,
//! GPU adapter details, license summary, and manual update check.

use crate::branding;
use crate::state::{ActiveModal, EditorState};
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme;
use anakot_ui::{
    draw_badge, draw_modal_frame, draw_text_button, ButtonTone, HitMap, Icon, InputState,
    TextAlign, TextRenderer, TextStyle,
};

/// Format a `wgpu::AdapterInfo` into a compact human-readable label.
pub fn format_gpu_adapter_info(info: &wgpu::AdapterInfo) -> String {
    format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type)
}

/// Render and handle the About Anakot modal on `overlay`.
#[allow(clippy::too_many_arguments)]
pub fn render_about_modal(
    state: &mut EditorState,
    win: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    brand_logo_uv: Option<[f32; 4]>,
) {
    if state.active_modal() != ActiveModal::About {
        return;
    }

    let frame = draw_modal_frame(
        overlay,
        text,
        hits,
        input,
        "about",
        win,
        480.0,
        368.0,
        Icon::Info,
        "About Anakot",
        58,
    );
    if frame.close_clicked || frame.backdrop_clicked {
        state.close_modal();
        return;
    }

    let body = frame.body;
    let th = theme::active_theme();
    let pad_x = 20.0;
    let content_x = body.x + pad_x;
    let content_w = (body.w - pad_x * 2.0).max(200.0);

    // Brand header row.
    let logo_sz = 64.0;
    let logo_r = UiRect::new(content_x, body.y + 18.0, logo_sz, logo_sz);
    branding::draw_logo(overlay, text, logo_r, brand_logo_uv);

    let title_x = logo_r.x + logo_sz + 16.0;
    let title_w = (content_x + content_w - title_x).max(80.0);
    text.draw_label(
        overlay,
        UiRect::new(title_x, body.y + 20.0, title_w, 24.0),
        "Anakot Studio",
        TextStyle::ui_bold(18.0, th.text_primary),
    );
    text.draw_label(
        overlay,
        UiRect::new(title_x, body.y + 44.0, title_w, 18.0),
        "Pure-Rust GPU NLE & Real-Time AI Co-Editor",
        TextStyle::ui(11.5, th.text_secondary),
    );
    let version = format!("v{}", env!("CARGO_PKG_VERSION"));
    let badge_w = 68.0;
    draw_badge(
        overlay,
        text,
        UiRect::new(title_x, body.y + 66.0, badge_w, 19.0),
        &version,
        th.accent_outline_fill,
        th.accent_outline_border,
        th.accent_hover,
    );

    // Runtime details card.
    let card_y = body.y + 100.0;
    let row_h = 34.0;
    let platform = format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH);
    let gpu = state
        .gpu_adapter_summary
        .as_deref()
        .unwrap_or("Unavailable");
    let rows = [
        ("Version", version.as_str()),
        ("Platform", platform.as_str()),
        ("GPU Adapter", gpu),
        ("License", "MIT License — Open Source"),
    ];
    let card_h = rows.len() as f32 * row_h + 8.0;
    let card_r = UiRect::new(content_x, card_y, content_w, card_h);
    overlay.push_rounded_rect(card_r, th.bg_canvas, 8.0, th.border_subtle, 1.0);

    for (idx, (label, value)) in rows.iter().enumerate() {
        let ry = card_y + 4.0 + idx as f32 * row_h;
        if idx > 0 {
            overlay.push_line(
                [card_r.x + 12.0, ry],
                [card_r.x + card_r.w - 12.0, ry],
                1.0,
                th.border_subtle,
            );
        }
        let label_w = 104.0;
        text.draw_label(
            overlay,
            UiRect::new(card_r.x + 12.0, ry, label_w, row_h),
            label,
            TextStyle::ui(11.5, th.text_secondary),
        );
        text.draw_label(
            overlay,
            UiRect::new(
                card_r.x + 12.0 + label_w,
                ry,
                (card_r.w - label_w - 24.0).max(60.0),
                row_h,
            ),
            value,
            TextStyle::ui(11.5, th.text_primary).with_align(TextAlign::Right),
        );
    }

    // Footer actions.
    let footer_h = 50.0;
    let footer_y = body.y + body.h - footer_h;
    overlay.push_line(
        [content_x, footer_y],
        [content_x + content_w, footer_y],
        1.0,
        th.border_subtle,
    );

    let busy = state.updater.is_busy();
    let upd_label = if busy {
        "Checking…"
    } else {
        "Check for Updates"
    };
    let upd_w = 158.0;
    let upd_resp = draw_text_button(
        overlay,
        text,
        hits,
        input,
        "about:check_updates",
        UiRect::new(content_x, footer_y + 10.0, upd_w, 30.0),
        upd_label,
        Some(Icon::Download),
        if busy {
            ButtonTone::Subtle
        } else {
            ButtonTone::Filled
        },
        th.radius_control,
        64,
    );
    if upd_resp.clicked && !busy {
        state.close_modal();
        state.updater.trigger_manual_check();
        return;
    }

    let close_w = 88.0;
    if draw_text_button(
        overlay,
        text,
        hits,
        input,
        "about:close_btn",
        UiRect::new(content_x + content_w - close_w, footer_y + 10.0, close_w, 30.0),
        "Close",
        None,
        ButtonTone::Accent,
        th.radius_control,
        64,
    )
    .clicked
    {
        state.close_modal();
    }
}
