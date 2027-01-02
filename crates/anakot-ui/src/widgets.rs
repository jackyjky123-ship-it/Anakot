//! Clean immediate-mode Nori-style widgets and deterministic hit-testing
//! primitives for Anakot Studio.

use crate::icons::{draw_icon, Icon};
use crate::input::{InputState, TextEditResult, TextEditState};
use crate::text::{TextAlign, TextRenderer, TextStyle};
use crate::theme::{self, SPLITTER_ACTIVE_THICKNESS, SPLITTER_LINE_THICKNESS};
use anakot_gpu::{UiBatchRenderer, UiRect};

/// Deterministic hit-test record registered during frame layout/rendering.
#[derive(Debug, Clone, PartialEq)]
pub struct HitEntry {
    pub id: String,
    pub rect: UiRect,
    pub z_order: i32,
}

/// Per-frame hit-testing registry used for both live pointer queries and tests.
#[derive(Debug, Clone, Default)]
pub struct HitMap {
    entries: Vec<HitEntry>,
}

impl HitMap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn register(&mut self, id: impl Into<String>, rect: UiRect, z_order: i32) {
        self.entries.push(HitEntry {
            id: id.into(),
            rect,
            z_order,
        });
    }

    /// Return the topmost widget ID containing `(x, y)` (highest `z_order`,
    /// breaking ties by latest registration order).
    pub fn hit_test(&self, x: f32, y: f32) -> Option<&str> {
        let mut best: Option<(i32, usize, &str)> = None;
        for (idx, entry) in self.entries.iter().enumerate() {
            if !entry.rect.contains(x, y) {
                continue;
            }
            match best {
                None => best = Some((entry.z_order, idx, entry.id.as_str())),
                Some((best_z, best_idx, _))
                    if entry.z_order > best_z || (entry.z_order == best_z && idx > best_idx) =>
                {
                    best = Some((entry.z_order, idx, entry.id.as_str()));
                }
                _ => {}
            }
        }
        best.map(|(_, _, id)| id)
    }

    pub fn rect_of(&self, id: &str) -> Option<UiRect> {
        self.entries
            .iter()
            .rev()
            .find(|e| e.id == id)
            .map(|e| e.rect)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Interactive response from a single immediate-mode widget draw call.
#[derive(Debug, Clone, Copy, Default)]
pub struct WidgetResponse {
    pub hovered: bool,
    pub clicked: bool,
    pub active: bool,
}

/// Visual tone for buttons and pills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonTone {
    Subtle,
    Filled,
    Active,
    Accent,
    AccentOutline,
}

/// Draw a rounded icon button (e.g., header toggle, timeline tool rail, transport button).
#[allow(clippy::too_many_arguments)]
pub fn draw_icon_button(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    id: &str,
    rect: UiRect,
    icon: Icon,
    tone: ButtonTone,
    z_order: i32,
) -> WidgetResponse {
    hits.register(id, rect, z_order);
    let hovered = rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let clicked = hovered && input.mouse_pressed;

    let (fill, border, icon_col) = match tone {
        ButtonTone::Subtle => (
            if hovered { theme::active_theme().bg_input } else { [0.0; 4] },
            if hovered { theme::active_theme().border } else { [0.0; 4] },
            if hovered { theme::active_theme().text_primary } else { theme::active_theme().text_secondary },
        ),
        ButtonTone::Filled => (
            if hovered { theme::active_theme().bg_input_hover } else { theme::active_theme().bg_input },
            theme::active_theme().border_subtle,
            theme::active_theme().text_primary,
        ),
        ButtonTone::Active => (
            if hovered { theme::active_theme().bg_active_control } else { theme::active_theme().bg_input_hover },
            theme::active_theme().border,
            theme::active_theme().text_primary,
        ),
        ButtonTone::Accent => (
            if hovered { theme::active_theme().accent_hover } else { theme::active_theme().accent },
            theme::active_theme().accent_hover,
            theme::active_theme().text_on_accent,
        ),
        ButtonTone::AccentOutline => (
            if hovered {
                theme::active_theme().accent_outline_fill_hover
            } else {
                theme::active_theme().accent_outline_fill
            },
            theme::active_theme().accent_outline_border,
            theme::active_theme().text_primary,
        ),
    };

    if fill[3] > 0.0 || border[3] > 0.0 {
        ui.push_rounded_rect(rect, fill, theme::active_theme().radius_control, border, if border[3] > 0.0 { 1.0 } else { 0.0 });
    }
    let icon_pad = (rect.w.min(rect.h) * 0.19).clamp(2.5, 8.0);
    let icon_rect = UiRect::new(
        rect.x + icon_pad,
        rect.y + icon_pad,
        (rect.w - icon_pad * 2.0).max(8.0),
        (rect.h - icon_pad * 2.0).max(8.0),
    );
    draw_icon(ui, text, icon, icon_rect, icon_col);

    WidgetResponse {
        hovered,
        clicked,
        active: matches!(tone, ButtonTone::Active | ButtonTone::Accent | ButtonTone::AccentOutline),
    }
}

/// Draw a pill/rounded button with optional leading icon and crisp label.
#[allow(clippy::too_many_arguments)]
pub fn draw_text_button(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    id: &str,
    rect: UiRect,
    label: &str,
    icon: Option<Icon>,
    tone: ButtonTone,
    radius: f32,
    z_order: i32,
) -> WidgetResponse {
    hits.register(id, rect, z_order);
    let hovered = rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let clicked = hovered && input.mouse_pressed;

    let (fill, border, fg) = match tone {
        ButtonTone::Subtle => (
            if hovered { theme::active_theme().bg_input } else { [0.0; 4] },
            if hovered { theme::active_theme().border } else { [0.0; 4] },
            if hovered { theme::active_theme().text_primary } else { theme::active_theme().text_secondary },
        ),
        ButtonTone::Filled => (
            if hovered { theme::active_theme().bg_input_hover } else { theme::active_theme().bg_input },
            theme::active_theme().border,
            theme::active_theme().text_primary,
        ),
        ButtonTone::Active => (
            theme::active_theme().bg_active_control,
            theme::active_theme().border,
            theme::active_theme().text_primary,
        ),
        ButtonTone::Accent => (
            if hovered { theme::active_theme().accent_hover } else { theme::active_theme().accent },
            theme::active_theme().accent_hover,
            theme::active_theme().text_on_accent,
        ),
        ButtonTone::AccentOutline => (
            if hovered {
                theme::active_theme().accent_outline_fill_hover
            } else {
                theme::active_theme().accent_outline_fill
            },
            theme::active_theme().accent_outline_border,
            theme::active_theme().text_primary,
        ),
    };

    ui.push_rounded_rect(rect, fill, radius, border, if border[3] > 0.0 { 1.0 } else { 0.0 });

    if let Some(ic) = icon {
        let ic_size = (rect.h * 0.5).clamp(11.0, 15.0);
        let ic_rect = UiRect::new(
            rect.x + 9.0,
            rect.y + (rect.h - ic_size) * 0.5,
            ic_size,
            ic_size,
        );
        draw_icon(ui, text, ic, ic_rect, fg);
        let label_rect = UiRect::new(
            ic_rect.x + ic_rect.w + 6.0,
            rect.y,
            (rect.w - ic_size - 22.0).max(8.0),
            rect.h,
        );
        text.draw_label(ui, label_rect, label, TextStyle::ui(12.0, fg));
    } else {
        let label_rect = UiRect::new(rect.x + 8.0, rect.y, (rect.w - 16.0).max(8.0), rect.h);
        text.draw_label(
            ui,
            label_rect,
            label,
            TextStyle::ui(12.0, fg).with_align(TextAlign::Center),
        );
    }

    WidgetResponse {
        hovered,
        clicked,
        active: matches!(tone, ButtonTone::Active | ButtonTone::Accent | ButtonTone::AccentOutline),
    }
}

