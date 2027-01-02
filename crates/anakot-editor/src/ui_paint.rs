//! Interactive Shrimply-parity Paint canvas tools, floating preview toolbar,
//! and 3-card Inspector (Palette, Stroke, Stroke Transform) for `StripType::Paint`.

use crate::state::EditorState;
use anakot_core::{
    append_stroke_point, apply_bucket_fill, erase_swept_circle, evaluate_clip_color_at,
    evaluate_clip_property_at, has_color_keyframe_at, has_keyframe_at, hit_test_vertex,
    move_selected_vertex, remove_selected_vertex, toggle_color_keyframe, toggle_property_keyframe,
    Clip, EasingType, PaintFillOptions, PaintPaletteEntry, PaintPoint, PaintStroke,
    PaintStrokeOptions, PaintStripData, PaintTaperMode, PaintTextureOptions, PaintTransform,
    PaintVertexRef, ProjectManifest, DEFAULT_STROKE_WIDTH,
};
use anakot_gpu::{PaintOnionSkinFlags, UiBatchRenderer, UiRect};
use anakot_ui::theme;
use anakot_ui::{
    draw_icon, draw_icon_button, draw_slider, draw_text_button, draw_text_input, ButtonTone,
    HitMap, Icon, InputState, KeyAction, TextAlign, TextEditState, TextRenderer, TextStyle,
};

/// Default eraser diameter multiplier relative to the active pen `tool_size`.
pub const ERASER_SIZE_MULTIPLIER: f32 = 2.0;

const PAINT_COLOR_PRESETS: &[[f32; 4]] = &[
    [0.0, 0.0, 0.0, 1.0],       // Black
    [1.0, 1.0, 1.0, 1.0],       // White
    [0.953, 0.545, 0.659, 1.0], // Red / Pink
    [0.980, 0.702, 0.529, 1.0], // Peach / Orange
    [0.976, 0.886, 0.686, 1.0], // Yellow
    [0.651, 0.890, 0.631, 1.0], // Green
    [0.537, 0.706, 0.980, 1.0], // Blue
    [0.796, 0.651, 0.969, 1.0], // Mauve
];

/// Primary interactive tool mode on the Paint preview canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PaintToolMode {
    #[default]
    Pen,
    Fill,
    StrokeTransform,
}

impl PaintToolMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pen => "Pen",
            Self::Fill => "Fill",
            Self::StrokeTransform => "Move",
        }
    }
}

/// Interactive preview canvas & inspector editing state for the active Paint clip.
#[derive(Debug, Clone)]
pub struct PaintPreviewState {
    pub mode: PaintToolMode,
    pub eraser: bool,
    pub adjust_points: bool,
    pub tool_size: f32,
    pub palette_index: usize,
    pub onion_skin_prev: bool,
    pub onion_skin_next: bool,
    pub active_stroke_id: Option<String>,
    pub selected_vertex: Option<PaintVertexRef>,
    // Internal live-drag session fields for single-commit undo.
    dragging_canvas: bool,
    drag_initial_manifest: Option<ProjectManifest>,
    last_canvas_pos: Option<[f32; 2]>,
    drag_start_canvas_pos: Option<[f32; 2]>,
    drag_origin_transform: Option<PaintTransform>,
    drag_dirty: bool,
    texture_path_edit: TextEditState,
    texture_edit_palette_idx: Option<usize>,
}

impl Default for PaintPreviewState {
    fn default() -> Self {
        Self {
            mode: PaintToolMode::Pen,
            eraser: false,
            adjust_points: false,
            tool_size: DEFAULT_STROKE_WIDTH,
            palette_index: 0,
            onion_skin_prev: false,
            onion_skin_next: false,
            active_stroke_id: None,
            selected_vertex: None,
            dragging_canvas: false,
            drag_initial_manifest: None,
            last_canvas_pos: None,
            drag_start_canvas_pos: None,
            drag_origin_transform: None,
            drag_dirty: false,
            texture_path_edit: TextEditState::new("", false),
            texture_edit_palette_idx: None,
        }
    }
}

impl PaintPreviewState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn onion_flags(&self) -> PaintOnionSkinFlags {
        PaintOnionSkinFlags {
            show_prev: self.onion_skin_prev,
            show_next: self.onion_skin_next,
        }
    }

    /// Effective eraser diameter in stage pixels (defaults to 2× `tool_size`).
    pub fn eraser_diameter(&self) -> f32 {
        (self.tool_size * ERASER_SIZE_MULTIPLIER).clamp(4.0, 256.0)
    }

    #[allow(dead_code)]
    pub fn is_dragging(&self) -> bool {
        self.dragging_canvas
    }

    pub fn reset_interaction(&mut self) {
        self.active_stroke_id = None;
        self.dragging_canvas = false;
        self.drag_initial_manifest = None;
        self.last_canvas_pos = None;
        self.drag_start_canvas_pos = None;
        self.drag_origin_transform = None;
        self.drag_dirty = false;
    }
}

// ============================================================================
// Coordinate Conversion Helpers (Stage Screen <-> Canvas <-> Local Drawing)
// ============================================================================

/// Map a screen-space pointer position on `stage` to canvas pixel coordinates.
pub fn screen_to_canvas(pos: [f32; 2], stage: UiRect, canvas_w: f32, canvas_h: f32) -> [f32; 2] {
    let u = (pos[0] - stage.x) / stage.w.max(1.0);
    let v = (pos[1] - stage.y) / stage.h.max(1.0);
    [u * canvas_w.max(1.0), v * canvas_h.max(1.0)]
}

/// Map canvas pixel coordinates to screen-space coordinates on `stage`.
pub fn canvas_to_screen(pos: [f32; 2], stage: UiRect, canvas_w: f32, canvas_h: f32) -> [f32; 2] {
    [
        stage.x + (pos[0] / canvas_w.max(1.0)) * stage.w,
        stage.y + (pos[1] / canvas_h.max(1.0)) * stage.h,
    ]
}

/// Forward `PaintTransform` mapping local drawing coords -> canvas coords.
pub fn local_to_canvas(pt: [f32; 2], tr: &PaintTransform, canvas_w: f32, canvas_h: f32) -> [f32; 2] {
    let cx = canvas_w * 0.5;
    let cy = canvas_h * 0.5;
    let sx = (pt[0] - cx) * tr.scale_x;
    let sy = (pt[1] - cy) * tr.scale_y;
    let rad = tr.rotation_degrees.to_radians();
    let (sin_r, cos_r) = rad.sin_cos();
    let rx = sx * cos_r - sy * sin_r;
    let ry = sx * sin_r + sy * cos_r;
    [rx + cx + tr.x, ry + cy + tr.y]
}

/// Inverse `PaintTransform` mapping canvas coords -> local drawing coords.
pub fn canvas_to_local(pt: [f32; 2], tr: &PaintTransform, canvas_w: f32, canvas_h: f32) -> [f32; 2] {
    let cx = canvas_w * 0.5;
    let cy = canvas_h * 0.5;
    let dx = pt[0] - cx - tr.x;
    let dy = pt[1] - cy - tr.y;
    let rad = (-tr.rotation_degrees).to_radians();
    let (sin_r, cos_r) = rad.sin_cos();
    let rx = dx * cos_r - dy * sin_r;
    let ry = dx * sin_r + dy * cos_r;
    let sx = if tr.scale_x.abs() > 1e-4 { tr.scale_x } else { 1.0 };
    let sy = if tr.scale_y.abs() > 1e-4 { tr.scale_y } else { 1.0 };
    [rx / sx + cx, ry / sy + cy]
}

