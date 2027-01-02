//! Clip Source tab: clip label, source path/filename, dimensions/duration,
//! Relink/Replace Source action, folded clip metadata, and Duplicate/Delete.

use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn render_clip_source_tab(
    state: &mut EditorState,
    clip: &Clip,
    x: f32,
    mut y: f32,
    w: f32,
    _scroll_view: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    let name_res = draw_pill_input_row(
        ui,
        text,
        hits,
        input,
        "inspector:clip_name",
        UiRect::new(x, y, w, 30.0),
        "Label",
        &mut state.clip_name_edit,
        false,
        state.time_sec,
        6,
    );
    if name_res.cancelled {
        state.clip_name_edit.set_text(&clip.name);
    } else if name_res.submitted {
        commit_blurred_inspector_field(state, "inspector:clip_name");
    }
    y += 38.0;

    // Source File & Media Properties
    let raw_source = clip.motion_path().or(clip.source_path.as_deref());
    let file_name = raw_source
        .and_then(|p| std::path::Path::new(p).file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("Procedural / Built-in")
        .to_string();
    let source_path_str = raw_source.unwrap_or("Built-in").to_string();
    let src_duration = clip
        .source_duration
        .map(|d| format!("{:.2}s", d))
        .unwrap_or_else(|| format!("{:.2}s", clip.duration));
    let dims = format!("{}×{}", state.manifest.width, state.manifest.height);

    text.draw_label(
        ui,
        UiRect::new(x, y, w, 18.0),
        "SOURCE MEDIA",
        TextStyle::ui_bold(10.0, theme::active_theme().text_muted),
    );
    y += 22.0;

    let source_rows = [
        ("Filename", file_name),
        ("Path", source_path_str),
        ("Resolution", dims),
        ("Source Len", src_duration),
    ];
    for (k, v) in source_rows {
        let r = UiRect::new(x, y, w, 24.0);
        ui.push_rounded_rect(r, theme::active_theme().bg_card, 6.0, theme::active_theme().border_subtle, 1.0);
        text.draw_label(
            ui,
            UiRect::new(r.x + 8.0, r.y, 76.0, r.h),
            k,
            TextStyle::ui(11.0, theme::active_theme().text_muted),
        );
        text.draw_label(
            ui,
            UiRect::new(r.x + 86.0, r.y, (r.w - 94.0).max(20.0), r.h),
            &v,
            TextStyle::mono(10.5, theme::active_theme().text_primary).with_align(TextAlign::Right),
        );
        y += 27.0;
    }

    // Relink / Replace Source control
    y += 4.0;
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:relink_source",
        UiRect::new(x, y, w, 28.0),
        "Replace / Relink Source…",
        Some(Icon::Folder),
        ButtonTone::Filled,
        theme::active_theme().radius_control,
        6,
    )
    .clicked
    {
        state.open_file_dialog(FileDialogTarget::ReplaceClipSource {
            clip_id: clip.id.clone(),
        });
    }
    y += 38.0;

    // Folded Clip Metadata section (replaces the old competing top-level Info tab)
    text.draw_label(
        ui,
        UiRect::new(x, y, w, 18.0),
        "CLIP METADATA",
        TextStyle::ui_bold(10.0, theme::active_theme().text_muted),
    );
    y += 22.0;
    y = render_clip_metadata_rows(state, clip, x, y, w, ui, text);
    y += 8.0;

    // Clip Actions: Duplicate / Delete
    let half = (w - 8.0) * 0.5;
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:clip_duplicate",
        UiRect::new(x, y, half, 28.0),
        "Duplicate",
        None,
        ButtonTone::Filled,
        theme::active_theme().radius_control,
        6,
    )
    .clicked
    {
        state.duplicate_selected();
    }
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:clip_delete",
        UiRect::new(x + half + 8.0, y, half, 28.0),
        "Delete",
        None,
        ButtonTone::AccentOutline,
        theme::active_theme().radius_control,
        6,
    )
    .clicked
    {
        state.delete_selected(false);
    }
    y + 38.0
}

fn render_clip_metadata_rows(
    state: &EditorState,
    clip: &Clip,
    x: f32,
    mut y: f32,
    w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
) -> f32 {
    let track_name = state
        .manifest
        .tracks
        .iter()
        .find(|t| t.id == clip.track_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| clip.track_id.clone());
    let kf_count: usize = clip
        .keyframes
        .as_ref()
        .map(|m| m.values().map(Vec::len).sum())
        .unwrap_or(0)
        + clip
            .visual_modifiers
            .iter()
            .map(|m| m.keyframes.values().map(Vec::len).sum::<usize>())
            .sum::<usize>();

    let rows = [
        ("Clip ID", clip.id.clone()),
        ("Track", format!("{track_name} ({:?})", clip.kind)),
        (
            "In / Out",
            format!(
                "{} → {}",
                state.format_timecode(clip.timeline_start),
                state.format_timecode(clip.timeline_end())
            ),
        ),
        ("Duration", format!("{:.2}s", clip.duration)),
        (
            "Blend Mode",
            clip.blend_mode
                .unwrap_or(BlendMode::Normal)
                .label()
                .to_string(),
        ),
        ("Visual Mods", format!("{} stacked", clip.visual_modifiers.len())),
        ("Audio FX", format!("{} stacked", clip.audio_modifiers.len())),
        ("Keyframes", format!("{kf_count} points")),
    ];

    for (label, val) in rows {
        let r = UiRect::new(x, y, w, 24.0);
        ui.push_rounded_rect(r, theme::active_theme().bg_card, 6.0, theme::active_theme().border_subtle, 1.0);
        text.draw_label(
            ui,
            UiRect::new(r.x + 8.0, r.y, 88.0, r.h),
            label,
            TextStyle::ui(11.0, theme::active_theme().text_muted),
        );
        text.draw_label(
            ui,
            UiRect::new(r.x + 98.0, r.y, (r.w - 106.0).max(20.0), r.h),
            &val,
            TextStyle::mono(10.5, theme::active_theme().text_primary).with_align(TextAlign::Right),
        );
        y += 27.0;
    }
    y
}