/// Draw a segmented pill tab strip (`Project | Info | Media Bin` or `Effect | Source | Text`).
/// Returns `Some(selected_index)` when a tab is clicked.
#[allow(clippy::too_many_arguments)]
pub fn draw_segmented_tabs(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    id_prefix: &str,
    rect: UiRect,
    tabs: &[(&str, Option<Icon>)],
    active_index: usize,
    z_order: i32,
) -> Option<usize> {
    if tabs.is_empty() {
        return None;
    }
    ui.push_rounded_rect(rect, theme::active_theme().bg_elevated, theme::active_theme().radius_control, theme::active_theme().border_subtle, 1.0);
    let pad = 2.0;
    let tab_w = (rect.w - pad * 2.0) / tabs.len() as f32;
    let tab_h = (rect.h - pad * 2.0).max(16.0);
    let mut clicked_tab = None;

    for (idx, &(label, icon)) in tabs.iter().enumerate() {
        let tab_rect = UiRect::new(
            rect.x + pad + idx as f32 * tab_w,
            rect.y + pad,
            tab_w,
            tab_h,
        );
        let hit_id = format!("{id_prefix}:{idx}");
        hits.register(&hit_id, tab_rect, z_order);
        let hovered = tab_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
        if hovered && input.mouse_pressed {
            clicked_tab = Some(idx);
        }

        let selected = idx == active_index;
        if selected {
            ui.push_rounded_rect(tab_rect, theme::active_theme().bg_active_control, theme::active_theme().radius_control - 2.0, theme::active_theme().border, 1.0);
        } else if hovered {
            ui.push_rounded_rect(tab_rect, theme::active_theme().bg_input, theme::active_theme().radius_control - 2.0, [0.0; 4], 0.0);
        }

        let fg = if selected || hovered {
            theme::active_theme().text_primary
        } else {
            theme::active_theme().text_secondary
        };
        if let Some(ic) = icon {
            let ic_size = 12.0;
            let (tw, _) = text.measure_line(label, TextStyle::ui(11.5, fg));
            let content_w = (ic_size + 5.0 + tw).min(tab_rect.w - 8.0);
            let start_x = tab_rect.x + (tab_rect.w - content_w) * 0.5;
            draw_icon(
                ui,
                text,
                ic,
                UiRect::new(start_x, tab_rect.y + (tab_rect.h - ic_size) * 0.5, ic_size, ic_size),
                fg,
            );
            let text_rect = UiRect::new(
                start_x + ic_size + 5.0,
                tab_rect.y,
                (tab_rect.x + tab_rect.w - (start_x + ic_size + 5.0) - 4.0).max(4.0),
                tab_rect.h,
            );
            text.draw_label(
                ui,
                text_rect,
                label,
                TextStyle::ui(11.5, fg),
            );
        } else {
            text.draw_label(
                ui,
                UiRect::new(tab_rect.x + 4.0, tab_rect.y, tab_rect.w - 8.0, tab_rect.h),
                label,
                TextStyle::ui(11.5, fg).with_align(TextAlign::Center),
            );
        }
    }

    clicked_tab
}

/// Draw a clean horizontal inspector pill input field (`Label` on left, rounded `#25252f`
/// pill field on right) with focus outline, cursor-positioned caret, and live editing.
#[allow(clippy::too_many_arguments)]
pub fn draw_pill_input_row(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
    id: &str,
    row_rect: UiRect,
    label: &str,
    field: &mut TextEditState,
    align_right: bool,
    time_sec: f32,
    z_order: i32,
) -> TextEditResult {
    let label_w = (row_rect.w * 0.36).clamp(74.0, 108.0);
    let label_rect = UiRect::new(row_rect.x, row_rect.y, label_w - 6.0, row_rect.h);
    text.draw_label(ui, label_rect, label, TextStyle::ui(12.0, theme::active_theme().text_secondary));

    let input_rect = UiRect::new(
        row_rect.x + label_w,
        row_rect.y,
        (row_rect.w - label_w).max(60.0),
        row_rect.h,
    );
    draw_text_input(
        ui,
        text,
        hits,
        input,
        id,
        input_rect,
        field,
        "",
        align_right,
        time_sec,
        z_order,
    )
}

/// Draw a single-line rounded text input box with cursor-positioned caret & selection highlight.
#[allow(clippy::too_many_arguments)]
pub fn draw_text_input(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
    id: &str,
    rect: UiRect,
    field: &mut TextEditState,
    placeholder: &str,
    align_right: bool,
    time_sec: f32,
    z_order: i32,
) -> TextEditResult {
    draw_text_input_ex(
        ui,
        text,
        hits,
        input,
        id,
        rect,
        field,
        placeholder,
        align_right,
        false,
        false,
        false,
        time_sec,
        z_order,
    )
}

/// Extended single-line rounded text input supporting `disabled`, `error`, and
/// `masked` (password bullet) states.
#[allow(clippy::too_many_arguments)]
pub fn draw_text_input_ex(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
    id: &str,
    rect: UiRect,
    field: &mut TextEditState,
    placeholder: &str,
    align_right: bool,
    disabled: bool,
    error: bool,
    masked: bool,
    time_sec: f32,
    z_order: i32,
) -> TextEditResult {
    hits.register(id, rect, z_order);
    let hovered = !disabled && rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if hovered && input.mouse_pressed {
        input.focus(id);
        field.cursor = field.text.len();
        field.selection_anchor = None;
    }

    let focused = !disabled && input.is_focused(id);
    let result = if focused {
        field.handle_keys_ex(input, !masked)
    } else {
        TextEditResult::default()
    };

    let fill = if disabled {
        theme::with_alpha(theme::active_theme().bg_input, 0.5)
    } else if focused || hovered {
        theme::active_theme().bg_input_hover
    } else {
        theme::active_theme().bg_input
    };
    let border = if error {
        theme::active_theme().status_err
    } else if focused {
        theme::active_theme().border_focus
    } else if disabled {
        theme::with_alpha(theme::active_theme().border_subtle, 0.65)
    } else {
        theme::active_theme().border_subtle
    };
    ui.push_rounded_rect(rect, fill, theme::active_theme().radius_control, border, 1.0);

    let inner = UiRect::new(rect.x + 10.0, rect.y, (rect.w - 20.0).max(8.0), rect.h);
    let align = if align_right {
        TextAlign::Right
    } else {
        TextAlign::Left
    };
    let text_col = if disabled { theme::active_theme().text_muted } else { theme::active_theme().text_primary };
    let style = TextStyle::ui(12.5, text_col).with_align(align);

    let display_owned: String;
    let display_text: &str = if masked {
        let count = field.text.chars().count();
        display_owned = "•".repeat(count);
        &display_owned
    } else {
        &field.text
    };
    let byte_to_display_prefix = |byte_idx: usize| -> String {
        let clamped = byte_idx.min(field.text.len());
        let mut idx = clamped;
        while idx > 0 && !field.text.is_char_boundary(idx) {
            idx -= 1;
        }
        if masked {
            "•".repeat(field.text[..idx].chars().count())
        } else {
            field.text[..idx].to_string()
        }
    };

    // Highlight text selection if active while focused.
    if focused {
        if let Some((lo, hi)) = field.selection_range() {
            let (total_w, _) = text.measure_line(display_text, style);
            let base_x = if align_right {
                (inner.x + inner.w - total_w).max(inner.x)
            } else {
                inner.x
            };
            let lo_str = byte_to_display_prefix(lo);
            let hi_str = byte_to_display_prefix(hi);
            let (lo_w, _) = text.measure_line(&lo_str, style);
            let (hi_w, _) = text.measure_line(&hi_str, style);
            let sel_x0 = (base_x + lo_w).clamp(inner.x, inner.x + inner.w);
            let sel_x1 = (base_x + hi_w).clamp(inner.x, inner.x + inner.w);
            if sel_x1 > sel_x0 + 0.5 {
                ui.push_rounded_rect(
                    UiRect::new(sel_x0, rect.y + 5.0, sel_x1 - sel_x0, (rect.h - 10.0).max(4.0)),
                    theme::active_theme().text_selection_color,
                    3.0,
                    [0.0; 4],
                    0.0,
                );
            }
        }
    }

    if field.text.is_empty() && !placeholder.is_empty() {
        text.draw_label(ui, inner, placeholder, TextStyle::ui(12.5, theme::active_theme().text_muted).with_align(align));
    } else {
        text.draw_label(ui, inner, display_text, style);
    }

    // Draw caret at the actual `field.cursor` offset when focused.
    if focused && ((time_sec * 2.0) as i32 % 2 == 0) {
        let prefix = byte_to_display_prefix(field.cursor);
        let (total_w, _) = text.measure_line(display_text, style);
        let (prefix_w, _) = text.measure_line(&prefix, style);
        let base_x = if align_right {
            (inner.x + inner.w - total_w).max(inner.x)
        } else {
            inner.x
        };
        let caret_x = (base_x + prefix_w + 0.5).clamp(inner.x, rect.x + rect.w - 8.0);
        ui.push_line(
            [caret_x, rect.y + 6.0],
            [caret_x, rect.y + rect.h - 6.0],
            1.5,
            theme::active_theme().accent_hover,
        );
    }

    result
}

