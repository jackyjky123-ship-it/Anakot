//! Studio project lifecycle modals: **Save Project As…**, **Find Missing Media**,
//! and **Unsaved Changes** confirmation.

use crate::state::{
    ActiveModal, EditorState, FileDialogTarget, MissingMediaKind, PendingUnsavedAction,
};
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme;
use anakot_ui::{
    draw_badge, draw_modal_frame, draw_scrollbar, draw_text_button, draw_text_input_ex,
    ButtonTone, HitMap, Icon, InputState, TextAlign, TextRenderer, TextStyle,
};

/// Render and handle the in-app **Save Project As…** modal on `overlay`.
#[allow(clippy::too_many_arguments)]
pub fn render_save_as_modal(
    state: &mut EditorState,
    win: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    if state.active_modal() != ActiveModal::SaveAs {
        return;
    }

    let has_err = state.save_as_modal.error.is_some();
    let frame = draw_modal_frame(
        overlay,
        text,
        hits,
        input,
        "save_as",
        win,
        488.0,
        if has_err { 294.0 } else { 256.0 },
        Icon::Copy,
        "Save Project As…",
        58,
    );
    if frame.close_clicked || frame.backdrop_clicked {
        state.close_modal();
        return;
    }

    let body = frame.body;
    let th = theme::active_theme();
    let ix = body.x + 20.0;
    let iw = (body.w - 40.0).max(160.0);
    let mut y = body.y + 14.0;

    text.draw_label(
        overlay,
        UiRect::new(ix, y, iw, 16.0),
        "Project Name",
        TextStyle::ui(11.0, th.text_secondary),
    );
    y += 19.0;
    let name_empty = state.save_as_modal.name_edit.text.trim().is_empty();
    let name_res = draw_text_input_ex(
        overlay,
        text,
        hits,
        input,
        "save_as:name",
        UiRect::new(ix, y, iw, 32.0),
        &mut state.save_as_modal.name_edit,
        "Untitled Project",
        false,
        false,
        has_err && name_empty,
        false,
        state.time_sec,
        62,
    );
    y += 42.0;

    text.draw_label(
        overlay,
        UiRect::new(ix, y, iw, 16.0),
        "Parent Folder",
        TextStyle::ui(11.0, th.text_secondary),
    );
    y += 19.0;
    let browse_w = 88.0;
    let loc_res = draw_text_input_ex(
        overlay,
        text,
        hits,
        input,
        "save_as:location",
        UiRect::new(ix, y, (iw - browse_w - 8.0).max(120.0), 32.0),
        &mut state.save_as_modal.location_edit,
        "/path/to/projects",
        false,
        false,
        false,
        false,
        state.time_sec,
        62,
    );
    if draw_text_button(
        overlay,
        text,
        hits,
        input,
        "save_as:browse",
        UiRect::new(ix + iw - browse_w, y, browse_w, 32.0),
        "Browse…",
        Some(Icon::Folder),
        ButtonTone::Filled,
        th.radius_control,
        62,
    )
    .clicked
    {
        state.open_file_dialog(FileDialogTarget::PickSaveAsLocation);
    }
    y += 42.0;

    if let Some(ref err) = state.save_as_modal.error {
        let err_r = UiRect::new(ix, y, iw, 28.0);
        overlay.push_rounded_rect(
            err_r,
            theme::with_alpha(th.status_err, 0.14),
            6.0,
            th.status_err,
            1.0,
        );
        text.draw_label(
            overlay,
            UiRect::new(err_r.x + 10.0, err_r.y, (err_r.w - 20.0).max(40.0), err_r.h),
            err,
            TextStyle::ui(11.0, th.status_err),
        );
    }

    let footer_y = body.y + body.h - 48.0;
    overlay.push_line(
        [ix, footer_y - 6.0],
        [ix + iw, footer_y - 6.0],
        1.0,
        th.border_subtle,
    );
    let submit_w = 128.0;
    let cancel_w = 84.0;
    let cancel_clicked = draw_text_button(
        overlay,
        text,
        hits,
        input,
        "save_as:cancel",
        UiRect::new(ix + iw - submit_w - 8.0 - cancel_w, footer_y + 4.0, cancel_w, 30.0),
        "Cancel",
        None,
        ButtonTone::Filled,
        th.radius_control,
        62,
    )
    .clicked;
    let submit_clicked = draw_text_button(
        overlay,
        text,
        hits,
        input,
        "save_as:submit",
        UiRect::new(ix + iw - submit_w, footer_y + 4.0, submit_w, 30.0),
        "Save Project",
        Some(Icon::Check),
        ButtonTone::Accent,
        th.radius_control,
        62,
    )
    .clicked;

    if cancel_clicked || name_res.cancelled || loc_res.cancelled {
        state.close_modal();
    } else if submit_clicked || name_res.submitted || loc_res.submitted {
        let _ = state.submit_save_as_modal();
    }
}

