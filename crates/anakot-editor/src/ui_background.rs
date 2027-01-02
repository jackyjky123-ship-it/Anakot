//! Inspector card for procedural `StripType::Background` (and legacy `StripType::Color`)
//! clips: generator Type selector across all 10 Shrimply generators, per-generator parameter
//! sliders/toggles/color pickers, linked-axis vector lock controls, keyframe diamonds, and
//! Reset to generator defaults.

use crate::state::EditorState;
use anakot_core::{
    evaluate_clip_color_at, evaluate_clip_property_at, evaluate_clip_step_at,
    has_color_keyframe_at, has_keyframe_at, has_step_keyframe_at, toggle_color_keyframe,
    toggle_property_keyframe, toggle_step_keyframe, BackgroundGenerator, BackgroundGeneratorKind,
    BackgroundStripData, Clip, EasingType, GradientMode, GridLineStyle, NoiseColorMode,
    NoiseDistribution, PerlinMode, RainbowMode, TestPatternKind, VoronoiMode,
};
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme;
use anakot_ui::{
    draw_icon, draw_icon_button, draw_slider, draw_text_button, ButtonTone, HitMap, Icon,
    InputState, TextAlign, TextRenderer, TextStyle,
};

const BG_COLOR_SWATCHES: &[[f32; 4]] = &[
    [0.067, 0.067, 0.106, 1.0], // Crust #11111b
    [0.118, 0.118, 0.180, 1.0], // Base #1e1e2e
    [0.208, 0.518, 0.894, 1.0], // Blue #3584e4
    [0.796, 0.651, 0.969, 1.0], // Mauve #cba6f7
    [0.651, 0.890, 0.631, 1.0], // Green #a6e3a1
    [0.980, 0.702, 0.529, 1.0], // Peach #fab387
    [0.953, 0.545, 0.659, 1.0], // Red #f38ba8
    [0.961, 0.961, 0.969, 1.0], // White #f5f5f7
];