/// Draw a sleek mauve-filled horizontal scrubber / slider bar.
/// Returns `Some(new_t_0_to_1)` while interacted with.
#[allow(clippy::too_many_arguments)]
pub fn draw_slider(
    ui: &mut UiBatchRenderer,
    hits: &mut HitMap,
    input: &InputState,
    id: &str,
    rect: UiRect,
    value_norm: f32,
    dragging: bool,
    z_order: i32,
) -> (bool, f32) {
    hits.register(id, rect, z_order);
    let hovered = rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let t = value_norm.clamp(0.0, 1.0);

    let track_h = 4.0;
    let track_y = rect.y + (rect.h - track_h) * 0.5;
    let track_rect = UiRect::new(rect.x, track_y, rect.w, track_h);
    ui.push_rounded_rect(track_rect, theme::active_theme().bg_input_hover, 2.0, [0.0; 4], 0.0);

    let fill_w = (rect.w * t).max(0.0);
    if fill_w > 0.5 {
        ui.push_rounded_rect(
            UiRect::new(rect.x, track_y, fill_w, track_h),
            theme::active_theme().accent,
            2.0,
            [0.0; 4],
            0.0,
        );
    }

    let knob_r = if hovered || dragging { 7.0 } else { 5.5 };
    let knob_x = rect.x + rect.w * t;
    let knob_y = rect.y + rect.h * 0.5;
    ui.push_circle(knob_x, knob_y, knob_r + 1.5, theme::hex_alpha(0x000000, 0.4), [0.0; 4], 0.0);
    ui.push_circle(
        knob_x,
        knob_y,
        knob_r,
        if dragging { theme::active_theme().accent_hover } else { theme::active_theme().text_primary },
        theme::active_theme().accent,
        if hovered || dragging { 1.5 } else { 0.0 },
    );

    let pointer_t = ((input.mouse_pos[0] - rect.x) / rect.w.max(1.0)).clamp(0.0, 1.0);
    let started = hovered && input.mouse_pressed;
    (started, pointer_t)
}

/// Draw a compact pill status badge (e.g. phase pill, FPS chip, scene jump chip).
pub fn draw_badge(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    rect: UiRect,
    label: &str,
    fill: [f32; 4],
    border: [f32; 4],
    fg: [f32; 4],
) {
    ui.push_rounded_rect(rect, fill, theme::active_theme().radius_pill, border, if border[3] > 0.0 { 1.0 } else { 0.0 });
    text.draw_label(
        ui,
        UiRect::new(rect.x + 8.0, rect.y, (rect.w - 16.0).max(4.0), rect.h),
        label,
        TextStyle::ui(11.0, fg).with_align(TextAlign::Center),
    );
}

/// Orientation of a split-pane resize bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitterOrientation {
    /// Vertical seam separating left/right panes (horizontal resize).
    Vertical,
    /// Horizontal seam separating top/bottom panes (vertical resize).
    Horizontal,
}

/// Interactive state returned by [`draw_splitter`].
#[derive(Debug, Clone, Copy, Default)]
pub struct SplitterResponse {
    pub hovered: bool,
    pub pressed: bool,
    pub double_clicked: bool,
}

/// Draw a 1 px visible divider centered inside its wider hit-area rect,
/// expanding to a 2 px accent highlight on hover or active drag.
#[allow(clippy::too_many_arguments)]
pub fn draw_splitter(
    ui: &mut UiBatchRenderer,
    hits: &mut HitMap,
    input: &InputState,
    id: &str,
    hit_rect: UiRect,
    orientation: SplitterOrientation,
    dragging: bool,
    z_order: i32,
) -> SplitterResponse {
    hits.register(id, hit_rect, z_order);
    let hovered = hit_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let pressed = hovered && input.mouse_pressed;
    let double_clicked = hovered && input.double_clicked;

    let (line_col, line_w) = if dragging {
        (theme::active_theme().splitter_drag, SPLITTER_ACTIVE_THICKNESS)
    } else if hovered {
        (theme::active_theme().splitter_hover, SPLITTER_ACTIVE_THICKNESS)
    } else {
        (theme::active_theme().splitter_idle, SPLITTER_LINE_THICKNESS)
    };

    match orientation {
        SplitterOrientation::Vertical => {
            let cx = hit_rect.x + hit_rect.w * 0.5;
            if hovered || dragging {
                ui.push_rect(
                    UiRect::new(cx - 2.0, hit_rect.y, 4.0, hit_rect.h),
                    theme::with_alpha(line_col, 0.14),
                );
            }
            ui.push_line(
                [cx, hit_rect.y],
                [cx, hit_rect.y + hit_rect.h],
                line_w,
                line_col,
            );
        }
        SplitterOrientation::Horizontal => {
            let cy = hit_rect.y + hit_rect.h * 0.5;
            if hovered || dragging {
                ui.push_rect(
                    UiRect::new(hit_rect.x, cy - 2.0, hit_rect.w, 4.0),
                    theme::with_alpha(line_col, 0.14),
                );
            }
            ui.push_line(
                [hit_rect.x, cy],
                [hit_rect.x + hit_rect.w, cy],
                line_w,
                line_col,
            );
        }
    }

    SplitterResponse {
        hovered,
        pressed,
        double_clicked,
    }
}

/// Draw a floating popover card container with drop shadow, solid opaque fill, and crisp border.
pub fn draw_popover_frame(overlay: &mut UiBatchRenderer, rect: UiRect) {
    let th = theme::active_theme();
    overlay.push_shadow(rect, th.radius_control, th.shadow_popover_blur, th.shadow_popover);
    overlay.push_rounded_rect(rect, th.bg_popover, th.radius_control, th.border, th.border_width);
}