/// Render and handle the **Find Missing Media** relinking modal on `overlay`.
#[allow(clippy::too_many_arguments)]
pub fn render_missing_media_modal(
    state: &mut EditorState,
    win: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    if state.active_modal() != ActiveModal::MissingMedia {
        return;
    }

    let frame = draw_modal_frame(
        overlay,
        text,
        hits,
        input,
        "missing_media",
        win,
        660.0,
        440.0,
        Icon::Search,
        "Find Missing Media",
        58,
    );
    if frame.close_clicked || frame.backdrop_clicked {
        state.close_modal();
        return;
    }

    let body = frame.body;
    let th = theme::active_theme();
    let ix = body.x + 16.0;
    let iw = (body.w - 32.0).max(200.0);
    let count = state.missing_media_items.len();

    let summary = format!(
        "{count} missing {} found. Locate a file to relink matching clips in the same folder.",
        if count == 1 { "reference" } else { "references" }
    );
    text.draw_label(
        overlay,
        UiRect::new(ix, body.y + 10.0, iw, 20.0),
        &summary,
        TextStyle::ui(11.0, th.text_secondary),
    );

    let footer_h = 50.0;
    let footer_y = body.y + body.h - footer_h;
    let viewport = UiRect::new(
        ix,
        body.y + 36.0,
        iw,
        (footer_y - 10.0 - (body.y + 36.0)).max(60.0),
    );

    let row_h = 64.0_f32;
    let row_gap = 6.0_f32;
    let total_h = if count == 0 {
        0.0
    } else {
        count as f32 * row_h + (count - 1) as f32 * row_gap
    };
    let scroll_reserve = if total_h > viewport.h + 0.5 { 12.0 } else { 0.0 };
    let row_w = (viewport.w - scroll_reserve).max(160.0);
    let max_scroll = (total_h - viewport.h).max(0.0);
    state.missing_media_scroll_y = state.missing_media_scroll_y.clamp(0.0, max_scroll);

    let row_interactive = viewport.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let mut row_input = input.clone();
    if !row_interactive {
        row_input.mouse_pressed = false;
        row_input.mouse_down = false;
    }

    let mut locate_clip: Option<String> = None;
    let mut remove_clip: Option<String> = None;
    let items_snapshot = state.missing_media_items.clone();

    overlay.push_clip(viewport);
    if items_snapshot.is_empty() {
        text.draw_label(
            overlay,
            UiRect::new(viewport.x, viewport.y + viewport.h * 0.4, viewport.w, 24.0),
            "All project media files are present.",
            TextStyle::ui_bold(12.5, th.text_secondary).with_align(TextAlign::Center),
        );
    } else {
        let mut y = viewport.y - state.missing_media_scroll_y;
        for entry in &items_snapshot {
            let rr = UiRect::new(viewport.x, y, row_w, row_h);
            if rr.y + rr.h > viewport.y && rr.y < viewport.y + viewport.h {
                overlay.push_rounded_rect(rr, th.bg_canvas, 7.0, th.border_subtle, 1.0);

                let rm_w = 78.0;
                let loc_w = 88.0;
                let rm_r = UiRect::new(rr.x + rr.w - 10.0 - rm_w, rr.y + 18.0, rm_w, 28.0);
                let loc_r = UiRect::new(rm_r.x - 6.0 - loc_w, rr.y + 18.0, loc_w, 28.0);
                let text_w = (loc_r.x - 10.0 - (rr.x + 12.0)).max(60.0);

                let kind_label = match entry.kind {
                    MissingMediaKind::SourceMedia => "Media",
                    MissingMediaKind::MotionScene => "Motion",
                };
                text.draw_label(
                    overlay,
                    UiRect::new(rr.x + 12.0, rr.y + 9.0, (text_w - 122.0).max(40.0), 18.0),
                    &entry.clip_name,
                    TextStyle::ui_bold(12.0, th.text_primary),
                );
                let pill_x = (loc_r.x - 10.0 - 54.0).max(rr.x + 12.0);
                draw_badge(
                    overlay,
                    text,
                    UiRect::new(pill_x, rr.y + 9.0, 52.0, 18.0),
                    kind_label,
                    theme::with_alpha(th.status_warn, 0.14),
                    theme::with_alpha(th.status_warn, 0.4),
                    th.status_warn,
                );
                draw_badge(
                    overlay,
                    text,
                    UiRect::new((pill_x - 56.0).max(rr.x + 12.0), rr.y + 9.0, 50.0, 18.0),
                    &entry.track_name,
                    th.bg_elevated,
                    th.border_subtle,
                    th.text_secondary,
                );
                text.draw_label(
                    overlay,
                    UiRect::new(rr.x + 12.0, rr.y + 34.0, text_w, 18.0),
                    &entry.stored_path,
                    TextStyle::mono(10.0, th.status_err),
                );

                if draw_text_button(
                    overlay,
                    text,
                    hits,
                    &row_input,
                    &format!("missing_media:locate:{}", entry.clip_id),
                    loc_r,
                    "Locate…",
                    Some(Icon::Folder),
                    ButtonTone::AccentOutline,
                    th.radius_control,
                    62,
                )
                .clicked
                {
                    locate_clip = Some(entry.clip_id.clone());
                }
                if draw_text_button(
                    overlay,
                    text,
                    hits,
                    &row_input,
                    &format!("missing_media:remove:{}", entry.clip_id),
                    rm_r,
                    "Remove",
                    Some(Icon::Trash),
                    ButtonTone::Filled,
                    th.radius_control,
                    62,
                )
                .clicked
                {
                    remove_clip = Some(entry.clip_id.clone());
                }
            }
            y += row_h + row_gap;
        }
    }
    overlay.pop_clip();

    let sb = draw_scrollbar(
        overlay,
        hits,
        input,
        "missing_media:scrollbar",
        viewport,
        total_h,
        state.missing_media_scroll_y,
        state.missing_media_scrollbar_dragging,
        &mut state.missing_media_scrollbar_grab_y,
        66,
    );
    state.missing_media_scroll_y = sb.scroll_y;
    state.missing_media_scrollbar_dragging = sb.dragging;

    overlay.push_line(
        [ix, footer_y],
        [ix + iw, footer_y],
        1.0,
        th.border_subtle,
    );
    if draw_text_button(
        overlay,
        text,
        hits,
        input,
        "missing_media:rescan",
        UiRect::new(ix, footer_y + 10.0, 96.0, 30.0),
        "Rescan",
        Some(Icon::Reset),
        ButtonTone::Filled,
        th.radius_control,
        64,
    )
    .clicked
    {
        state.refresh_missing_media_list();
    }
    if draw_text_button(
        overlay,
        text,
        hits,
        input,
        "missing_media:close_btn",
        UiRect::new(ix + iw - 86.0, footer_y + 10.0, 86.0, 30.0),
        "Close",
        None,
        ButtonTone::Accent,
        th.radius_control,
        64,
    )
    .clicked
    {
        state.close_modal();
        return;
    }

    if let Some(clip_id) = locate_clip {
        state.open_file_dialog(FileDialogTarget::ReplaceClipSource { clip_id });
    } else if let Some(clip_id) = remove_clip {
        state.remove_missing_media_clip(&clip_id);
    }
}

