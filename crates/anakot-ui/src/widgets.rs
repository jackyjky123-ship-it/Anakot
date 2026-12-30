//! Clean immediate-mode Nori-style widgets and deterministic hit-testing
//! primitives for Anakot Studio.

use crate::icons::{draw_icon, Icon};
use crate::input::{InputState, TextEditResult, TextEditState};
use crate::text::{TextAlign, TextRenderer, TextStyle};
use crate::theme::{
    self, ACCENT_LAVENDER, ACCENT_MAUVE, ACCENT_SOFT, BG_ACTIVE_CONTROL, BG_ELEVATED, BG_INPUT,
    BG_INPUT_HOVER, BG_PANEL, BG_ROW_HOVER, BORDER, BORDER_FOCUS, BORDER_SUBTLE, RADIUS_CONTROL,
    RADIUS_PILL, SHADOW_POPOVER, SPLITTER_ACTIVE_THICKNESS, SPLITTER_DRAG, SPLITTER_HOVER,
    SPLITTER_IDLE, SPLITTER_LINE_THICKNESS, TEXT_MUTED, TEXT_ON_ACCENT, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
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
            if hovered { BG_INPUT } else { [0.0; 4] },
            if hovered { BORDER } else { [0.0; 4] },
            if hovered { TEXT_PRIMARY } else { TEXT_SECONDARY },
        ),
        ButtonTone::Filled => (
            if hovered { BG_INPUT_HOVER } else { BG_INPUT },
            BORDER_SUBTLE,
            TEXT_PRIMARY,
        ),
        ButtonTone::Active => (
            if hovered { BG_ACTIVE_CONTROL } else { BG_INPUT_HOVER },
            BORDER,
            TEXT_PRIMARY,
        ),
        ButtonTone::Accent => (
            if hovered { ACCENT_LAVENDER } else { ACCENT_MAUVE },
            ACCENT_LAVENDER,
            TEXT_ON_ACCENT,
        ),
        ButtonTone::AccentOutline => (
            if hovered {
                theme::hex(0x62657c)
            } else {
                BG_ACTIVE_CONTROL
            },
            theme::hex(0x6c7086),
            TEXT_PRIMARY,
        ),
    };

    if fill[3] > 0.0 || border[3] > 0.0 {
        ui.push_rounded_rect(rect, fill, RADIUS_CONTROL, border, if border[3] > 0.0 { 1.0 } else { 0.0 });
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
            if hovered { BG_INPUT } else { [0.0; 4] },
            if hovered { BORDER } else { [0.0; 4] },
            if hovered { TEXT_PRIMARY } else { TEXT_SECONDARY },
        ),
        ButtonTone::Filled => (
            if hovered { BG_INPUT_HOVER } else { BG_INPUT },
            BORDER,
            TEXT_PRIMARY,
        ),
        ButtonTone::Active => (
            BG_ACTIVE_CONTROL,
            BORDER,
            TEXT_PRIMARY,
        ),
        ButtonTone::Accent => (
            if hovered { ACCENT_LAVENDER } else { ACCENT_MAUVE },
            ACCENT_LAVENDER,
            TEXT_ON_ACCENT,
        ),
        ButtonTone::AccentOutline => (
            if hovered {
                theme::hex(0x62657c)
            } else {
                BG_ACTIVE_CONTROL
            },
            theme::hex(0x6c7086),
            TEXT_PRIMARY,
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
    ui.push_rounded_rect(rect, BG_ELEVATED, RADIUS_CONTROL, BORDER_SUBTLE, 1.0);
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
            ui.push_rounded_rect(tab_rect, BG_ACTIVE_CONTROL, RADIUS_CONTROL - 2.0, BORDER, 1.0);
        } else if hovered {
            ui.push_rounded_rect(tab_rect, BG_INPUT, RADIUS_CONTROL - 2.0, [0.0; 4], 0.0);
        }

        let fg = if selected || hovered {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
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
    text.draw_label(ui, label_rect, label, TextStyle::ui(12.0, TEXT_SECONDARY));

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
    hits.register(id, rect, z_order);
    let hovered = rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if hovered && input.mouse_pressed {
        input.focus(id);
        field.cursor = field.text.len();
        field.selection_anchor = None;
    }

    let focused = input.is_focused(id);
    let result = if focused {
        field.handle_keys(input)
    } else {
        TextEditResult::default()
    };

    let fill = if focused || hovered {
        BG_INPUT_HOVER
    } else {
        BG_INPUT
    };
    let border = if focused { BORDER_FOCUS } else { BORDER_SUBTLE };
    ui.push_rounded_rect(rect, fill, RADIUS_CONTROL, border, 1.0);

    let inner = UiRect::new(rect.x + 10.0, rect.y, (rect.w - 20.0).max(8.0), rect.h);
    let align = if align_right {
        TextAlign::Right
    } else {
        TextAlign::Left
    };
    let style = TextStyle::ui(12.5, TEXT_PRIMARY).with_align(align);

    // Highlight text selection if active while focused.
    if focused {
        if let Some((lo, hi)) = field.selection_range() {
            let (total_w, _) = text.measure_line(&field.text, style);
            let base_x = if align_right {
                (inner.x + inner.w - total_w).max(inner.x)
            } else {
                inner.x
            };
            let (lo_w, _) = text.measure_line(&field.text[..lo], style);
            let (hi_w, _) = text.measure_line(&field.text[..hi], style);
            let sel_x0 = (base_x + lo_w).clamp(inner.x, inner.x + inner.w);
            let sel_x1 = (base_x + hi_w).clamp(inner.x, inner.x + inner.w);
            if sel_x1 > sel_x0 + 0.5 {
                ui.push_rounded_rect(
                    UiRect::new(sel_x0, rect.y + 5.0, sel_x1 - sel_x0, (rect.h - 10.0).max(4.0)),
                    ACCENT_SOFT,
                    3.0,
                    [0.0; 4],
                    0.0,
                );
            }
        }
    }

    if field.text.is_empty() && !placeholder.is_empty() {
        text.draw_label(ui, inner, placeholder, TextStyle::ui(12.5, TEXT_MUTED).with_align(align));
    } else {
        text.draw_label(ui, inner, &field.text, style);
    }

    // Draw caret at the actual `field.cursor` offset when focused.
    if focused && ((time_sec * 2.0) as i32 % 2 == 0) {
        let mut cur = field.cursor.min(field.text.len());
        while cur > 0 && !field.text.is_char_boundary(cur) {
            cur -= 1;
        }
        let (total_w, _) = text.measure_line(&field.text, style);
        let (prefix_w, _) = text.measure_line(&field.text[..cur], style);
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
            ACCENT_LAVENDER,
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
    ui.push_rounded_rect(track_rect, BG_INPUT_HOVER, 2.0, [0.0; 4], 0.0);

    let fill_w = (rect.w * t).max(0.0);
    if fill_w > 0.5 {
        ui.push_rounded_rect(
            UiRect::new(rect.x, track_y, fill_w, track_h),
            ACCENT_MAUVE,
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
        if dragging { ACCENT_LAVENDER } else { TEXT_PRIMARY },
        ACCENT_MAUVE,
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
    ui.push_rounded_rect(rect, fill, RADIUS_PILL, border, if border[3] > 0.0 { 1.0 } else { 0.0 });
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
        (SPLITTER_DRAG, SPLITTER_ACTIVE_THICKNESS)
    } else if hovered {
        (SPLITTER_HOVER, SPLITTER_ACTIVE_THICKNESS)
    } else {
        (SPLITTER_IDLE, SPLITTER_LINE_THICKNESS)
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
    overlay.push_shadow(rect, RADIUS_CONTROL, 12.0, SHADOW_POPOVER);
    overlay.push_rounded_rect(rect, theme::hex(0x232433), RADIUS_CONTROL, BORDER, 1.0);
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
        overlay.push_rounded_rect(rect, BG_ROW_HOVER, 6.0, [0.0; 4], 0.0);
    } else if selected {
        overlay.push_rounded_rect(rect, BG_INPUT_HOVER, 6.0, [0.0; 4], 0.0);
    }

    let mut label_x = rect.x + 10.0;
    if let Some(ic) = icon {
        let ic_col = if selected || hovered {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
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
            TEXT_PRIMARY,
        );
        label_x = rect.x + 26.0;
    }

    let right_reserve = if shortcut.is_some() { 54.0 } else { 10.0 };
    let label_col = TEXT_PRIMARY;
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
            TextStyle::mono(10.5, TEXT_MUTED).with_align(TextAlign::Right),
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
        ui.push_rounded_rect(rect, BG_ROW_HOVER, 6.0, [0.0; 4], 0.0);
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
        if hovered { TEXT_PRIMARY } else { TEXT_SECONDARY },
    );

    let title_x = rect.x + 22.0;
    text.draw_label(
        ui,
        UiRect::new(title_x, rect.y, (right_edge - title_x - 10.0).max(16.0), rect.h),
        title,
        TextStyle::ui_bold(11.5, TEXT_PRIMARY),
    );

    if modified {
        let (tw, _) = text.measure_line(title, TextStyle::ui_bold(11.5, TEXT_PRIMARY));
        let dot_x = (title_x + tw + 7.0).min(right_edge - 5.0);
        ui.push_circle(dot_x, rect.y + rect.h * 0.5, 2.5, ACCENT_MAUVE, [0.0; 4], 0.0);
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
    let style = TextStyle::ui(11.0, TEXT_PRIMARY);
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
    overlay.push_shadow(rect, 6.0, 8.0, SHADOW_POPOVER);
    overlay.push_rounded_rect(rect, BG_PANEL, 6.0, BORDER, 1.0);
    text.draw_label(
        overlay,
        UiRect::new(rect.x + 8.0, rect.y, rect.w - 16.0, rect.h),
        label,
        style.with_align(TextAlign::Center),
    );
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
}