/// Draw a single hoverable row inside a floating dropdown/popover menu.
#[allow(clippy::too_many_arguments)]
pub fn draw_popover_row(
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    id: &str,
    rect: UiRect,
    label: &str,
    icon: Option<Icon>,
    shortcut: Option<&str>,
    selected: bool,
    z_order: i32,
) -> WidgetResponse {
    hits.register(id, rect, z_order);
    let hovered = rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let clicked = hovered && input.mouse_pressed;

    if hovered {
        overlay.push_rounded_rect(rect, theme::active_theme().bg_row_hover, 6.0, [0.0; 4], 0.0);
    } else if selected {
        overlay.push_rounded_rect(rect, theme::active_theme().bg_input_hover, 6.0, [0.0; 4], 0.0);
    }

    let mut label_x = rect.x + 10.0;
    if let Some(ic) = icon {
        let ic_col = if selected || hovered {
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
    } else if selected {
        draw_icon(
            overlay,
            text,
            Icon::Check,
            UiRect::new(rect.x + 8.0, rect.y + (rect.h - 12.0) * 0.5, 12.0, 12.0),
            theme::active_theme().text_primary,
        );
        label_x = rect.x + 26.0;
    }

    let right_reserve = if shortcut.is_some() { 54.0 } else { 10.0 };
    let label_col = theme::active_theme().text_primary;
    text.draw_label(
        overlay,
        UiRect::new(
            label_x,
            rect.y,
            (rect.x + rect.w - label_x - right_reserve).max(16.0),
            rect.h,
        ),
        label,
        TextStyle::ui(11.5, label_col),
    );

    if let Some(sc) = shortcut {
        text.draw_label(
            overlay,
            UiRect::new(rect.x + rect.w - 56.0, rect.y, 48.0, rect.h),
            sc,
            TextStyle::mono(10.5, theme::active_theme().text_muted).with_align(TextAlign::Right),
        );
    }

    WidgetResponse {
        hovered,
        clicked,
        active: selected,
    }
}

/// Interactive response from a reusable collapsible inspector section header.
#[derive(Debug, Clone, Copy, Default)]
pub struct SectionHeaderResponse {
    pub hovered: bool,
    pub toggled: bool,
    pub reset_clicked: bool,
    pub keyframe_clicked: bool,
}

/// Draw a consistent collapsible section header with chevron, title, optional
/// reset button, and optional stopwatch/keyframe indicator.
#[allow(clippy::too_many_arguments)]
pub fn draw_collapsible_section_header(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    id: &str,
    rect: UiRect,
    title: &str,
    collapsed: bool,
    modified: bool,
    show_reset: bool,
    keyframe_active: Option<bool>,
    z_order: i32,
) -> SectionHeaderResponse {
    let mut right_edge = rect.x + rect.w - 6.0;
    let mut reset_clicked = false;
    let mut keyframe_clicked = false;

    let btn_sz = 20.0;
    let btn_y = rect.y + (rect.h - btn_sz) * 0.5;

    if show_reset {
        right_edge -= btn_sz;
        let reset_r = UiRect::new(right_edge, btn_y, btn_sz, btn_sz);
        if draw_icon_button(
            ui,
            text,
            hits,
            input,
            &format!("{id}:reset"),
            reset_r,
            Icon::Reset,
            ButtonTone::Subtle,
            z_order + 1,
        )
        .clicked
        {
            reset_clicked = true;
        }
        right_edge -= 4.0;
    }

    if let Some(kf_on) = keyframe_active {
        right_edge -= btn_sz;
        let kf_r = UiRect::new(right_edge, btn_y, btn_sz, btn_sz);
        if draw_icon_button(
            ui,
            text,
            hits,
            input,
            &format!("{id}:keyframe"),
            kf_r,
            Icon::Stopwatch,
            if kf_on {
                ButtonTone::AccentOutline
            } else {
                ButtonTone::Subtle
            },
            z_order + 1,
        )
        .clicked
        {
            keyframe_clicked = true;
        }
        right_edge -= 4.0;
    }

    let toggle_r = UiRect::new(rect.x, rect.y, (right_edge - rect.x).max(24.0), rect.h);
    hits.register(id, toggle_r, z_order);
    let hovered = toggle_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let toggled = hovered && input.mouse_pressed && !reset_clicked && !keyframe_clicked;

    if hovered {
        ui.push_rounded_rect(rect, theme::active_theme().bg_row_hover, 6.0, [0.0; 4], 0.0);
    }

    let chev = if collapsed {
        Icon::ChevronRight
    } else {
        Icon::ChevronDown
    };
    draw_icon(
        ui,
        text,
        chev,
        UiRect::new(rect.x + 6.0, rect.y + (rect.h - 12.0) * 0.5, 12.0, 12.0),
        if hovered { theme::active_theme().text_primary } else { theme::active_theme().text_secondary },
    );

    let title_x = rect.x + 22.0;
    text.draw_label(
        ui,
        UiRect::new(title_x, rect.y, (right_edge - title_x - 10.0).max(16.0), rect.h),
        title,
        TextStyle::ui_bold(11.5, theme::active_theme().text_primary),
    );

    if modified {
        let (tw, _) = text.measure_line(title, TextStyle::ui_bold(11.5, theme::active_theme().text_primary));
        let dot_x = (title_x + tw + 7.0).min(right_edge - 5.0);
        ui.push_circle(dot_x, rect.y + rect.h * 0.5, 2.5, theme::active_theme().accent, [0.0; 4], 0.0);
    }

    SectionHeaderResponse {
        hovered,
        toggled,
        reset_clicked,
        keyframe_clicked,
    }
}

/// Draw a compact hover tooltip pill clamped inside `window_bounds`.
pub fn draw_tooltip(
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    anchor: UiRect,
    window_bounds: UiRect,
    label: &str,
) {
    let style = TextStyle::ui(11.0, theme::active_theme().text_primary);
    let (tw, _) = text.measure_line(label, style);
    let w = (tw + 16.0).clamp(40.0, 280.0);
    let h = 24.0;
    let x = (anchor.x + (anchor.w - w) * 0.5).clamp(
        window_bounds.x + 6.0,
        (window_bounds.x + window_bounds.w - w - 6.0).max(window_bounds.x + 6.0),
    );
    let mut y = anchor.y + anchor.h + 6.0;
    if y + h > window_bounds.y + window_bounds.h - 6.0 {
        y = (anchor.y - h - 6.0).max(window_bounds.y + 6.0);
    }
    let rect = UiRect::new(x, y, w, h);
    overlay.push_shadow(rect, 6.0, 8.0, theme::active_theme().shadow_popover);
    overlay.push_rounded_rect(rect, theme::active_theme().bg_panel, 6.0, theme::active_theme().border, 1.0);
    text.draw_label(
        overlay,
        UiRect::new(rect.x + 8.0, rect.y, rect.w - 16.0, rect.h),
        label,
        style.with_align(TextAlign::Center),
    );
}

// ---------------------------------------------------------------------------
// Reusable Settings & Modal Controls
// ---------------------------------------------------------------------------

/// Semantic color tone for status dots, badges, and validation rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatusTone {
    #[default]
    Neutral,
    Ok,
    Warn,
    Error,
}

impl StatusTone {
    pub fn color(self) -> [f32; 4] {
        match self {
            Self::Neutral => theme::active_theme().text_muted,
            Self::Ok => theme::active_theme().status_ok,
            Self::Warn => theme::active_theme().status_warn,
            Self::Error => theme::active_theme().status_err,
        }
    }

    pub fn bg(self) -> [f32; 4] {
        match self {
            Self::Neutral => theme::active_theme().bg_elevated,
            Self::Ok => theme::with_alpha(theme::active_theme().status_ok, 0.16),
            Self::Warn => theme::with_alpha(theme::active_theme().status_warn, 0.16),
            Self::Error => theme::with_alpha(theme::active_theme().status_err, 0.16),
        }
    }
}

/// Geometry and interaction outcome from [`draw_modal_frame`].
#[derive(Debug, Clone, Copy)]
pub struct ModalFrameResponse {
    pub card: UiRect,
    pub body: UiRect,
    pub close_clicked: bool,
    pub backdrop_clicked: bool,
}

