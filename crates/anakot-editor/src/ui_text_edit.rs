//! Upgraded Text UI for Anakot Studio:
//! 1. **Inline Preview Canvas Text Editor** ([`InlineTextEditState`],
//!    [`try_begin_inline_text_edit_on_double_click`],
//!    [`render_inline_text_editor_overlay`]): double-clicking a visible Text clip
//!    on the preview stage enters inline editing with blinking caret, selection
//!    highlight, multiline Shift+Enter, live draft preview, Escape cancel, and
//!    single coalesced undo commit on Enter or blur.
//! 2. **Two-Card Shrimply Text Inspector** ([`render_text_inspector_cards`]):
//!    - **Text card**: content editor, font family list & system font selector,
//!      horizontal align, vertical align, direction (Horizontal / Vertical),
//!      keyframe toggles.
//!    - **Appearance card**: size, weight (100–900), tracking, line height, style
//!      (Normal/Italic/Oblique), text color, background box (enabled/color/
//!      roundness/padding), outline (color/width), shadow (color/distance/
//!      direction/width/blur), Reset button, and keyframe diamonds.

use crate::state::EditorState;
use anakot_core::{
    channel_of_track, evaluate_clip_property_at, has_color_keyframe_at, has_keyframe_at,
    has_step_keyframe_at, reset_text_appearance, resolve_text_for_clip, rgba_to_hex,
    sanitize_text_strip_data, shadow_polar_to_offset, toggle_color_keyframe,
    toggle_property_keyframe, toggle_step_keyframe, Clip, EasingType, ProjectManifest,
    ResolvedText, TextAlign as CoreTextAlign, TextDirection, TextFontStyle, TextOutline,
    TextShadow, TextStripData, TextValign, TimelineTool,
};
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme;
use anakot_ui::{
    draw_icon, draw_icon_button, draw_slider, draw_text_button, draw_text_input, ButtonTone,
    HitMap, Icon, InputState, KeyAction, TextAlign, TextEditState, TextRenderer, TextStyle,
};

/// Focus field ID reserved for inline preview canvas text editing.
pub const INLINE_TEXT_FIELD_ID: &str = "preview:inline_text_edit";
/// Focus field ID for the Inspector content text input.
const INSPECTOR_TEXT_CONTENT_ID: &str = "inspector:text_content_edit";

const TEXT_COLOR_SWATCHES: &[[f32; 4]] = &[
    [1.000, 1.000, 1.000, 1.0], // White #ffffff
    [0.804, 0.839, 0.957, 1.0], // Mocha Text #cdd6f4
    [0.796, 0.651, 0.969, 1.0], // Mauve #cba6f7
    [0.537, 0.706, 0.980, 1.0], // Blue #89b4fa
    [0.651, 0.890, 0.631, 1.0], // Green #a6e3a1
    [0.980, 0.702, 0.529, 1.0], // Peach #fab387
    [0.953, 0.545, 0.659, 1.0], // Red #f38ba8
    [0.067, 0.067, 0.106, 1.0], // Crust #11111b
];

const GENERIC_FONT_FAMILIES: &[&str] = &["Sans-Serif", "Serif", "Monospace"];

// ===========================================================================
// Part 1: Inline Preview Canvas Text Editor
// ===========================================================================

/// Session state for double-click inline text editing directly on the preview stage.
#[derive(Debug, Clone, Default)]
pub struct InlineTextEditState {
    pub clip_id: Option<String>,
    pub edit: TextEditState,
    baseline_manifest: Option<ProjectManifest>,
    baseline_text: String,
    /// Tracks whether the font family browser list is expanded inside the Text card.
    pub font_picker_expanded: bool,
    /// Scroll offset inside the font family picker list.
    pub font_picker_page: usize,
}

impl InlineTextEditState {
    pub fn new() -> Self {
        Self {
            clip_id: None,
            edit: TextEditState::new("", true),
            baseline_manifest: None,
            baseline_text: String::new(),
            font_picker_expanded: false,
            font_picker_page: 0,
        }
    }

    pub fn is_active(&self) -> bool {
        self.clip_id.is_some()
    }

    pub fn is_editing_clip(&self, clip_id: &str) -> bool {
        self.clip_id.as_deref() == Some(clip_id)
    }

    /// Enter inline editing mode for `clip_id`. Captures the pre-edit manifest so
    /// Enter/blur produces a single coalesced undo entry and Escape reverts cleanly.
    pub fn begin(
        &mut self,
        state: &mut EditorState,
        clip_id: &str,
        input: &mut InputState,
    ) -> bool {
        if self.is_editing_clip(clip_id) {
            input.focus(INLINE_TEXT_FIELD_ID);
            return true;
        }
        if self.is_active() {
            self.commit(state, input);
        }
        state.flush_pending_text_draft();

        let Some(clip) = state.manifest.clips.iter().find(|c| c.id == clip_id) else {
            return false;
        };
        if clip.text.is_none() || is_clip_or_track_locked(state, clip) {
            return false;
        }
        let initial_text = clip
            .text
            .as_ref()
            .map(|t| t.text.clone())
            .unwrap_or_default();

        if state.primary_selected_clip().map(|c| c.id.as_str()) != Some(clip_id) {
            state.select_single_clip(Some(clip_id.to_string()));
        }

        self.baseline_manifest = Some(state.manifest.clone());
        self.baseline_text = initial_text.clone();
        self.clip_id = Some(clip_id.to_string());
        self.edit = TextEditState::new(initial_text, true);
        // Select all on double-click entry so immediate typing replaces placeholder cleanly.
        self.edit.selection_anchor = if self.edit.text.is_empty() {
            None
        } else {
            Some(0)
        };
        self.edit.cursor = self.edit.text.len();
        input.focus(INLINE_TEXT_FIELD_ID);
        true
    }

    /// Push the current draft text directly onto `state.manifest` for 60fps live preview
    /// without pushing an undo entry yet.
    pub fn sync_live_draft(&self, state: &mut EditorState) {
        let Some(clip_id) = self.clip_id.as_deref() else {
            return;
        };
        if let Some(clip) = state.manifest.clips.iter_mut().find(|c| c.id == clip_id) {
            if let Some(td) = clip.text.as_mut() {
                td.text = self.edit.text.clone();
            }
        }
        state.clip_text_edit.set_text(&self.edit.text);
    }

    /// Finish inline editing, committing a single coalesced undo step if text changed.
    pub fn commit(&mut self, state: &mut EditorState, input: &mut InputState) -> bool {
        let Some(clip_id) = self.clip_id.take() else {
            return false;
        };
        let baseline_manifest = self.baseline_manifest.take();
        let baseline_text = std::mem::take(&mut self.baseline_text);
        if input.is_focused(INLINE_TEXT_FIELD_ID) {
            input.blur();
        }

        let edited = self.edit.text.clone();
        if edited != baseline_text {
            let mut next = state.manifest.clone();
            if let Some(clip) = next.clips.iter_mut().find(|c| c.id == clip_id) {
                let td = clip
                    .text
                    .get_or_insert_with(crate::quick_add::default_quick_add_text_data);
                td.text = edited.clone();
            }
            // Restore baseline manifest BEFORE `commit_manifest` so undo returns to pre-edit state!
            if let Some(base) = baseline_manifest {
                state.manifest = base;
            }
            state.commit_manifest(next);
            state.clip_text_edit.set_text(&edited);
            true
        } else {
            if let Some(base) = baseline_manifest {
                state.manifest = base;
            }
            state.clip_text_edit.set_text(&baseline_text);
            false
        }
    }

    /// Cancel inline editing (Escape), restoring pre-edit manifest with zero undo entries.
    pub fn cancel(&mut self, state: &mut EditorState, input: &mut InputState) -> bool {
        if self.clip_id.take().is_none() {
            return false;
        }
        let baseline_text = std::mem::take(&mut self.baseline_text);
        if let Some(base) = self.baseline_manifest.take() {
            state.manifest = base;
        }
        self.edit.set_text(&baseline_text);
        state.clip_text_edit.set_text(&baseline_text);
        if input.is_focused(INLINE_TEXT_FIELD_ID) {
            input.blur();
        }
        true
    }
}