// ============================================================================
// Manifest Mutation Helpers
// ============================================================================

fn mutate_paint_commit<F>(state: &mut EditorState, clip_id: &str, f: F)
where
    F: FnOnce(&mut PaintStripData),
{
    let mut next = state.manifest.clone();
    if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip_id) {
        let p = c.paint.get_or_insert_with(PaintStripData::default);
        f(p);
        p.sanitize();
        p.bump_revision();
        state.commit_manifest(next);
    }
}

fn mutate_paint_live<F>(state: &mut EditorState, clip_id: &str, f: F) -> bool
where
    F: FnOnce(&mut PaintStripData) -> bool,
{
    if let Some(c) = state.manifest.clips.iter_mut().find(|c| c.id == clip_id) {
        let p = c.paint.get_or_insert_with(PaintStripData::default);
        let changed = f(p);
        if changed {
            p.sanitize();
            p.bump_revision();
        }
        return changed;
    }
    false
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

// ============================================================================
// Floating Contextual Preview Toolbar
// ============================================================================

/// Render the floating contextual Paint toolbar centered near the bottom of `stage`.
/// Returns the toolbar `UiRect` so [`handle_paint_canvas_input`] can ignore clicks on it.
#[allow(clippy::too_many_arguments)]
pub fn render_paint_preview_toolbar(
    state: &mut EditorState,
    paint_ui: &mut PaintPreviewState,
    clip_id: &str,
    local_t: f64,
    stage: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) -> UiRect {
    let Some(paint_snapshot) = state
        .manifest
        .clips
        .iter()
        .find(|c| c.id == clip_id)
        .map(|c| c.paint.clone().unwrap_or_default())
    else {
        return UiRect::new(0.0, 0.0, 0.0, 0.0);
    };

    if paint_ui.palette_index >= paint_snapshot.palette.len() {
        paint_ui.palette_index = 0;
    }

    let max_bar_w = (stage.w - 20.0).max(260.0);
    let compact = max_bar_w < 540.0;
    let bar_h = if compact { 68.0 } else { 38.0 };
    let bar_w = max_bar_w.min(640.0);
    let bar_x = stage.x + (stage.w - bar_w) * 0.5;
    let bar_y = (stage.y + stage.h - bar_h - 10.0).max(stage.y + 6.0);
    let bar_rect = UiRect::new(bar_x, bar_y, bar_w, bar_h);

    overlay.push_shadow(bar_rect, theme::active_theme().radius_pill.min(10.0), 12.0, theme::hex_alpha(0x000000, 0.5));
    overlay.push_rounded_rect(
        bar_rect,
        theme::hex_alpha(0x181825, 0.94),
        10.0,
        theme::active_theme().border,
        1.0,
    );
    hits.register("paint:toolbar_bg", bar_rect, 18);

    let pad = 6.0;
    let btn_h = 24.0;
    let row1_y = bar_rect.y + 7.0;
    let mut cx = bar_rect.x + pad;

    // 1. Mode buttons: Pen | Fill | Move
    for (mode, id) in [
        (PaintToolMode::Pen, "paint:mode_pen"),
        (PaintToolMode::Fill, "paint:mode_fill"),
        (PaintToolMode::StrokeTransform, "paint:mode_move"),
    ] {
        let bw = if mode == PaintToolMode::StrokeTransform {
            46.0
        } else {
            40.0
        };
        let active = !paint_ui.eraser && !paint_ui.adjust_points && paint_ui.mode == mode;
        let resp = draw_text_button(
            overlay,
            text,
            hits,
            input,
            id,
            UiRect::new(cx, row1_y, bw, btn_h),
            mode.label(),
            None,
            if active {
                ButtonTone::Accent
            } else {
                ButtonTone::Subtle
            },
            6.0,
            20,
        );
        if resp.clicked {
            paint_ui.mode = mode;
            paint_ui.eraser = false;
            paint_ui.adjust_points = false;
            paint_ui.selected_vertex = None;
        }
        cx += bw + 3.0;
    }

    // 2. Eraser toggle (scale x2 default)
    let erase_resp = draw_text_button(
        overlay,
        text,
        hits,
        input,
        "paint:toggle_eraser",
        UiRect::new(cx, row1_y, 48.0, btn_h),
        "Erase",
        None,
        if paint_ui.eraser {
            ButtonTone::AccentOutline
        } else {
            ButtonTone::Subtle
        },
        6.0,
        20,
    );
    if erase_resp.clicked {
        paint_ui.eraser = !paint_ui.eraser;
        if paint_ui.eraser {
            paint_ui.adjust_points = false;
            paint_ui.selected_vertex = None;
        }
    }
    cx += 51.0;

    // 3. Adjust-Points toggle
    let pts_resp = draw_text_button(
        overlay,
        text,
        hits,
        input,
        "paint:toggle_points",
        UiRect::new(cx, row1_y, 48.0, btn_h),
        "Pts",
        None,
        if paint_ui.adjust_points {
            ButtonTone::AccentOutline
        } else {
            ButtonTone::Subtle
        },
        6.0,
        20,
    );
    if pts_resp.clicked {
        paint_ui.adjust_points = !paint_ui.adjust_points;
        if paint_ui.adjust_points {
            paint_ui.eraser = false;
        } else {
            paint_ui.selected_vertex = None;
        }
    }
    cx += 53.0;

    // Row 2 layout when compact.
    let mut row2_y = row1_y;
    if compact {
        cx = bar_rect.x + pad;
        row2_y = bar_rect.y + 37.0;
    } else {
        overlay.push_line([cx, row1_y + 3.0], [cx, row1_y + btn_h - 3.0], 1.0, theme::active_theme().border_subtle);
        cx += 6.0;
    }

    // 4. Context-aware Size slider (Pen width / Eraser diameter / Fill closure tolerance).
    let (size_label, cur_val, min_v, max_v) = if paint_ui.eraser {
        ("Era", paint_ui.eraser_diameter(), 4.0, 192.0)
    } else if paint_ui.mode == PaintToolMode::Fill {
        (
            "Gap",
            paint_snapshot.fill_options.closure_tolerance,
            0.0,
            160.0,
        )
    } else {
        ("Pen", paint_ui.tool_size, 1.0, 128.0)
    };
    text.draw_label(
        overlay,
        UiRect::new(cx, row2_y, 54.0, btn_h),
        &format!("{size_label} {:.0}", cur_val),
        TextStyle::mono(10.0, theme::active_theme().text_secondary),
    );
    cx += 54.0;

    let slider_w = if compact { 84.0 } else { 72.0 };
    let sl_rect = UiRect::new(cx, row2_y + 4.0, slider_w, 16.0);
    let norm = ((cur_val - min_v) / (max_v - min_v).max(1e-5)).clamp(0.0, 1.0);
    let sl_hover = sl_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let (sl_clicked, next_norm) = draw_slider(
        overlay,
        hits,
        input,
        "paint:toolbar_size",
        sl_rect,
        norm,
        sl_hover && input.mouse_down,
        20,
    );
    if sl_clicked || (sl_hover && input.mouse_down && (next_norm - norm).abs() > 0.005) {
        let next_v = min_v + next_norm * (max_v - min_v);
        if paint_ui.eraser {
            paint_ui.tool_size = (next_v / ERASER_SIZE_MULTIPLIER).clamp(1.0, 128.0);
        } else if paint_ui.mode == PaintToolMode::Fill {
            mutate_paint_commit(state, clip_id, |p| {
                p.fill_options.closure_tolerance = next_v;
            });
        } else {
            paint_ui.tool_size = next_v.clamp(1.0, 128.0);
            mutate_paint_commit(state, clip_id, |p| {
                p.stroke_options.width = paint_ui.tool_size;
            });
        }
    }
    cx += slider_w + 8.0;

    // 5. Palette swatches (up to 6 visible inline).
    let max_swatches = paint_snapshot.palette.len().min(6);
    for (idx, entry) in paint_snapshot.palette.iter().take(max_swatches).enumerate() {
        let sw_r = UiRect::new(cx, row2_y + 3.0, 18.0, 18.0);
        hits.register(format!("paint:toolbar_sw:{idx}"), sw_r, 20);
        let selected = paint_ui.palette_index == idx;
        overlay.push_rounded_rect(
            sw_r,
            entry.color,
            4.0,
            if selected { theme::active_theme().accent } else { theme::active_theme().border },
            if selected { 2.0 } else { 1.0 },
        );
        if entry.texture.as_ref().is_some_and(|t| !t.asset_path.is_empty()) {
            overlay.push_circle(
                sw_r.x + sw_r.w - 4.0,
                sw_r.y + 4.0,
                2.5,
                theme::active_theme().accent_hover,
                [0.0; 4],
                0.0,
            );
        }
        if sw_r.contains(input.mouse_pos[0], input.mouse_pos[1]) && input.mouse_pressed {
            paint_ui.palette_index = idx;
            paint_ui.eraser = false;
        }
        cx += 21.0;
    }

    // 6. Onion Skin Prev / Next toggles pinned right.
    let onion_w = 36.0;
    let next_x = bar_rect.x + bar_rect.w - pad - onion_w;
    let prev_x = next_x - onion_w - 4.0;
    let prev_resp = draw_text_button(
        overlay,
        text,
        hits,
        input,
        "paint:onion_prev",
        UiRect::new(prev_x, row2_y, onion_w, btn_h),
        "<O",
        None,
        if paint_ui.onion_skin_prev {
            ButtonTone::AccentOutline
        } else {
            ButtonTone::Subtle
        },
        6.0,
        20,
    );
    if prev_resp.clicked {
        paint_ui.onion_skin_prev = !paint_ui.onion_skin_prev;
    }

    let next_resp = draw_text_button(
        overlay,
        text,
        hits,
        input,
        "paint:onion_next",
        UiRect::new(next_x, row2_y, onion_w, btn_h),
        "O>",
        None,
        if paint_ui.onion_skin_next {
            ButtonTone::AccentOutline
        } else {
            ButtonTone::Subtle
        },
        6.0,
        20,
    );
    if next_resp.clicked {
        paint_ui.onion_skin_next = !paint_ui.onion_skin_next;
    }

    let _ = local_t;
    bar_rect
}

// ============================================================================
// Interactive Preview Canvas Pointer & Overlay Handler
// ============================================================================

/// Handle direct Paint canvas drawing, erasing, bucket fill, Adjust-Points vertex
/// dragging/deletion, and Stroke Transform dragging on `stage`.
/// Draws brush ring & vertex handles on `overlay`. Returns `true` if input was consumed.
#[allow(clippy::too_many_arguments)]
pub fn handle_paint_canvas_input(
    state: &mut EditorState,
    paint_ui: &mut PaintPreviewState,
    clip_id: &str,
    local_t: f64,
    stage: UiRect,
    toolbar_rect: UiRect,
    overlay: &mut UiBatchRenderer,
    input: &InputState,
) -> bool {
    if stage.w <= 2.0 || stage.h <= 2.0 {
        return false;
    }

    let canvas_w = state.manifest.width.max(1) as f32;
    let canvas_h = state.manifest.height.max(1) as f32;
    let Some(paint_snapshot) = state
        .manifest
        .clips
        .iter()
        .find(|c| c.id == clip_id)
        .map(|c| c.paint.clone().unwrap_or_default())
    else {
        return false;
    };

    let tr = paint_snapshot.stroke_transform;
    let over_stage = stage.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let over_toolbar = toolbar_rect.w > 0.0
        && toolbar_rect.contains(input.mouse_pos[0], input.mouse_pos[1]);

    // 1. Draw Adjust-Points vertex handles when enabled.
    if paint_ui.adjust_points {
        let drawing = paint_snapshot.active_drawing_at(local_t);
        for stroke in &drawing.strokes {
            for (idx, pt) in stroke.points.iter().enumerate() {
                let c_pos = local_to_canvas(pt.pos(), &tr, canvas_w, canvas_h);
                let s_pos = canvas_to_screen(c_pos, stage, canvas_w, canvas_h);
                let vref = PaintVertexRef::StrokePoint {
                    stroke_id: stroke.id.clone(),
                    point_index: idx,
                };
                let selected = paint_ui.selected_vertex.as_ref() == Some(&vref);
                overlay.push_circle(
                    s_pos[0],
                    s_pos[1],
                    if selected { 5.0 } else { 3.5 },
                    if selected { theme::active_theme().accent } else { theme::active_theme().text_primary },
                    theme::hex(0x11111b),
                    1.2,
                );
            }
        }
        for fill in &drawing.fills {
            for (li, lp) in fill.loops.iter().enumerate() {
                for (vi, &v) in lp.iter().enumerate() {
                    let c_pos = local_to_canvas(v, &tr, canvas_w, canvas_h);
                    let s_pos = canvas_to_screen(c_pos, stage, canvas_w, canvas_h);
                    let vref = PaintVertexRef::FillVertex {
                        fill_id: fill.id.clone(),
                        loop_index: li,
                        vertex_index: vi,
                    };
                    let selected = paint_ui.selected_vertex.as_ref() == Some(&vref);
                    let half = if selected { 4.5 } else { 3.0 };
                    overlay.push_rounded_rect(
                        UiRect::new(s_pos[0] - half, s_pos[1] - half, half * 2.0, half * 2.0),
                        if selected {
                            theme::active_theme().accent
                        } else {
                            theme::active_theme().accent_hover
                        },
                        1.5,
                        theme::hex(0x11111b),
                        1.0,
                    );
                }
            }
        }

        // Delete / Backspace removes the currently selected vertex with 1 undo step.
        if let Some(sel_v) = paint_ui.selected_vertex.clone() {
            let delete_pressed = input
                .keys_pressed
                .iter()
                .any(|k| matches!(k, KeyAction::Delete | KeyAction::Backspace));
            if delete_pressed && input.focused_field.is_none() {
                mutate_paint_commit(state, clip_id, |p| {
                    let drawing = p.active_drawing_mut_at(local_t);
                    remove_selected_vertex(drawing, &sel_v);
                });
                paint_ui.selected_vertex = None;
                return true;
            }
        }
    }

    // 2. Draw hover cursor ring for Pen / Eraser or crosshair for StrokeTransform.
    if over_stage && !over_toolbar {
        if paint_ui.eraser || (paint_ui.mode == PaintToolMode::Pen && !paint_ui.adjust_points) {
            let stage_scale = stage.w / canvas_w;
            let diam_px = if paint_ui.eraser {
                paint_ui.eraser_diameter()
            } else {
                paint_ui.tool_size
            };
            let screen_r = (diam_px * 0.5 * stage_scale).clamp(3.0, stage.w * 0.35);
            let ring_col = if paint_ui.eraser {
                theme::hex(0xf38ba8)
            } else {
                theme::active_theme().accent_hover
            };
            overlay.push_circle(
                input.mouse_pos[0],
                input.mouse_pos[1],
                screen_r,
                [0.0; 4],
                ring_col,
                1.5,
            );
        } else if paint_ui.mode == PaintToolMode::StrokeTransform && !paint_ui.adjust_points {
            let c_origin = local_to_canvas([canvas_w * 0.5, canvas_h * 0.5], &tr, canvas_w, canvas_h);
            let s_origin = canvas_to_screen(c_origin, stage, canvas_w, canvas_h);
            overlay.push_line(
                [s_origin[0] - 10.0, s_origin[1]],
                [s_origin[0] + 10.0, s_origin[1]],
                1.5,
                theme::active_theme().accent,
            );
            overlay.push_line(
                [s_origin[0], s_origin[1] - 10.0],
                [s_origin[0], s_origin[1] + 10.0],
                1.5,
                theme::active_theme().accent,
            );
        }
    }

    let canvas_pos = screen_to_canvas(input.mouse_pos, stage, canvas_w, canvas_h);
    let local_pos = canvas_to_local(canvas_pos, &tr, canvas_w, canvas_h);

    // 3. Handle pointer press inside stage (outside toolbar).
    if input.mouse_pressed && over_stage && !over_toolbar {
        if paint_ui.adjust_points {
            let hit_r = (10.0 / (stage.w / canvas_w).max(0.05)).clamp(4.0, 36.0);
            let drawing = paint_snapshot.active_drawing_at(local_t);
            paint_ui.selected_vertex = hit_test_vertex(drawing, local_pos, hit_r);
            if paint_ui.selected_vertex.is_some() {
                paint_ui.dragging_canvas = true;
                paint_ui.drag_initial_manifest = Some(state.manifest.clone());
                paint_ui.drag_dirty = false;
                paint_ui.last_canvas_pos = Some(local_pos);
            }
            return true;
        }

        if paint_ui.eraser {
            paint_ui.dragging_canvas = true;
            paint_ui.drag_initial_manifest = Some(state.manifest.clone());
            paint_ui.last_canvas_pos = Some(local_pos);
            let r = (paint_ui.eraser_diameter() * 0.5)
                / tr.scale_x.abs().max(tr.scale_y.abs()).max(0.05);
            let changed = mutate_paint_live(state, clip_id, |p| {
                let d = p.active_drawing_mut_at(local_t);
                erase_swept_circle(d, local_pos, local_pos, r)
            });
            paint_ui.drag_dirty = changed;
            return true;
        }

        match paint_ui.mode {
            PaintToolMode::Pen => {
                paint_ui.dragging_canvas = true;
                paint_ui.drag_initial_manifest = Some(state.manifest.clone());
                paint_ui.last_canvas_pos = Some(local_pos);
                let palette_idx = paint_ui
                    .palette_index
                    .min(paint_snapshot.palette.len().saturating_sub(1));
                let width_scale =
                    (paint_ui.tool_size / paint_snapshot.stroke_options.width.max(1.0))
                        .clamp(0.05, 16.0);
                let mut stroke = PaintStroke::new(
                    palette_idx,
                    width_scale,
                    vec![PaintPoint::new(local_pos[0], local_pos[1], Some(0.5))],
                );
                let stroke_id = stroke.id.clone();
                let changed = mutate_paint_live(state, clip_id, |p| {
                    let d = p.active_drawing_mut_at(local_t);
                    d.strokes.push(std::mem::replace(
                        &mut stroke,
                        PaintStroke::new(0, 1.0, Vec::new()),
                    ));
                    true
                });
                paint_ui.active_stroke_id = Some(stroke_id);
                paint_ui.drag_dirty = changed;
                return true;
            }
            PaintToolMode::Fill => {
                let palette_idx = paint_ui
                    .palette_index
                    .min(paint_snapshot.palette.len().saturating_sub(1));
                let mut did_fill = false;
                let mut next = state.manifest.clone();
                if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip_id) {
                    let p = c.paint.get_or_insert_with(PaintStripData::default);
                    let sw = p.stroke_options.width;
                    let tol = p.fill_options.closure_tolerance;
                    let d = p.active_drawing_mut_at(local_t);
                    did_fill =
                        apply_bucket_fill(d, local_pos, palette_idx, sw, tol, [canvas_w, canvas_h]);
                    if did_fill {
                        p.sanitize();
                        p.bump_revision();
                    }
                }
                if did_fill {
                    state.commit_manifest(next);
                } else {
                    state.show_toast("No enclosed region — close gap or increase Gap Tolerance");
                }
                return true;
            }
            PaintToolMode::StrokeTransform => {
                paint_ui.dragging_canvas = true;
                paint_ui.drag_initial_manifest = Some(state.manifest.clone());
                paint_ui.drag_start_canvas_pos = Some(canvas_pos);
                paint_ui.drag_origin_transform = Some(tr);
                paint_ui.drag_dirty = false;
                return true;
            }
        }
    }

    // 4. Continue active canvas drag while pointer is held down.
    if paint_ui.dragging_canvas && input.mouse_down {
        if paint_ui.adjust_points {
            if let Some(sel_v) = paint_ui.selected_vertex.clone() {
                let changed = mutate_paint_live(state, clip_id, |p| {
                    let d = p.active_drawing_mut_at(local_t);
                    move_selected_vertex(d, &sel_v, local_pos)
                });
                paint_ui.drag_dirty |= changed;
            }
            return true;
        }

        if paint_ui.eraser {
            let prev = paint_ui.last_canvas_pos.unwrap_or(local_pos);
            let r = (paint_ui.eraser_diameter() * 0.5)
                / tr.scale_x.abs().max(tr.scale_y.abs()).max(0.05);
            let changed = mutate_paint_live(state, clip_id, |p| {
                let d = p.active_drawing_mut_at(local_t);
                erase_swept_circle(d, prev, local_pos, r)
            });
            paint_ui.drag_dirty |= changed;
            paint_ui.last_canvas_pos = Some(local_pos);
            return true;
        }

        match paint_ui.mode {
            PaintToolMode::Pen => {
                if let Some(sid) = paint_ui.active_stroke_id.clone() {
                    let changed = mutate_paint_live(state, clip_id, |p| {
                        let d = p.active_drawing_mut_at(local_t);
                        if let Some(st) = d.strokes.iter_mut().find(|s| s.id == sid) {
                            append_stroke_point(
                                st,
                                PaintPoint::new(local_pos[0], local_pos[1], Some(0.5)),
                                1.5,
                            )
                        } else {
                            false
                        }
                    });
                    paint_ui.drag_dirty |= changed;
                    paint_ui.last_canvas_pos = Some(local_pos);
                }
                return true;
            }
            PaintToolMode::StrokeTransform => {
                if let (Some(start_c), Some(orig_tr)) = (
                    paint_ui.drag_start_canvas_pos,
                    paint_ui.drag_origin_transform,
                ) {
                    let dx = canvas_pos[0] - start_c[0];
                    let dy = canvas_pos[1] - start_c[1];
                    if dx.abs() > 0.1 || dy.abs() > 0.1 {
                        let changed = mutate_paint_live(state, clip_id, |p| {
                            p.stroke_transform.x = orig_tr.x + dx;
                            p.stroke_transform.y = orig_tr.y + dy;
                            true
                        });
                        paint_ui.drag_dirty |= changed;
                    }
                }
                return true;
            }
            PaintToolMode::Fill => {}
        }
    }

    // 5. Complete drag on release -> single undo commit!
    if paint_ui.dragging_canvas && (!input.mouse_down || input.mouse_released) {
        let dirty = paint_ui.drag_dirty;
        let _initial = paint_ui.drag_initial_manifest.take();
        paint_ui.reset_interaction();
        if dirty {
            let final_manifest = state.manifest.clone();
            state.commit_manifest(final_manifest);
        }
        return true;
    }

    false
}