/// Draw a centered modal dialog frame with scrim backdrop, drop shadow, header
/// icon, title, close button, and divider line.
#[allow(clippy::too_many_arguments)]
pub fn draw_modal_frame(
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    id_prefix: &str,
    win: UiRect,
    width: f32,
    height: f32,
    icon: Icon,
    title: &str,
    z_order: i32,
) -> ModalFrameResponse {
    let th = theme::active_theme();
    overlay.push_rect(win, th.scrim);
    let mw = width.min((win.w - 28.0).max(280.0));
    let mh = height.min((win.h - 24.0).max(220.0));
    let card = UiRect::new(
        win.x + (win.w - mw) * 0.5,
        win.y + (win.h - mh) * 0.5,
        mw,
        mh,
    );
    hits.register(format!("modal:{id_prefix}_backdrop"), win, z_order - 2);
    hits.register(format!("modal:{id_prefix}_card"), card, z_order);

    let backdrop_clicked = input.mouse_pressed && !card.contains(input.mouse_pos[0], input.mouse_pos[1]);

    overlay.push_shadow(card, th.radius_card, th.shadow_modal_blur, th.shadow_modal);
    overlay.push_rounded_rect(card, th.bg_panel, th.radius_card, th.border, th.border_width);

    let header_h = 44.0;
    draw_icon(
        overlay,
        text,
        icon,
        UiRect::new(card.x + 16.0, card.y + 14.0, 16.0, 16.0),
        theme::active_theme().accent_hover,
    );
    text.draw_label(
        overlay,
        UiRect::new(card.x + 38.0, card.y + 11.0, (card.w - 86.0).max(40.0), 22.0),
        title,
        TextStyle::ui_bold(14.0, theme::active_theme().text_primary),
    );
    let close_clicked = draw_icon_button(
        overlay,
        text,
        hits,
        input,
        &format!("modal:close_{id_prefix}"),
        UiRect::new(card.x + card.w - 36.0, card.y + 10.0, 24.0, 24.0),
        Icon::Close,
        ButtonTone::Subtle,
        z_order + 8,
    )
    .clicked;
    overlay.push_line(
        [card.x + 12.0, card.y + header_h],
        [card.x + card.w - 12.0, card.y + header_h],
        1.0,
        theme::active_theme().border_subtle,
    );

    let body = UiRect::new(card.x, card.y + header_h, card.w, (card.h - header_h).max(0.0));
    ModalFrameResponse {
        card,
        body,
        close_clicked,
        backdrop_clicked,
    }
}

/// Pure metrics for a vertical scrollbar thumb.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollbarMetrics {
    pub max_scroll: f32,
    pub clamped_scroll: f32,
    pub thumb_y: f32,
    pub thumb_h: f32,
}

/// Compute clamped scroll offset and thumb geometry for a vertical viewport.
pub fn compute_scrollbar_metrics(
    track: UiRect,
    content_height: f32,
    viewport_height: f32,
    scroll_y: f32,
) -> Option<ScrollbarMetrics> {
    let max_scroll = (content_height - viewport_height).max(0.0);
    if max_scroll <= 0.5 || track.h <= 8.0 || content_height <= 0.0 {
        return None;
    }
    let clamped_scroll = scroll_y.clamp(0.0, max_scroll);
    let ratio = (viewport_height / content_height).clamp(0.08, 1.0);
    let thumb_h = (track.h * ratio).clamp(24.0, track.h);
    let travel = (track.h - thumb_h).max(0.0);
    let thumb_y = track.y + (clamped_scroll / max_scroll) * travel;
    Some(ScrollbarMetrics {
        max_scroll,
        clamped_scroll,
        thumb_y,
        thumb_h,
    })
}

/// Result of rendering and interacting with [`draw_scrollbar`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollbarResponse {
    pub scroll_y: f32,
    pub dragging: bool,
    pub changed: bool,
}

/// Render a vertical scrollbar and apply mouse-wheel & thumb-drag scrolling.
#[allow(clippy::too_many_arguments)]
pub fn draw_scrollbar(
    ui: &mut UiBatchRenderer,
    hits: &mut HitMap,
    input: &InputState,
    id: &str,
    viewport: UiRect,
    content_height: f32,
    scroll_y: f32,
    dragging: bool,
    drag_grab_y: &mut f32,
    z_order: i32,
) -> ScrollbarResponse {
    let track_w = 8.0;
    let track = UiRect::new(
        viewport.x + viewport.w - track_w - 2.0,
        viewport.y + 2.0,
        track_w,
        (viewport.h - 4.0).max(0.0),
    );
    let Some(mut m) = compute_scrollbar_metrics(track, content_height, viewport.h, scroll_y) else {
        return ScrollbarResponse {
            scroll_y: 0.0,
            dragging: false,
            changed: scroll_y.abs() > 0.01,
        };
    };

    let mut next_scroll = m.clamped_scroll;
    let mut next_dragging = dragging;

    if viewport.contains(input.mouse_pos[0], input.mouse_pos[1]) && input.wheel_delta[1] != 0.0 {
        next_scroll = (next_scroll - input.wheel_delta[1] * 36.0).clamp(0.0, m.max_scroll);
    }

    let thumb_rect = UiRect::new(track.x + 1.0, m.thumb_y, track.w - 2.0, m.thumb_h);
    hits.register(id, track, z_order);
    let track_hov = track.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let thumb_hov = thumb_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);

    if input.mouse_pressed && track_hov {
        next_dragging = true;
        if thumb_hov {
            *drag_grab_y = input.mouse_pos[1] - m.thumb_y;
        } else {
            *drag_grab_y = m.thumb_h * 0.5;
        }
    }
    if next_dragging {
        if input.mouse_down {
            let travel = (track.h - m.thumb_h).max(1.0);
            let target_thumb_y = (input.mouse_pos[1] - *drag_grab_y - track.y).clamp(0.0, travel);
            next_scroll = (target_thumb_y / travel) * m.max_scroll;
        } else {
            next_dragging = false;
        }
    }

    if let Some(updated) = compute_scrollbar_metrics(track, content_height, viewport.h, next_scroll)
    {
        m = updated;
    }

    ui.push_rounded_rect(track, theme::with_alpha(theme::active_theme().bg_canvas, 0.35), 4.0, [0.0; 4], 0.0);
    let thumb_col = if next_dragging {
        theme::active_theme().accent_hover
    } else if thumb_hov || track_hov {
        theme::active_theme().text_secondary
    } else {
        theme::with_alpha(theme::active_theme().text_muted, 0.55)
    };
    ui.push_rounded_rect(
        UiRect::new(track.x + 1.0, m.thumb_y, track.w - 2.0, m.thumb_h),
        thumb_col,
        3.0,
        [0.0; 4],
        0.0,
    );

    ScrollbarResponse {
        scroll_y: m.clamped_scroll,
        dragging: next_dragging,
        changed: (m.clamped_scroll - scroll_y).abs() > 0.01,
    }
}

/// Draw an uppercase Settings group heading with a subtle bottom hairline.
pub fn draw_settings_section_header(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    rect: UiRect,
    title: &str,
) {
    let upper = title.to_ascii_uppercase();
    text.draw_label(
        ui,
        UiRect::new(rect.x + 2.0, rect.y, (rect.w - 4.0).max(16.0), 16.0),
        &upper,
        TextStyle::ui_bold(10.5, theme::active_theme().text_secondary),
    );
    ui.push_line(
        [rect.x + 2.0, rect.y + rect.h - 2.0],
        [rect.x + rect.w - 2.0, rect.y + rect.h - 2.0],
        1.0,
        theme::active_theme().border_subtle,
    );
}

