#![allow(clippy::too_many_arguments)]
//! Left-dock Media & Sequences library modeled after the minimal reference design:
//! - Top row: `[ 🔍 Search files ]` + `[ + ]` menu (`New Sequence`, `Import Files…`,
//!   `Import Folder…`, `New Folder`).
//! - Clean single-line list of sequences (stacked layers icon) and media files
//!   (video/image/audio icons) with rounded selection highlight.
//! - Text-to-Speech has been moved out of Media/Sequences into the dedicated Audio tab.

use super::*;

pub(super) fn render_media_bin_tab(
    state: &mut EditorState,
    x: f32,
    mut y: f32,
    w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    let active_folder = state
        .active_media_folder_id
        .as_deref()
        .and_then(|fid| state.media_folders.iter().find(|f| f.id == fid))
        .cloned();

    // 1. Minimal top bar: `[ 🔍 Search files ] [ + ]` (matching reference image 5)
    let plus_sz = 28.0;
    let search_w = (w - plus_sz - 6.0).max(80.0);
    let search_r = UiRect::new(x, y, search_w, 28.0);
    let plus_r = UiRect::new(x + search_w + 6.0, y, plus_sz, 28.0);

    // Search input with leading magnifying glass icon
    hits.register("inspector:media_search", search_r, 6);
    let s_hov = search_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if s_hov && input.mouse_pressed {
        input.focus("inspector:media_search");
        state.media_search_edit.cursor = state.media_search_edit.text.len();
        state.media_search_edit.selection_anchor = None;
    }
    let s_focused = input.is_focused("inspector:media_search");
    if s_focused {
        let _ = state.media_search_edit.handle_keys(input);
    }
    ui.push_rounded_rect(
        search_r,
        if s_focused || s_hov {
            theme::active_theme().bg_input_hover
        } else {
            theme::active_theme().bg_input
        },
        7.0,
        if s_focused {
            theme::active_theme().accent
        } else {
            theme::active_theme().border_subtle
        },
        1.0,
    );
    draw_icon(
        ui,
        text,
        Icon::Search,
        UiRect::new(search_r.x + 8.0, search_r.y + 7.5, 13.0, 13.0),
        theme::active_theme().text_muted,
    );
    let has_query = !state.media_search_edit.text.is_empty();
    let clear_reserve = if has_query { 24.0 } else { 8.0 };
    let text_inner = UiRect::new(
        search_r.x + 26.0,
        search_r.y,
        (search_r.w - 26.0 - clear_reserve).max(16.0),
        search_r.h,
    );
    let style = TextStyle::ui(12.0, theme::active_theme().text_primary);
    if !has_query {
        text.draw_label(ui, text_inner, "Search files", TextStyle::ui(12.0, theme::active_theme().text_muted));
    } else {
        text.draw_label(ui, text_inner, &state.media_search_edit.text, style);
    }
    if s_focused && ((state.time_sec * 2.0) as i32 % 2 == 0) {
        let mut cur = state
            .media_search_edit
            .cursor
            .min(state.media_search_edit.text.len());
        while cur > 0 && !state.media_search_edit.text.is_char_boundary(cur) {
            cur -= 1;
        }
        let (pw, _) = text.measure_line(&state.media_search_edit.text[..cur], style);
        let cx = (text_inner.x + pw + 0.5).clamp(text_inner.x, text_inner.x + text_inner.w);
        ui.push_line(
            [cx, search_r.y + 6.0],
            [cx, search_r.y + search_r.h - 6.0],
            1.5,
            theme::active_theme().accent_hover,
        );
    }
    if has_query {
        let clr_r = UiRect::new(search_r.x + search_r.w - 22.0, search_r.y + 4.0, 20.0, 20.0);
        if draw_icon_button(
            ui,
            text,
            hits,
            input,
            "inspector:media_search_clear",
            clr_r,
            Icon::Close,
            ButtonTone::Subtle,
            7,
        )
        .clicked
        {
            state.media_search_edit.clear();
        }
    }

    // `+` add menu trigger (New Sequence, Import Files…, Import Folder…, New Folder)
    state.media_add_anchor = Some(plus_r);
    if draw_icon_button(
        ui,
        text,
        hits,
        input,
        "inspector:media_add_btn",
        plus_r,
        Icon::Plus,
        if state.show_media_add_menu {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        6,
    )
    .clicked
    {
        state.show_media_add_menu = !state.show_media_add_menu;
    }
    y += 36.0;

    // 2. Folder breadcrumb row (shown only when navigated inside a folder)
    if let Some(folder) = &active_folder {
        let back_r = UiRect::new(x, y, 62.0_f32.min(w * 0.5), 22.0);
        hits.register("inspector:media_breadcrumb_root", back_r, 6);
        let bhov = back_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
        if bhov {
            ui.push_rounded_rect(back_r, theme::active_theme().bg_input_hover, 5.0, [0.0; 4], 0.0);
        }
        text.draw_label(
            ui,
            UiRect::new(back_r.x + 2.0, back_r.y, back_r.w - 4.0, back_r.h),
            "All Media",
            TextStyle::ui(11.0, if bhov { theme::active_theme().accent_hover } else { theme::active_theme().text_secondary }),
        );
        if bhov && input.mouse_pressed {
            state.active_media_folder_id = None;
            state.moving_media_item_idx = None;
        }
        text.draw_label(
            ui,
            UiRect::new(
                back_r.x + back_r.w,
                y,
                (w - back_r.w).max(20.0),
                22.0,
            ),
            &format!("/ {}", folder.name),
            TextStyle::ui_bold(11.0, theme::active_theme().text_primary),
        );
        y += 28.0;
    }

    // 3. Inline new-folder creation row (opened from `+` -> New Folder)
    if state.creating_media_folder {
        let inp_w = (w - 76.0).max(60.0);
        let res = draw_text_input(
            ui,
            text,
            hits,
            input,
            "inspector:new_folder_input",
            UiRect::new(x, y, inp_w, 26.0),
            &mut state.new_folder_name_edit,
            "New folder name…",
            false,
            state.time_sec,
            6,
        );
        let confirm = draw_text_button(
            ui,
            text,
            hits,
            input,
            "inspector:new_folder_confirm",
            UiRect::new(x + inp_w + 4.0, y, 46.0, 26.0),
            "Add",
            None,
            ButtonTone::Accent,
            6.0,
            6,
        );
        let cancel = draw_icon_button(
            ui,
            text,
            hits,
            input,
            "inspector:new_folder_cancel",
            UiRect::new(x + inp_w + 54.0, y, 22.0, 26.0),
            Icon::Close,
            ButtonTone::Subtle,
            6,
        );
        if res.cancelled || cancel.clicked {
            state.creating_media_folder = false;
            state.new_folder_name_edit.clear();
        } else if res.submitted || confirm.clicked {
            let name = state.new_folder_name_edit.text.clone();
            if state.create_media_bin_folder(&name).is_some() {
                state.creating_media_folder = false;
                state.new_folder_name_edit.clear();
            }
        }
        y += 32.0;
    }

    // 4. Collapsible Folder List (shown at root when user created folders)
    let media_query = state.media_search_edit.text.trim().to_ascii_lowercase();
    let folders_snapshot = state.media_folders.clone();
    let items_snapshot = state.media_bin.clone();
    if active_folder.is_none() && media_query.is_empty() && !folders_snapshot.is_empty() {
        let mut toggle_collapse_id: Option<String> = None;
        let mut open_folder_id: Option<String> = None;
        let mut start_rename_folder: Option<(String, String)> = None;
        let mut delete_folder_id: Option<String> = None;

        for folder in &folders_snapshot {
            let count = items_snapshot
                .iter()
                .filter(|it| it.folder_id.as_deref() == Some(folder.id.as_str()))
                .count();
            let is_renaming =
                state.renaming_media_folder_id.as_deref() == Some(folder.id.as_str());

            if is_renaming {
                let ren_w = (w - 50.0).max(60.0);
                let res = draw_text_input(
                    ui,
                    text,
                    hits,
                    input,
                    "inspector:rename_folder_input",
                    UiRect::new(x, y, ren_w, 26.0),
                    &mut state.rename_folder_edit,
                    "Folder name…",
                    false,
                    state.time_sec,
                    6,
                );
                let save = draw_icon_button(
                    ui,
                    text,
                    hits,
                    input,
                    "inspector:rename_folder_save",
                    UiRect::new(x + ren_w + 4.0, y, 22.0, 26.0),
                    Icon::Check,
                    ButtonTone::Accent,
                    6,
                );
                let cancel = draw_icon_button(
                    ui,
                    text,
                    hits,
                    input,
                    "inspector:rename_folder_cancel",
                    UiRect::new(x + ren_w + 28.0, y, 22.0, 26.0),
                    Icon::Close,
                    ButtonTone::Subtle,
                    6,
                );
                if res.cancelled || cancel.clicked {
                    state.renaming_media_folder_id = None;
                } else if res.submitted || save.clicked {
                    let next_name = state.rename_folder_edit.text.clone();
                    if state.rename_media_bin_folder(&folder.id, &next_name) {
                        state.renaming_media_folder_id = None;
                    }
                }
                y += 30.0;
                continue;
            }

            let row = UiRect::new(x, y, w, 28.0);
            let row_hov = row.contains(input.mouse_pos[0], input.mouse_pos[1]);
            if row_hov {
                ui.push_rounded_rect(row, theme::active_theme().bg_input_hover, 6.0, [0.0; 4], 0.0);
            }

            let chev_r = UiRect::new(row.x + 2.0, row.y + 5.0, 18.0, 18.0);
            hits.register(format!("inspector:folder_toggle:{}", folder.id), chev_r, 6);
            let chev_hov = chev_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
            draw_icon(
                ui,
                text,
                if folder.collapsed {
                    Icon::ChevronRight
                } else {
                    Icon::ChevronDown
                },
                UiRect::new(chev_r.x + 3.0, chev_r.y + 3.0, 12.0, 12.0),
                if chev_hov { theme::active_theme().text_primary } else { theme::active_theme().text_secondary },
            );
            if chev_hov && input.mouse_pressed {
                toggle_collapse_id = Some(folder.id.clone());
            }

            let open_r = UiRect::new(row.x + 22.0, row.y, (row.w - 68.0).max(40.0), row.h);
            hits.register(format!("inspector:folder_open:{}", folder.id), open_r, 6);
            let open_hov = open_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
            draw_icon(
                ui,
                text,
                Icon::Folder,
                UiRect::new(open_r.x + 2.0, open_r.y + 7.0, 14.0, 14.0),
                if open_hov {
                    theme::active_theme().accent_hover
                } else {
                    theme::active_theme().text_secondary
                },
            );
            text.draw_label(
                ui,
                UiRect::new(open_r.x + 20.0, open_r.y, (open_r.w - 22.0).max(20.0), open_r.h),
                &format!("{} ({count})", folder.name),
                TextStyle::ui(11.5, if open_hov { theme::active_theme().text_primary } else { theme::active_theme().text_secondary }),
            );
            if open_hov && input.mouse_pressed {
                open_folder_id = Some(folder.id.clone());
            }

            if draw_icon_button(
                ui,
                text,
                hits,
                input,
                &format!("inspector:folder_rename_btn:{}", folder.id),
                UiRect::new(row.x + row.w - 44.0, row.y + 4.0, 20.0, 20.0),
                Icon::Edit,
                ButtonTone::Subtle,
                6,
            )
            .clicked
            {
                start_rename_folder = Some((folder.id.clone(), folder.name.clone()));
            }
            if draw_icon_button(
                ui,
                text,
                hits,
                input,
                &format!("inspector:folder_delete:{}", folder.id),
                UiRect::new(row.x + row.w - 22.0, row.y + 4.0, 20.0, 20.0),
                Icon::Trash,
                ButtonTone::Subtle,
                6,
            )
            .clicked
            {
                delete_folder_id = Some(folder.id.clone());
            }
            y += 30.0;

            if !folder.collapsed {
                for (idx, item) in items_snapshot.iter().enumerate() {
                    if item.folder_id.as_deref() != Some(folder.id.as_str()) {
                        continue;
                    }
                    y = render_media_bin_item_row(
                        state,
                        idx,
                        item,
                        &folders_snapshot,
                        x + 14.0,
                        y,
                        (w - 14.0).max(70.0),
                        ui,
                        text,
                        hits,
                        input,
                    );
                }
            }
        }

        if let Some(fid) = toggle_collapse_id {
            if let Some(f) = state.media_folders.iter_mut().find(|f| f.id == fid) {
                f.collapsed = !f.collapsed;
            }
        }
        if let Some(fid) = open_folder_id {
            state.active_media_folder_id = Some(fid);
            state.moving_media_item_idx = None;
        }
        if let Some((fid, cur_name)) = start_rename_folder {
            state.renaming_media_folder_id = Some(fid);
            state.rename_folder_edit.set_text(&cur_name);
            input.focus("inspector:rename_folder_input");
        }
        if let Some(fid) = delete_folder_id {
            state.delete_media_bin_folder(&fid);
        }
        y += 4.0;
    }

    // 5. Minimalist Media & Sequence rows matching reference image 5
    // Sequences first, then imported media files
    let mut ordered_indices: Vec<usize> = (0..items_snapshot.len()).collect();
    ordered_indices.sort_by_key(|&i| if items_snapshot[i].motion_scene.is_some() { 0 } else { 1 });

    let mut visible_count = 0usize;
    for idx in ordered_indices {
        let item = &items_snapshot[idx];
        let matches_view = if !media_query.is_empty() {
            item.name.to_ascii_lowercase().contains(&media_query)
                || item
                    .path
                    .as_deref()
                    .is_some_and(|p| p.to_ascii_lowercase().contains(&media_query))
        } else {
            match active_folder.as_ref() {
                Some(f) => item.folder_id.as_deref() == Some(f.id.as_str()),
                None => item.folder_id.is_none(),
            }
        };
        if !matches_view {
            continue;
        }
        visible_count += 1;
        y = render_media_bin_item_row(
            state,
            idx,
            item,
            &folders_snapshot,
            x,
            y,
            w,
            ui,
            text,
            hits,
            input,
        );
    }

    if visible_count == 0
        && (!media_query.is_empty() || active_folder.is_some() || folders_snapshot.is_empty())
    {
        let empty_r = UiRect::new(x, y + 6.0, w, 34.0);
        text.draw_label(
            ui,
            empty_r,
            if !media_query.is_empty() {
                "No matching files"
            } else if active_folder.is_some() {
                "Folder is empty"
            } else {
                "No files yet · Click + to add sequence or import"
            },
            TextStyle::ui(11.0, theme::active_theme().text_muted).with_align(TextAlign::Center),
        );
        y += 44.0;
    }

    y + 8.0
}

#[allow(clippy::too_many_arguments)]
fn render_media_bin_item_row(
    state: &mut EditorState,
    idx: usize,
    item: &crate::state::MediaBinItem,
    folders: &[crate::state::MediaBinFolder],
    x: f32,
    mut y: f32,
    w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    let row = UiRect::new(x, y, w, 30.0);
    let has_folders = !folders.is_empty();
    let move_btn_w = if has_folders { 22.0 } else { 0.0 };
    let insert_r = UiRect::new(row.x, row.y, (row.w - move_btn_w).max(40.0), row.h);
    hits.register(format!("inspector:bin:{idx}"), insert_r, 6);
    let hov = insert_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let selected = state.selected_media_item_idx == Some(idx);

    if selected {
        ui.push_rounded_rect(row, theme::active_theme().bg_input_hover, 7.0, [0.0; 4], 0.0);
    } else if hov {
        ui.push_rounded_rect(row, theme::active_theme().bg_card, 7.0, [0.0; 4], 0.0);
    }

    let icon = if item.motion_scene.is_some() {
        Icon::VisualLayer
    } else if item.kind == TrackKind::Audio {
        Icon::Volume
    } else if item
        .path
        .as_deref()
        .is_some_and(|p| anakot_media::is_image_path(std::path::Path::new(p)))
    {
        Icon::Image
    } else {
        Icon::Video
    };

    draw_icon(
        ui,
        text,
        icon,
        UiRect::new(row.x + 8.0, row.y + 8.0, 14.0, 14.0),
        if selected || hov {
            theme::active_theme().text_primary
        } else {
            theme::active_theme().text_secondary
        },
    );

    let display_label = item
        .path
        .as_deref()
        .filter(|p| !p.trim().is_empty())
        .unwrap_or(&item.name);
    let label_w = (row.w - 34.0 - move_btn_w).max(40.0);
    text.draw_label(
        ui,
        UiRect::new(row.x + 28.0, row.y, label_w, row.h),
        display_label,
        TextStyle::ui(
            12.0,
            if selected || hov {
                theme::active_theme().text_primary
            } else {
                theme::active_theme().text_secondary
            },
        ),
    );

    if hov && input.mouse_pressed {
        state.selected_media_item_idx = Some(idx);
        state.insert_media_bin_item(item);
    }

    if has_folders {
        let is_moving = state.moving_media_item_idx == Some(idx);
        if draw_icon_button(
            ui,
            text,
            hits,
            input,
            &format!("inspector:bin_move:{idx}"),
            UiRect::new(row.x + row.w - 22.0, row.y + 5.0, 20.0, 20.0),
            Icon::Folder,
            if is_moving {
                ButtonTone::AccentOutline
            } else {
                ButtonTone::Subtle
            },
            7,
        )
        .clicked
        {
            state.moving_media_item_idx = if is_moving { None } else { Some(idx) };
        }
    }
    y += 32.0;

    // Inline folder-assignment pill bar when moving item to a folder
    if state.moving_media_item_idx == Some(idx) && has_folders {
        let mut px = x + 4.0;
        let row_h = 22.0;
        let in_root = item.folder_id.is_none();
        let root_w = 46.0;
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            &format!("inspector:bin_assign:{idx}:root"),
            UiRect::new(px, y, root_w, row_h),
            "Root",
            None,
            if in_root {
                ButtonTone::AccentOutline
            } else {
                ButtonTone::Filled
            },
            5.0,
            7,
        )
        .clicked
        {
            state.move_media_bin_item_to_folder(idx, None);
            state.moving_media_item_idx = None;
        }
        px += root_w + 4.0;

        for folder in folders {
            let bw = (folder.name.len() as f32 * 6.5 + 14.0).clamp(44.0, 110.0);
            if px + bw > x + w + 1.0 {
                px = x + 4.0;
                y += row_h + 4.0;
            }
            let active = item.folder_id.as_deref() == Some(folder.id.as_str());
            if draw_text_button(
                ui,
                text,
                hits,
                input,
                &format!("inspector:bin_assign:{idx}:{}", folder.id),
                UiRect::new(px, y, bw, row_h),
                &folder.name,
                None,
                if active {
                    ButtonTone::AccentOutline
                } else {
                    ButtonTone::Filled
                },
                5.0,
                7,
            )
            .clicked
            {
                state.move_media_bin_item_to_folder(idx, Some(folder.id.clone()));
                state.moving_media_item_idx = None;
            }
            px += bw + 4.0;
        }
        y += row_h + 8.0;
    }

    y
}