// ============================================================================
// Inspector Cards (Palette, Stroke, Stroke Transform)
// ============================================================================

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
fn draw_paint_slider_row(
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
    value: f32,
    min: f32,
    max: f32,
    suffix: &str,
    kf_active: Option<bool>,
) -> (Option<f32>, bool, f32) {
    let kf_w = if kf_active.is_some() { 20.0 } else { 0.0 };
    let val_w = 54.0;
    text.draw_label(
        ui,
        UiRect::new(x, y, (w - val_w - kf_w - 6.0).max(40.0), 16.0),
        label,
        TextStyle::ui(10.5, theme::active_theme().text_secondary),
    );
    text.draw_label(
        ui,
        UiRect::new(x + w - val_w - kf_w - 4.0, y, val_w, 16.0),
        &format!("{value:.2}{suffix}"),
        TextStyle::mono(10.0, theme::active_theme().text_primary).with_align(TextAlign::Right),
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
fn draw_section_header(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    in_scroll: bool,
    x: f32,
    y: f32,
    w: f32,
    icon: Icon,
    title: &str,
    reset_id: Option<&str>,
) -> (bool, f32) {
    let hdr_r = UiRect::new(x, y, w, 28.0);
    ui.push_rounded_rect(hdr_r, theme::active_theme().bg_card, theme::active_theme().radius_control, theme::active_theme().border_subtle, 1.0);
    draw_icon(
        ui,
        text,
        icon,
        UiRect::new(x + 10.0, y + 7.0, 14.0, 14.0),
        theme::active_theme().accent_hover,
    );
    text.draw_label(
        ui,
        UiRect::new(x + 28.0, y, (w - 60.0).max(40.0), 28.0),
        title,
        TextStyle::ui_bold(11.0, theme::active_theme().text_primary),
    );
    let reset_clicked = if let Some(rid) = reset_id {
        let resp = draw_icon_button(
            ui,
            text,
            hits,
            input,
            rid,
            UiRect::new(x + w - 26.0, y + 4.0, 20.0, 20.0),
            Icon::Reset,
            ButtonTone::Subtle,
            7,
        );
        in_scroll && resp.clicked
    } else {
        false
    };
    (reset_clicked, y + 34.0)
}

/// Render all three Shrimply Paint Inspector cards (**Palette**, **Stroke**,
/// **Stroke Transform**) inside the Inspector scroll viewport.
#[allow(clippy::too_many_arguments)]
pub fn render_paint_inspector_cards(
    state: &mut EditorState,
    paint_ui: &mut PaintPreviewState,
    clip: &Clip,
    local_t: f64,
    x: f32,
    mut y: f32,
    w: f32,
    scroll_view: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
    time_sec: f32,
) -> f32 {
    let ix = x + 10.0;
    let iw = (w - 20.0).max(60.0);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let clip_id = clip.id.clone();

    let mut paint = clip.paint.clone().unwrap_or_default();
    paint.sanitize();
    if paint_ui.palette_index >= paint.palette.len() {
        paint_ui.palette_index = 0;
    }

    // ========================================================================
    // Card 1: Palette (colors, keyframes, add/remove, repeating image texture)
    // ========================================================================
    let (reset_pal, ny) = draw_section_header(
        ui,
        text,
        hits,
        input,
        in_scroll,
        x,
        y,
        w,
        Icon::Palette,
        &format!("Palette · {} swatches", paint.palette.len()),
        Some("inspector:paint_pal_reset"),
    );
    y = ny;
    if reset_pal {
        mutate_paint_commit(state, &clip_id, |p| {
            p.palette = anakot_core::paint::default_paint_palette();
        });
        paint_ui.palette_index = 0;
    }

    // Palette swatch strip + Add / Remove buttons.
    let sw_gap = 4.0;
    let btn_sz = 22.0;
    let mut sx = ix;
    for (idx, entry) in paint.palette.iter().enumerate() {
        let color_key = format!("paint.palette.{idx}.color");
        let eff_col = evaluate_clip_color_at(clip, &color_key, local_t).unwrap_or(entry.color);
        if sx + btn_sz > ix + iw - 54.0 {
            sx = ix;
            y += btn_sz + 4.0;
        }
        let r = UiRect::new(sx, y, btn_sz, btn_sz);
        hits.register(format!("inspector:paint_pal_sel:{idx}"), r, 7);
        let selected = paint_ui.palette_index == idx;
        ui.push_rounded_rect(
            r,
            eff_col,
            4.0,
            if selected { theme::active_theme().accent } else { theme::active_theme().border },
            if selected { 2.0 } else { 1.0 },
        );
        if in_scroll && r.contains(input.mouse_pos[0], input.mouse_pos[1]) && input.mouse_pressed {
            paint_ui.palette_index = idx;
            paint_ui.texture_edit_palette_idx = None;
        }
        sx += btn_sz + sw_gap;
    }

    let add_r = UiRect::new(ix + iw - 48.0, y, 22.0, btn_sz);
    let add_resp = draw_icon_button(
        ui,
        text,
        hits,
        input,
        "inspector:paint_pal_add",
        add_r,
        Icon::Plus,
        ButtonTone::Filled,
        7,
    );
    if in_scroll && add_resp.clicked {
        let next_col = PAINT_COLOR_PRESETS[paint.palette.len() % PAINT_COLOR_PRESETS.len()];
        let new_idx = paint.palette.len();
        mutate_paint_commit(state, &clip_id, |p| {
            p.palette.push(PaintPaletteEntry::solid(next_col));
        });
        paint_ui.palette_index = new_idx;
        paint_ui.texture_edit_palette_idx = None;
    }

    let rem_r = UiRect::new(ix + iw - 22.0, y, 22.0, btn_sz);
    let rem_resp = draw_icon_button(
        ui,
        text,
        hits,
        input,
        "inspector:paint_pal_remove",
        rem_r,
        Icon::Minus,
        ButtonTone::Subtle,
        7,
    );
    if in_scroll && rem_resp.clicked && paint.palette.len() > 1 {
        let rm_idx = paint_ui.palette_index;
        mutate_paint_commit(state, &clip_id, |p| {
            if rm_idx < p.palette.len() && p.palette.len() > 1 {
                p.palette.remove(rm_idx);
            }
        });
        paint_ui.palette_index = paint_ui.palette_index.saturating_sub(1);
        paint_ui.texture_edit_palette_idx = None;
    }
    y += btn_sz + 8.0;

    // Active swatch color picker + color keyframe diamond.
    let active_idx = paint_ui
        .palette_index
        .min(paint.palette.len().saturating_sub(1));
    let active_entry = paint.palette[active_idx].clone();
    let pal_color_key = format!("paint.palette.{active_idx}.color");
    let eff_color = evaluate_clip_color_at(clip, &pal_color_key, local_t).unwrap_or(active_entry.color);

    text.draw_label(
        ui,
        UiRect::new(ix, y, (iw - 48.0).max(40.0), 18.0),
        &format!("Swatch #{} Color", active_idx + 1),
        TextStyle::ui(10.5, theme::active_theme().text_secondary),
    );
    ui.push_rounded_rect(
        UiRect::new(ix + iw - 44.0, y + 1.0, 20.0, 16.0),
        eff_color,
        4.0,
        theme::active_theme().border,
        1.0,
    );
    if draw_kf_btn(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:paint_pal_col_kf",
        UiRect::new(ix + iw - 20.0, y, 20.0, 18.0),
        has_color_keyframe_at(clip, &pal_color_key, local_t),
    ) {
        toggle_col_kf(state, &clip_id, &pal_color_key, local_t, eff_color);
    }
    y += 21.0;

    let psw_gap = 4.0;
    let psw_w = ((iw - psw_gap * (PAINT_COLOR_PRESETS.len() as f32 - 1.0))
        / PAINT_COLOR_PRESETS.len() as f32)
        .clamp(14.0, 28.0);
    for (i, &sw) in PAINT_COLOR_PRESETS.iter().enumerate() {
        let r = UiRect::new(ix + i as f32 * (psw_w + psw_gap), y, psw_w, 16.0);
        hits.register(format!("inspector:paint_preset:{i}"), r, 7);
        let selected = (eff_color[0] - sw[0]).abs() < 0.03
            && (eff_color[1] - sw[1]).abs() < 0.03
            && (eff_color[2] - sw[2]).abs() < 0.03;
        ui.push_rounded_rect(
            r,
            sw,
            3.5,
            if selected { theme::active_theme().accent } else { theme::active_theme().border_subtle },
            if selected { 1.8 } else { 1.0 },
        );
        if in_scroll && r.contains(input.mouse_pos[0], input.mouse_pos[1]) && input.mouse_pressed {
            let col = [sw[0], sw[1], sw[2], eff_color[3].clamp(0.05, 1.0)];
            mutate_paint_commit(state, &clip_id, |p| {
                if let Some(e) = p.palette.get_mut(active_idx) {
                    e.color = col;
                }
            });
        }
    }
    y += 22.0;

    // Opacity slider for active palette entry.
    let (next_alpha, _, ny) = draw_paint_slider_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:paint_pal_alpha",
        ix,
        y,
        iw,
        "Swatch Opacity",
        eff_color[3] * 100.0,
        0.0,
        100.0,
        "%",
        None,
    );
    y = ny;
    if let Some(a_pct) = next_alpha {
        let a = (a_pct / 100.0).clamp(0.0, 1.0);
        mutate_paint_commit(state, &clip_id, |p| {
            if let Some(e) = p.palette.get_mut(active_idx) {
                e.color[3] = a;
            }
        });
    }

    // Texture options for active palette entry.
    let has_tex = active_entry.texture.is_some();
    let tex_btn = draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:paint_tex_toggle",
        UiRect::new(ix, y, iw, 22.0),
        if has_tex {
            "Remove Repeating Texture"
        } else {
            "+ Add Repeating Texture"
        },
        Some(Icon::Image),
        if has_tex {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        6.0,
        7,
    );
    y += 26.0;
    if in_scroll && tex_btn.clicked {
        mutate_paint_commit(state, &clip_id, |p| {
            if let Some(e) = p.palette.get_mut(active_idx) {
                e.texture = if e.texture.is_some() {
                    None
                } else {
                    Some(PaintTextureOptions::default())
                };
            }
        });
        paint_ui.texture_edit_palette_idx = None;
    }

    if let Some(tex) = &active_entry.texture {
        if paint_ui.texture_edit_palette_idx != Some(active_idx) {
            paint_ui.texture_path_edit.set_text(&tex.asset_path);
            paint_ui.texture_edit_palette_idx = Some(active_idx);
        }
        text.draw_label(
            ui,
            UiRect::new(ix, y, iw, 15.0),
            "Texture PNG Asset Path",
            TextStyle::ui(10.0, theme::active_theme().text_muted),
        );
        y += 16.0;
        let tex_res = draw_text_input(
            ui,
            text,
            hits,
            input,
            "inspector:paint_tex_path",
            UiRect::new(ix, y, iw, 24.0),
            &mut paint_ui.texture_path_edit,
            "assets/paper.png",
            false,
            time_sec,
            7,
        );
        y += 28.0;
        if tex_res.submitted || tex_res.changed {
            let new_path = paint_ui.texture_path_edit.text.trim().to_string();
            mutate_paint_commit(state, &clip_id, |p| {
                if let Some(e) = p.palette.get_mut(active_idx) {
                    if let Some(t) = &mut e.texture {
                        t.asset_path = new_path;
                    }
                }
            });
        }

        let (ns, _, ny) = draw_paint_slider_row(
            ui,
            text,
            hits,
            input,
            in_scroll,
            "inspector:paint_tex_scale",
            ix,
            y,
            iw,
            "Repeat Scale",
            tex.repeat_scale,
            0.1,
            8.0,
            "x",
            None,
        );
        y = ny;
        if let Some(v) = ns {
            mutate_paint_commit(state, &clip_id, |p| {
                if let Some(t) = p.palette.get_mut(active_idx).and_then(|e| e.texture.as_mut()) {
                    t.repeat_scale = v;
                }
            });
        }

        let (nr, _, ny) = draw_paint_slider_row(
            ui,
            text,
            hits,
            input,
            in_scroll,
            "inspector:paint_tex_rot",
            ix,
            y,
            iw,
            "Texture Rotation",
            tex.rotation_degrees,
            -180.0,
            180.0,
            "°",
            None,
        );
        y = ny;
        if let Some(v) = nr {
            mutate_paint_commit(state, &clip_id, |p| {
                if let Some(t) = p.palette.get_mut(active_idx).and_then(|e| e.texture.as_mut()) {
                    t.rotation_degrees = v;
                }
            });
        }
    }

    y += 4.0;

    // ========================================================================
    // Card 2: Stroke (drawing summary, cel keyframes, stroke & fill options)
    // ========================================================================
    let (reset_stroke, ny) = draw_section_header(
        ui,
        text,
        hits,
        input,
        in_scroll,
        x,
        y,
        w,
        Icon::Sliders,
        "Stroke & Drawing",
        Some("inspector:paint_stroke_reset"),
    );
    y = ny;
    if reset_stroke {
        mutate_paint_commit(state, &clip_id, |p| {
            p.stroke_options = PaintStrokeOptions::default();
            p.fill_options = PaintFillOptions::default();
        });
        paint_ui.tool_size = DEFAULT_STROKE_WIDTH;
    }

    // Drawing summary pill.
    let active_drawing = paint.active_drawing_at(local_t);
    let summary = format!(
        "{} strokes · {} fills · {} cels",
        active_drawing.strokes.len(),
        active_drawing.fills.len(),
        paint.drawing_keyframes.len().max(1),
    );
    let sum_r = UiRect::new(ix, y, iw, 22.0);
    ui.push_rounded_rect(sum_r, theme::active_theme().bg_elevated, 5.0, theme::active_theme().border_subtle, 1.0);
    text.draw_label(
        ui,
        UiRect::new(sum_r.x + 8.0, sum_r.y, sum_r.w - 16.0, sum_r.h),
        &summary,
        TextStyle::mono(10.0, theme::active_theme().text_secondary),
    );
    y += 26.0;

    // Drawing keyframe actions at playhead.
    let has_kf = paint.has_drawing_keyframe_at(local_t);
    let kf_btn_w = ((iw - 8.0) / 3.0).max(40.0);
    let add_cel = draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:paint_kf_dup",
        UiRect::new(ix, y, kf_btn_w, 22.0),
        "+ Keyframe",
        None,
        ButtonTone::Filled,
        5.0,
        7,
    );
    let blank_cel = draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:paint_kf_blank",
        UiRect::new(ix + kf_btn_w + 4.0, y, kf_btn_w, 22.0),
        "+ Blank",
        None,
        ButtonTone::Subtle,
        5.0,
        7,
    );
    let del_cel = draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:paint_kf_del",
        UiRect::new(ix + (kf_btn_w + 4.0) * 2.0, y, kf_btn_w, 22.0),
        "Del KF",
        None,
        if has_kf {
            ButtonTone::AccentOutline
        } else {
            ButtonTone::Subtle
        },
        5.0,
        7,
    );
    y += 28.0;
    if in_scroll && add_cel.clicked {
        mutate_paint_commit(state, &clip_id, |p| {
            p.add_drawing_keyframe_at(local_t, false);
        });
    }
    if in_scroll && blank_cel.clicked {
        mutate_paint_commit(state, &clip_id, |p| {
            p.add_drawing_keyframe_at(local_t, true);
        });
    }
    if in_scroll && del_cel.clicked && has_kf {
        mutate_paint_commit(state, &clip_id, |p| {
            p.delete_drawing_keyframe_at(local_t);
        });
    }

    // Stroke option sliders with live keyframe evaluation.
    let so = &paint.stroke_options;
    let width = evaluate_clip_property_at(clip, "paint.stroke.width", local_t)
        .map(|v| v as f32)
        .unwrap_or(so.width);
    let (nv, kf, ny) = draw_paint_slider_row(
        ui, text, hits, input, in_scroll, "inspector:paint_sw", ix, y, iw,
        "Width", width, 1.0, 128.0, "px", Some(has_keyframe_at(clip, "paint.stroke.width", local_t)),
    );
    y = ny;
    if let Some(v) = nv {
        paint_ui.tool_size = v;
        mutate_paint_commit(state, &clip_id, |p| p.stroke_options.width = v);
    }
    if kf {
        toggle_num_kf(state, &clip_id, "paint.stroke.width", local_t, width as f64);
    }

    let thinning = evaluate_clip_property_at(clip, "paint.stroke.thinning", local_t)
        .map(|v| v as f32)
        .unwrap_or(so.thinning);
    let (nv, kf, ny) = draw_paint_slider_row(
        ui, text, hits, input, in_scroll, "inspector:paint_thin", ix, y, iw,
        "Thinning", thinning, -1.0, 1.0, "", Some(has_keyframe_at(clip, "paint.stroke.thinning", local_t)),
    );
    y = ny;
    if let Some(v) = nv {
        mutate_paint_commit(state, &clip_id, |p| p.stroke_options.thinning = v);
    }
    if kf {
        toggle_num_kf(state, &clip_id, "paint.stroke.thinning", local_t, thinning as f64);
    }

    let smoothing = evaluate_clip_property_at(clip, "paint.stroke.smoothing", local_t)
        .map(|v| v as f32)
        .unwrap_or(so.smoothing);
    let (nv, kf, ny) = draw_paint_slider_row(
        ui, text, hits, input, in_scroll, "inspector:paint_smooth", ix, y, iw,
        "Smoothing", smoothing, 0.0, 1.0, "", Some(has_keyframe_at(clip, "paint.stroke.smoothing", local_t)),
    );
    y = ny;
    if let Some(v) = nv {
        mutate_paint_commit(state, &clip_id, |p| p.stroke_options.smoothing = v);
    }
    if kf {
        toggle_num_kf(state, &clip_id, "paint.stroke.smoothing", local_t, smoothing as f64);
    }

    let streamline = evaluate_clip_property_at(clip, "paint.stroke.streamline", local_t)
        .map(|v| v as f32)
        .unwrap_or(so.streamline);
    let (nv, kf, ny) = draw_paint_slider_row(
        ui, text, hits, input, in_scroll, "inspector:paint_stream", ix, y, iw,
        "Streamline", streamline, 0.0, 1.0, "", Some(has_keyframe_at(clip, "paint.stroke.streamline", local_t)),
    );
    y = ny;
    if let Some(v) = nv {
        mutate_paint_commit(state, &clip_id, |p| p.stroke_options.streamline = v);
    }
    if kf {
        toggle_num_kf(state, &clip_id, "paint.stroke.streamline", local_t, streamline as f64);
    }

    let simp = evaluate_clip_property_at(clip, "paint.stroke.simplificationTolerance", local_t)
        .map(|v| v as f32)
        .unwrap_or(so.simplification_tolerance);
    let (nv, kf, ny) = draw_paint_slider_row(
        ui, text, hits, input, in_scroll, "inspector:paint_simp", ix, y, iw,
        "Simplification", simp, 0.0, 8.0, "px",
        Some(has_keyframe_at(clip, "paint.stroke.simplificationTolerance", local_t)),
    );
    y = ny;
    if let Some(v) = nv {
        mutate_paint_commit(state, &clip_id, |p| {
            p.stroke_options.simplification_tolerance = v;
        });
    }
    if kf {
        toggle_num_kf(
            state,
            &clip_id,
            "paint.stroke.simplificationTolerance",
            local_t,
            simp as f64,
        );
    }

    let subdiv = evaluate_clip_property_at(clip, "paint.stroke.maxSubdivisionSpacing", local_t)
        .map(|v| v as f32)
        .unwrap_or(so.max_subdivision_spacing);
    let (nv, kf, ny) = draw_paint_slider_row(
        ui, text, hits, input, in_scroll, "inspector:paint_subdiv", ix, y, iw,
        "Subdivision", subdiv, 0.0, 64.0, "px",
        Some(has_keyframe_at(clip, "paint.stroke.maxSubdivisionSpacing", local_t)),
    );
    y = ny;
    if let Some(v) = nv {
        mutate_paint_commit(state, &clip_id, |p| {
            p.stroke_options.max_subdivision_spacing = v;
        });
    }
    if kf {
        toggle_num_kf(
            state,
            &clip_id,
            "paint.stroke.maxSubdivisionSpacing",
            local_t,
            subdiv as f64,
        );
    }

    // Start Cap / End Cap toggles.
    let half_w = ((iw - 4.0) * 0.5).max(40.0);
    let sc_resp = draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:paint_start_cap",
        UiRect::new(ix, y, half_w, 22.0),
        if so.start_cap { "Start Cap: On" } else { "Start Cap: Off" },
        None,
        if so.start_cap {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        5.0,
        7,
    );
    let ec_resp = draw_text_button(
        ui,
        text,
        hits,
        input,
        "inspector:paint_end_cap",
        UiRect::new(ix + half_w + 4.0, y, half_w, 22.0),
        if so.end_cap { "End Cap: On" } else { "End Cap: Off" },
        None,
        if so.end_cap {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        5.0,
        7,
    );
    y += 28.0;
    if in_scroll && sc_resp.clicked {
        mutate_paint_commit(state, &clip_id, |p| {
            p.stroke_options.start_cap = !p.stroke_options.start_cap;
        });
    }
    if in_scroll && ec_resp.clicked {
        mutate_paint_commit(state, &clip_id, |p| {
            p.stroke_options.end_cap = !p.stroke_options.end_cap;
        });
    }

    // Taper mode segmented selector.
    text.draw_label(
        ui,
        UiRect::new(ix, y, iw, 15.0),
        "Taper Mode",
        TextStyle::ui(10.5, theme::active_theme().text_secondary),
    );
    y += 17.0;
    let tm_w = ((iw - 8.0) / 3.0).max(36.0);
    for (idx, &mode) in PaintTaperMode::ALL.iter().enumerate() {
        let resp = draw_text_button(
            ui,
            text,
            hits,
            input,
            &format!("inspector:paint_taper:{idx}"),
            UiRect::new(ix + idx as f32 * (tm_w + 4.0), y, tm_w, 22.0),
            mode.label(),
            None,
            if so.taper_mode == mode {
                ButtonTone::Active
            } else {
                ButtonTone::Subtle
            },
            5.0,
            7,
        );
        if in_scroll && resp.clicked && so.taper_mode != mode {
            mutate_paint_commit(state, &clip_id, |p| p.stroke_options.taper_mode = mode);
        }
    }
    y += 28.0;

    if so.taper_mode == PaintTaperMode::Distance {
        let td = evaluate_clip_property_at(clip, "paint.stroke.taperDistance", local_t)
            .map(|v| v as f32)
            .unwrap_or(so.taper_distance);
        let (nv, kf, ny) = draw_paint_slider_row(
            ui, text, hits, input, in_scroll, "inspector:paint_taper_dist", ix, y, iw,
            "Taper Distance", td, 0.0, 256.0, "px",
            Some(has_keyframe_at(clip, "paint.stroke.taperDistance", local_t)),
        );
        y = ny;
        if let Some(v) = nv {
            mutate_paint_commit(state, &clip_id, |p| p.stroke_options.taper_distance = v);
        }
        if kf {
            toggle_num_kf(state, &clip_id, "paint.stroke.taperDistance", local_t, td as f64);
        }
    }

    // Fill closure tolerance.
    let ctol = evaluate_clip_property_at(clip, "paint.fill.closureTolerance", local_t)
        .map(|v| v as f32)
        .unwrap_or(paint.fill_options.closure_tolerance);
    let (nv, kf, ny) = draw_paint_slider_row(
        ui, text, hits, input, in_scroll, "inspector:paint_fill_tol", ix, y, iw,
        "Fill Gap Tolerance", ctol, 0.0, 160.0, "px",
        Some(has_keyframe_at(clip, "paint.fill.closureTolerance", local_t)),
    );
    y = ny;
    if let Some(v) = nv {
        mutate_paint_commit(state, &clip_id, |p| p.fill_options.closure_tolerance = v);
    }
    if kf {
        toggle_num_kf(state, &clip_id, "paint.fill.closureTolerance", local_t, ctol as f64);
    }

    y += 4.0;

    // ========================================================================
    // Card 3: Stroke Transform (X, Y, Scale X/Y, Rotation + Reset)
    // ========================================================================
    let (reset_tr, ny) = draw_section_header(
        ui,
        text,
        hits,
        input,
        in_scroll,
        x,
        y,
        w,
        Icon::VisualLayer,
        "Stroke Transform",
        Some("inspector:paint_tr_reset"),
    );
    y = ny;
    if reset_tr {
        mutate_paint_commit(state, &clip_id, |p| {
            p.stroke_transform = PaintTransform::default();
        });
    }

    let tr = &paint.stroke_transform;
    let tx = evaluate_clip_property_at(clip, "paint.transform.x", local_t)
        .map(|v| v as f32)
        .unwrap_or(tr.x);
    let (nv, kf, ny) = draw_paint_slider_row(
        ui, text, hits, input, in_scroll, "inspector:paint_tr_x", ix, y, iw,
        "Position X", tx, -960.0, 960.0, "px",
        Some(has_keyframe_at(clip, "paint.transform.x", local_t)),
    );
    y = ny;
    if let Some(v) = nv {
        mutate_paint_commit(state, &clip_id, |p| p.stroke_transform.x = v);
    }
    if kf {
        toggle_num_kf(state, &clip_id, "paint.transform.x", local_t, tx as f64);
    }

    let ty = evaluate_clip_property_at(clip, "paint.transform.y", local_t)
        .map(|v| v as f32)
        .unwrap_or(tr.y);
    let (nv, kf, ny) = draw_paint_slider_row(
        ui, text, hits, input, in_scroll, "inspector:paint_tr_y", ix, y, iw,
        "Position Y", ty, -540.0, 540.0, "px",
        Some(has_keyframe_at(clip, "paint.transform.y", local_t)),
    );
    y = ny;
    if let Some(v) = nv {
        mutate_paint_commit(state, &clip_id, |p| p.stroke_transform.y = v);
    }
    if kf {
        toggle_num_kf(state, &clip_id, "paint.transform.y", local_t, ty as f64);
    }

    let sx = evaluate_clip_property_at(clip, "paint.transform.scaleX", local_t)
        .map(|v| v as f32)
        .unwrap_or(tr.scale_x);
    let (nv, kf, ny) = draw_paint_slider_row(
        ui, text, hits, input, in_scroll, "inspector:paint_tr_sx", ix, y, iw,
        "Scale X", sx, 0.1, 4.0, "x",
        Some(has_keyframe_at(clip, "paint.transform.scaleX", local_t)),
    );
    y = ny;
    if let Some(v) = nv {
        mutate_paint_commit(state, &clip_id, |p| p.stroke_transform.scale_x = v);
    }
    if kf {
        toggle_num_kf(state, &clip_id, "paint.transform.scaleX", local_t, sx as f64);
    }

    let sy = evaluate_clip_property_at(clip, "paint.transform.scaleY", local_t)
        .map(|v| v as f32)
        .unwrap_or(tr.scale_y);
    let (nv, kf, ny) = draw_paint_slider_row(
        ui, text, hits, input, in_scroll, "inspector:paint_tr_sy", ix, y, iw,
        "Scale Y", sy, 0.1, 4.0, "x",
        Some(has_keyframe_at(clip, "paint.transform.scaleY", local_t)),
    );
    y = ny;
    if let Some(v) = nv {
        mutate_paint_commit(state, &clip_id, |p| p.stroke_transform.scale_y = v);
    }
    if kf {
        toggle_num_kf(state, &clip_id, "paint.transform.scaleY", local_t, sy as f64);
    }

    let rot = evaluate_clip_property_at(clip, "paint.transform.rotation", local_t)
        .map(|v| v as f32)
        .unwrap_or(tr.rotation_degrees);
    let (nv, kf, ny) = draw_paint_slider_row(
        ui, text, hits, input, in_scroll, "inspector:paint_tr_rot", ix, y, iw,
        "Rotation", rot, -180.0, 180.0, "°",
        Some(has_keyframe_at(clip, "paint.transform.rotation", local_t)),
    );
    y = ny;
    if let Some(v) = nv {
        mutate_paint_commit(state, &clip_id, |p| p.stroke_transform.rotation_degrees = v);
    }
    if kf {
        toggle_num_kf(state, &clip_id, "paint.transform.rotation", local_t, rot as f64);
    }

    y + 6.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paint_transform_local_canvas_round_trip() {
        let tr = PaintTransform {
            x: 45.0,
            y: -30.0,
            scale_x: 1.5,
            scale_y: 0.75,
            rotation_degrees: 37.0,
        };
        let p = [420.0, 310.0];
        let c = local_to_canvas(p, &tr, 1920.0, 1080.0);
        let back = canvas_to_local(c, &tr, 1920.0, 1080.0);
        assert!((back[0] - p[0]).abs() < 1e-3, "x mismatch: {back:?}");
        assert!((back[1] - p[1]).abs() < 1e-3, "y mismatch: {back:?}");
    }

    #[test]
    fn paint_preview_state_defaults_and_eraser_scale() {
        let ps = PaintPreviewState::default();
        assert_eq!(ps.mode, PaintToolMode::Pen);
        assert!(!ps.eraser);
        assert!(!ps.adjust_points);
        assert!((ps.tool_size - 16.0).abs() < 1e-5);
        assert!((ps.eraser_diameter() - 32.0).abs() < 1e-5);
        assert_eq!(ps.onion_flags(), PaintOnionSkinFlags::NONE);
    }
}
