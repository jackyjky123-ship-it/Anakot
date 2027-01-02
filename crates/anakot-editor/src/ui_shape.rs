//! Two-card Shrimply-parity Inspector for `StripType::Shape` clips:
//! - **Shape card**: 11-primitive selector, Width/Height, Corner Radius + Rounding Strategy
//!   (shown only for polygon/rect primitives), and kind-specific sliders dynamically shown
//!   only for the active `ShapeKind` (Star / Arrow / Cross / Ellipse).
//! - **Appearance card**: Fill toggle & color, Outline toggle/color/width, Shadow
//!   toggle/color/distance/direction/width/blur, Reset buttons, and keyframe diamonds (`◆`).

use crate::state::EditorState;
use anakot_core::shape::{
    RoundingStrategy, ShapeKind, ShapeShadow, ShapeStripData, ShapeStroke, DEFAULT_SHAPE_FILL,
    DEFAULT_SHAPE_STROKE_COLOR, DEFAULT_SHAPE_STROKE_WIDTH,
};
use anakot_core::{
    evaluate_clip_color_at, evaluate_clip_property_at, evaluate_clip_step_at,
    has_color_keyframe_at, has_keyframe_at, has_step_keyframe_at, toggle_color_keyframe,
    toggle_property_keyframe, toggle_step_keyframe, Clip, ColorRgba, EasingType,
};
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme;
use anakot_ui::{
    draw_icon, draw_icon_button, draw_slider, draw_text_button, ButtonTone, HitMap, Icon,
    InputState, TextAlign, TextRenderer, TextStyle,
};

const SHAPE_COLOR_SWATCHES: &[[f32; 4]] = &[
    [0.000, 0.000, 0.000, 1.0], // Black #000000
    [0.208, 0.518, 0.894, 1.0], // Blue #3584e4
    [0.796, 0.651, 0.969, 1.0], // Mauve #cba6f7
    [0.651, 0.890, 0.631, 1.0], // Green #a6e3a1
    [0.976, 0.886, 0.686, 1.0], // Yellow #f9e2af
    [0.980, 0.702, 0.529, 1.0], // Peach #fab387
    [0.953, 0.545, 0.659, 1.0], // Red #f38ba8
    [1.000, 1.000, 1.000, 1.0], // White #ffffff
];