fn mutate_bg<F>(state: &mut EditorState, clip_id: &str, f: F)
where
    F: FnOnce(&mut BackgroundStripData),
{
    let mut next = state.manifest.clone();
    if let Some(c) = next.clips.iter_mut().find(|c| c.id == clip_id) {
        let bg = c
            .background
            .get_or_insert_with(BackgroundStripData::default);
        f(bg);
        bg.sanitize();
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
fn draw_bg_slider_row(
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
    kf_active: bool,
) -> (Option<f32>, bool, f32) {
    let kf_w = 20.0;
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
fn draw_bg_color_row(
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
    let sw_count = BG_COLOR_SWATCHES.len() as f32;
    let sw_w = ((w - sw_gap * (sw_count - 1.0)) / sw_count).clamp(14.0, 26.0);
    let sw_y = y + 21.0;
    for (i, &sw) in BG_COLOR_SWATCHES.iter().enumerate() {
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
fn draw_bg_mode_row<T: Copy + PartialEq>(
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
    kf_active: bool,
) -> (Option<T>, bool, f32) {
    let kf_w = 20.0;
    text.draw_label(
        ui,
        UiRect::new(x, y, (w - kf_w - 6.0).max(40.0), 16.0),
        label,
        TextStyle::ui(10.5, theme::active_theme().text_secondary),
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
            10.5,
            7,
        );
        if in_scroll && resp.clicked && val != current {
            picked = Some(val);
        }
    }
    (picked, kf_clicked, y + 46.0)
}

#[allow(clippy::too_many_arguments)]
fn draw_bg_linked_vec2_row(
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
    val: [f32; 2],
    linked: bool,
    min: f32,
    max: f32,
    suffix: &str,
    kf_x_active: bool,
    kf_y_active: bool,
) -> (Option<[f32; 2]>, bool, bool, bool, f32) {
    let lock_w = 22.0;
    text.draw_label(
        ui,
        UiRect::new(x, y, (w - lock_w - 6.0).max(40.0), 18.0),
        label,
        TextStyle::ui_bold(10.5, theme::active_theme().text_primary),
    );
    let lock_resp = draw_icon_button(
        ui,
        text,
        hits,
        input,
        &format!("{id}:link"),
        UiRect::new(x + w - lock_w, y, lock_w, 18.0),
        Icon::Link,
        if linked {
            ButtonTone::Active
        } else {
            ButtonTone::Subtle
        },
        7,
    );
    let toggle_link = in_scroll && lock_resp.clicked;
    let mut cur_y = y + 20.0;

    let (nx, kfx, y1) = draw_bg_slider_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        &format!("{id}:x"),
        x,
        cur_y,
        w,
        if linked { "X / Y" } else { "X" },
        val[0],
        min,
        max,
        suffix,
        kf_x_active,
    );
    cur_y = y1;

    if linked {
        let next_v = nx.map(|vx| [vx, vx]);
        return (next_v, toggle_link, kfx, false, cur_y);
    }

    let (ny, kfy, y2) = draw_bg_slider_row(
        ui,
        text,
        hits,
        input,
        in_scroll,
        &format!("{id}:y"),
        x,
        cur_y,
        w,
        "Y",
        val[1],
        min,
        max,
        suffix,
        kf_y_active,
    );
    let next_v = match (nx, ny) {
        (Some(vx), Some(vy)) => Some([vx, vy]),
        (Some(vx), None) => Some([vx, val[1]]),
        (None, Some(vy)) => Some([val[0], vy]),
        (None, None) => None,
    };
    (next_v, toggle_link, kfx, kfy, y2)
}

#[allow(clippy::too_many_arguments)]
fn draw_bg_seed_row(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
    in_scroll: bool,
    id: &str,
    x: f32,
    y: f32,
    w: f32,
    seed: i32,
    kf_active: bool,
) -> (Option<i32>, bool, f32) {
    let kf_w = 20.0;
    let btn_w = 24.0;
    let val_w = 48.0;
    text.draw_label(
        ui,
        UiRect::new(x, y, (w - btn_w * 2.0 - val_w - kf_w - 14.0).max(36.0), 22.0),
        "Seed",
        TextStyle::ui(10.5, theme::active_theme().text_secondary),
    );
    let mut rx = x + w - kf_w;
    let kf_clicked = draw_kf_btn(
        ui,
        text,
        hits,
        input,
        in_scroll,
        &format!("{id}:kf"),
        UiRect::new(rx, y + 2.0, kf_w, 18.0),
        kf_active,
    );
    rx -= btn_w + 4.0;
    let plus = draw_text_button(
        ui,
        text,
        hits,
        input,
        &format!("{id}:plus"),
        UiRect::new(rx, y, btn_w, 22.0),
        "+",
        None,
        ButtonTone::Subtle,
        11.0,
        7,
    );
    rx -= val_w + 4.0;
    let val_r = UiRect::new(rx, y, val_w, 22.0);
    ui.push_rounded_rect(val_r, theme::active_theme().bg_input, 5.0, theme::active_theme().border_subtle, 1.0);
    text.draw_label(
        ui,
        val_r,
        &format!("{seed}"),
        TextStyle::mono(10.5, theme::active_theme().text_primary).with_align(TextAlign::Center),
    );
    rx -= btn_w + 4.0;
    let minus = draw_text_button(
        ui,
        text,
        hits,
        input,
        &format!("{id}:minus"),
        UiRect::new(rx, y, btn_w, 22.0),
        "-",
        None,
        ButtonTone::Subtle,
        11.0,
        7,
    );
    let next_seed = if in_scroll && plus.clicked {
        Some(seed.saturating_add(1))
    } else if in_scroll && minus.clicked {
        Some(seed.saturating_sub(1))
    } else {
        None
    };
    (next_seed, kf_clicked, y + 28.0)
}

/// Render the procedural Background Generator card at the top of the Visual tab.
#[allow(clippy::too_many_arguments)]
pub fn render_background_card(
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
    let card_top = y;
    let ix = x + 10.0;
    let iw = (w - 20.0).max(60.0);
    let in_scroll = scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1]);

    let bg = clip.background.clone().unwrap_or_default();
    let active_kind = bg.generator.kind();

    // Reserve backdrop rect after measuring content? Since `UiBatchRenderer` draws in
    // submission order, draw a crisp card frame header + subtle divider cleanly.
    let hdr_r = UiRect::new(x, card_top, w, 30.0);
    ui.push_rounded_rect(hdr_r, theme::active_theme().bg_card, theme::active_theme().radius_control, theme::active_theme().border_subtle, 1.0);
    draw_icon(
        ui,
        text,
        Icon::Wallpaper,
        UiRect::new(ix, card_top + 8.0, 14.0, 14.0),
        theme::active_theme().accent_hover,
    );
    text.draw_label(
        ui,
        UiRect::new(ix + 20.0, card_top, (iw - 50.0).max(40.0), 30.0),
        &format!("Background · {}", active_kind.label()),
        TextStyle::ui_bold(11.0, theme::active_theme().text_primary),
    );
    let reset_resp = draw_icon_button(
        ui,
        text,
        hits,
        input,
        "inspector:bg_reset",
        UiRect::new(x + w - 28.0, card_top + 5.0, 20.0, 20.0),
        Icon::Reset,
        ButtonTone::Subtle,
        7,
    );
    if in_scroll && reset_resp.clicked {
        mutate_bg(state, &clip.id, |b| {
            b.generator = active_kind.default_generator();
        });
    }
    y = card_top + 36.0;

    // 2-column Generator Type selector (all 10 Shrimply generators).
    text.draw_label(
        ui,
        UiRect::new(ix, y, iw, 16.0),
        "Generator Type",
        TextStyle::ui(10.0, theme::active_theme().text_muted),
    );
    y += 18.0;
    let col_gap = 4.0;
    let col_w = ((iw - col_gap) * 0.5).max(40.0);
    for (idx, &kind) in BackgroundGeneratorKind::ALL.iter().enumerate() {
        let col = idx % 2;
        let row = idx / 2;
        let r = UiRect::new(
            ix + col as f32 * (col_w + col_gap),
            y + row as f32 * 24.0,
            col_w,
            21.0,
        );
        let resp = draw_text_button(
            ui,
            text,
            hits,
            input,
            &format!("inspector:bg_kind:{idx}"),
            r,
            kind.label(),
            None,
            if kind == active_kind {
                ButtonTone::Active
            } else {
                ButtonTone::Subtle
            },
            10.0,
            7,
        );
        if in_scroll && resp.clicked && kind != active_kind {
            mutate_bg(state, &clip.id, |b| {
                b.generator = kind.default_generator();
            });
            return y + 5.0 * 24.0 + 8.0;
        }
    }
    y += 5.0 * 24.0 + 6.0;
    ui.push_line([ix, y], [ix + iw, y], 1.0, theme::active_theme().border_subtle);
    y += 8.0;

    // Per-generator controls (with live keyframe evaluation + toggles).
    let clip_id = clip.id.clone();
    match bg.generator {
        BackgroundGenerator::SolidColor(g) => {
            let eff = evaluate_clip_color_at(clip, "bg.color", local_t).unwrap_or(g.color);
            let (picked, kfc, ny) = draw_bg_color_row(
                ui,
                text,
                hits,
                input,
                in_scroll,
                "inspector:bg_solid_col",
                ix,
                y,
                iw,
                "Color",
                eff,
                has_color_keyframe_at(clip, "bg.color", local_t),
            );
            y = ny;
            if let Some(c) = picked {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::SolidColor(s) = &mut b.generator {
                        s.color = c;
                    }
                });
            }
            if kfc {
                toggle_col_kf(state, &clip_id, "bg.color", local_t, eff);
            }
        }
        BackgroundGenerator::ColorGradient(g) => {
            let eff_mode = evaluate_clip_step_at(clip, "bg.mode", local_t)
                .and_then(GradientMode::from_wire)
                .unwrap_or(g.mode);
            let (m_pick, m_kf, ny) = draw_bg_mode_row(
                ui,
                text,
                hits,
                input,
                in_scroll,
                "inspector:bg_grad_mode",
                ix,
                y,
                iw,
                "Mode",
                &[
                    (GradientMode::Solid, "Solid"),
                    (GradientMode::Linear, "Linear"),
                    (GradientMode::Radial, "Radial"),
                    (GradientMode::Conic, "Conic"),
                ],
                eff_mode,
                has_step_keyframe_at(clip, "bg.mode", local_t),
            );
            y = ny;
            if let Some(m) = m_pick {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::ColorGradient(x) = &mut b.generator {
                        x.mode = m;
                    }
                });
            }
            if m_kf {
                toggle_stp_kf(state, &clip_id, "bg.mode", local_t, eff_mode.wire());
            }

            let c1 = evaluate_clip_color_at(clip, "bg.colorStart", local_t).unwrap_or(g.color_start);
            let (p1, k1, ny) = draw_bg_color_row(
                ui, text, hits, input, in_scroll, "inspector:bg_grad_c1", ix, y, iw,
                "Start Color", c1, has_color_keyframe_at(clip, "bg.colorStart", local_t),
            );
            y = ny;
            if let Some(c) = p1 {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::ColorGradient(x) = &mut b.generator {
                        x.color_start = c;
                    }
                });
            }
            if k1 {
                toggle_col_kf(state, &clip_id, "bg.colorStart", local_t, c1);
            }

            let c2 = evaluate_clip_color_at(clip, "bg.colorEnd", local_t).unwrap_or(g.color_end);
            let (p2, k2, ny) = draw_bg_color_row(
                ui, text, hits, input, in_scroll, "inspector:bg_grad_c2", ix, y, iw,
                "End Color", c2, has_color_keyframe_at(clip, "bg.colorEnd", local_t),
            );
            y = ny;
            if let Some(c) = p2 {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::ColorGradient(x) = &mut b.generator {
                        x.color_end = c;
                    }
                });
            }
            if k2 {
                toggle_col_kf(state, &clip_id, "bg.colorEnd", local_t, c2);
            }

            let ang = evaluate_clip_property_at(clip, "bg.angle", local_t)
                .map(|v| v as f32)
                .unwrap_or(g.angle);
            let (nv, kf, ny) = draw_bg_slider_row(
                ui, text, hits, input, in_scroll, "inspector:bg_grad_ang", ix, y, iw,
                "Angle", ang, -180.0, 180.0, "°", has_keyframe_at(clip, "bg.angle", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::ColorGradient(x) = &mut b.generator {
                        x.angle = v;
                    }
                });
            }
            if kf {
                toggle_num_kf(state, &clip_id, "bg.angle", local_t, ang as f64);
            }

            let sc = evaluate_clip_property_at(clip, "bg.scale", local_t)
                .map(|v| v as f32)
                .unwrap_or(g.scale);
            let (nv, kf, ny) = draw_bg_slider_row(
                ui, text, hits, input, in_scroll, "inspector:bg_grad_sc", ix, y, iw,
                "Scale", sc, 0.1, 6.0, "x", has_keyframe_at(clip, "bg.scale", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::ColorGradient(x) = &mut b.generator {
                        x.scale = v;
                    }
                });
            }
            if kf {
                toggle_num_kf(state, &clip_id, "bg.scale", local_t, sc as f64);
            }

            let curve = evaluate_clip_property_at(clip, "bg.curve", local_t)
                .map(|v| v as f32)
                .unwrap_or(g.curve);
            let (nv, kf, ny) = draw_bg_slider_row(
                ui, text, hits, input, in_scroll, "inspector:bg_grad_curve", ix, y, iw,
                "Curve", curve, 0.2, 4.0, "", has_keyframe_at(clip, "bg.curve", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::ColorGradient(x) = &mut b.generator {
                        x.curve = v;
                    }
                });
            }
            if kf {
                toggle_num_kf(state, &clip_id, "bg.curve", local_t, curve as f64);
            }

            let cyc = evaluate_clip_property_at(clip, "bg.cyclePosition", local_t)
                .map(|v| v as f32)
                .unwrap_or(g.cycle_position);
            let (nv, kf, ny) = draw_bg_slider_row(
                ui, text, hits, input, in_scroll, "inspector:bg_grad_cyc", ix, y, iw,
                "Cycle", cyc, 0.0, 1.0, "", has_keyframe_at(clip, "bg.cyclePosition", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::ColorGradient(x) = &mut b.generator {
                        x.cycle_position = v;
                    }
                });
            }
            if kf {
                toggle_num_kf(state, &clip_id, "bg.cyclePosition", local_t, cyc as f64);
            }
        }
        BackgroundGenerator::Grid(g) => {
            let bgc = evaluate_clip_color_at(clip, "bg.backgroundColor", local_t)
                .unwrap_or(g.background_color);
            let (p, k, ny) = draw_bg_color_row(
                ui, text, hits, input, in_scroll, "inspector:bg_grid_bg", ix, y, iw,
                "Background", bgc, has_color_keyframe_at(clip, "bg.backgroundColor", local_t),
            );
            y = ny;
            if let Some(c) = p {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Grid(x) = &mut b.generator {
                        x.background_color = c;
                    }
                });
            }
            if k {
                toggle_col_kf(state, &clip_id, "bg.backgroundColor", local_t, bgc);
            }

            let hc = evaluate_clip_color_at(clip, "bg.horizontalColor", local_t)
                .unwrap_or(g.horizontal_color);
            let (p, k, ny) = draw_bg_color_row(
                ui, text, hits, input, in_scroll, "inspector:bg_grid_hc", ix, y, iw,
                "Horizontal Lines", hc, has_color_keyframe_at(clip, "bg.horizontalColor", local_t),
            );
            y = ny;
            if let Some(c) = p {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Grid(x) = &mut b.generator {
                        x.horizontal_color = c;
                    }
                });
            }
            if k {
                toggle_col_kf(state, &clip_id, "bg.horizontalColor", local_t, hc);
            }

            let vc = evaluate_clip_color_at(clip, "bg.verticalColor", local_t)
                .unwrap_or(g.vertical_color);
            let (p, k, ny) = draw_bg_color_row(
                ui, text, hits, input, in_scroll, "inspector:bg_grid_vc", ix, y, iw,
                "Vertical Lines", vc, has_color_keyframe_at(clip, "bg.verticalColor", local_t),
            );
            y = ny;
            if let Some(c) = p {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Grid(x) = &mut b.generator {
                        x.vertical_color = c;
                    }
                });
            }
            if k {
                toggle_col_kf(state, &clip_id, "bg.verticalColor", local_t, vc);
            }

            let sp = [
                evaluate_clip_property_at(clip, "bg.spacing.x", local_t)
                    .map(|v| v as f32)
                    .unwrap_or(g.spacing[0]),
                evaluate_clip_property_at(clip, "bg.spacing.y", local_t)
                    .map(|v| v as f32)
                    .unwrap_or(g.spacing[1]),
            ];
            let (nv, tlink, kfx, kfy, ny) = draw_bg_linked_vec2_row(
                ui, text, hits, input, in_scroll, "inspector:bg_grid_sp", ix, y, iw,
                "Spacing", sp, g.spacing_linked, 8.0, 256.0, "px",
                has_keyframe_at(clip, "bg.spacing.x", local_t),
                has_keyframe_at(clip, "bg.spacing.y", local_t),
            );
            y = ny;
            if tlink {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Grid(x) = &mut b.generator {
                        x.spacing_linked = !x.spacing_linked;
                    }
                });
            }
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Grid(x) = &mut b.generator {
                        x.spacing = v;
                    }
                });
            }
            if kfx {
                toggle_num_kf(state, &clip_id, "bg.spacing.x", local_t, sp[0] as f64);
            }
            if kfy {
                toggle_num_kf(state, &clip_id, "bg.spacing.y", local_t, sp[1] as f64);
            }

            let lw = [
                evaluate_clip_property_at(clip, "bg.lineWidth.x", local_t)
                    .map(|v| v as f32)
                    .unwrap_or(g.line_width[0]),
                evaluate_clip_property_at(clip, "bg.lineWidth.y", local_t)
                    .map(|v| v as f32)
                    .unwrap_or(g.line_width[1]),
            ];
            let (nv, tlink, kfx, kfy, ny) = draw_bg_linked_vec2_row(
                ui, text, hits, input, in_scroll, "inspector:bg_grid_lw", ix, y, iw,
                "Line Width", lw, g.line_width_linked, 0.0, 24.0, "px",
                has_keyframe_at(clip, "bg.lineWidth.x", local_t),
                has_keyframe_at(clip, "bg.lineWidth.y", local_t),
            );
            y = ny;
            if tlink {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Grid(x) = &mut b.generator {
                        x.line_width_linked = !x.line_width_linked;
                    }
                });
            }
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Grid(x) = &mut b.generator {
                        x.line_width = v;
                    }
                });
            }
            if kfx {
                toggle_num_kf(state, &clip_id, "bg.lineWidth.x", local_t, lw[0] as f64);
            }
            if kfy {
                toggle_num_kf(state, &clip_id, "bg.lineWidth.y", local_t, lw[1] as f64);
            }

            let ls = evaluate_clip_step_at(clip, "bg.lineStyle", local_t)
                .and_then(GridLineStyle::from_wire)
                .unwrap_or(g.line_style);
            let (mp, mkf, ny) = draw_bg_mode_row(
                ui, text, hits, input, in_scroll, "inspector:bg_grid_ls", ix, y, iw,
                "Line Style",
                &[
                    (GridLineStyle::Solid, "Solid"),
                    (GridLineStyle::Dashed, "Dashed"),
                    (GridLineStyle::Dotted, "Dotted"),
                ],
                ls,
                has_step_keyframe_at(clip, "bg.lineStyle", local_t),
            );
            y = ny;
            if let Some(m) = mp {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Grid(x) = &mut b.generator {
                        x.line_style = m;
                    }
                });
            }
            if mkf {
                toggle_stp_kf(state, &clip_id, "bg.lineStyle", local_t, ls.wire());
            }

            let rot = evaluate_clip_property_at(clip, "bg.rotation", local_t)
                .map(|v| v as f32)
                .unwrap_or(g.rotation);
            let (nv, kf, ny) = draw_bg_slider_row(
                ui, text, hits, input, in_scroll, "inspector:bg_grid_rot", ix, y, iw,
                "Rotation", rot, -180.0, 180.0, "°", has_keyframe_at(clip, "bg.rotation", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Grid(x) = &mut b.generator {
                        x.rotation = v;
                    }
                });
            }
            if kf {
                toggle_num_kf(state, &clip_id, "bg.rotation", local_t, rot as f64);
            }

            let (ns, skf, ny) = draw_bg_seed_row(
                ui, text, hits, input, in_scroll, "inspector:bg_grid_seed", ix, y, iw,
                g.seed, has_step_keyframe_at(clip, "bg.seed", local_t),
            );
            y = ny;
            if let Some(s) = ns {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Grid(x) = &mut b.generator {
                        x.seed = s;
                    }
                });
            }
            if skf {
                toggle_stp_kf(state, &clip_id, "bg.seed", local_t, &g.seed.to_string());
            }
        }
        BackgroundGenerator::WhiteNoise(g) => {
            let dist = evaluate_clip_step_at(clip, "bg.distribution", local_t)
                .and_then(NoiseDistribution::from_wire)
                .unwrap_or(g.distribution);
            let (mp, mkf, ny) = draw_bg_mode_row(
                ui, text, hits, input, in_scroll, "inspector:bg_wn_dist", ix, y, iw,
                "Distribution",
                &[
                    (NoiseDistribution::Uniform, "Uniform"),
                    (NoiseDistribution::Gaussian, "Gaussian"),
                ],
                dist,
                has_step_keyframe_at(clip, "bg.distribution", local_t),
            );
            y = ny;
            if let Some(m) = mp {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::WhiteNoise(x) = &mut b.generator {
                        x.distribution = m;
                    }
                });
            }
            if mkf {
                toggle_stp_kf(state, &clip_id, "bg.distribution", local_t, dist.wire());
            }

            let cm = evaluate_clip_step_at(clip, "bg.colorMode", local_t)
                .and_then(NoiseColorMode::from_wire)
                .unwrap_or(g.color_mode);
            let (mp, mkf, ny) = draw_bg_mode_row(
                ui, text, hits, input, in_scroll, "inspector:bg_wn_cm", ix, y, iw,
                "Color Mode",
                &[
                    (NoiseColorMode::Grayscale, "Gray"),
                    (NoiseColorMode::Rgb, "RGB"),
                    (NoiseColorMode::TwoColor, "2-Color"),
                ],
                cm,
                has_step_keyframe_at(clip, "bg.colorMode", local_t),
            );
            y = ny;
            if let Some(m) = mp {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::WhiteNoise(x) = &mut b.generator {
                        x.color_mode = m;
                    }
                });
            }
            if mkf {
                toggle_stp_kf(state, &clip_id, "bg.colorMode", local_t, cm.wire());
            }

            let ps = [
                evaluate_clip_property_at(clip, "bg.pixelSize.x", local_t)
                    .map(|v| v as f32)
                    .unwrap_or(g.pixel_size[0]),
                evaluate_clip_property_at(clip, "bg.pixelSize.y", local_t)
                    .map(|v| v as f32)
                    .unwrap_or(g.pixel_size[1]),
            ];
            let (nv, tlink, kfx, kfy, ny) = draw_bg_linked_vec2_row(
                ui, text, hits, input, in_scroll, "inspector:bg_wn_ps", ix, y, iw,
                "Pixel Size", ps, g.pixel_size_linked, 1.0, 64.0, "px",
                has_keyframe_at(clip, "bg.pixelSize.x", local_t),
                has_keyframe_at(clip, "bg.pixelSize.y", local_t),
            );
            y = ny;
            if tlink {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::WhiteNoise(x) = &mut b.generator {
                        x.pixel_size_linked = !x.pixel_size_linked;
                    }
                });
            }
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::WhiteNoise(x) = &mut b.generator {
                        x.pixel_size = v;
                    }
                });
            }
            if kfx {
                toggle_num_kf(state, &clip_id, "bg.pixelSize.x", local_t, ps[0] as f64);
            }
            if kfy {
                toggle_num_kf(state, &clip_id, "bg.pixelSize.y", local_t, ps[1] as f64);
            }

            let con = evaluate_clip_property_at(clip, "bg.contrast", local_t)
                .map(|v| v as f32)
                .unwrap_or(g.contrast);
            let (nv, kf, ny) = draw_bg_slider_row(
                ui, text, hits, input, in_scroll, "inspector:bg_wn_con", ix, y, iw,
                "Contrast", con, 0.0, 3.0, "x", has_keyframe_at(clip, "bg.contrast", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::WhiteNoise(x) = &mut b.generator {
                        x.contrast = v;
                    }
                });
            }
            if kf {
                toggle_num_kf(state, &clip_id, "bg.contrast", local_t, con as f64);
            }

            let (ns, skf, ny) = draw_bg_seed_row(
                ui, text, hits, input, in_scroll, "inspector:bg_wn_seed", ix, y, iw,
                g.seed, has_step_keyframe_at(clip, "bg.seed", local_t),
            );
            y = ny;
            if let Some(s) = ns {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::WhiteNoise(x) = &mut b.generator {
                        x.seed = s;
                    }
                });
            }
            if skf {
                toggle_stp_kf(state, &clip_id, "bg.seed", local_t, &g.seed.to_string());
            }
        }
        BackgroundGenerator::PerlinNoise(g) => {
            let mode = evaluate_clip_step_at(clip, "bg.mode", local_t)
                .and_then(PerlinMode::from_wire)
                .unwrap_or(g.mode);
            let (mp, mkf, ny) = draw_bg_mode_row(
                ui, text, hits, input, in_scroll, "inspector:bg_pn_mode", ix, y, iw,
                "Mode",
                &[
                    (PerlinMode::Fbm, "FBM"),
                    (PerlinMode::Ridged, "Ridged"),
                    (PerlinMode::Turbulence, "Turb"),
                ],
                mode,
                has_step_keyframe_at(clip, "bg.mode", local_t),
            );
            y = ny;
            if let Some(m) = mp {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::PerlinNoise(x) = &mut b.generator {
                        x.mode = m;
                    }
                });
            }
            if mkf {
                toggle_stp_kf(state, &clip_id, "bg.mode", local_t, mode.wire());
            }

            let ca = evaluate_clip_color_at(clip, "bg.colorA", local_t).unwrap_or(g.color_a);
            let (p, k, ny) = draw_bg_color_row(
                ui, text, hits, input, in_scroll, "inspector:bg_pn_ca", ix, y, iw,
                "Low Color", ca, has_color_keyframe_at(clip, "bg.colorA", local_t),
            );
            y = ny;
            if let Some(c) = p {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::PerlinNoise(x) = &mut b.generator {
                        x.color_a = c;
                    }
                });
            }
            if k {
                toggle_col_kf(state, &clip_id, "bg.colorA", local_t, ca);
            }

            let cb = evaluate_clip_color_at(clip, "bg.colorB", local_t).unwrap_or(g.color_b);
            let (p, k, ny) = draw_bg_color_row(
                ui, text, hits, input, in_scroll, "inspector:bg_pn_cb", ix, y, iw,
                "High Color", cb, has_color_keyframe_at(clip, "bg.colorB", local_t),
            );
            y = ny;
            if let Some(c) = p {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::PerlinNoise(x) = &mut b.generator {
                        x.color_b = c;
                    }
                });
            }
            if k {
                toggle_col_kf(state, &clip_id, "bg.colorB", local_t, cb);
            }

            let sc = [
                evaluate_clip_property_at(clip, "bg.scale.x", local_t)
                    .map(|v| v as f32)
                    .unwrap_or(g.scale[0]),
                evaluate_clip_property_at(clip, "bg.scale.y", local_t)
                    .map(|v| v as f32)
                    .unwrap_or(g.scale[1]),
            ];
            let (nv, tlink, kfx, kfy, ny) = draw_bg_linked_vec2_row(
                ui, text, hits, input, in_scroll, "inspector:bg_pn_sc", ix, y, iw,
                "Scale", sc, g.scale_linked, 0.5, 24.0, "",
                has_keyframe_at(clip, "bg.scale.x", local_t),
                has_keyframe_at(clip, "bg.scale.y", local_t),
            );
            y = ny;
            if tlink {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::PerlinNoise(x) = &mut b.generator {
                        x.scale_linked = !x.scale_linked;
                    }
                });
            }
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::PerlinNoise(x) = &mut b.generator {
                        x.scale = v;
                    }
                });
            }
            if kfx {
                toggle_num_kf(state, &clip_id, "bg.scale.x", local_t, sc[0] as f64);
            }
            if kfy {
                toggle_num_kf(state, &clip_id, "bg.scale.y", local_t, sc[1] as f64);
            }

            let evo = evaluate_clip_property_at(clip, "bg.evolution", local_t)
                .map(|v| v as f32)
                .unwrap_or(g.evolution);
            let (nv, kf, ny) = draw_bg_slider_row(
                ui, text, hits, input, in_scroll, "inspector:bg_pn_evo", ix, y, iw,
                "Evolution", evo, 0.0, 20.0, "", has_keyframe_at(clip, "bg.evolution", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::PerlinNoise(x) = &mut b.generator {
                        x.evolution = v;
                    }
                });
            }
            if kf {
                toggle_num_kf(state, &clip_id, "bg.evolution", local_t, evo as f64);
            }

            let warp = evaluate_clip_property_at(clip, "bg.warpAmount", local_t)
                .map(|v| v as f32)
                .unwrap_or(g.warp_amount);
            let (nv, kf, ny) = draw_bg_slider_row(
                ui, text, hits, input, in_scroll, "inspector:bg_pn_warp", ix, y, iw,
                "Warp", warp, 0.0, 2.5, "", has_keyframe_at(clip, "bg.warpAmount", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::PerlinNoise(x) = &mut b.generator {
                        x.warp_amount = v;
                    }
                });
            }
            if kf {
                toggle_num_kf(state, &clip_id, "bg.warpAmount", local_t, warp as f64);
            }

            let (ns, skf, ny) = draw_bg_seed_row(
                ui, text, hits, input, in_scroll, "inspector:bg_pn_seed", ix, y, iw,
                g.seed, has_step_keyframe_at(clip, "bg.seed", local_t),
            );
            y = ny;
            if let Some(s) = ns {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::PerlinNoise(x) = &mut b.generator {
                        x.seed = s;
                    }
                });
            }
            if skf {
                toggle_stp_kf(state, &clip_id, "bg.seed", local_t, &g.seed.to_string());
            }
        }
        BackgroundGenerator::CenteredLines(g) => {
            let bgc = evaluate_clip_color_at(clip, "bg.backgroundColor", local_t)
                .unwrap_or(g.background_color);
            let (p, k, ny) = draw_bg_color_row(
                ui, text, hits, input, in_scroll, "inspector:bg_cl_bg", ix, y, iw,
                "Background", bgc, has_color_keyframe_at(clip, "bg.backgroundColor", local_t),
            );
            y = ny;
            if let Some(c) = p {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::CenteredLines(x) = &mut b.generator {
                        x.background_color = c;
                    }
                });
            }
            if k {
                toggle_col_kf(state, &clip_id, "bg.backgroundColor", local_t, bgc);
            }

            let lc = evaluate_clip_color_at(clip, "bg.lineColor", local_t).unwrap_or(g.line_color);
            let (p, k, ny) = draw_bg_color_row(
                ui, text, hits, input, in_scroll, "inspector:bg_cl_ln", ix, y, iw,
                "Line Color", lc, has_color_keyframe_at(clip, "bg.lineColor", local_t),
            );
            y = ny;
            if let Some(c) = p {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::CenteredLines(x) = &mut b.generator {
                        x.line_color = c;
                    }
                });
            }
            if k {
                toggle_col_kf(state, &clip_id, "bg.lineColor", local_t, lc);
            }

            let cnt = evaluate_clip_property_at(clip, "bg.lineCount", local_t)
                .map(|v| v as f32)
                .unwrap_or(g.line_count as f32);
            let (nv, kf, ny) = draw_bg_slider_row(
                ui, text, hits, input, in_scroll, "inspector:bg_cl_cnt", ix, y, iw,
                "Line Count", cnt, 4.0, 128.0, "", has_keyframe_at(clip, "bg.lineCount", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::CenteredLines(x) = &mut b.generator {
                        x.line_count = v.round() as i32;
                    }
                });
            }
            if kf {
                toggle_num_kf(state, &clip_id, "bg.lineCount", local_t, cnt as f64);
            }

            let rot = evaluate_clip_property_at(clip, "bg.rotation", local_t)
                .map(|v| v as f32)
                .unwrap_or(g.rotation);
            let (nv, kf, ny) = draw_bg_slider_row(
                ui, text, hits, input, in_scroll, "inspector:bg_cl_rot", ix, y, iw,
                "Rotation", rot, -180.0, 180.0, "°", has_keyframe_at(clip, "bg.rotation", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::CenteredLines(x) = &mut b.generator {
                        x.rotation = v;
                    }
                });
            }
            if kf {
                toggle_num_kf(state, &clip_id, "bg.rotation", local_t, rot as f64);
            }

            let (ns, skf, ny) = draw_bg_seed_row(
                ui, text, hits, input, in_scroll, "inspector:bg_cl_seed", ix, y, iw,
                g.seed, has_step_keyframe_at(clip, "bg.seed", local_t),
            );
            y = ny;
            if let Some(s) = ns {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::CenteredLines(x) = &mut b.generator {
                        x.seed = s;
                    }
                });
            }
            if skf {
                toggle_stp_kf(state, &clip_id, "bg.seed", local_t, &g.seed.to_string());
            }
        }
        BackgroundGenerator::Rainbow(g) => {
            let mode = evaluate_clip_step_at(clip, "bg.mode", local_t)
                .and_then(RainbowMode::from_wire)
                .unwrap_or(g.mode);
            let (mp, mkf, ny) = draw_bg_mode_row(
                ui, text, hits, input, in_scroll, "inspector:bg_rb_mode", ix, y, iw,
                "Mode",
                &[
                    (RainbowMode::Linear, "Linear"),
                    (RainbowMode::Radial, "Radial"),
                    (RainbowMode::Conic, "Conic"),
                ],
                mode,
                has_step_keyframe_at(clip, "bg.mode", local_t),
            );
            y = ny;
            if let Some(m) = mp {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Rainbow(x) = &mut b.generator {
                        x.mode = m;
                    }
                });
            }
            if mkf {
                toggle_stp_kf(state, &clip_id, "bg.mode", local_t, mode.wire());
            }

            let sc = evaluate_clip_property_at(clip, "bg.scale", local_t)
                .map(|v| v as f32)
                .unwrap_or(g.scale);
            let (nv, kf, ny) = draw_bg_slider_row(
                ui, text, hits, input, in_scroll, "inspector:bg_rb_sc", ix, y, iw,
                "Scale", sc, 0.2, 6.0, "x", has_keyframe_at(clip, "bg.scale", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Rainbow(x) = &mut b.generator {
                        x.scale = v;
                    }
                });
            }
            if kf {
                toggle_num_kf(state, &clip_id, "bg.scale", local_t, sc as f64);
            }

            let cyc = evaluate_clip_property_at(clip, "bg.cyclePosition", local_t)
                .map(|v| v as f32)
                .unwrap_or(g.cycle_position);
            let (nv, kf, ny) = draw_bg_slider_row(
                ui, text, hits, input, in_scroll, "inspector:bg_rb_cyc", ix, y, iw,
                "Cycle", cyc, 0.0, 1.0, "", has_keyframe_at(clip, "bg.cyclePosition", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Rainbow(x) = &mut b.generator {
                        x.cycle_position = v;
                    }
                });
            }
            if kf {
                toggle_num_kf(state, &clip_id, "bg.cyclePosition", local_t, cyc as f64);
            }

            let sat = evaluate_clip_property_at(clip, "bg.saturation", local_t)
                .map(|v| v as f32)
                .unwrap_or(g.saturation);
            let (nv, kf, ny) = draw_bg_slider_row(
                ui, text, hits, input, in_scroll, "inspector:bg_rb_sat", ix, y, iw,
                "Saturation", sat, 0.0, 1.0, "", has_keyframe_at(clip, "bg.saturation", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Rainbow(x) = &mut b.generator {
                        x.saturation = v;
                    }
                });
            }
            if kf {
                toggle_num_kf(state, &clip_id, "bg.saturation", local_t, sat as f64);
            }
        }
        BackgroundGenerator::Checkerboard(g) => {
            let ca = evaluate_clip_color_at(clip, "bg.colorA", local_t).unwrap_or(g.color_a);
            let (p, k, ny) = draw_bg_color_row(
                ui, text, hits, input, in_scroll, "inspector:bg_chk_ca", ix, y, iw,
                "Color A", ca, has_color_keyframe_at(clip, "bg.colorA", local_t),
            );
            y = ny;
            if let Some(c) = p {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Checkerboard(x) = &mut b.generator {
                        x.color_a = c;
                    }
                });
            }
            if k {
                toggle_col_kf(state, &clip_id, "bg.colorA", local_t, ca);
            }

            let cb = evaluate_clip_color_at(clip, "bg.colorB", local_t).unwrap_or(g.color_b);
            let (p, k, ny) = draw_bg_color_row(
                ui, text, hits, input, in_scroll, "inspector:bg_chk_cb", ix, y, iw,
                "Color B", cb, has_color_keyframe_at(clip, "bg.colorB", local_t),
            );
            y = ny;
            if let Some(c) = p {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Checkerboard(x) = &mut b.generator {
                        x.color_b = c;
                    }
                });
            }
            if k {
                toggle_col_kf(state, &clip_id, "bg.colorB", local_t, cb);
            }

            let cs = [
                evaluate_clip_property_at(clip, "bg.cellSize.x", local_t)
                    .map(|v| v as f32)
                    .unwrap_or(g.cell_size[0]),
                evaluate_clip_property_at(clip, "bg.cellSize.y", local_t)
                    .map(|v| v as f32)
                    .unwrap_or(g.cell_size[1]),
            ];
            let (nv, tlink, kfx, kfy, ny) = draw_bg_linked_vec2_row(
                ui, text, hits, input, in_scroll, "inspector:bg_chk_cs", ix, y, iw,
                "Cell Size", cs, g.cell_size_linked, 8.0, 256.0, "px",
                has_keyframe_at(clip, "bg.cellSize.x", local_t),
                has_keyframe_at(clip, "bg.cellSize.y", local_t),
            );
            y = ny;
            if tlink {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Checkerboard(x) = &mut b.generator {
                        x.cell_size_linked = !x.cell_size_linked;
                    }
                });
            }
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Checkerboard(x) = &mut b.generator {
                        x.cell_size = v;
                    }
                });
            }
            if kfx {
                toggle_num_kf(state, &clip_id, "bg.cellSize.x", local_t, cs[0] as f64);
            }
            if kfy {
                toggle_num_kf(state, &clip_id, "bg.cellSize.y", local_t, cs[1] as f64);
            }

            let rot = evaluate_clip_property_at(clip, "bg.rotation", local_t)
                .map(|v| v as f32)
                .unwrap_or(g.rotation);
            let (nv, kf, ny) = draw_bg_slider_row(
                ui, text, hits, input, in_scroll, "inspector:bg_chk_rot", ix, y, iw,
                "Rotation", rot, -180.0, 180.0, "°", has_keyframe_at(clip, "bg.rotation", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Checkerboard(x) = &mut b.generator {
                        x.rotation = v;
                    }
                });
            }
            if kf {
                toggle_num_kf(state, &clip_id, "bg.rotation", local_t, rot as f64);
            }
        }
        BackgroundGenerator::Voronoi(g) => {
            let mode = evaluate_clip_step_at(clip, "bg.mode", local_t)
                .and_then(VoronoiMode::from_wire)
                .unwrap_or(g.mode);
            let (mp, mkf, ny) = draw_bg_mode_row(
                ui, text, hits, input, in_scroll, "inspector:bg_vor_mode", ix, y, iw,
                "Mode",
                &[
                    (VoronoiMode::Cells, "Cells"),
                    (VoronoiMode::Distance, "Dist"),
                    (VoronoiMode::Edges, "Edges"),
                ],
                mode,
                has_step_keyframe_at(clip, "bg.mode", local_t),
            );
            y = ny;
            if let Some(m) = mp {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Voronoi(x) = &mut b.generator {
                        x.mode = m;
                    }
                });
            }
            if mkf {
                toggle_stp_kf(state, &clip_id, "bg.mode", local_t, mode.wire());
            }

            let ca = evaluate_clip_color_at(clip, "bg.colorA", local_t).unwrap_or(g.color_a);
            let (p, k, ny) = draw_bg_color_row(
                ui, text, hits, input, in_scroll, "inspector:bg_vor_ca", ix, y, iw,
                "Color A", ca, has_color_keyframe_at(clip, "bg.colorA", local_t),
            );
            y = ny;
            if let Some(c) = p {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Voronoi(x) = &mut b.generator {
                        x.color_a = c;
                    }
                });
            }
            if k {
                toggle_col_kf(state, &clip_id, "bg.colorA", local_t, ca);
            }

            let cb = evaluate_clip_color_at(clip, "bg.colorB", local_t).unwrap_or(g.color_b);
            let (p, k, ny) = draw_bg_color_row(
                ui, text, hits, input, in_scroll, "inspector:bg_vor_cb", ix, y, iw,
                "Color B", cb, has_color_keyframe_at(clip, "bg.colorB", local_t),
            );
            y = ny;
            if let Some(c) = p {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Voronoi(x) = &mut b.generator {
                        x.color_b = c;
                    }
                });
            }
            if k {
                toggle_col_kf(state, &clip_id, "bg.colorB", local_t, cb);
            }

            let sc = [
                evaluate_clip_property_at(clip, "bg.scale.x", local_t)
                    .map(|v| v as f32)
                    .unwrap_or(g.scale[0]),
                evaluate_clip_property_at(clip, "bg.scale.y", local_t)
                    .map(|v| v as f32)
                    .unwrap_or(g.scale[1]),
            ];
            let (nv, tlink, kfx, kfy, ny) = draw_bg_linked_vec2_row(
                ui, text, hits, input, in_scroll, "inspector:bg_vor_sc", ix, y, iw,
                "Scale", sc, g.scale_linked, 1.0, 24.0, "",
                has_keyframe_at(clip, "bg.scale.x", local_t),
                has_keyframe_at(clip, "bg.scale.y", local_t),
            );
            y = ny;
            if tlink {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Voronoi(x) = &mut b.generator {
                        x.scale_linked = !x.scale_linked;
                    }
                });
            }
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Voronoi(x) = &mut b.generator {
                        x.scale = v;
                    }
                });
            }
            if kfx {
                toggle_num_kf(state, &clip_id, "bg.scale.x", local_t, sc[0] as f64);
            }
            if kfy {
                toggle_num_kf(state, &clip_id, "bg.scale.y", local_t, sc[1] as f64);
            }

            let evo = evaluate_clip_property_at(clip, "bg.evolution", local_t)
                .map(|v| v as f32)
                .unwrap_or(g.evolution);
            let (nv, kf, ny) = draw_bg_slider_row(
                ui, text, hits, input, in_scroll, "inspector:bg_vor_evo", ix, y, iw,
                "Evolution", evo, 0.0, 20.0, "", has_keyframe_at(clip, "bg.evolution", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Voronoi(x) = &mut b.generator {
                        x.evolution = v;
                    }
                });
            }
            if kf {
                toggle_num_kf(state, &clip_id, "bg.evolution", local_t, evo as f64);
            }

            let (ns, skf, ny) = draw_bg_seed_row(
                ui, text, hits, input, in_scroll, "inspector:bg_vor_seed", ix, y, iw,
                g.seed, has_step_keyframe_at(clip, "bg.seed", local_t),
            );
            y = ny;
            if let Some(s) = ns {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::Voronoi(x) = &mut b.generator {
                        x.seed = s;
                    }
                });
            }
            if skf {
                toggle_stp_kf(state, &clip_id, "bg.seed", local_t, &g.seed.to_string());
            }
        }
        BackgroundGenerator::TestPattern(g) => {
            let pat = evaluate_clip_step_at(clip, "bg.pattern", local_t)
                .and_then(TestPatternKind::from_wire)
                .unwrap_or(g.pattern);
            let (mp, mkf, ny) = draw_bg_mode_row(
                ui, text, hits, input, in_scroll, "inspector:bg_tp_pat", ix, y, iw,
                "Pattern",
                &[
                    (TestPatternKind::SmpteBars, "SMPTE"),
                    (TestPatternKind::ColorBars, "Bars"),
                    (TestPatternKind::GridChart, "Chart"),
                ],
                pat,
                has_step_keyframe_at(clip, "bg.pattern", local_t),
            );
            y = ny;
            if let Some(m) = mp {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::TestPattern(x) = &mut b.generator {
                        x.pattern = m;
                    }
                });
            }
            if mkf {
                toggle_stp_kf(state, &clip_id, "bg.pattern", local_t, pat.wire());
            }

            let br = evaluate_clip_property_at(clip, "bg.brightness", local_t)
                .map(|v| v as f32)
                .unwrap_or(g.brightness);
            let (nv, kf, ny) = draw_bg_slider_row(
                ui, text, hits, input, in_scroll, "inspector:bg_tp_br", ix, y, iw,
                "Brightness", br, 0.0, 2.0, "x", has_keyframe_at(clip, "bg.brightness", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::TestPattern(x) = &mut b.generator {
                        x.brightness = v;
                    }
                });
            }
            if kf {
                toggle_num_kf(state, &clip_id, "bg.brightness", local_t, br as f64);
            }

            let sat = evaluate_clip_property_at(clip, "bg.saturation", local_t)
                .map(|v| v as f32)
                .unwrap_or(g.saturation);
            let (nv, kf, ny) = draw_bg_slider_row(
                ui, text, hits, input, in_scroll, "inspector:bg_tp_sat", ix, y, iw,
                "Saturation", sat, 0.0, 2.0, "x", has_keyframe_at(clip, "bg.saturation", local_t),
            );
            y = ny;
            if let Some(v) = nv {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::TestPattern(x) = &mut b.generator {
                        x.saturation = v;
                    }
                });
            }
            if kf {
                toggle_num_kf(state, &clip_id, "bg.saturation", local_t, sat as f64);
            }

            let grid_btn = draw_text_button(
                ui,
                text,
                hits,
                input,
                "inspector:bg_tp_grid",
                UiRect::new(ix, y, iw, 22.0),
                if g.show_grid {
                    "Overlay Grid: ON"
                } else {
                    "Overlay Grid: OFF"
                },
                None,
                if g.show_grid {
                    ButtonTone::Active
                } else {
                    ButtonTone::Subtle
                },
                10.5,
                7,
            );
            if in_scroll && grid_btn.clicked {
                mutate_bg(state, &clip_id, |b| {
                    if let BackgroundGenerator::TestPattern(x) = &mut b.generator {
                        x.show_grid = !x.show_grid;
                    }
                });
            }
            y += 28.0;
        }
    }

    y + 6.0
}