/// Standalone pill toggle switch (`38×20`) supporting hover, active, and disabled states.
#[allow(clippy::too_many_arguments)]
pub fn draw_toggle_switch(
    ui: &mut UiBatchRenderer,
    hits: &mut HitMap,
    input: &InputState,
    id: &str,
    rect: UiRect,
    value: bool,
    disabled: bool,
    z_order: i32,
) -> WidgetResponse {
    hits.register(id, rect, z_order);
    let hovered = !disabled && rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let clicked = hovered && input.mouse_pressed;

    let sw_w = 38.0_f32.min(rect.w);
    let sw_h = 20.0_f32.min(rect.h);
    let sw_r = UiRect::new(
        rect.x + (rect.w - sw_w) * 0.5,
        rect.y + (rect.h - sw_h) * 0.5,
        sw_w,
        sw_h,
    );
    let (fill, border, knob_col) = if disabled {
        (
            theme::with_alpha(if value { theme::active_theme().accent } else { theme::active_theme().bg_input }, 0.35),
            theme::with_alpha(theme::active_theme().border_subtle, 0.5),
            theme::with_alpha(theme::active_theme().text_muted, 0.6),
        )
    } else if value {
        (
            if hovered { theme::active_theme().accent_hover } else { theme::active_theme().accent },
            theme::active_theme().accent_hover,
            theme::active_theme().text_on_accent,
        )
    } else {
        (
            if hovered { theme::active_theme().bg_input_hover } else { theme::active_theme().bg_input },
            if hovered { theme::active_theme().border } else { theme::active_theme().border_subtle },
            theme::active_theme().text_secondary,
        )
    };
    ui.push_rounded_rect(sw_r, fill, sw_h * 0.5, border, 1.0);
    let pad = 10.0_f32.min(sw_w * 0.3);
    let knob_x = if value {
        sw_r.x + sw_w - pad
    } else {
        sw_r.x + pad
    };
    ui.push_circle(
        knob_x,
        sw_r.y + sw_h * 0.5,
        (sw_h * 0.32).clamp(4.0, 6.5),
        knob_col,
        [0.0; 4],
        0.0,
    );

    WidgetResponse {
        hovered,
        clicked,
        active: value,
    }
}

/// Interactive response from a [`draw_choice_row`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ChoiceRowResponse {
    pub trigger_clicked: bool,
    pub trigger_rect: UiRect,
    pub reset_clicked: bool,
}

/// Draw a labeled dropdown choice row with optional per-row reset button.
#[allow(clippy::too_many_arguments)]
pub fn draw_choice_row(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    id: &str,
    rect: UiRect,
    label: &str,
    description: &str,
    current_label: &str,
    is_open: bool,
    show_reset: bool,
    disabled: bool,
    z_order: i32,
) -> ChoiceRowResponse {
    let trig_w = 156.0_f32.min((rect.w * 0.42).max(110.0));
    let trig_h = 28.0;
    let mut right_edge = rect.x + rect.w - 8.0;
    let trig_rect = UiRect::new(
        right_edge - trig_w,
        rect.y + (rect.h - trig_h) * 0.5,
        trig_w,
        trig_h,
    );
    right_edge = trig_rect.x - 6.0;

    let mut reset_clicked = false;
    if show_reset && !disabled {
        right_edge -= 22.0;
        let reset_r = UiRect::new(right_edge, rect.y + (rect.h - 22.0) * 0.5, 22.0, 22.0);
        if draw_icon_button(
            ui,
            text,
            hits,
            input,
            &format!("{id}:reset"),
            reset_r,
            Icon::Reset,
            ButtonTone::Subtle,
            z_order + 1,
        )
        .clicked
        {
            reset_clicked = true;
        }
        right_edge -= 4.0;
    }

    let text_w = (right_edge - (rect.x + 10.0)).max(40.0);
    text.draw_label(
        ui,
        UiRect::new(rect.x + 10.0, rect.y + 4.0, text_w, 16.0),
        label,
        TextStyle::ui(12.0, if disabled { theme::active_theme().text_muted } else { theme::active_theme().text_primary }),
    );
    text.draw_label(
        ui,
        UiRect::new(rect.x + 10.0, rect.y + 20.0, text_w, 14.0),
        description,
        TextStyle::ui(10.0, theme::active_theme().text_muted),
    );

    hits.register(id, trig_rect, z_order);
    let hovered = !disabled && trig_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let fill = if disabled {
        theme::with_alpha(theme::active_theme().bg_input, 0.5)
    } else if is_open {
        theme::active_theme().bg_active_control
    } else if hovered {
        theme::active_theme().bg_input_hover
    } else {
        theme::active_theme().bg_input
    };
    let border = if is_open {
        theme::active_theme().border_focus
    } else if hovered {
        theme::active_theme().border
    } else {
        theme::active_theme().border_subtle
    };
    ui.push_rounded_rect(trig_rect, fill, theme::active_theme().radius_control, border, 1.0);
    text.draw_label(
        ui,
        UiRect::new(trig_rect.x + 10.0, trig_rect.y, (trig_rect.w - 30.0).max(16.0), trig_rect.h),
        current_label,
        TextStyle::ui(11.5, if disabled { theme::active_theme().text_muted } else { theme::active_theme().text_primary }),
    );
    draw_icon(
        ui,
        text,
        Icon::ChevronDown,
        UiRect::new(
            trig_rect.x + trig_rect.w - 19.0,
            trig_rect.y + (trig_rect.h - 12.0) * 0.5,
            12.0,
            12.0,
        ),
        if is_open || hovered {
            theme::active_theme().text_primary
        } else {
            theme::active_theme().text_muted
        },
    );

    ChoiceRowResponse {
        trigger_clicked: hovered && input.mouse_pressed,
        trigger_rect: trig_rect,
        reset_clicked,
    }
}

/// Draw an anchored choice dropdown popover outside any clip region, clamped
/// inside `window_bounds`. Returns `(selected_index, dismissed)`.
#[allow(clippy::too_many_arguments)]
pub fn draw_choice_popover(
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    id_prefix: &str,
    anchor: UiRect,
    window_bounds: UiRect,
    options: &[&str],
    selected_idx: Option<usize>,
    z_order: i32,
) -> (Option<usize>, bool) {
    let row_h = 28.0;
    let pad = 5.0;
    let w = anchor.w.max(168.0).min((window_bounds.w - 16.0).max(120.0));
    let h = pad * 2.0 + options.len() as f32 * row_h;
    let x = anchor.x.clamp(
        window_bounds.x + 8.0,
        (window_bounds.x + window_bounds.w - w - 8.0).max(window_bounds.x + 8.0),
    );
    let below_y = anchor.y + anchor.h + 4.0;
    let y = if below_y + h <= window_bounds.y + window_bounds.h - 8.0 {
        below_y
    } else {
        (anchor.y - h - 4.0).max(window_bounds.y + 8.0)
    };
    let menu_r = UiRect::new(x, y, w, h);
    draw_popover_frame(overlay, menu_r);

    let mut chosen = None;
    for (idx, opt) in options.iter().enumerate() {
        let row_r = UiRect::new(x + pad, y + pad + idx as f32 * row_h, w - pad * 2.0, row_h);
        if draw_popover_row(
            overlay,
            text,
            hits,
            input,
            &format!("{id_prefix}:opt:{idx}"),
            row_r,
            opt,
            None,
            None,
            selected_idx == Some(idx),
            z_order,
        )
        .clicked
        {
            chosen = Some(idx);
        }
    }

    let in_menu = menu_r.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let dismissed = input.mouse_pressed && chosen.is_none() && !in_menu;
    (chosen, dismissed)
}

/// Outcome of rendering a [`draw_numeric_spinner`].
#[derive(Debug, Clone, Copy, Default)]
pub struct NumericSpinnerResponse {
    pub stepped_delta: i32,
    pub changed: bool,
    pub committed: bool,
    pub reverted: bool,
    pub reset_clicked: bool,
}