fn mutate_shape<F>(state: &mut EditorState, clip_id: &str, f: F)
where
    F: FnOnce(&mut ShapeStripData),
{
    let cw = state.manifest.width;
    let ch = state.manifest.height;
    let mut next = state.manifest.clone();
    if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip_id) {
        let shp = c
            .shape
            .get_or_insert_with(|| ShapeStripData::default_for_canvas(cw, ch));
        f(shp);
        shp.sanitize();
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

fn parse_hex_rgba(hex: &str, fallback: [f32; 4]) -> [f32; 4] {
    ColorRgba::from_hex(hex.trim())
        .map(|c| c.to_array())
        .unwrap_or(fallback)
}

fn rgba_to_hex(c: [f32; 4]) -> String {
    ColorRgba::new(c[0], c[1], c[2], c[3]).to_hex()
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
fn draw_shape_slider_row(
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
    decimals: usize,
    kf_active: bool,
) -> (Option<f32>, bool, f32) {
    let kf_w = 20.0;
    let val_w = 56.0;
    text.draw_label(
        ui,
        UiRect::new(x, y, (w - val_w - kf_w - 6.0).max(40.0), 16.0),
        label,
        TextStyle::ui(10.5, theme::active_theme().text_secondary),
    );
    let formatted = format!("{value:.decimals$}{suffix}");
    text.draw_label(
        ui,
        UiRect::new(x + w - val_w - kf_w - 4.0, y, val_w, 16.0),
        &formatted,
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
fn draw_shape_color_row(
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
    let sw_count = SHAPE_COLOR_SWATCHES.len() as f32;
    let sw_w = ((w - sw_gap * (sw_count - 1.0)) / sw_count).clamp(14.0, 26.0);
    let sw_y = y + 21.0;
    for (i, &sw) in SHAPE_COLOR_SWATCHES.iter().enumerate() {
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
            picked = Some([sw[0], sw[1], sw[2], color[3].clamp(0.05, 1.0)]);
        }
    }
    (picked, kf_clicked, y + 43.0)
}

#[allow(clippy::too_many_arguments)]
fn draw_toggle_row(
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
    enabled: bool,
) -> (bool, f32) {
    let btn_w = 46.0;
    text.draw_label(
        ui,
        UiRect::new(x, y, (w - btn_w - 6.0).max(40.0), 22.0),
        label,
        TextStyle::ui_bold(10.5, theme::active_theme().text_primary),
    );
    let resp = draw_text_button(
        ui,
        text,
        hits,
        input,
        id,
        UiRect::new(x + w - btn_w, y, btn_w, 20.0),
        if enabled { "On" } else { "Off" },
        None,
        if enabled {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        6.0,
        7,
    );
    (in_scroll && resp.clicked, y + 26.0)
}

/// Render the two-card Shrimply-parity Shape Inspector (**Shape** card + **Appearance** card).
#[allow(clippy::too_many_arguments)]
pub fn render_shape_inspector_cards(
    state: &mut EditorState,
    clip: &Clip,
    local_t: f64,
    x: f32,
    mut y: f32,
    w: f32,
    scroll_view: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) -> f32 {
    let ix = x + 10.0;
    let iw = (w - 20.0).max(60.0);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);
    let clip_id = clip.id.clone();

    let shape = clip.shape.clone().unwrap_or_else(|| {
        ShapeStripData::default_for_canvas(state.manifest.width, state.manifest.height)
    });

    let active_kind = evaluate_clip_step_at(clip, "shape.kind", local_t)
        .and_then(ShapeKind::from_wire)
        .unwrap_or(shape.kind);

    // =========================================================================
    // Card 1: Shape (Kind selector, Dimensions, Rounding, Per-Kind Params)
    // =========================================================================
    let card1_top = y;
    ui.push_rounded_rect(
        UiRect::new(x, card1_top, w, 30.0),
        theme::active_theme().bg_card,
        theme::active_theme().radius_control,
        theme::active_theme().border_subtle,
        1.0,
    );
    draw_icon(
        ui,
        text,
        Icon::Shapes,
        UiRect::new(ix, card1_top + 8.0, 14.0, 14.0),
        theme::active_theme().accent_hover,
    );
    text.draw_label(
        ui,
        UiRect::new(ix + 20.0, card1_top, (iw - 50.0).max(40.0), 30.0),
        &format!("Shape · {}", active_kind.label()),
        TextStyle::ui_bold(11.0, theme::active_theme().text_primary),
    );
    let reset_geom = draw_icon_button(
        ui,
        text,
        hits,
        input,
        "inspector:shape_reset",
        UiRect::new(x + w - 28.0, card1_top + 5.0, 20.0, 20.0),
        Icon::Reset,
        ButtonTone::Subtle,
        7,
    );
    if in_scroll && reset_geom.clicked {
        mutate_shape(state, &clip_id, |s| s.reset_geometry());
    }
    y = card1_top + 36.0;

    // 11-kind selector header + step keyframe diamond
    let kf_w = 20.0;
    text.draw_label(
        ui,
        UiRect::new(ix, y, (iw - kf_w - 6.0).max(40.0), 16.0),
        "Primitive",
        TextStyle::ui(10.0, theme::active_theme().text_muted),
    );
    if draw_kf_btn(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:shape_kind:kf",
        UiRect::new(ix + iw - kf_w, y - 1.0, kf_w, 18.0),
        has_step_keyframe_at(clip, "shape.kind", local_t),
    ) {
        toggle_stp_kf(state, &clip_id, "shape.kind", local_t, active_kind.wire());
    }
    y += 18.0;

    // 3-column grid for all 11 Shrimply primitives (4 rows).
    let cols = 3usize;
    let gap = 4.0;
    let col_w = ((iw - gap * (cols as f32 - 1.0)) / cols as f32).max(36.0);
    let row_h = 24.0;
    for (idx, &kind) in ShapeKind::ALL.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let r = UiRect::new(
            ix + col as f32 * (col_w + gap),
            y + row as f32 * row_h,
            col_w,
            21.0,
        );
        let label = if col_w < 68.0 {
            kind.short_label()
        } else {
            kind.label()
        };
        let resp = draw_text_button(
            ui,
            text,
            hits,
            input,
            &format!("inspector:shape_kind:{idx}"),
            r,
            label,
            None,
            if kind == active_kind {
                ButtonTone::Active
            } else {
                ButtonTone::Subtle
            },
            6.0,
            7,
        );
        if in_scroll && resp.clicked && kind != active_kind {
            mutate_shape(state, &clip_id, |s| s.kind = kind);
        }
    }
    let rows = ShapeKind::ALL.len().div_ceil(cols);
    y += rows as f32 * row_h + 6.0;
    ui.push_line([ix, y], [ix + iw, y], 1.0, theme::active_theme().border_subtle);
    y += 8.0;

    // Width & Height
    let eff_w = evaluate_clip_property_at(clip, "shape.width", local_t)
        .map(|v| v as f32)
        .unwrap_or(shape.width);
    let max_w = (state.manifest.width as f32).max(1920.0);
    let (nw, kfw, ny) = draw_shape_slider_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:shape_width",
        ix,
        y,
        iw,
        "Width",
        eff_w,
        4.0,
        max_w,
        " px",
        0,
        has_keyframe_at(clip, "shape.width", local_t),
    );
    y = ny;
    if let Some(v) = nw {
        mutate_shape(state, &clip_id, |s| s.width = v.round());
    }
    if kfw {
        toggle_num_kf(state, &clip_id, "shape.width", local_t, eff_w as f64);
    }

    let eff_h = evaluate_clip_property_at(clip, "shape.height", local_t)
        .map(|v| v as f32)
        .unwrap_or(shape.height);
    let max_h = (state.manifest.height as f32).max(1080.0);
    let (nh, kfh, ny) = draw_shape_slider_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:shape_height",
        ix,
        y,
        iw,
        "Height",
        eff_h,
        4.0,
        max_h,
        " px",
        0,
        has_keyframe_at(clip, "shape.height", local_t),
    );
    y = ny;
    if let Some(v) = nh {
        mutate_shape(state, &clip_id, |s| s.height = v.round());
    }
    if kfh {
        toggle_num_kf(state, &clip_id, "shape.height", local_t, eff_h as f64);
    }

    // Corner Radius & Rounding Strategy (only for polygon/rect kinds)
    if active_kind.supports_corner_rounding() {
        let max_r = (0.5 * eff_w.min(eff_h)).max(1.0);
        let eff_cr = evaluate_clip_property_at(clip, "shape.cornerRadius", local_t)
            .map(|v| (v as f32).clamp(0.0, max_r))
            .unwrap_or(shape.corner_radius.clamp(0.0, max_r));
        let (ncr, kfcr, ny) = draw_shape_slider_row(
            ui,
            text,
            hits,
            input,
            in_scroll,
            "inspector:shape_corner_radius",
            ix,
            y,
            iw,
            "Corner Radius",
            eff_cr,
            0.0,
            max_r,
            " px",
            0,
            has_keyframe_at(clip, "shape.cornerRadius", local_t),
        );
        y = ny;
        if let Some(v) = ncr {
            mutate_shape(state, &clip_id, |s| s.corner_radius = v.round());
        }
        if kfcr {
            toggle_num_kf(state, &clip_id, "shape.cornerRadius", local_t, eff_cr as f64);
        }

        let eff_rs = evaluate_clip_step_at(clip, "shape.roundingStrategy", local_t)
            .and_then(RoundingStrategy::from_wire)
            .unwrap_or(shape.rounding_strategy);
        text.draw_label(
            ui,
            UiRect::new(ix, y, (iw - kf_w - 6.0).max(40.0), 16.0),
            "Rounding",
            TextStyle::ui(10.5, theme::active_theme().text_secondary),
        );
        if draw_kf_btn(
            ui,
            text,
            hits,
            input,
            in_scroll,
            "inspector:shape_rounding:kf",
            UiRect::new(ix + iw - kf_w, y - 1.0, kf_w, 18.0),
            has_step_keyframe_at(clip, "shape.roundingStrategy", local_t),
        ) {
            toggle_stp_kf(
                state,
                &clip_id,
                "shape.roundingStrategy",
                local_t,
                eff_rs.wire(),
            );
        }
        let rs_gap = 4.0;
        let rs_w = ((iw - rs_gap * 2.0) / 3.0).max(36.0);
        for (idx, &strat) in RoundingStrategy::ALL.iter().enumerate() {
            let r = UiRect::new(ix + idx as f32 * (rs_w + rs_gap), y + 18.0, rs_w, 22.0);
            let resp = draw_text_button(
                ui,
                text,
                hits,
                input,
                &format!("inspector:shape_rounding:{idx}"),
                r,
                strat.label(),
                None,
                if strat == eff_rs {
                    ButtonTone::Active
                } else {
                    ButtonTone::Subtle
                },
                6.0,
                7,
            );
            if in_scroll && resp.clicked && strat != eff_rs {
                mutate_shape(state, &clip_id, |s| s.rounding_strategy = strat);
            }
        }
        y += 46.0;
    }

    // Dynamic kind-specific sliders (shown ONLY for the active ShapeKind!)
    match active_kind {
        ShapeKind::Star => {
            let eff_pts = evaluate_clip_property_at(clip, "shape.starPoints", local_t)
                .map(|v| v.round().clamp(3.0, 32.0) as f32)
                .unwrap_or(shape.star_points as f32);
            let (nv, kf, ny) = draw_shape_slider_row(
                ui,
                text,
                hits,
                input,
                in_scroll,
                "inspector:shape_star_points",
                ix,
                y,
                iw,
                "Star Points",
                eff_pts,
                3.0,
                32.0,
                "",
                0,
                has_keyframe_at(clip, "shape.starPoints", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_shape(state, &clip_id, |s| {
                    s.star_points = v.round().clamp(3.0, 64.0) as u32;
                });
            }
            if kf {
                toggle_num_kf(
                    state,
                    &clip_id,
                    "shape.starPoints",
                    local_t,
                    eff_pts.round() as f64,
                );
            }

            let eff_ir = evaluate_clip_property_at(clip, "shape.starInnerRadius", local_t)
                .map(|v| v as f32)
                .unwrap_or(shape.star_inner_radius_percent);
            let (nv, kf, ny) = draw_shape_slider_row(
                ui,
                text,
                hits,
                input,
                in_scroll,
                "inspector:shape_star_inner",
                ix,
                y,
                iw,
                "Inner Radius",
                eff_ir,
                5.0,
                95.0,
                "%",
                0,
                has_keyframe_at(clip, "shape.starInnerRadius", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_shape(state, &clip_id, |s| s.star_inner_radius_percent = v.round());
            }
            if kf {
                toggle_num_kf(
                    state,
                    &clip_id,
                    "shape.starInnerRadius",
                    local_t,
                    eff_ir as f64,
                );
            }
        }
        ShapeKind::Arrow => {
            let eff_sw = evaluate_clip_property_at(clip, "shape.arrowShaftWidth", local_t)
                .map(|v| v as f32)
                .unwrap_or(shape.arrow_shaft_width_percent);
            let (nv, kf, ny) = draw_shape_slider_row(
                ui,
                text,
                hits,
                input,
                in_scroll,
                "inspector:shape_arrow_shaft",
                ix,
                y,
                iw,
                "Shaft Width",
                eff_sw,
                5.0,
                95.0,
                "%",
                0,
                has_keyframe_at(clip, "shape.arrowShaftWidth", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_shape(state, &clip_id, |s| s.arrow_shaft_width_percent = v.round());
            }
            if kf {
                toggle_num_kf(
                    state,
                    &clip_id,
                    "shape.arrowShaftWidth",
                    local_t,
                    eff_sw as f64,
                );
            }

            let eff_hl = evaluate_clip_property_at(clip, "shape.arrowHeadLength", local_t)
                .map(|v| v as f32)
                .unwrap_or(shape.arrow_head_length_percent);
            let (nv, kf, ny) = draw_shape_slider_row(
                ui,
                text,
                hits,
                input,
                in_scroll,
                "inspector:shape_arrow_head",
                ix,
                y,
                iw,
                "Head Length",
                eff_hl,
                5.0,
                95.0,
                "%",
                0,
                has_keyframe_at(clip, "shape.arrowHeadLength", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_shape(state, &clip_id, |s| s.arrow_head_length_percent = v.round());
            }
            if kf {
                toggle_num_kf(
                    state,
                    &clip_id,
                    "shape.arrowHeadLength",
                    local_t,
                    eff_hl as f64,
                );
            }
        }
        ShapeKind::Cross => {
            let eff_arm = evaluate_clip_property_at(clip, "shape.crossArmThickness", local_t)
                .map(|v| v as f32)
                .unwrap_or(shape.cross_arm_thickness_percent);
            let (nv, kf, ny) = draw_shape_slider_row(
                ui,
                text,
                hits,
                input,
                in_scroll,
                "inspector:shape_cross_arm",
                ix,
                y,
                iw,
                "Arm Thickness",
                eff_arm,
                5.0,
                95.0,
                "%",
                0,
                has_keyframe_at(clip, "shape.crossArmThickness", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_shape(state, &clip_id, |s| s.cross_arm_thickness_percent = v.round());
            }
            if kf {
                toggle_num_kf(
                    state,
                    &clip_id,
                    "shape.crossArmThickness",
                    local_t,
                    eff_arm as f64,
                );
            }
        }
        ShapeKind::Ellipse => {
            let eff_ir = evaluate_clip_property_at(clip, "shape.ellipseInnerRadius", local_t)
                .map(|v| v as f32)
                .unwrap_or(shape.ellipse_inner_radius_percent);
            let (nv, kf, ny) = draw_shape_slider_row(
                ui,
                text,
                hits,
                input,
                in_scroll,
                "inspector:shape_ellipse_inner",
                ix,
                y,
                iw,
                "Inner Radius",
                eff_ir,
                0.0,
                99.0,
                "%",
                0,
                has_keyframe_at(clip, "shape.ellipseInnerRadius", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_shape(state, &clip_id, |s| {
                    s.ellipse_inner_radius_percent = v.round();
                });
            }
            if kf {
                toggle_num_kf(
                    state,
                    &clip_id,
                    "shape.ellipseInnerRadius",
                    local_t,
                    eff_ir as f64,
                );
            }

            let eff_comp = evaluate_clip_property_at(clip, "shape.ellipseCompletion", local_t)
                .map(|v| v as f32)
                .unwrap_or(shape.ellipse_completion_degrees);
            let (nv, kf, ny) = draw_shape_slider_row(
                ui,
                text,
                hits,
                input,
                in_scroll,
                "inspector:shape_ellipse_completion",
                ix,
                y,
                iw,
                "Completion",
                eff_comp,
                0.0,
                360.0,
                "°",
                0,
                has_keyframe_at(clip, "shape.ellipseCompletion", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_shape(state, &clip_id, |s| {
                    s.ellipse_completion_degrees = v.round();
                });
            }
            if kf {
                toggle_num_kf(
                    state,
                    &clip_id,
                    "shape.ellipseCompletion",
                    local_t,
                    eff_comp as f64,
                );
            }
        }
        _ => {}
    }

    y += 10.0;

    // =========================================================================
    // Card 2: Appearance (Fill, Outline, Shadow, Reset, Keyframe Diamonds)
    // =========================================================================
    let card2_top = y;
    ui.push_rounded_rect(
        UiRect::new(x, card2_top, w, 30.0),
        theme::active_theme().bg_card,
        theme::active_theme().radius_control,
        theme::active_theme().border_subtle,
        1.0,
    );
    draw_icon(
        ui,
        text,
        Icon::Palette,
        UiRect::new(ix, card2_top + 8.0, 14.0, 14.0),
        theme::active_theme().accent_hover,
    );
    text.draw_label(
        ui,
        UiRect::new(ix + 20.0, card2_top, (iw - 50.0).max(40.0), 30.0),
        "Appearance",
        TextStyle::ui_bold(11.0, theme::active_theme().text_primary),
    );
    let reset_app = draw_icon_button(
        ui,
        text,
        hits,
        input,
        "inspector:shape_appearance_reset",
        UiRect::new(x + w - 28.0, card2_top + 5.0, 20.0, 20.0),
        Icon::Reset,
        ButtonTone::Subtle,
        7,
    );
    if in_scroll && reset_app.clicked {
        mutate_shape(state, &clip_id, |s| s.reset_appearance());
    }
    y = card2_top + 36.0;

    // Fill toggle + color
    let fill_on = shape.fill.is_some();
    let (toggle_fill, ny) = draw_toggle_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:shape_fill_toggle",
        ix,
        y,
        iw,
        "Fill",
        fill_on,
    );
    y = ny;
    if toggle_fill {
        mutate_shape(state, &clip_id, |s| {
            if s.fill.is_some() {
                s.fill = None;
            } else {
                s.fill = Some(DEFAULT_SHAPE_FILL.to_string());
            }
        });
    }
    if let Some(fill_hex) = &shape.fill {
        let base_fill = parse_hex_rgba(fill_hex, [0.208, 0.518, 0.894, 1.0]);
        let eff_fill = evaluate_clip_color_at(clip, "shape.fill", local_t).unwrap_or(base_fill);
        let (picked, kfc, ny) = draw_shape_color_row(
            ui,
            text,
            hits,
            input,
            in_scroll,
            "inspector:shape_fill_color",
            ix,
            y,
            iw,
            "Fill Color",
            eff_fill,
            has_color_keyframe_at(clip, "shape.fill", local_t),
        );
        y = ny;
        if let Some(c) = picked {
            mutate_shape(state, &clip_id, |s| s.fill = Some(rgba_to_hex(c)));
        }
        if kfc {
            toggle_col_kf(state, &clip_id, "shape.fill", local_t, eff_fill);
        }
    }

    ui.push_line([ix, y], [ix + iw, y], 1.0, theme::active_theme().border_subtle);
    y += 8.0;

    // Outline (Stroke) toggle + color + width
    let stroke_on = shape.stroke.is_some();
    let (toggle_stroke, ny) = draw_toggle_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:shape_stroke_toggle",
        ix,
        y,
        iw,
        "Outline",
        stroke_on,
    );
    y = ny;
    if toggle_stroke {
        mutate_shape(state, &clip_id, |s| {
            if s.stroke.is_some() {
                s.stroke = None;
            } else {
                s.stroke = Some(ShapeStroke::new(
                    DEFAULT_SHAPE_STROKE_COLOR,
                    DEFAULT_SHAPE_STROKE_WIDTH,
                ));
            }
        });
    }
    if let Some(stroke) = &shape.stroke {
        let base_sc = parse_hex_rgba(&stroke.color, [1.0, 1.0, 1.0, 1.0]);
        let eff_sc =
            evaluate_clip_color_at(clip, "shape.strokeColor", local_t).unwrap_or(base_sc);
        let (picked, kfc, ny) = draw_shape_color_row(
            ui,
            text,
            hits,
            input,
            in_scroll,
            "inspector:shape_stroke_color",
            ix,
            y,
            iw,
            "Outline Color",
            eff_sc,
            has_color_keyframe_at(clip, "shape.strokeColor", local_t),
        );
        y = ny;
        if let Some(c) = picked {
            mutate_shape(state, &clip_id, |s| {
                if let Some(st) = s.stroke.as_mut() {
                    st.color = rgba_to_hex(c);
                }
            });
        }
        if kfc {
            toggle_col_kf(state, &clip_id, "shape.strokeColor", local_t, eff_sc);
        }

        let eff_sw = evaluate_clip_property_at(clip, "shape.strokeWidth", local_t)
            .map(|v| v as f32)
            .unwrap_or(stroke.width);
        let (nv, kf, ny) = draw_shape_slider_row(
            ui,
            text,
            hits,
            input,
            in_scroll,
            "inspector:shape_stroke_width",
            ix,
            y,
            iw,
            "Outline Width",
            eff_sw,
            0.0,
            64.0,
            " px",
            1,
            has_keyframe_at(clip, "shape.strokeWidth", local_t),
        );
        y = ny;
        if let Some(v) = nv {
            mutate_shape(state, &clip_id, |s| {
                if let Some(st) = s.stroke.as_mut() {
                    st.width = (v * 2.0).round() * 0.5;
                }
            });
        }
        if kf {
            toggle_num_kf(state, &clip_id, "shape.strokeWidth", local_t, eff_sw as f64);
        }
    }

    ui.push_line([ix, y], [ix + iw, y], 1.0, theme::active_theme().border_subtle);
    y += 8.0;

    // Drop Shadow toggle + color + distance + direction + width + blur
    let shadow_on = shape.shadow.is_some();
    let (toggle_shadow, ny) = draw_toggle_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        "inspector:shape_shadow_toggle",
        ix,
        y,
        iw,
        "Shadow",
        shadow_on,
    );
    y = ny;
    if toggle_shadow {
        mutate_shape(state, &clip_id, |s| {
            if s.shadow.is_some() {
                s.shadow = None;
            } else {
                s.shadow = Some(ShapeShadow::default_enabled());
            }
        });
    }
    if let Some(shadow) = &shape.shadow {
        let base_shc = parse_hex_rgba(&shadow.color, [0.0, 0.0, 0.0, 0.65]);
        let eff_shc =
            evaluate_clip_color_at(clip, "shape.shadow.color", local_t).unwrap_or(base_shc);
        let (picked, kfc, ny) = draw_shape_color_row(
            ui,
            text,
            hits,
            input,
            in_scroll,
            "inspector:shape_shadow_color",
            ix,
            y,
            iw,
            "Shadow Color",
            eff_shc,
            has_color_keyframe_at(clip, "shape.shadow.color", local_t),
        );
        y = ny;
        if let Some(c) = picked {
            mutate_shape(state, &clip_id, |s| {
                if let Some(sh) = s.shadow.as_mut() {
                    sh.color = rgba_to_hex(c);
                }
            });
        }
        if kfc {
            toggle_col_kf(state, &clip_id, "shape.shadow.color", local_t, eff_shc);
        }

        let eff_dist = evaluate_clip_property_at(clip, "shape.shadow.distance", local_t)
            .map(|v| v as f32)
            .unwrap_or(shadow.distance);
        let (nv, kf, ny) = draw_shape_slider_row(
            ui,
            text,
            hits,
            input,
            in_scroll,
            "inspector:shape_shadow_distance",
            ix,
            y,
            iw,
            "Distance",
            eff_dist,
            0.0,
            200.0,
            " px",
            0,
            has_keyframe_at(clip, "shape.shadow.distance", local_t),
        );
        y = ny;
        if let Some(v) = nv {
            mutate_shape(state, &clip_id, |s| {
                if let Some(sh) = s.shadow.as_mut() {
                    sh.distance = v.round();
                }
            });
        }
        if kf {
            toggle_num_kf(
                state,
                &clip_id,
                "shape.shadow.distance",
                local_t,
                eff_dist as f64,
            );
        }

        let eff_dir = evaluate_clip_property_at(clip, "shape.shadow.direction", local_t)
            .map(|v| v as f32)
            .unwrap_or(shadow.direction_degrees);
        let (nv, kf, ny) = draw_shape_slider_row(
            ui,
            text,
            hits,
            input,
            in_scroll,
            "inspector:shape_shadow_direction",
            ix,
            y,
            iw,
            "Direction",
            eff_dir,
            0.0,
            360.0,
            "°",
            0,
            has_keyframe_at(clip, "shape.shadow.direction", local_t),
        );
        y = ny;
        if let Some(v) = nv {
            mutate_shape(state, &clip_id, |s| {
                if let Some(sh) = s.shadow.as_mut() {
                    sh.direction_degrees = v.round();
                }
            });
        }
        if kf {
            toggle_num_kf(
                state,
                &clip_id,
                "shape.shadow.direction",
                local_t,
                eff_dir as f64,
            );
        }

        let eff_w = evaluate_clip_property_at(clip, "shape.shadow.width", local_t)
            .map(|v| v as f32)
            .unwrap_or(shadow.width);
        let (nv, kf, ny) = draw_shape_slider_row(
            ui,
            text,
            hits,
            input,
            in_scroll,
            "inspector:shape_shadow_width",
            ix,
            y,
            iw,
            "Spread",
            eff_w,
            0.0,
            80.0,
            " px",
            0,
            has_keyframe_at(clip, "shape.shadow.width", local_t),
        );
        y = ny;
        if let Some(v) = nv {
            mutate_shape(state, &clip_id, |s| {
                if let Some(sh) = s.shadow.as_mut() {
                    sh.width = v.round();
                }
            });
        }
        if kf {
            toggle_num_kf(
                state,
                &clip_id,
                "shape.shadow.width",
                local_t,
                eff_w as f64,
            );
        }

        let eff_blur = evaluate_clip_property_at(clip, "shape.shadow.blur", local_t)
            .map(|v| v as f32)
            .unwrap_or(shadow.blur);
        let (nv, kf, ny) = draw_shape_slider_row(
            ui,
            text,
            hits,
            input,
            in_scroll,
            "inspector:shape_shadow_blur",
            ix,
            y,
            iw,
            "Blur",
            eff_blur,
            0.0,
            100.0,
            " px",
            0,
            has_keyframe_at(clip, "shape.shadow.blur", local_t),
        );
        y = ny;
        if let Some(v) = nv {
            mutate_shape(state, &clip_id, |s| {
                if let Some(sh) = s.shadow.as_mut() {
                    sh.blur = v.round();
                }
            });
        }
        if kf {
            toggle_num_kf(
                state,
                &clip_id,
                "shape.shadow.blur",
                local_t,
                eff_blur as f64,
            );
        }
    }

    y + 8.0
}