/// Detect double-clicks on any visible unlocked Text clip in `stage` and begin inline editing.
/// Returns `true` if inline editing was entered on this frame.
pub fn try_begin_inline_text_edit_on_double_click(
    inline: &mut InlineTextEditState,
    state: &mut EditorState,
    stage: UiRect,
    text: &mut TextRenderer,
    input: &mut InputState,
) -> bool {
    if !input.double_clicked
        || state.welcome_active
        || state.active_tool != TimelineTool::Pointer
        || state.select_object_mode
        || state.show_ruler
        || !stage.contains(input.mouse_pos[0], input.mouse_pos[1])
    {
        return false;
    }

    let mx = input.mouse_pos[0];
    let my = input.mouse_pos[1];
    let primary_id = state.selected_clip_ids.first().map(String::as_str);
    let mut hits_found: Vec<(bool, i32, String)> = Vec::new();

    for clip in &state.manifest.clips {
        let Some((rect, _resolved, _style)) =
            compute_inline_text_stage_rect(state, clip, stage, text)
        else {
            continue;
        };
        if is_clip_or_track_locked(state, clip) || !rect.contains(mx, my) {
            continue;
        }
        let ch = state
            .manifest
            .tracks
            .iter()
            .find(|tr| tr.id == clip.track_id)
            .map(|tr| channel_of_track(tr, &state.manifest.tracks))
            .unwrap_or(1);
        let is_sel = primary_id == Some(clip.id.as_str());
        hits_found.push((is_sel, ch, clip.id.clone()));
    }
    hits_found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    if let Some((_, _, clip_id)) = hits_found.pop() {
        return inline.begin(state, &clip_id, input);
    }
    false
}