/// Draw a labeled numeric input row with `−` / `+` steppers, error border,
/// and optional per-row reset icon.
#[allow(clippy::too_many_arguments)]
pub fn draw_numeric_spinner(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
    id: &str,
    rect: UiRect,
    label: &str,
    description: &str,
    field: &mut TextEditState,
    show_reset: bool,
    disabled: bool,
    error: bool,
    time_sec: f32,
    z_order: i32,
) -> NumericSpinnerResponse {
    let mut right_edge = rect.x + rect.w - 8.0;
    let ctrl_h = 26.0;
    let ctrl_y = rect.y + (rect.h - ctrl_h) * 0.5;

    let plus_r = UiRect::new(right_edge - 24.0, ctrl_y, 24.0, ctrl_h);
    right_edge -= 28.0;
    let input_w = 72.0;
    let input_r = UiRect::new(right_edge - input_w, ctrl_y, input_w, ctrl_h);
    right_edge -= input_w + 4.0;
    let minus_r = UiRect::new(right_edge - 24.0, ctrl_y, 24.0, ctrl_h);
    right_edge -= 30.0;

    let mut reset_clicked = false;
    if show_reset && !disabled {
        right_edge -= 22.0;
        let reset_r = UiRect::new(right_edge, rect.y + (rect.h - 22.0) * 0.5, 22.0, 22.0);
        if draw_icon_button(
            ui,
            text,
            hits,
            input,
            &format!("{id}:reset"),
            reset_r,
            Icon::Reset,
            ButtonTone::Subtle,
            z_order + 1,
        )
        .clicked
        {
            reset_clicked = true;
        }
        right_edge -= 4.0;
    }

    let text_w = (right_edge - (rect.x + 10.0)).max(40.0);
    text.draw_label(
        ui,
        UiRect::new(rect.x + 10.0, rect.y + 4.0, text_w, 16.0),
        label,
        TextStyle::ui(12.0, if disabled { theme::active_theme().text_muted } else { theme::active_theme().text_primary }),
    );
    text.draw_label(
        ui,
        UiRect::new(rect.x + 10.0, rect.y + 20.0, text_w, 14.0),
        description,
        TextStyle::ui(10.0, if error { theme::active_theme().status_err } else { theme::active_theme().text_muted }),
    );

    let mut stepped_delta = 0;
    let btn_tone = if disabled {
        ButtonTone::Subtle
    } else {
        ButtonTone::Filled
    };
    if draw_icon_button(
        ui,
        text,
        hits,
        input,
        &format!("{id}:dec"),
        minus_r,
        Icon::Minus,
        btn_tone,
        z_order,
    )
    .clicked
        && !disabled
    {
        stepped_delta -= 1;
    }
    let edit_res = draw_text_input_ex(
        ui,
        text,
        hits,
        input,
        id,
        input_r,
        field,
        "",
        true,
        disabled,
        error,
        false,
        time_sec,
        z_order,
    );
    if draw_icon_button(
        ui,
        text,
        hits,
        input,
        &format!("{id}:inc"),
        plus_r,
        Icon::Plus,
        btn_tone,
        z_order,
    )
    .clicked
        && !disabled
    {
        stepped_delta += 1;
    }

    NumericSpinnerResponse {
        stepped_delta,
        changed: edit_res.changed,
        committed: edit_res.submitted,
        reverted: edit_res.cancelled,
        reset_clicked,
    }
}

/// Outcome of rendering a [`draw_color_field`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ColorFieldResponse {
    pub changed: bool,
    pub committed: bool,
    pub reverted: bool,
    pub reset_clicked: bool,
}

/// Draw a labeled color preference row with live RGBA swatch and hex text input.
#[allow(clippy::too_many_arguments)]
pub fn draw_color_field(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
    id: &str,
    rect: UiRect,
    label: &str,
    description: &str,
    swatch_rgba: [f32; 4],
    field: &mut TextEditState,
    show_reset: bool,
    disabled: bool,
    error: bool,
    time_sec: f32,
    z_order: i32,
) -> ColorFieldResponse {
    let mut right_edge = rect.x + rect.w - 8.0;
    let ctrl_h = 26.0;
    let ctrl_y = rect.y + (rect.h - ctrl_h) * 0.5;
    let input_w = 104.0;
    let input_r = UiRect::new(right_edge - input_w, ctrl_y, input_w, ctrl_h);
    right_edge -= input_w + 6.0;
    let sw_r = UiRect::new(right_edge - 26.0, ctrl_y, 26.0, ctrl_h);
    right_edge -= 32.0;

    let mut reset_clicked = false;
    if show_reset && !disabled {
        right_edge -= 22.0;
        let reset_r = UiRect::new(right_edge, rect.y + (rect.h - 22.0) * 0.5, 22.0, 22.0);
        if draw_icon_button(
            ui,
            text,
            hits,
            input,
            &format!("{id}:reset"),
            reset_r,
            Icon::Reset,
            ButtonTone::Subtle,
            z_order + 1,
        )
        .clicked
        {
            reset_clicked = true;
        }
        right_edge -= 4.0;
    }

    let text_w = (right_edge - (rect.x + 10.0)).max(40.0);
    text.draw_label(
        ui,
        UiRect::new(rect.x + 10.0, rect.y + 4.0, text_w, 16.0),
        label,
        TextStyle::ui(12.0, if disabled { theme::active_theme().text_muted } else { theme::active_theme().text_primary }),
    );
    text.draw_label(
        ui,
        UiRect::new(rect.x + 10.0, rect.y + 20.0, text_w, 14.0),
        description,
        TextStyle::ui(10.0, if error { theme::active_theme().status_err } else { theme::active_theme().text_muted }),
    );

    // Checkerboard backing so semi-transparent swatches are readable.
    ui.push_rounded_rect(sw_r, theme::active_theme().bg_canvas, 6.0, theme::active_theme().border, 1.0);
    ui.push_rounded_rect(
        UiRect::new(sw_r.x + 2.0, sw_r.y + 2.0, sw_r.w - 4.0, sw_r.h - 4.0),
        swatch_rgba,
        4.0,
        [0.0; 4],
        0.0,
    );

    let edit_res = draw_text_input_ex(
        ui,
        text,
        hits,
        input,
        id,
        input_r,
        field,
        "#cba6f7",
        false,
        disabled,
        error,
        false,
        time_sec,
        z_order,
    );

    ColorFieldResponse {
        changed: edit_res.changed,
        committed: edit_res.submitted,
        reverted: edit_res.cancelled,
        reset_clicked,
    }
}

/// Outcome of rendering a [`draw_path_row`].
#[derive(Debug, Clone, Copy, Default)]
pub struct PathRowResponse {
    pub changed: bool,
    pub committed: bool,
    pub browse_clicked: bool,
    pub clear_clicked: bool,
    pub reset_clicked: bool,
}