/// Render and handle the **Unsaved Changes** confirmation modal on `overlay`.
#[allow(clippy::too_many_arguments)]
pub fn render_confirm_unsaved_modal(
    state: &mut EditorState,
    win: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) {
    if state.active_modal() != ActiveModal::ConfirmUnsaved {
        return;
    }

    let frame = draw_modal_frame(
        overlay,
        text,
        hits,
        input,
        "confirm_unsaved",
        win,
        460.0,
        214.0,
        Icon::Info,
        "Unsaved Changes",
        58,
    );
    if frame.close_clicked || frame.backdrop_clicked {
        state.cancel_confirm_unsaved();
        return;
    }

    let body = frame.body;
    let th = theme::active_theme();
    let ix = body.x + 20.0;
    let iw = (body.w - 40.0).max(160.0);
    let is_closing = matches!(
        state.pending_unsaved_action,
        Some(PendingUnsavedAction::CloseApp)
    );
    let is_demo = state.project_root.is_none();

    let heading = if is_closing {
        "Save your changes before closing?"
    } else {
        "Save your changes before switching projects?"
    };
    let detail = if is_demo {
        "This demo project has not been saved to disk yet. Choosing Save will prompt for a folder."
    } else {
        "Your latest changes have not been written to project.json yet."
    };

    text.draw_label(
        overlay,
        UiRect::new(ix, body.y + 18.0, iw, 22.0),
        heading,
        TextStyle::ui_bold(13.0, th.text_primary),
    );
    text.draw_label(
        overlay,
        UiRect::new(ix, body.y + 44.0, iw, 36.0),
        detail,
        TextStyle::ui(11.0, th.text_secondary),
    );

    let footer_y = body.y + body.h - 50.0;
    overlay.push_line(
        [ix, footer_y],
        [ix + iw, footer_y],
        1.0,
        th.border_subtle,
    );

    let save_label = if is_closing {
        "Save & Quit"
    } else {
        "Save & Continue"
    };
    let discard_label = if is_closing {
        "Discard & Quit"
    } else {
        "Discard Changes"
    };
    let save_w = if is_closing { 108.0 } else { 132.0 };
    let discard_w = if is_closing { 118.0 } else { 128.0 };
    let cancel_w = 78.0;

    let save_r = UiRect::new(ix + iw - save_w, footer_y + 10.0, save_w, 30.0);
    let discard_r = UiRect::new(save_r.x - 8.0 - discard_w, footer_y + 10.0, discard_w, 30.0);
    let cancel_r = UiRect::new(ix, footer_y + 10.0, cancel_w, 30.0);

    if draw_text_button(
        overlay,
        text,
        hits,
        input,
        "confirm_unsaved:cancel",
        cancel_r,
        "Cancel",
        None,
        ButtonTone::Subtle,
        th.radius_control,
        64,
    )
    .clicked
    {
        state.cancel_confirm_unsaved();
    } else if draw_text_button(
        overlay,
        text,
        hits,
        input,
        "confirm_unsaved:discard",
        discard_r,
        discard_label,
        None,
        ButtonTone::Filled,
        th.radius_control,
        64,
    )
    .clicked
    {
        state.confirm_unsaved_discard();
    } else if draw_text_button(
        overlay,
        text,
        hits,
        input,
        "confirm_unsaved:save",
        save_r,
        save_label,
        None,
        ButtonTone::Accent,
        th.radius_control,
        64,
    )
    .clicked
    {
        state.confirm_unsaved_save();
    }
}