/// Render and process keyboard/pointer interactions for the active inline preview
/// canvas text editor overlay. Returns `true` while inline editing is active (or
/// just consumed an Enter/Escape/outside-click commit on this frame).
#[allow(clippy::too_many_arguments)]
pub fn render_inline_text_editor_overlay(
    inline: &mut InlineTextEditState,
    state: &mut EditorState,
    stage: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> bool {
    let Some(clip_id) = inline.clip_id.clone() else {
        return false;
    };

    let clip_opt = state.manifest.clips.iter().find(|c| c.id == clip_id).cloned();
    let Some(clip) = clip_opt else {
        inline.cancel(state, input);
        return true;
    };

    // If the playhead moved outside the clip, commit cleanly.
    if state.playhead_sec < clip.timeline_start || state.playhead_sec > clip.timeline_end() {
        inline.commit(state, input);
        return true;
    }

    let Some((edit_rect, resolved, preview_style)) =
        compute_inline_text_stage_rect(state, &clip, stage, text)
    else {
        inline.commit(state, input);
        return true;
    };

    let pad_x = 12.0_f32;
    let pad_y = 8.0_f32;
    let box_r = UiRect::new(
        (edit_rect.x - pad_x).clamp(stage.x + 6.0, (stage.x + stage.w - 80.0).max(stage.x + 6.0)),
        (edit_rect.y - pad_y).clamp(stage.y + 6.0, (stage.y + stage.h - 44.0).max(stage.y + 6.0)),
        (edit_rect.w + pad_x * 2.0).clamp(120.0, (stage.w - 12.0).max(120.0)),
        (edit_rect.h + pad_y * 2.0).clamp(38.0, (stage.h - 32.0).max(38.0)),
    );
    hits.register(INLINE_TEXT_FIELD_ID, box_r, 35);

    // Click outside commits inline edits cleanly.
    if input.mouse_pressed && !box_r.contains(input.mouse_pos[0], input.mouse_pos[1]) {
        inline.commit(state, input);
        return true;
    }

    // Click inside repositions caret to clicked line & column.
    if input.mouse_pressed && box_r.contains(input.mouse_pos[0], input.mouse_pos[1]) {
        input.focus(INLINE_TEXT_FIELD_ID);
        let inner = UiRect::new(
            box_r.x + pad_x,
            box_r.y + pad_y,
            (box_r.w - pad_x * 2.0).max(20.0),
            (box_r.h - pad_y * 2.0).max(16.0),
        );
        let next_cursor =
            hit_test_multiline_caret(&inline.edit.text, inner, preview_style, input.mouse_pos, text);
        inline.edit.cursor = next_cursor;
        inline.edit.selection_anchor = None;
    }

    // Process keyboard events (including ArrowUp / ArrowDown multiline navigation).
    if input.is_focused(INLINE_TEXT_FIELD_ID) {
        handle_vertical_arrow_keys(&mut inline.edit, input);
        let res = inline.edit.handle_keys(input);
        if res.changed {
            inline.sync_live_draft(state);
        }
        if res.cancelled {
            inline.cancel(state, input);
            return true;
        }
        if res.submitted {
            inline.commit(state, input);
            return true;
        }
    }

    // Draw focus chrome, selection highlight, text lines, and blinking caret on `overlay`.
    overlay.push_clip(stage);
    overlay.push_shadow(box_r, 8.0, 12.0, theme::hex_alpha(0x000000, 0.55));
    overlay.push_rounded_rect(
        box_r,
        theme::hex_alpha(0x11111b, 0.88),
        8.0,
        theme::active_theme().border_focus,
        1.75,
    );

    let inner = UiRect::new(
        box_r.x + pad_x,
        box_r.y + pad_y,
        (box_r.w - pad_x * 2.0).max(20.0),
        (box_r.h - pad_y * 2.0).max(16.0),
    );
    let line_h = preview_style.line_height.max(preview_style.font_size + 4.0);
    let sel_range = inline.edit.selection_range();

    let mut byte_offset = 0usize;
    let lines: Vec<&str> = inline.edit.text.split('\n').collect();
    let mut caret_drawn = false;

    for (line_idx, line) in lines.iter().enumerate() {
        let line_start = byte_offset;
        let line_end = line_start + line.len();
        let ly = inner.y + line_idx as f32 * line_h;
        let line_rect = UiRect::new(inner.x, ly, inner.w, line_h);

        let (line_w, _) = text.measure_line(line, preview_style);
        let base_x = match preview_style.align {
            TextAlign::Left => inner.x,
            TextAlign::Center => inner.x + ((inner.w - line_w) * 0.5).max(0.0),
            TextAlign::Right => inner.x + (inner.w - line_w).max(0.0),
        };

        // Selection highlight slice on this line
        if let Some((slo, shi)) = sel_range {
            let ov_lo = slo.max(line_start);
            let ov_hi = shi.min(line_end);
            if ov_hi > ov_lo || (slo <= line_start && shi > line_end) {
                let rel_lo = ov_lo.saturating_sub(line_start).min(line.len());
                let rel_hi = ov_hi.saturating_sub(line_start).min(line.len());
                let (w0, _) = text.measure_line(&line[..rel_lo], preview_style);
                let (w1, _) = text.measure_line(&line[..rel_hi], preview_style);
                let extra = if shi > line_end { 6.0 } else { 0.0 };
                let sx0 = (base_x + w0).clamp(inner.x, inner.x + inner.w);
                let sx1 = (base_x + w1 + extra).clamp(inner.x, inner.x + inner.w);
                if sx1 > sx0 + 0.5 {
                    overlay.push_rounded_rect(
                        UiRect::new(sx0, ly + 1.0, sx1 - sx0, (line_h - 2.0).max(6.0)),
                        theme::active_theme().text_selection_color,
                        3.0,
                        [0.0; 4],
                        0.0,
                    );
                }
            }
        }

        if !line.is_empty() {
            text.draw_label(overlay, line_rect, line, preview_style);
        } else if lines.len() == 1 {
            text.draw_label(
                overlay,
                line_rect,
                "Type text…",
                TextStyle {
                    color: theme::active_theme().text_muted,
                    ..preview_style
                },
            );
        }

        // Blinking caret
        let cur = inline.edit.cursor.min(inline.edit.text.len());
        if !caret_drawn && cur >= line_start && cur <= line_end {
            caret_drawn = true;
            if (state.time_sec * 2.0) as i32 % 2 == 0 {
                let mut rel = cur - line_start;
                while rel > 0 && !line.is_char_boundary(rel) {
                    rel -= 1;
                }
                let (prefix_w, _) = text.measure_line(&line[..rel], preview_style);
                let cx = (base_x + prefix_w + 0.5).clamp(inner.x, inner.x + inner.w);
                overlay.push_line(
                    [cx, ly + 2.0],
                    [cx, ly + line_h - 2.0],
                    2.0,
                    theme::active_theme().accent_hover,
                );
            }
        }

        byte_offset = line_end + 1; // +1 for '\n'
    }

    // Subtle shortcut hint pill below (or above) the inline editor box
    let dir_tag = if resolved.direction == TextDirection::Vertical {
        "Vertical · "
    } else {
        ""
    };
    let hint = format!("{dir_tag}Enter commit · Shift+Enter newline · Esc cancel");
    let hstyle = TextStyle::ui(9.5, theme::active_theme().text_secondary).with_align(TextAlign::Center);
    let (hw, _) = text.measure_line(&hint, hstyle);
    let pill_w = (hw + 16.0).min((stage.w - 16.0).max(100.0));
    let pill_h = 20.0;
    let pill_y = if box_r.y + box_r.h + pill_h + 6.0 <= stage.y + stage.h {
        box_r.y + box_r.h + 5.0
    } else {
        (box_r.y - pill_h - 5.0).max(stage.y + 4.0)
    };
    let pill_x = (box_r.x + (box_r.w - pill_w) * 0.5)
        .clamp(stage.x + 6.0, (stage.x + stage.w - pill_w - 6.0).max(stage.x + 6.0));
    let pill_r = UiRect::new(pill_x, pill_y, pill_w, pill_h);
    overlay.push_rounded_rect(
        pill_r,
        theme::with_alpha(theme::active_theme().bg_elevated, 0.94),
        6.0,
        theme::active_theme().border_subtle,
        1.0,
    );
    text.draw_label(overlay, pill_r, &hint, hstyle);

    overlay.pop_clip();
    true
}

fn is_clip_or_track_locked(state: &EditorState, clip: &Clip) -> bool {
    clip.locked == Some(true)
        || state
            .manifest
            .tracks
            .iter()
            .find(|tr| tr.id == clip.track_id)
            .is_some_and(|tr| tr.locked)
}

fn compute_inline_text_stage_rect(
    state: &EditorState,
    clip: &Clip,
    stage: UiRect,
    text: &mut TextRenderer,
) -> Option<(UiRect, ResolvedText, TextStyle)> {
    if clip.muted == Some(true) {
        return None;
    }
    let t = state.playhead_sec;
    if t < clip.timeline_start || t > clip.timeline_end() {
        return None;
    }
    let track_visible = state
        .manifest
        .tracks
        .iter()
        .find(|tr| tr.id == clip.track_id)
        .is_none_or(|tr| !tr.hidden && !tr.muted);
    if !track_visible {
        return None;
    }

    let local_t = (t - clip.timeline_start).clamp(0.0, clip.duration);
    let resolved = resolve_text_for_clip(
        clip,
        local_t,
        state.resolved_default_font_family(),
    )?;

    let sx_stage = stage.w / state.manifest.width.max(1) as f32;
    let sy_stage = stage.h / state.manifest.height.max(1) as f32;
    let dx = (evaluate_clip_property_at(clip, "transform.x", local_t)
        .unwrap_or(clip.transform.x) as f32)
        * sx_stage;
    let dy = (evaluate_clip_property_at(clip, "transform.y", local_t)
        .unwrap_or(clip.transform.y) as f32)
        * sy_stage;
    let base_scale = evaluate_clip_property_at(clip, "transform.scale", local_t)
        .unwrap_or(clip.transform.scale) as f32;
    let scale_y = evaluate_clip_property_at(clip, "transform.scaleY", local_t)
        .or(clip.transform.scale_y)
        .unwrap_or(base_scale as f64) as f32;

    let scaled_fs = (resolved.font_size * sy_stage * scale_y.max(0.1)).clamp(12.0, 96.0);
    let scaled_lh = (scaled_fs * resolved.line_height).max(scaled_fs + 4.0);
    let ui_align = match resolved.align {
        CoreTextAlign::Left => TextAlign::Left,
        CoreTextAlign::Center => TextAlign::Center,
        CoreTextAlign::Right => TextAlign::Right,
    };
    let style = TextStyle {
        font_size: scaled_fs,
        line_height: scaled_lh,
        color: resolved.color,
        bold: resolved.font_weight >= 600,
        monospace: resolved
            .font_families
            .first()
            .is_some_and(|f| f.to_ascii_lowercase().contains("mono")),
        align: ui_align,
    };

    let mut max_line_w = 120.0_f32;
    let lines: Vec<&str> = resolved.content.split('\n').collect();
    for line in &lines {
        let (lw, _) = text.measure_line(line, style);
        max_line_w = max_line_w.max(lw + 18.0);
    }
    let box_w = max_line_w.clamp(140.0, (stage.w * 0.86).max(140.0));
    let box_h = (lines.len().max(1) as f32 * scaled_lh + 6.0).clamp(scaled_lh + 6.0, stage.h * 0.72);

    let cx = match resolved.align {
        CoreTextAlign::Left => stage.x + stage.w * 0.08 + dx,
        CoreTextAlign::Center => stage.x + (stage.w - box_w) * 0.5 + dx,
        CoreTextAlign::Right => stage.x + stage.w * 0.92 - box_w + dx,
    };
    let cy = match resolved.valign {
        TextValign::Top => stage.y + stage.h * 0.08 + dy,
        TextValign::Middle => stage.y + (stage.h - box_h) * 0.5 + dy,
        TextValign::Bottom => stage.y + stage.h * 0.88 - box_h + dy,
    };

    Some((UiRect::new(cx, cy, box_w, box_h), resolved, style))
}

fn hit_test_multiline_caret(
    content: &str,
    inner: UiRect,
    style: TextStyle,
    mouse_pos: [f32; 2],
    text: &mut TextRenderer,
) -> usize {
    let line_h = style.line_height.max(style.font_size + 4.0);
    let lines: Vec<&str> = content.split('\n').collect();
    let target_line = (((mouse_pos[1] - inner.y) / line_h).floor() as isize)
        .clamp(0, lines.len().saturating_sub(1) as isize) as usize;

    let mut line_start = 0usize;
    for l in &lines[..target_line] {
        line_start += l.len() + 1;
    }
    let line = lines[target_line];
    let (line_w, _) = text.measure_line(line, style);
    let base_x = match style.align {
        TextAlign::Left => inner.x,
        TextAlign::Center => inner.x + ((inner.w - line_w) * 0.5).max(0.0),
        TextAlign::Right => inner.x + (inner.w - line_w).max(0.0),
    };
    let rel_x = mouse_pos[0] - base_x;
    if rel_x <= 0.0 {
        return line_start;
    }

    let mut best_offset = line.len();
    let mut best_dist = (line_w - rel_x).abs();
    for (byte_idx, _) in line.char_indices() {
        let (pw, _) = text.measure_line(&line[..byte_idx], style);
        let d = (pw - rel_x).abs();
        if d < best_dist {
            best_dist = d;
            best_offset = byte_idx;
        }
    }
    line_start + best_offset
}

fn handle_vertical_arrow_keys(edit: &mut TextEditState, input: &mut InputState) {
    let shift = input.modifiers.shift;
    let mut remaining = Vec::with_capacity(input.keys_pressed.len());
    for key in std::mem::take(&mut input.keys_pressed) {
        match key {
            KeyAction::ArrowUp => {
                if shift && edit.selection_anchor.is_none() {
                    edit.selection_anchor = Some(edit.cursor);
                }
                edit.cursor = move_caret_vertical(&edit.text, edit.cursor, -1);
                if !shift {
                    edit.selection_anchor = None;
                }
            }
            KeyAction::ArrowDown => {
                if shift && edit.selection_anchor.is_none() {
                    edit.selection_anchor = Some(edit.cursor);
                }
                edit.cursor = move_caret_vertical(&edit.text, edit.cursor, 1);
                if !shift {
                    edit.selection_anchor = None;
                }
            }
            other => remaining.push(other),
        }
    }
    input.keys_pressed = remaining;
}

fn move_caret_vertical(text: &str, cursor: usize, delta_lines: isize) -> usize {
    let cur = cursor.min(text.len());
    let mut line_starts = vec![0usize];
    for (idx, b) in text.bytes().enumerate() {
        if b == b'\n' {
            line_starts.push(idx + 1);
        }
    }
    let cur_line = line_starts
        .partition_point(|&start| start <= cur)
        .saturating_sub(1);
    let target_line = (cur_line as isize + delta_lines)
        .clamp(0, line_starts.len().saturating_sub(1) as isize) as usize;
    if target_line == cur_line {
        return if delta_lines < 0 { 0 } else { text.len() };
    }
    let col_chars = text[line_starts[cur_line]..cur].chars().count();
    let target_start = line_starts[target_line];
    let target_end = if target_line + 1 < line_starts.len() {
        line_starts[target_line + 1] - 1
    } else {
        text.len()
    };
    let target_slice = &text[target_start..target_end];
    let offset = target_slice
        .char_indices()
        .nth(col_chars)
        .map(|(i, _)| i)
        .unwrap_or(target_slice.len());
    target_start + offset
}

// ===========================================================================
// Part 2: Two-Card Shrimply Text Inspector (Text + Appearance)
// ===========================================================================

fn mutate_text<F>(state: &mut EditorState, clip_id: &str, f: F)
where
    F: FnOnce(&mut TextStripData),
{
    state.flush_pending_text_draft();
    let mut next = state.manifest.clone();
    if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip_id) {
        let td = c
            .text
            .get_or_insert_with(crate::quick_add::default_quick_add_text_data);
        f(td);
        sanitize_text_strip_data(td);
        state.commit_manifest(next);
    }
}