/// Draw a filesystem path row with input field, `Browse…`, optional `Clear`,
/// per-row reset, and status badge.
#[allow(clippy::too_many_arguments)]
pub fn draw_path_row(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
    id: &str,
    rect: UiRect,
    label: &str,
    description: &str,
    field: &mut TextEditState,
    placeholder: &str,
    status: Option<(&str, StatusTone)>,
    show_reset: bool,
    disabled: bool,
    time_sec: f32,
    z_order: i32,
) -> PathRowResponse {
    let mut header_right = rect.x + rect.w - 8.0;
    let mut reset_clicked = false;
    if show_reset && !disabled {
        header_right -= 22.0;
        if draw_icon_button(
            ui,
            text,
            hits,
            input,
            &format!("{id}:reset"),
            UiRect::new(header_right, rect.y + 2.0, 22.0, 22.0),
            Icon::Reset,
            ButtonTone::Subtle,
            z_order + 1,
        )
        .clicked
        {
            reset_clicked = true;
        }
        header_right -= 4.0;
    }
    if let Some((badge_text, tone)) = status {
        let style = TextStyle::ui(11.0, tone.color());
        let (tw, _) = text.measure_line(badge_text, style);
        let bw = (tw + 18.0).clamp(44.0, 140.0);
        let badge_r = UiRect::new(header_right - bw, rect.y + 3.0, bw, 18.0);
        draw_badge(
            ui,
            text,
            badge_r,
            badge_text,
            tone.bg(),
            [0.0; 4],
            tone.color(),
        );
        header_right -= bw + 6.0;
    }

    text.draw_label(
        ui,
        UiRect::new(rect.x + 10.0, rect.y + 2.0, (header_right - rect.x - 10.0).max(40.0), 16.0),
        label,
        TextStyle::ui(12.0, if disabled { theme::active_theme().text_muted } else { theme::active_theme().text_primary }),
    );
    text.draw_label(
        ui,
        UiRect::new(rect.x + 10.0, rect.y + 18.0, (rect.w - 20.0).max(40.0), 13.0),
        description,
        TextStyle::ui(10.0, theme::active_theme().text_muted),
    );

    let row_y = rect.y + 34.0;
    let ctrl_h = 28.0;
    let mut right_edge = rect.x + rect.w - 8.0;
    let browse_w = 84.0;
    right_edge -= browse_w;
    let browse_r = UiRect::new(right_edge, row_y, browse_w, ctrl_h);
    right_edge -= 6.0;

    let mut clear_clicked = false;
    if !field.text.is_empty() && !disabled {
        right_edge -= 28.0;
        if draw_icon_button(
            ui,
            text,
            hits,
            input,
            &format!("{id}:clear"),
            UiRect::new(right_edge, row_y, 28.0, ctrl_h),
            Icon::Close,
            ButtonTone::Filled,
            z_order,
        )
        .clicked
        {
            clear_clicked = true;
        }
        right_edge -= 6.0;
    }

    let input_r = UiRect::new(
        rect.x + 10.0,
        row_y,
        (right_edge - (rect.x + 10.0)).max(60.0),
        ctrl_h,
    );
    let edit_res = draw_text_input_ex(
        ui,
        text,
        hits,
        input,
        id,
        input_r,
        field,
        placeholder,
        false,
        disabled,
        matches!(status, Some((_, StatusTone::Error))),
        false,
        time_sec,
        z_order,
    );
    let browse_clicked = draw_text_button(
        ui,
        text,
        hits,
        input,
        &format!("{id}:browse"),
        browse_r,
        "Browse…",
        Some(Icon::Folder),
        ButtonTone::Filled,
        theme::active_theme().radius_control,
        z_order,
    )
    .clicked
        && !disabled;

    PathRowResponse {
        changed: edit_res.changed,
        committed: edit_res.submitted,
        browse_clicked,
        clear_clicked,
        reset_clicked,
    }
}

/// Outcome of rendering a [`draw_status_row`].
#[derive(Debug, Clone, Copy, Default)]
pub struct StatusRowResponse {
    pub action_clicked: bool,
}

/// Draw a compact status card row with colored status dot, title, subtitle,
/// and optional right-aligned action button.
#[allow(clippy::too_many_arguments)]
pub fn draw_status_row(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    id: &str,
    rect: UiRect,
    title: &str,
    subtitle: &str,
    status_line: &str,
    tone: StatusTone,
    action_label: Option<&str>,
    action_icon: Option<Icon>,
    action_tone: ButtonTone,
    action_disabled: bool,
    z_order: i32,
) -> StatusRowResponse {
    let th = theme::active_theme();
    if th.shadow_card_blur > 0.0 {
        ui.push_shadow(rect, th.radius_control, th.shadow_card_blur, th.shadow_popover);
    }
    ui.push_rounded_rect(rect, th.bg_canvas, th.radius_control, th.border_subtle, th.border_width);

    let mut right_edge = rect.x + rect.w - 12.0;
    let mut action_clicked = false;
    if let Some(btn_label) = action_label {
        let style = TextStyle::ui_bold(11.5, theme::active_theme().text_primary);
        let (tw, _) = text.measure_line(btn_label, style);
        let bw = (tw + if action_icon.is_some() { 40.0 } else { 26.0 }).clamp(88.0, 168.0);
        right_edge -= bw;
        let btn_r = UiRect::new(right_edge, rect.y + (rect.h - 28.0) * 0.5, bw, 28.0);
        let resp = draw_text_button(
            ui,
            text,
            hits,
            input,
            id,
            btn_r,
            btn_label,
            action_icon,
            if action_disabled {
                ButtonTone::Filled
            } else {
                action_tone
            },
            theme::active_theme().radius_control,
            z_order,
        );
        action_clicked = resp.clicked && !action_disabled;
        right_edge -= 12.0;
    }

    let text_x = rect.x + 12.0;
    let text_w = (right_edge - text_x).max(40.0);
    text.draw_label(
        ui,
        UiRect::new(text_x, rect.y + 9.0, text_w, 16.0),
        title,
        TextStyle::ui_bold(12.5, theme::active_theme().text_primary),
    );
    text.draw_label(
        ui,
        UiRect::new(text_x, rect.y + 27.0, text_w, 14.0),
        subtitle,
        TextStyle::ui(10.5, theme::active_theme().text_secondary),
    );
    ui.push_circle(text_x + 4.0, rect.y + 50.0, 3.0, tone.color(), [0.0; 4], 0.0);
    text.draw_label(
        ui,
        UiRect::new(text_x + 12.0, rect.y + 43.0, (text_w - 12.0).max(24.0), 14.0),
        status_line,
        TextStyle::ui(10.5, tone.color()),
    );

    StatusRowResponse { action_clicked }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_map_respects_z_order_and_registration_order() {
        let mut map = HitMap::new();
        map.register("panel", UiRect::new(0.0, 0.0, 300.0, 200.0), 0);
        map.register("button", UiRect::new(20.0, 20.0, 80.0, 32.0), 5);
        map.register("popover", UiRect::new(10.0, 10.0, 120.0, 100.0), 20);

        assert_eq!(map.hit_test(50.0, 30.0), Some("popover"));
        assert_eq!(map.hit_test(200.0, 150.0), Some("panel"));
        assert_eq!(map.hit_test(500.0, 500.0), None);
    }

    #[test]
    fn scrollbar_metrics_clamp_and_hide_when_content_fits() {
        let track = UiRect::new(100.0, 10.0, 8.0, 200.0);
        assert!(compute_scrollbar_metrics(track, 180.0, 200.0, 0.0).is_none());
        let top = compute_scrollbar_metrics(track, 600.0, 200.0, -50.0).unwrap();
        assert_eq!(top.max_scroll, 400.0);
        assert_eq!(top.clamped_scroll, 0.0);
        assert_eq!(top.thumb_y, track.y);

        let bottom = compute_scrollbar_metrics(track, 600.0, 200.0, 999.0).unwrap();
        assert_eq!(bottom.clamped_scroll, 400.0);
        assert!((bottom.thumb_y + bottom.thumb_h - (track.y + track.h)).abs() < 0.01);
    }

    #[test]
    fn toggle_switch_respects_disabled_state() {
        let Ok(ctx) = anakot_gpu::GpuContext::new_headless() else {
            return;
        };
        let mut ui = UiBatchRenderer::new(&ctx, ctx.surface_format());
        let mut hits = HitMap::new();
        let mut input = InputState::new();
        let r = UiRect::new(10.0, 10.0, 38.0, 20.0);
        input.mouse_pos = [20.0, 20.0];
        input.on_left_press();

        let disabled_resp = draw_toggle_switch(&mut ui, &mut hits, &input, "sw:disabled", r, false, true, 10);
        assert!(!disabled_resp.clicked);
        assert!(!disabled_resp.hovered);

        let enabled_resp = draw_toggle_switch(&mut ui, &mut hits, &input, "sw:enabled", r, false, false, 10);
        assert!(enabled_resp.clicked);
        assert!(enabled_resp.hovered);
    }
}
