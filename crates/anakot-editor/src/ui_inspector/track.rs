#![allow(clippy::too_many_arguments)]
//! Track selection inspector: name, visibility/mute, solo, lock, and audio track controls.

use super::*;

pub(super) fn render_track_inspector(
    state: &mut EditorState,
    track: &anakot_core::Track,
    x: f32,
    mut y: f32,
    w: f32,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    let half = (w - 6.0) * 0.5;
    let is_solo = state.track_solo_id.as_deref() == Some(track.id.as_str());

    // Visibility & Mute row
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:track_vis",
        UiRect::new(x, y, half, 28.0),
        if track.hidden { "Hidden" } else { "Visible" },
        Some(if track.hidden { Icon::EyeOff } else { Icon::Eye }),
        if track.hidden {
            ButtonTone::Subtle
        } else {
            ButtonTone::Active
        },
        theme::active_theme().radius_control,
        6,
    )
    .clicked
    {
        let mut next = state.manifest.clone();
        if let Some(tr) = next.tracks.iter_mut().find(|t| t.id == track.id) {
            tr.hidden = !tr.hidden;
        }
        state.commit_manifest(next);
    }

    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:track_mute",
        UiRect::new(x + half + 6.0, y, half, 28.0),
        if track.muted { "Muted" } else { "Active" },
        Some(if track.muted {
            Icon::VolumeMute
        } else {
            Icon::Volume
        }),
        if track.muted {
            ButtonTone::AccentOutline
        } else {
            ButtonTone::Filled
        },
        theme::active_theme().radius_control,
        6,
    )
    .clicked
    {
        let mut next = state.manifest.clone();
        if let Some(tr) = next.tracks.iter_mut().find(|t| t.id == track.id) {
            tr.muted = !tr.muted;
        }
        state.commit_manifest(next);
    }
    y += 34.0;

    // Solo & Lock row
    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:track_solo",
        UiRect::new(x, y, half, 28.0),
        if is_solo { "Solo ON" } else { "Solo" },
        None,
        if is_solo {
            ButtonTone::Accent
        } else {
            ButtonTone::Filled
        },
        theme::active_theme().radius_control,
        6,
    )
    .clicked
    {
        let mut next = state.manifest.clone();
        if is_solo {
            state.track_solo_id = None;
            for tr in &mut next.tracks {
                tr.muted = false;
            }
        } else {
            state.track_solo_id = Some(track.id.clone());
            for tr in &mut next.tracks {
                tr.muted = tr.id != track.id && tr.kind == track.kind;
            }
        }
        state.commit_manifest(next);
    }

    if draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:track_lock",
        UiRect::new(x + half + 6.0, y, half, 28.0),
        if track.locked { "Locked" } else { "Unlocked" },
        Some(Icon::Lock),
        if track.locked {
            ButtonTone::AccentOutline
        } else {
            ButtonTone::Filled
        },
        theme::active_theme().radius_control,
        6,
    )
    .clicked
    {
        let mut next = state.manifest.clone();
        if let Some(tr) = next.tracks.iter_mut().find(|t| t.id == track.id) {
            tr.locked = !tr.locked;
        }
        state.commit_manifest(next);
    }
    y += 40.0;

    // Track info summary
    let clip_count = state
        .manifest
        .clips
        .iter()
        .filter(|c| c.track_id == track.id)
        .count();
    let info_r = UiRect::new(x, y, w, 26.0);
    ui.push_rounded_rect(info_r, theme::active_theme().bg_card, 6.0, theme::active_theme().border_subtle, 1.0);
    text.draw_label(
        ui,
        UiRect::new(info_r.x + 8.0, info_r.y, 100.0, info_r.h),
        "Clips on Track",
        TextStyle::ui(11.0, theme::active_theme().text_muted),
    );
    text.draw_label(
        ui,
        UiRect::new(info_r.x + 108.0, info_r.y, (info_r.w - 116.0).max(20.0), info_r.h),
        &format!("{clip_count}"),
        TextStyle::mono(11.5, theme::active_theme().text_primary).with_align(TextAlign::Right),
    );
    y += 38.0;

    text.draw_label(
        ui,
        UiRect::new(x, y, w, 18.0),
        "Add Track",
        TextStyle::ui_bold(11.5, theme::active_theme().text_secondary),
    );
    y += 22.0;

    let third = (w - 10.0) / 3.0;
    for (idx, (label, kind)) in [
        ("+ Video", TrackKind::Video),
        ("+ Audio", TrackKind::Audio),
        ("+ Text", TrackKind::Caption),
    ]
    .iter()
    .enumerate()
    {
        if draw_text_button(
            ui,
            text,
            hits,
            input,
            &format!("inspector:add_track:{idx}"),
            UiRect::new(x + idx as f32 * (third + 5.0), y, third, 26.0),
            label,
            None,
            ButtonTone::Filled,
            theme::active_theme().radius_control,
            6,
        )
        .clicked
        {
            state.add_track(*kind);
        }
    }
    y + 38.0
}