fn toggle_num_kf(state: &mut EditorState, clip_id: &str, key: &str, local_t: f64, val: f64) {
    let mut next = state.manifest.clone();
    if toggle_property_keyframe(&mut next, clip_id, key, local_t, val, EasingType::Linear).is_ok()
    {
        state.commit_manifest(next);
    }
}

fn toggle_col_kf(state: &mut EditorState, clip_id: &str, key: &str, local_t: f64, val: [f32; 4]) {
    let mut next = state.manifest.clone();
    if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip_id) {
        toggle_color_keyframe(c, key, local_t, val, EasingType::Linear);
        state.commit_manifest(next);
    }
}

fn toggle_stp_kf(state: &mut EditorState, clip_id: &str, key: &str, local_t: f64, val: &str) {
    let mut next = state.manifest.clone();
    if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip_id) {
        toggle_step_keyframe(c, key, local_t, val);
        state.commit_manifest(next);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_kf_btn(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    in_scroll: bool,
    id: &str,
    rect: UiRect,
    active: bool,
) -> bool {
    let resp = draw_icon_button(
        ui,
        text,
        hits,
        input,
        id,
        rect,
        Icon::Keyframes,
        if active {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        7,
    );
    in_scroll && resp.clicked
}

#[allow(clippy::too_many_arguments)]
fn draw_text_slider_row(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    in_scroll: bool,
    id: &str,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    value_label: &str,
    value: f32,
    min: f32,
    max: f32,
    kf_active: bool,
) -> (Option<f32>, bool, f32) {
    let kf_w = 20.0;
    let val_w = 64.0;
    text.draw_label(
        ui,
        UiRect::new(x, y, (w - val_w - kf_w - 6.0).max(40.0), 16.0),
        label,
        TextStyle::ui(10.5, theme::active_theme().text_secondary),
    );
    text.draw_label(
        ui,
        UiRect::new(x + w - val_w - kf_w - 4.0, y, val_w, 16.0),
        value_label,
        TextStyle::mono(10.0, theme::active_theme().text_primary).with_align(TextAlign::Right),
    );
    let kf_clicked = draw_kf_btn(
        ui,
        text,
        hits,
        input,
        in_scroll,
        &format!("{id}:kf"),
        UiRect::new(x + w - kf_w, y - 1.0, kf_w, 18.0),
        kf_active,
    );

    let span = (max - min).max(1e-5);
    let norm = ((value - min) / span).clamp(0.0, 1.0);
    let sl_r = UiRect::new(x, y + 17.0, w, 16.0);
    let hovered = in_scroll && sl_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let dragging = hovered && input.mouse_down;
    let (changed, next_norm) = draw_slider(ui, hits, input, id, sl_r, norm, dragging, 7);
    let next_val = if in_scroll && changed {
        Some(min + next_norm * span)
    } else {
        None
    };
    (next_val, kf_clicked, y + 38.0)
}

#[allow(clippy::too_many_arguments)]
fn draw_text_color_row(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    in_scroll: bool,
    id: &str,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    color: [f32; 4],
    kf_active: bool,
) -> (Option<[f32; 4]>, bool, f32) {
    let kf_w = 20.0;
    let preview_w = 20.0;
    text.draw_label(
        ui,
        UiRect::new(x, y, (w - preview_w - kf_w - 10.0).max(40.0), 18.0),
        label,
        TextStyle::ui(10.5, theme::active_theme().text_secondary),
    );
    ui.push_rounded_rect(
        UiRect::new(x + w - kf_w - preview_w - 6.0, y + 1.0, preview_w, 16.0),
        color,
        4.0,
        theme::active_theme().border,
        1.0,
    );
    let kf_clicked = draw_kf_btn(
        ui,
        text,
        hits,
        input,
        in_scroll,
        &format!("{id}:kf"),
        UiRect::new(x + w - kf_w, y, kf_w, 18.0),
        kf_active,
    );

    let mut picked = None;
    let sw_gap = 4.0;
    let sw_count = TEXT_COLOR_SWATCHES.len() as f32;
    let sw_w = ((w - sw_gap * (sw_count - 1.0)) / sw_count).clamp(14.0, 26.0);
    let sw_y = y + 21.0;
    for (i, &sw) in TEXT_COLOR_SWATCHES.iter().enumerate() {
        let r = UiRect::new(x + i as f32 * (sw_w + sw_gap), sw_y, sw_w, 16.0);
        hits.register(format!("{id}:sw:{i}"), r, 7);
        let selected = (color[0] - sw[0]).abs() < 0.03
            && (color[1] - sw[1]).abs() < 0.03
            && (color[2] - sw[2]).abs() < 0.03;
        ui.push_rounded_rect(
            r,
            sw,
            3.5,
            if selected { theme::active_theme().accent } else { theme::active_theme().border_subtle },
            if selected { 1.8 } else { 1.0 },
        );
        if in_scroll && r.contains(input.mouse_pos[0], input.mouse_pos[1]) && input.mouse_pressed {
            picked = Some([sw[0], sw[1], sw[2], color[3].clamp(0.1, 1.0)]);
        }
    }
    (picked, kf_clicked, y + 43.0)
}

#[allow(clippy::too_many_arguments)]
fn draw_text_mode_row<T: Copy + PartialEq>(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    in_scroll: bool,
    id: &str,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    options: &[(T, &str)],
    current: T,
    kf_active: Option<bool>,
) -> (Option<T>, bool, f32) {
    let kf_w = if kf_active.is_some() { 20.0 } else { 0.0 };
    text.draw_label(
        ui,
        UiRect::new(x, y, (w - kf_w - 6.0).max(40.0), 16.0),
        label,
        TextStyle::ui(10.5, theme::active_theme().text_secondary),
    );
    let kf_clicked = if let Some(active) = kf_active {
        draw_kf_btn(
            ui,
            text,
            hits,
            input,
            in_scroll,
            &format!("{id}:kf"),
            UiRect::new(x + w - kf_w, y - 1.0, kf_w, 18.0),
            active,
        )
    } else {
        false
    };

    let gap = 4.0;
    let btn_w = ((w - gap * (options.len().saturating_sub(1) as f32)) / options.len().max(1) as f32)
        .max(24.0);
    let mut picked = None;
    for (idx, &(val, lbl)) in options.iter().enumerate() {
        let r = UiRect::new(x + idx as f32 * (btn_w + gap), y + 18.0, btn_w, 22.0);
        let resp = draw_text_button(
            ui,
            text,
            hits,
            input,
            &format!("{id}:{idx}"),
            r,
            lbl,
            None,
            if val == current {
                ButtonTone::Active
            } else {
                ButtonTone::Subtle
            },
            6.0,
            7,
        );
        if in_scroll && resp.clicked && val != current {
            picked = Some(val);
        }
    }
    (picked, kf_clicked, y + 46.0)
}

fn font_weight_label(weight: u16) -> &'static str {
    match weight {
        0..=149 => "Thin",
        150..=249 => "XLight",
        250..=349 => "Light",
        350..=449 => "Regular",
        450..=549 => "Medium",
        550..=649 => "SemiBold",
        650..=749 => "Bold",
        750..=849 => "XBold",
        _ => "Black",
    }
}

/// Render the two-card Shrimply Text Inspector (**Text** + **Appearance**) for a
/// selected `StripType::Text` (or Caption) clip.
#[allow(clippy::too_many_arguments)]
pub fn render_text_inspector_cards(
    state: &mut EditorState,
    clip: &Clip,
    local_t: f64,
    x: f32,
    mut y: f32,
    w: f32,
    scroll_view: UiRect,
    available_fonts: &[String],
    inline_state: &mut InlineTextEditState,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) -> f32 {
    let ix = x + 10.0;
    let iw = (w - 20.0).max(60.0);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let clip_id = clip.id.clone();

    let resolved = resolve_text_for_clip(
        clip,
        local_t,
        state.resolved_default_font_family(),
    )
    .unwrap_or_else(|| {
        let mut tmp = clip.clone();
        tmp.text = Some(crate::quick_add::default_quick_add_text_data());
        resolve_text_for_clip(&tmp, local_t, state.resolved_default_font_family())
            .expect("default text resolves")
    });

    // =======================================================================
    // CARD 1: Text (Content, Font Family List, H-Align, V-Align, Direction)
    // =======================================================================
    let hdr1 = UiRect::new(x, y, w, 30.0);
    ui.push_rounded_rect(hdr1, theme::active_theme().bg_card, theme::active_theme().radius_control, theme::active_theme().border_subtle, 1.0);
    draw_icon(
        ui,
        text,
        Icon::TextLayer,
        UiRect::new(ix, y + 8.0, 14.0, 14.0),
        theme::active_theme().accent_hover,
    );
    text.draw_label(
        ui,
        UiRect::new(ix + 20.0, y, (iw - 84.0).max(40.0), 30.0),
        "Text",
        TextStyle::ui_bold(11.0, theme::active_theme().text_primary),
    );
    // Quick button to enter inline preview editing directly from the inspector
    let inline_btn = draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:text_edit_inline",
        UiRect::new(x + w - 68.0, y + 4.0, 60.0, 22.0),
        if inline_state.is_editing_clip(&clip_id) {
            "Done"
        } else {
            "On Stage"
        },
        None,
        if inline_state.is_editing_clip(&clip_id) {
            ButtonTone::Accent
        } else {
            ButtonTone::Subtle
        },
        6.0,
        7,
    );
    if in_scroll && inline_btn.clicked {
        if inline_state.is_editing_clip(&clip_id) {
            inline_state.commit(state, input);
        } else {
            inline_state.begin(state, &clip_id, input);
        }
    }
    y += 36.0;

    // Content editor row + `text.content` step keyframe toggle
    text.draw_label(
        ui,
        UiRect::new(ix, y, (iw - 26.0).max(40.0), 16.0),
        "Content",
        TextStyle::ui(10.5, theme::active_theme().text_secondary),
    );
    let content_kf_clicked = draw_kf_btn(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:text_content:kf",
        UiRect::new(ix + iw - 20.0, y - 1.0, 20.0, 18.0),
        has_step_keyframe_at(clip, "text.content", local_t),
    );
    y += 18.0;

    if !input.is_focused(INSPECTOR_TEXT_CONTENT_ID)
        && !inline_state.is_editing_clip(&clip_id)
        && state.clip_text_edit.text != resolved.content
    {
        state.clip_text_edit.set_text(&resolved.content);
    }
    let content_r = UiRect::new(ix, y, iw, 28.0);
    let edit_res = draw_text_input(
        ui,
        text,
        hits,
        input,
        INSPECTOR_TEXT_CONTENT_ID,
        content_r,
        &mut state.clip_text_edit,
        "Enter text…",
        false,
        state.time_sec,
        7,
    );
    if edit_res.changed {
        let live_val = state.clip_text_edit.text.clone();
        state.update_text_draft_live(&clip_id, live_val);
    }
    if edit_res.submitted {
        state.commit_text_draft();
        input.blur();
    }
    if edit_res.cancelled {
        state.cancel_text_draft();
    }
    if content_kf_clicked {
        toggle_stp_kf(state, &clip_id, "text.content", local_t, &resolved.content);
    }
    y += 34.0;

    // Font Family List & System Font Selector
    let mut family_catalog: Vec<String> = GENERIC_FONT_FAMILIES
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    for fam in available_fonts {
        if !family_catalog.iter().any(|c| c.eq_ignore_ascii_case(fam)) {
            family_catalog.push(fam.clone());
        }
    }
    let active_primary = resolved
        .font_families
        .first()
        .cloned()
        .unwrap_or_else(|| "Sans-Serif".to_string());
    let cur_fam_idx = family_catalog
        .iter()
        .position(|f| f.eq_ignore_ascii_case(&active_primary))
        .unwrap_or(0);

    text.draw_label(
        ui,
        UiRect::new(ix, y, (iw - 56.0).max(40.0), 16.0),
        "Font Families",
        TextStyle::ui(10.5, theme::active_theme().text_secondary),
    );
    let browse_resp = draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:text_font_browse",
        UiRect::new(ix + iw - 54.0, y - 2.0, 54.0, 18.0),
        if inline_state.font_picker_expanded {
            "Hide"
        } else {
            "Browse"
        },
        None,
        if inline_state.font_picker_expanded {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        5.0,
        7,
    );
    if in_scroll && browse_resp.clicked {
        inline_state.font_picker_expanded = !inline_state.font_picker_expanded;
    }
    y += 18.0;

    // Primary font cycler (`<` | Font Name | `>`)
    let arrow_w = 22.0;
    let prev_resp = draw_icon_button(
        ui,
        text,
        hits,
        input,
        "inspector:text_font_prev",
        UiRect::new(ix, y, arrow_w, 24.0),
        Icon::ChevronLeft,
        ButtonTone::Filled,
        7,
    );
    let name_r = UiRect::new(ix + arrow_w + 4.0, y, (iw - arrow_w * 2.0 - 8.0).max(40.0), 24.0);
    ui.push_rounded_rect(name_r, theme::active_theme().bg_input, 5.0, theme::active_theme().border_subtle, 1.0);
    text.draw_label(
        ui,
        UiRect::new(name_r.x + 8.0, name_r.y, (name_r.w - 16.0).max(16.0), name_r.h),
        &active_primary,
        TextStyle::ui(11.0, theme::active_theme().text_primary),
    );
    let next_resp = draw_icon_button(
        ui,
        text,
        hits,
        input,
        "inspector:text_font_next",
        UiRect::new(ix + iw - arrow_w, y, arrow_w, 24.0),
        Icon::ChevronRight,
        ButtonTone::Filled,
        7,
    );
    if in_scroll && (prev_resp.clicked || next_resp.clicked) && !family_catalog.is_empty() {
        let len = family_catalog.len();
        let next_idx = if next_resp.clicked {
            (cur_fam_idx + 1) % len
        } else {
            (cur_fam_idx + len - 1) % len
        };
        let chosen = family_catalog[next_idx].clone();
        mutate_text(state, &clip_id, |td| {
            let mut list = td.font_families.clone().unwrap_or_default();
            if list.is_empty() {
                list.push(chosen.clone());
            } else {
                list[0] = chosen.clone();
            }
            td.font_families = Some(list);
            td.font_family = Some(chosen);
        });
    }
    y += 28.0;

    // Fallback family chips (if > 1 configured)
    if let Some(fams) = clip.text.as_ref().and_then(|t| t.font_families.as_ref()) {
        if fams.len() > 1 {
            let mut remove_idx: Option<usize> = None;
            for (idx, fam) in fams.iter().enumerate().skip(1) {
                let chip_r = UiRect::new(ix, y, iw - 24.0, 20.0);
                ui.push_rounded_rect(chip_r, theme::active_theme().bg_elevated, 4.0, theme::active_theme().border_subtle, 1.0);
                text.draw_label(
                    ui,
                    UiRect::new(chip_r.x + 6.0, chip_r.y, (chip_r.w - 12.0).max(16.0), chip_r.h),
                    &format!("Fallback {idx}: {fam}"),
                    TextStyle::ui(9.5, theme::active_theme().text_secondary),
                );
                let del_r = UiRect::new(ix + iw - 20.0, y, 20.0, 20.0);
                if in_scroll
                    && draw_icon_button(
                        ui,
                        text,
                        hits,
                        input,
                        &format!("inspector:text_fam_rm:{idx}"),
                        del_r,
                        Icon::Close,
                        ButtonTone::Subtle,
                        7,
                    )
                    .clicked
                {
                    remove_idx = Some(idx);
                }
                y += 23.0;
            }
            if let Some(rm) = remove_idx {
                mutate_text(state, &clip_id, |td| {
                    if let Some(list) = td.font_families.as_mut() {
                        if rm < list.len() {
                            list.remove(rm);
                        }
                    }
                });
            }
        }
    }

    // Expandable paged system font list (set primary or append as fallback)
    if inline_state.font_picker_expanded && !family_catalog.is_empty() {
        const PAGE_SIZE: usize = 6;
        let total_pages = family_catalog.len().div_ceil(PAGE_SIZE).max(1);
        inline_state.font_picker_page = inline_state.font_picker_page.min(total_pages - 1);
        let start = inline_state.font_picker_page * PAGE_SIZE;
        let end = (start + PAGE_SIZE).min(family_catalog.len());

        for (offset, fam) in family_catalog[start..end].iter().enumerate() {
            let is_cur = fam.eq_ignore_ascii_case(&active_primary);
            let row_r = UiRect::new(ix, y, iw - 26.0, 20.0);
            let pick_resp = draw_text_button(
                ui,
                text,
                hits,
                input,
                &format!("inspector:text_font_opt:{offset}"),
                row_r,
                fam,
                None,
                if is_cur {
                    ButtonTone::Active
                } else {
                    ButtonTone::Subtle
                },
                5.0,
                7,
            );
            let add_fb_resp = draw_icon_button(
                ui,
                text,
                hits,
                input,
                &format!("inspector:text_font_fb:{offset}"),
                UiRect::new(ix + iw - 22.0, y, 22.0, 20.0),
                Icon::Plus,
                ButtonTone::Subtle,
                7,
            );
            if in_scroll && pick_resp.clicked {
                let chosen = fam.clone();
                mutate_text(state, &clip_id, |td| {
                    let mut list = td.font_families.clone().unwrap_or_default();
                    if list.is_empty() {
                        list.push(chosen.clone());
                    } else {
                        list[0] = chosen.clone();
                    }
                    td.font_families = Some(list);
                    td.font_family = Some(chosen);
                });
            } else if in_scroll && add_fb_resp.clicked {
                let chosen = fam.clone();
                mutate_text(state, &clip_id, |td| {
                    let mut list = td.font_families.clone().unwrap_or_else(|| {
                        td.font_family
                            .clone()
                            .map(|f| vec![f])
                            .unwrap_or_else(|| vec!["Sans-Serif".to_string()])
                    });
                    if !list.iter().any(|existing| existing.eq_ignore_ascii_case(&chosen)) {
                        list.push(chosen);
                    }
                    td.font_families = Some(list);
                });
            }
            y += 22.0;
        }

        if total_pages > 1 {
            let p_prev = draw_text_button(
                ui,
                text,
                hits,
                input,
                "inspector:text_font_pg_prev",
                UiRect::new(ix, y, 42.0, 20.0),
                "Prev",
                None,
                ButtonTone::Subtle,
                5.0,
                7,
            );
            text.draw_label(
                ui,
                UiRect::new(ix + 44.0, y, (iw - 88.0).max(24.0), 20.0),
                &format!("{}/{}", inline_state.font_picker_page + 1, total_pages),
                TextStyle::mono(9.5, theme::active_theme().text_muted).with_align(TextAlign::Center),
            );
            let p_next = draw_text_button(
                ui,
                text,
                hits,
                input,
                "inspector:text_font_pg_next",
                UiRect::new(ix + iw - 42.0, y, 42.0, 20.0),
                "Next",
                None,
                ButtonTone::Subtle,
                5.0,
                7,
            );
            if in_scroll && p_prev.clicked && inline_state.font_picker_page > 0 {
                inline_state.font_picker_page -= 1;
            }
            if in_scroll && p_next.clicked && inline_state.font_picker_page + 1 < total_pages {
                inline_state.font_picker_page += 1;
            }
            y += 24.0;
        }
        y += 4.0;
    }

    // Horizontal Align
    let (h_pick, _, ny) = draw_text_mode_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:text_halign",
        ix,
        y,
        iw,
        "Horizontal Align",
        &[
            (CoreTextAlign::Left, "Left"),
            (CoreTextAlign::Center, "Center"),
            (CoreTextAlign::Right, "Right"),
        ],
        resolved.align,
        None,
    );
    y = ny;
    if let Some(a) = h_pick {
        mutate_text(state, &clip_id, |td| td.align = a);
    }

    // Vertical Align
    let (v_pick, _, ny) = draw_text_mode_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:text_valign",
        ix,
        y,
        iw,
        "Vertical Align",
        &[
            (TextValign::Top, "Top"),
            (TextValign::Middle, "Middle"),
            (TextValign::Bottom, "Bottom"),
        ],
        resolved.valign,
        None,
    );
    y = ny;
    if let Some(v) = v_pick {
        mutate_text(state, &clip_id, |td| td.valign = Some(v));
    }

    // Direction (Horizontal / Vertical) + step keyframe toggle
    let (dir_pick, dir_kf, ny) = draw_text_mode_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:text_direction",
        ix,
        y,
        iw,
        "Direction",
        &[
            (TextDirection::Horizontal, "Horizontal"),
            (TextDirection::Vertical, "Vertical"),
        ],
        resolved.direction,
        Some(has_step_keyframe_at(clip, "text.direction", local_t)),
    );
    y = ny;
    if let Some(d) = dir_pick {
        mutate_text(state, &clip_id, |td| td.direction = Some(d));
    }
    if dir_kf {
        toggle_stp_kf(
            state,
            &clip_id,
            "text.direction",
            local_t,
            resolved.direction.wire(),
        );
    }

    y += 8.0;

    // =======================================================================
    // CARD 2: Appearance (Size, Weight, Tracking, Line Height, Style, Color,
    //         Background Box, Outline, Shadow, Reset)
    // =======================================================================
    let hdr2 = UiRect::new(x, y, w, 30.0);
    ui.push_rounded_rect(hdr2, theme::active_theme().bg_card, theme::active_theme().radius_control, theme::active_theme().border_subtle, 1.0);
    draw_icon(
        ui,
        text,
        Icon::Palette,
        UiRect::new(ix, y + 8.0, 14.0, 14.0),
        theme::active_theme().accent_hover,
    );
    text.draw_label(
        ui,
        UiRect::new(ix + 20.0, y, (iw - 50.0).max(40.0), 30.0),
        "Appearance",
        TextStyle::ui_bold(11.0, theme::active_theme().text_primary),
    );
    let reset_resp = draw_icon_button(
        ui,
        text,
        hits,
        input,
        "inspector:text_appearance_reset",
        UiRect::new(x + w - 28.0, y + 5.0, 20.0, 20.0),
        Icon::Reset,
        ButtonTone::Subtle,
        7,
    );
    if in_scroll && reset_resp.clicked {
        mutate_text(state, &clip_id, reset_text_appearance);
    }
    y += 36.0;

    // Font Size
    let (nv, kf, ny) = draw_text_slider_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:text_size",
        ix,
        y,
        iw,
        "Size",
        &format!("{:.0} px", resolved.font_size),
        resolved.font_size,
        8.0,
        240.0,
        has_keyframe_at(clip, "text.fontSize", local_t),
    );
    y = ny;
    if let Some(v) = nv {
        mutate_text(state, &clip_id, |td| td.size = v.round() as f64);
    }
    if kf {
        toggle_num_kf(
            state,
            &clip_id,
            "text.fontSize",
            local_t,
            resolved.font_size as f64,
        );
    }

    // Font Weight (100..=900)
    let (nv, kf, ny) = draw_text_slider_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:text_weight",
        ix,
        y,
        iw,
        "Weight",
        &format!("{} {}", resolved.font_weight, font_weight_label(resolved.font_weight)),
        resolved.font_weight as f32,
        100.0,
        900.0,
        has_keyframe_at(clip, "text.fontWeight", local_t),
    );
    y = ny;
    if let Some(v) = nv {
        let snapped = ((v / 100.0).round() as u16 * 100).clamp(100, 900);
        mutate_text(state, &clip_id, |td| {
            td.font_weight = Some(snapped);
            td.bold = Some(snapped >= 600);
        });
    }
    if kf {
        toggle_num_kf(
            state,
            &clip_id,
            "text.fontWeight",
            local_t,
            resolved.font_weight as f64,
        );
    }

    // Tracking (Letter Spacing)
    let (nv, kf, ny) = draw_text_slider_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:text_tracking",
        ix,
        y,
        iw,
        "Tracking",
        &format!("{:.1} px", resolved.tracking),
        resolved.tracking,
        -20.0,
        60.0,
        has_keyframe_at(clip, "text.tracking", local_t),
    );
    y = ny;
    if let Some(v) = nv {
        mutate_text(state, &clip_id, |td| td.tracking = Some((v * 2.0).round() * 0.5));
    }
    if kf {
        toggle_num_kf(
            state,
            &clip_id,
            "text.tracking",
            local_t,
            resolved.tracking as f64,
        );
    }

    // Line Height
    let (nv, kf, ny) = draw_text_slider_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:text_line_height",
        ix,
        y,
        iw,
        "Line Height",
        &format!("{:.2}x", resolved.line_height),
        resolved.line_height,
        0.6,
        3.0,
        has_keyframe_at(clip, "text.lineHeight", local_t),
    );
    y = ny;
    if let Some(v) = nv {
        mutate_text(state, &clip_id, |td| {
            td.line_height = Some((v * 20.0).round() / 20.0);
        });
    }
    if kf {
        toggle_num_kf(
            state,
            &clip_id,
            "text.lineHeight",
            local_t,
            resolved.line_height as f64,
        );
    }

    // Font Style (Normal / Italic / Oblique)
    let (st_pick, st_kf, ny) = draw_text_mode_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:text_font_style",
        ix,
        y,
        iw,
        "Style",
        &[
            (TextFontStyle::Normal, "Normal"),
            (TextFontStyle::Italic, "Italic"),
            (TextFontStyle::Oblique, "Oblique"),
        ],
        resolved.font_style,
        Some(has_step_keyframe_at(clip, "text.fontStyle", local_t)),
    );
    y = ny;
    if let Some(st) = st_pick {
        mutate_text(state, &clip_id, |td| {
            td.font_style = Some(st);
            td.italic = Some(st != TextFontStyle::Normal);
        });
    }
    if st_kf {
        toggle_stp_kf(
            state,
            &clip_id,
            "text.fontStyle",
            local_t,
            resolved.font_style.wire(),
        );
    }

    // Text Color
    let (col_pick, col_kf, ny) = draw_text_color_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:text_color",
        ix,
        y,
        iw,
        "Text Color",
        resolved.color,
        has_color_keyframe_at(clip, "text.color", local_t),
    );
    y = ny;
    if let Some(c) = col_pick {
        mutate_text(state, &clip_id, |td| td.color = rgba_to_hex(c));
    }
    if col_kf {
        toggle_col_kf(state, &clip_id, "text.color", local_t, resolved.color);
    }

    ui.push_line([ix, y], [ix + iw, y], 1.0, theme::active_theme().border_subtle);
    y += 8.0;

    // Background Box Section
    text.draw_label(
        ui,
        UiRect::new(ix, y, (iw - 58.0).max(40.0), 20.0),
        "Background Box",
        TextStyle::ui_bold(10.5, theme::active_theme().text_primary),
    );
    let box_toggle = draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:text_box_toggle",
        UiRect::new(ix + iw - 52.0, y, 52.0, 20.0),
        if resolved.box_enabled { "On" } else { "Off" },
        None,
        if resolved.box_enabled {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        5.0,
        7,
    );
    if in_scroll && box_toggle.clicked {
        let next_en = !resolved.box_enabled;
        mutate_text(state, &clip_id, |td| {
            td.box_enabled = Some(next_en);
            if next_en && td.box_color.is_none() {
                td.box_color = Some(rgba_to_hex(resolved.box_color));
            }
        });
    }
    y += 24.0;

    if resolved.box_enabled {
        let (p, k, ny) = draw_text_color_row(
            ui,
            text,
            hits,
            input,
            in_scroll,
            "inspector:text_box_color",
            ix,
            y,
            iw,
            "Box Color",
            resolved.box_color,
            has_color_keyframe_at(clip, "text.boxColor", local_t),
        );
        y = ny;
        if let Some(c) = p {
            mutate_text(state, &clip_id, |td| td.box_color = Some(rgba_to_hex(c)));
        }
        if k {
            toggle_col_kf(state, &clip_id, "text.boxColor", local_t, resolved.box_color);
        }

        let (nv, kf, ny) = draw_text_slider_row(
            ui,
            text,
            hits,
            input,
            in_scroll,
            "inspector:text_box_roundness",
            ix,
            y,
            iw,
            "Roundness",
            &format!("{:.0} px", resolved.box_roundness),
            resolved.box_roundness,
            0.0,
            64.0,
            has_keyframe_at(clip, "text.boxRoundness", local_t),
        );
        y = ny;
        if let Some(v) = nv {
            mutate_text(state, &clip_id, |td| {
                td.background_roundness = Some(v.round());
            });
        }
        if kf {
            toggle_num_kf(
                state,
                &clip_id,
                "text.boxRoundness",
                local_t,
                resolved.box_roundness as f64,
            );
        }

        let (nv, kf, ny) = draw_text_slider_row(
            ui,
            text,
            hits,
            input,
            in_scroll,
            "inspector:text_box_padding",
            ix,
            y,
            iw,
            "Padding",
            &format!("{:.0} px", resolved.box_margin),
            resolved.box_margin,
            0.0,
            80.0,
            has_keyframe_at(clip, "text.boxMargin", local_t),
        );
        y = ny;
        if let Some(v) = nv {
            mutate_text(state, &clip_id, |td| td.box_margin = Some(v.round() as f64));
        }
        if kf {
            toggle_num_kf(
                state,
                &clip_id,
                "text.boxMargin",
                local_t,
                resolved.box_margin as f64,
            );
        }
    }

    ui.push_line([ix, y], [ix + iw, y], 1.0, theme::active_theme().border_subtle);
    y += 8.0;

    // Outline Section
    text.draw_label(
        ui,
        UiRect::new(ix, y, iw, 16.0),
        "Outline",
        TextStyle::ui_bold(10.5, theme::active_theme().text_primary),
    );
    y += 20.0;

    let (nv, kf, ny) = draw_text_slider_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:text_outline_width",
        ix,
        y,
        iw,
        "Outline Width",
        &format!("{:.1} px", resolved.outline_width),
        resolved.outline_width,
        0.0,
        24.0,
        has_keyframe_at(clip, "text.outlineWidth", local_t),
    );
    y = ny;
    if let Some(v) = nv {
        let w_clean = (v * 2.0).round() * 0.5;
        mutate_text(state, &clip_id, |td| {
            if w_clean <= 0.01 {
                td.outline = None;
            } else {
                let col = td
                    .outline
                    .as_ref()
                    .map(|o| o.color.clone())
                    .unwrap_or_else(|| rgba_to_hex(resolved.outline_color));
                td.outline = Some(TextOutline {
                    width: w_clean as f64,
                    color: col,
                });
            }
        });
    }
    if kf {
        toggle_num_kf(
            state,
            &clip_id,
            "text.outlineWidth",
            local_t,
            resolved.outline_width as f64,
        );
    }

    let (p, k, ny) = draw_text_color_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:text_outline_color",
        ix,
        y,
        iw,
        "Outline Color",
        resolved.outline_color,
        has_color_keyframe_at(clip, "text.outlineColor", local_t),
    );
    y = ny;
    if let Some(c) = p {
        mutate_text(state, &clip_id, |td| {
            let cur_w = td
                .outline
                .as_ref()
                .map(|o| o.width)
                .unwrap_or(2.0)
                .max(1.0);
            td.outline = Some(TextOutline {
                width: cur_w,
                color: rgba_to_hex(c),
            });
        });
    }
    if k {
        toggle_col_kf(
            state,
            &clip_id,
            "text.outlineColor",
            local_t,
            resolved.outline_color,
        );
    }

    ui.push_line([ix, y], [ix + iw, y], 1.0, theme::active_theme().border_subtle);
    y += 8.0;

    // Shadow Section (Color, Distance, Direction, Width, Blur)
    text.draw_label(
        ui,
        UiRect::new(ix, y, iw, 16.0),
        "Drop Shadow",
        TextStyle::ui_bold(10.5, theme::active_theme().text_primary),
    );
    y += 20.0;

    let (p, k, ny) = draw_text_color_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:text_shadow_color",
        ix,
        y,
        iw,
        "Shadow Color",
        resolved.shadow_color,
        has_color_keyframe_at(clip, "text.shadowColor", local_t),
    );
    y = ny;
    if let Some(c) = p {
        mutate_text(state, &clip_id, |td| {
            let off = shadow_polar_to_offset(
                resolved.shadow_distance,
                resolved.shadow_direction_degrees,
            );
            td.shadow = Some(TextShadow {
                dx: off[0] as f64,
                dy: off[1] as f64,
                blur: resolved.shadow_blur as f64,
                color: rgba_to_hex(c),
            });
        });
    }
    if k {
        toggle_col_kf(
            state,
            &clip_id,
            "text.shadowColor",
            local_t,
            resolved.shadow_color,
        );
    }

    let (nv, kf, ny) = draw_text_slider_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:text_shadow_dist",
        ix,
        y,
        iw,
        "Distance",
        &format!("{:.1} px", resolved.shadow_distance),
        resolved.shadow_distance,
        0.0,
        60.0,
        has_keyframe_at(clip, "text.shadowDistance", local_t),
    );
    y = ny;
    if let Some(v) = nv {
        let d = (v * 2.0).round() * 0.5;
        mutate_text(state, &clip_id, |td| {
            td.shadow_distance = Some(d);
            let dir = td
                .shadow_direction_degrees
                .unwrap_or(resolved.shadow_direction_degrees);
            let off = shadow_polar_to_offset(d, dir);
            let sh = td.shadow.get_or_insert_with(|| TextShadow {
                dx: off[0] as f64,
                dy: off[1] as f64,
                blur: resolved.shadow_blur as f64,
                color: rgba_to_hex(resolved.shadow_color),
            });
            sh.dx = off[0] as f64;
            sh.dy = off[1] as f64;
        });
    }
    if kf {
        toggle_num_kf(
            state,
            &clip_id,
            "text.shadowDistance",
            local_t,
            resolved.shadow_distance as f64,
        );
    }

    let (nv, kf, ny) = draw_text_slider_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:text_shadow_dir",
        ix,
        y,
        iw,
        "Direction",
        &format!("{:.0}°", resolved.shadow_direction_degrees),
        resolved.shadow_direction_degrees.rem_euclid(360.0),
        0.0,
        360.0,
        has_keyframe_at(clip, "text.shadowDirection", local_t),
    );
    y = ny;
    if let Some(v) = nv {
        let deg = v.round();
        mutate_text(state, &clip_id, |td| {
            td.shadow_direction_degrees = Some(deg);
            let dist = td.shadow_distance.unwrap_or(resolved.shadow_distance);
            let off = shadow_polar_to_offset(dist, deg);
            let sh = td.shadow.get_or_insert_with(|| TextShadow {
                dx: off[0] as f64,
                dy: off[1] as f64,
                blur: resolved.shadow_blur as f64,
                color: rgba_to_hex(resolved.shadow_color),
            });
            sh.dx = off[0] as f64;
            sh.dy = off[1] as f64;
        });
    }
    if kf {
        toggle_num_kf(
            state,
            &clip_id,
            "text.shadowDirection",
            local_t,
            resolved.shadow_direction_degrees as f64,
        );
    }

    let (nv, kf, ny) = draw_text_slider_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:text_shadow_width",
        ix,
        y,
        iw,
        "Shadow Width",
        &format!("{:.1} px", resolved.shadow_width),
        resolved.shadow_width,
        0.0,
        24.0,
        has_keyframe_at(clip, "text.shadowWidth", local_t),
    );
    y = ny;
    if let Some(v) = nv {
        let sw = (v * 2.0).round() * 0.5;
        mutate_text(state, &clip_id, |td| {
            td.shadow_width = Some(sw);
            if td.shadow.is_none() && sw > 0.01 {
                let off = shadow_polar_to_offset(
                    resolved.shadow_distance,
                    resolved.shadow_direction_degrees,
                );
                td.shadow = Some(TextShadow {
                    dx: off[0] as f64,
                    dy: off[1] as f64,
                    blur: resolved.shadow_blur as f64,
                    color: rgba_to_hex(resolved.shadow_color),
                });
            }
        });
    }
    if kf {
        toggle_num_kf(
            state,
            &clip_id,
            "text.shadowWidth",
            local_t,
            resolved.shadow_width as f64,
        );
    }

    let (nv, kf, ny) = draw_text_slider_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:text_shadow_blur",
        ix,
        y,
        iw,
        "Shadow Blur",
        &format!("{:.1} px", resolved.shadow_blur),
        resolved.shadow_blur,
        0.0,
        40.0,
        has_keyframe_at(clip, "text.shadowBlur", local_t),
    );
    y = ny;
    if let Some(v) = nv {
        let bl = (v * 2.0).round() * 0.5;
        mutate_text(state, &clip_id, |td| {
            let off = shadow_polar_to_offset(
                resolved.shadow_distance,
                resolved.shadow_direction_degrees,
            );
            let sh = td.shadow.get_or_insert_with(|| TextShadow {
                dx: off[0] as f64,
                dy: off[1] as f64,
                blur: bl as f64,
                color: rgba_to_hex(resolved.shadow_color),
            });
            sh.blur = bl as f64;
        });
    }
    if kf {
        toggle_num_kf(
            state,
            &clip_id,
            "text.shadowBlur",
            local_t,
            resolved.shadow_blur as f64,
        );
    }

    y + 4.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use anakot_core::{StripType, TrackKind};

    fn make_state_with_text_clip(initial_text: &str) -> (EditorState, String) {
        let mut state = EditorState::new_demo(false);
        let track_id = state.manifest.tracks[0].id.clone();
        let clip_id = "inline-text-test".to_string();
        let mut clip = Clip::new(&clip_id, &track_id, TrackKind::Video, "Title", 0.0, 5.0);
        clip.strip_type = Some(StripType::Text);
        let mut td = crate::quick_add::default_quick_add_text_data();
        td.text = initial_text.to_string();
        clip.text = Some(td);
        let mut next = state.manifest.clone();
        next.clips.push(clip);
        state.commit_manifest(next);
        state.playhead_sec = 1.0;
        (state, clip_id)
    }

    #[test]
    fn inline_text_edit_commits_single_coalesced_undo_step() {
        let (mut state, clip_id) = make_state_with_text_clip("Initial");
        let mut inline = InlineTextEditState::new();
        let mut input = InputState::new();

        assert!(inline.begin(&mut state, &clip_id, &mut input));
        assert!(inline.is_editing_clip(&clip_id));
        assert!(input.is_focused(INLINE_TEXT_FIELD_ID));

        // Typing replaces initial selection ("Initial") -> "Live Edit"
        for ch in ["L", "i", "v", "e", " ", "E", "d", "i", "t"] {
            input.keys_pressed = vec![KeyAction::Character(ch.into())];
            let res = inline.edit.handle_keys(&mut input);
            assert!(res.changed);
            inline.sync_live_draft(&mut state);
        }
        assert_eq!(
            state
                .manifest
                .clips
                .iter()
                .find(|c| c.id == clip_id)
                .unwrap()
                .text
                .as_ref()
                .unwrap()
                .text,
            "Live Edit"
        );

        // Commit produces a single undoable step
        assert!(inline.commit(&mut state, &mut input));
        assert!(!inline.is_active());
        assert!(!input.is_focused(INLINE_TEXT_FIELD_ID));

        // Single undo reverts all the way back to "Initial"
        state.undo();
        assert_eq!(
            state
                .manifest
                .clips
                .iter()
                .find(|c| c.id == clip_id)
                .unwrap()
                .text
                .as_ref()
                .unwrap()
                .text,
            "Initial"
        );
    }

    #[test]
    fn inline_text_edit_escape_reverts_without_undo_entry() {
        let (mut state, clip_id) = make_state_with_text_clip("Keep Me");
        let mut inline = InlineTextEditState::new();
        let mut input = InputState::new();

        assert!(inline.begin(&mut state, &clip_id, &mut input));
        input.keys_pressed = vec![KeyAction::Character("X".into())];
        let _ = inline.edit.handle_keys(&mut input);
        inline.sync_live_draft(&mut state);
        assert_eq!(
            state
                .manifest
                .clips
                .iter()
                .find(|c| c.id == clip_id)
                .unwrap()
                .text
                .as_ref()
                .unwrap()
                .text,
            "X"
        );

        assert!(inline.cancel(&mut state, &mut input));
        assert!(!inline.is_active());
        assert_eq!(
            state
                .manifest
                .clips
                .iter()
                .find(|c| c.id == clip_id)
                .unwrap()
                .text
                .as_ref()
                .unwrap()
                .text,
            "Keep Me"
        );
    }

    #[test]
    fn vertical_arrow_navigation_moves_between_lines() {
        let s = "Hello\nWorld!\nEnd";
        // Cursor at index 2 ('l' on line 0) -> down moves to line 1 col 2 ('r', index 6+2=8)
        assert_eq!(move_caret_vertical(s, 2, 1), 8);
        // Down from col 5 on line 1 ('!', index 11) -> line 2 clamps to end ("End", index 16)
        assert_eq!(move_caret_vertical(s, 11, 1), 16);
        // Up from index 8 ('r' on line 1) -> line 0 col 2 (index 2)
        assert_eq!(move_caret_vertical(s, 8, -1), 2);
    }
}
