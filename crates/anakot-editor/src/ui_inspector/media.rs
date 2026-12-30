#![allow(clippy::too_many_arguments)]
//! Left-dock Media asset library: search, native import, folder CRUD, and clip insertion.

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
    // 1. Folder Breadcrumb + `+ Folder` button row
    let add_folder_w = 92.0;
    let active_folder = state
        .active_media_folder_id
        .as_deref()
        .and_then(|fid| state.media_folders.iter().find(|f| f.id == fid))
        .cloned();

    let crumb_w = (w - add_folder_w - 6.0).max(60.0);
    if let Some(folder) = &active_folder {
        // Clickable "All Media" back link + "/ <Folder>"
        let back_r = UiRect::new(x, y, 64.0_f32.min(crumb_w * 0.55), 24.0);
        hits.register("inspector:media_breadcrumb_root", back_r, 6);
        let bhov = back_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
        if bhov {
            ui.push_rounded_rect(back_r, BG_INPUT_HOVER, 5.0, [0.0; 4], 0.0);
        }
        text.draw_label(
            ui,
            UiRect::new(back_r.x + 2.0, back_r.y, back_r.w - 4.0, back_r.h),
            "All Media",
            TextStyle::ui(11.0, if bhov { ACCENT_LAVENDER } else { TEXT_SECONDARY }),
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
                (crumb_w - back_r.w).max(20.0),
                24.0,
            ),
            &format!("/ {}", folder.name),
            TextStyle::ui_bold(11.0, TEXT_PRIMARY),
        );
    } else {
        text.draw_label(
            ui,
            UiRect::new(x, y, crumb_w, 24.0),
            "All Media",
            TextStyle::ui_bold(11.5, TEXT_PRIMARY),
        );
    }

    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:media_add_folder",
        UiRect::new(x + w - add_folder_w, y, add_folder_w, 24.0),
        "New Folder",
        None,
        if state.creating_media_folder {
            ButtonTone::Accent
        } else {
            ButtonTone::AccentOutline
        },
        6.0,
        6,
    )
    .clicked
    {
        state.creating_media_folder = !state.creating_media_folder;
        if state.creating_media_folder {
            state.new_folder_name_edit.clear();
            input.focus("inspector:new_folder_input");
        }
    }
    y += 30.0;

    // 2. Inline new-folder creation row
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

    // 2b. Media search bar (live case-insensitive filter across names & paths)
    let search_r = UiRect::new(x, y, w, 26.0);
    let _ = draw_text_input(
        ui,
        text,
        hits,
        input,
        "inspector:media_search",
        search_r,
        &mut state.media_search_edit,
        "Search media…",
        false,
        state.time_sec,
        6,
    );
    if !state.media_search_edit.text.is_empty() {
        let clr_r = UiRect::new(search_r.x + search_r.w - 22.0, search_r.y + 3.0, 20.0, 20.0);
        if draw_icon_button(
            ui,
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
    y += 32.0;

    // 3. Native OS file/folder chooser import buttons (imports into active folder if open)
    let import_btn = draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:media_import_btn",
        UiRect::new(x, y, w, 28.0),
        "Import Files…",
        Some(Icon::Video),
        ButtonTone::Accent,
        RADIUS_CONTROL,
        6,
    );
    y += 32.0;
    let folder_btn = draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:media_import_folder_btn",
        UiRect::new(x, y, w, 28.0),
        "Import Folder…",
        Some(Icon::FolderPlus),
        ButtonTone::Filled,
        RADIUS_CONTROL,
        6,
    );
    if import_btn.clicked {
        state.open_file_dialog(crate::state::FileDialogTarget::ImportMediaFiles);
    }
    if folder_btn.clicked {
        state.open_file_dialog(crate::state::FileDialogTarget::ImportMediaFolder);
    }
    y += 36.0;

    // 4. Collapsible Folder List (shown at Root / All Media when not searching)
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
            ui.push_rounded_rect(row, BG_ELEVATED, RADIUS_CLIP, BORDER_SUBTLE, 1.0);

            // Collapse chevron
            let chev_r = UiRect::new(row.x + 4.0, row.y + 5.0, 18.0, 18.0);
            hits.register(format!("inspector:folder_toggle:{}", folder.id), chev_r, 6);
            let chev_hov = chev_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
            draw_icon(
                ui,
                if folder.collapsed {
                    Icon::ChevronRight
                } else {
                    Icon::ChevronDown
                },
                UiRect::new(chev_r.x + 3.0, chev_r.y + 3.0, 12.0, 12.0),
                if chev_hov { TEXT_PRIMARY } else { TEXT_SECONDARY },
            );
            if chev_hov && input.mouse_pressed {
                toggle_collapse_id = Some(folder.id.clone());
            }

            // Clickable folder icon + label (opens folder view)
            let open_r = UiRect::new(row.x + 24.0, row.y, (row.w - 72.0).max(40.0), row.h);
            hits.register(format!("inspector:folder_open:{}", folder.id), open_r, 6);
            let open_hov = open_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
            draw_icon(
                ui,
                Icon::Folder,
                UiRect::new(open_r.x + 2.0, open_r.y + 7.0, 14.0, 14.0),
                if open_hov {
                    ACCENT_LAVENDER
                } else {
                    TRACK_OVERLAY
                },
            );
            text.draw_label(
                ui,
                UiRect::new(open_r.x + 20.0, open_r.y, (open_r.w - 22.0).max(20.0), open_r.h),
                &format!("{} ({count})", folder.name),
                TextStyle::ui_bold(11.0, if open_hov { TEXT_PRIMARY } else { TEXT_SECONDARY }),
            );
            if open_hov && input.mouse_pressed {
                open_folder_id = Some(folder.id.clone());
            }

            // Rename & Delete icon buttons
            if draw_icon_button(
                ui,
                hits,
                input,
                &format!("inspector:folder_rename_btn:{}", folder.id),
                UiRect::new(row.x + row.w - 46.0, row.y + 4.0, 20.0, 20.0),
                Icon::Sliders,
                ButtonTone::Subtle,
                6,
            )
            .clicked
            {
                start_rename_folder = Some((folder.id.clone(), folder.name.clone()));
            }
            if draw_icon_button(
                ui,
                hits,
                input,
                &format!("inspector:folder_delete:{}", folder.id),
                UiRect::new(row.x + row.w - 24.0, row.y + 4.0, 20.0, 20.0),
                Icon::Trash,
                ButtonTone::Subtle,
                6,
            )
            .clicked
            {
                delete_folder_id = Some(folder.id.clone());
            }
            y += 32.0;

            // Show nested items indented when folder is expanded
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
                        x + 12.0,
                        y,
                        (w - 12.0).max(70.0),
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

    // 5. Media items list (root items in All Media, or items belonging to active folder)
    let mut visible_count = 0usize;
    for (idx, item) in items_snapshot.iter().enumerate() {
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
        let empty_r = UiRect::new(x, y, w, 34.0);
        ui.push_rounded_rect(empty_r, BG_CARD, RADIUS_CLIP, BORDER_SUBTLE, 1.0);
        text.draw_label(
            ui,
            empty_r,
            if !media_query.is_empty() {
                "No matching media"
            } else if active_folder.is_some() {
                "Folder is empty · Import or move items here"
            } else {
                "No media yet · Import a clip above"
            },
            TextStyle::ui(10.5, TEXT_MUTED).with_align(TextAlign::Center),
        );
        y += 40.0;
    }

    // 6. Gemini 3.8 TTS Voiceover trigger
    y += 6.0;
    ui.push_line([x, y], [x + w, y], 1.0, BORDER_SUBTLE);
    y += 10.0;
    text.draw_label(
        ui,
        UiRect::new(x, y, w, 18.0),
        "Gemini 3.8 TTS Voiceover",
        TextStyle::ui_bold(11.5, TEXT_PRIMARY),
    );
    y += 22.0;
    if state.pending_tts_focus {
        state.pending_tts_focus = false;
        input.focus("inspector:tts_script");
    }
    let _ = draw_text_input(
        ui,
        text,
        hits,
        input,
        "inspector:tts_script",
        UiRect::new(x, y, w, 28.0),
        &mut state.tts_script_edit,
        "Voiceover script…",
        false,
        state.time_sec,
        6,
    );
    y += 34.0;
    let btn_label = if state.tts_loading {
        "Synthesizing…"
    } else {
        "Generate Voiceover"
    };
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:tts_generate",
        UiRect::new(x, y, w, 28.0),
        btn_label,
        Some(Icon::Mic),
        if state.tts_loading {
            ButtonTone::Active
        } else {
            ButtonTone::AccentOutline
        },
        RADIUS_CONTROL,
        6,
    )
    .clicked
    {
        state.trigger_tts_voiceover();
    }
    y += 34.0;
    if let Some(status) = &state.tts_status {
        let col = if status.starts_with("TTS error") {
            STATUS_ERR
        } else {
            STATUS_OK
        };
        text.draw_label(ui, UiRect::new(x, y, w, 16.0), status, TextStyle::ui(10.5, col));
        y += 20.0;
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
    let card = UiRect::new(x, y, w, 34.0);
    let has_folders = !folders.is_empty();
    let move_btn_w = if has_folders { 22.0 } else { 0.0 };
    let insert_r = UiRect::new(card.x, card.y, (card.w - move_btn_w - 4.0).max(40.0), card.h);
    hits.register(format!("inspector:bin:{idx}"), insert_r, 6);
    let hov = insert_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    ui.push_rounded_rect(
        card,
        if hov { BG_INPUT_HOVER } else { BG_CARD },
        RADIUS_CLIP,
        if hov { BORDER } else { BORDER_SUBTLE },
        1.0,
    );
    let accent = if item.kind == TrackKind::Audio {
        TRACK_AUDIO
    } else {
        TRACK_VIDEO
    };
    ui.push_rounded_rect(
        UiRect::new(card.x + 6.0, card.y + 8.0, 4.0, 18.0),
        accent,
        2.0,
        [0.0; 4],
        0.0,
    );
    let label_w = (card.w - 46.0 - move_btn_w).max(40.0);
    text.draw_label(
        ui,
        UiRect::new(card.x + 16.0, card.y + 2.0, label_w, 18.0),
        &item.name,
        TextStyle::ui(11.5, TEXT_PRIMARY),
    );
    text.draw_label(
        ui,
        UiRect::new(card.x + 16.0, card.y + 18.0, label_w, 14.0),
        &format!("{:.1}s · click to insert", item.duration),
        TextStyle::ui(10.0, TEXT_MUTED),
    );
    draw_icon(
        ui,
        Icon::Plus,
        UiRect::new(
            card.x + card.w - 22.0 - move_btn_w,
            card.y + 10.0,
            13.0,
            13.0,
        ),
        if hov {
            ACCENT_LAVENDER
        } else {
            TEXT_SECONDARY
        },
    );
    if hov && input.mouse_pressed {
        state.insert_media_bin_item(item);
    }

    if has_folders {
        let is_moving = state.moving_media_item_idx == Some(idx);
        if draw_icon_button(
            ui,
            hits,
            input,
            &format!("inspector:bin_move:{idx}"),
            UiRect::new(card.x + card.w - 24.0, card.y + 7.0, 20.0, 20.0),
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
    y += 38.0;

    // Inline folder-assignment pill bar when user clicked the move-to-folder icon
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

