//! Native Shape strip data model (`ShapeStripData`, `ShapeKind`, `ShapeStroke`)
//! and shared transient single-layer [`MotionScene`] builder used by both the
//! live preview renderer and the headless export pipe.

use crate::modifiers::evaluate_clip_property_at;
use crate::motion_scene::{ColorRgba, LayerKind, LayerStroke, MotionLayer, MotionScene};
use crate::project::{BlendMode, Clip, ClipTransform};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Default fill color for newly created Shape layers (Anakot accent blue).
pub const DEFAULT_SHAPE_FILL: &str = "#3584e4";
/// Default stroke color when a Shape stroke is enabled.
pub const DEFAULT_SHAPE_STROKE_COLOR: &str = "#ffffff";
/// Default stroke width in canvas pixels.
pub const DEFAULT_SHAPE_STROKE_WIDTH: f32 = 4.0;
/// Default shape width in canvas pixels (1920x1080 canvas).
pub const DEFAULT_SHAPE_WIDTH: f32 = 480.0;
/// Default shape height in canvas pixels (1920x1080 canvas).
pub const DEFAULT_SHAPE_HEIGHT: f32 = 270.0;
/// Default rounded-rectangle corner radius in canvas pixels (1920x1080 canvas).
pub const DEFAULT_SHAPE_CORNER_RADIUS: f32 = 24.0;

const MIN_SHAPE_DIM: f32 = 1.0;

fn default_shape_width() -> f32 {
    DEFAULT_SHAPE_WIDTH
}

fn default_shape_height() -> f32 {
    DEFAULT_SHAPE_HEIGHT
}

fn default_shape_corner_radius() -> f32 {
    DEFAULT_SHAPE_CORNER_RADIUS
}

fn default_shape_fill() -> Option<String> {
    Some(DEFAULT_SHAPE_FILL.to_string())
}

fn default_shape_stroke_color() -> String {
    DEFAULT_SHAPE_STROKE_COLOR.to_string()
}

fn default_shape_stroke_width() -> f32 {
    DEFAULT_SHAPE_STROKE_WIDTH
}

/// Supported geometric primitives for native `StripType::Shape` clips.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    Rectangle,
    #[default]
    RoundedRectangle,
    Ellipse,
}

impl ShapeKind {
    pub const ALL: [Self; 3] = [Self::Rectangle, Self::RoundedRectangle, Self::Ellipse];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Rectangle => "Rectangle",
            Self::RoundedRectangle => "Rounded Rectangle",
            Self::Ellipse => "Ellipse",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Rectangle => "Rect",
            Self::RoundedRectangle => "Rounded",
            Self::Ellipse => "Ellipse",
        }
    }
}

/// Stroke configuration for a [`ShapeStripData`] clip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeStroke {
    #[serde(default = "default_shape_stroke_color")]
    pub color: String,
    #[serde(default = "default_shape_stroke_width")]
    pub width: f32,
}

impl ShapeStroke {
    pub fn new(color: impl Into<String>, width: f32) -> Self {
        let mut stroke = Self {
            color: color.into(),
            width,
        };
        stroke.sanitize();
        stroke
    }

    pub fn sanitize(&mut self) {
        if self.color.trim().is_empty() {
            self.color = DEFAULT_SHAPE_STROKE_COLOR.to_string();
        }
        self.width = if self.width.is_finite() {
            self.width.max(0.0)
        } else {
            DEFAULT_SHAPE_STROKE_WIDTH
        };
    }
}

impl Default for ShapeStroke {
    fn default() -> Self {
        Self {
            color: DEFAULT_SHAPE_STROKE_COLOR.to_string(),
            width: DEFAULT_SHAPE_STROKE_WIDTH,
        }
    }
}

/// Per-clip vector shape data stored inline on [`Clip::shape`].
///
/// Shapes are rendered via a transient single-layer [`MotionScene`] built in
/// memory—never by writing per-shape `.motion.json` files to disk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeStripData {
    #[serde(default)]
    pub kind: ShapeKind,
    #[serde(default = "default_shape_width")]
    pub width: f32,
    #[serde(default = "default_shape_height")]
    pub height: f32,
    #[serde(default = "default_shape_corner_radius")]
    pub corner_radius: f32,
    /// Optional fill hex color (`#RRGGBB` or `#RRGGBBAA`). `None` disables fill.
    ///
    /// Note: intentionally serialized as `null` when `None` so deserialization
    /// distinguishes explicit no-fill from a missing field in partial JSON.
    #[serde(default = "default_shape_fill")]
    pub fill: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<ShapeStroke>,
}

impl ShapeStripData {
    /// Construct the default centered rounded rectangle scaled proportionally
    /// to the project canvas dimensions (`canvas_width x canvas_height`).
    ///
    /// On a 1920x1080 canvas this yields a `480 x 270` rounded rectangle with
    /// `corner_radius = 24`, fill `#3584e4`, and no stroke.
    pub fn default_for_canvas(canvas_width: u32, canvas_height: u32) -> Self {
        let cw = canvas_width.max(2) as f32;
        let ch = canvas_height.max(2) as f32;
        let short_side = cw.min(ch);
        let width = (short_side * (4.0 / 9.0)).round().clamp(16.0, cw);
        let height = (short_side * 0.25).round().clamp(16.0, ch);
        let max_radius = 0.5 * width.min(height);
        let corner_radius = (short_side * (24.0 / 1080.0))
            .round()
            .clamp(0.0, max_radius);
        Self {
            kind: ShapeKind::RoundedRectangle,
            width,
            height,
            corner_radius,
            fill: Some(DEFAULT_SHAPE_FILL.to_string()),
            stroke: None,
        }
    }

    /// Clamp non-finite or out-of-range numeric values in place.
    pub fn sanitize(&mut self) {
        self.width = if self.width.is_finite() {
            self.width.max(MIN_SHAPE_DIM)
        } else {
            DEFAULT_SHAPE_WIDTH
        };
        self.height = if self.height.is_finite() {
            self.height.max(MIN_SHAPE_DIM)
        } else {
            DEFAULT_SHAPE_HEIGHT
        };
        let max_radius = 0.5 * self.width.min(self.height);
        self.corner_radius = if self.corner_radius.is_finite() {
            self.corner_radius.clamp(0.0, max_radius)
        } else {
            0.0
        };
        if let Some(fill) = &self.fill {
            if fill.trim().is_empty() {
                self.fill = None;
            }
        }
        if let Some(stroke) = &mut self.stroke {
            stroke.sanitize();
        }
    }
}

impl Default for ShapeStripData {
    fn default() -> Self {
        Self::default_for_canvas(1920, 1080)
    }
}

fn default_fill_rgba() -> ColorRgba {
    ColorRgba::from_hex(DEFAULT_SHAPE_FILL).unwrap_or(ColorRgba::WHITE)
}

fn parse_optional_fill(fill: Option<&str>) -> ColorRgba {
    match fill.map(str::trim).filter(|s| !s.is_empty()) {
        Some(hex) => ColorRgba::from_hex(hex).unwrap_or_else(default_fill_rgba),
        None => ColorRgba::TRANSPARENT,
    }
}

fn parse_optional_stroke(stroke: Option<&ShapeStroke>) -> Option<LayerStroke> {
    let s = stroke?;
    let width = if s.width.is_finite() {
        s.width.max(0.0)
    } else {
        0.0
    };
    if width <= 0.0 {
        return None;
    }
    let color = ColorRgba::from_hex(s.color.trim()).unwrap_or(ColorRgba::WHITE);
    Some(LayerStroke {
        color,
        width: width as f64,
    })
}

/// Build a transient single-layer [`MotionScene`] for a [`ShapeStripData`]
/// with the given evaluated [`ClipTransform`], canvas dimensions, fps, and blend mode.
///
/// The returned scene:
/// - Has `background = ColorRgba::TRANSPARENT`, `duration = 1.0`, `start_time = 0.0`,
///   `end_time = None`, so callers can render it at `time_sec = 0.0` (or `local_t`)
///   with `clear_background = false` and identity compositor transform.
/// - Bakes clip `x`, `y`, `scale_x`/`scale_y`, `rotation`, `origin_x`/`origin_y`,
///   and `opacity` directly into the single [`MotionLayer`].
/// - Always sets `layer.fill = Some(...)` (using `Some(ColorRgba::TRANSPARENT)`
///   when `shape.fill` is `None`) so `evaluate_scene` never substitutes opaque white.
/// - Maps `ShapeKind::Ellipse` onto `LayerKind::Circle` with a square base
///   `base = width.max(height).max(1.0)` and non-uniform `scale_x`/`scale_y` so
///   the GPU shader renders true non-square ellipses cleanly.
pub fn shape_to_motion_scene(
    layer_id: impl Into<String>,
    shape: &ShapeStripData,
    transform: &ClipTransform,
    canvas_width: u32,
    canvas_height: u32,
    fps: f64,
    blend_mode: BlendMode,
) -> MotionScene {
    let cw = canvas_width.max(2);
    let ch = canvas_height.max(2);
    let safe_fps = if fps.is_finite() && fps > 0.0 {
        fps
    } else {
        30.0
    };

    let w = if shape.width.is_finite() {
        (shape.width as f64).max(MIN_SHAPE_DIM as f64)
    } else {
        DEFAULT_SHAPE_WIDTH as f64
    };
    let h = if shape.height.is_finite() {
        (shape.height as f64).max(MIN_SHAPE_DIM as f64)
    } else {
        DEFAULT_SHAPE_HEIGHT as f64
    };

    let dx = if transform.x.is_finite() {
        transform.x
    } else {
        0.0
    };
    let dy = if transform.y.is_finite() {
        transform.y
    } else {
        0.0
    };
    let base_scale = if transform.scale.is_finite() {
        transform.scale.max(0.001)
    } else {
        1.0
    };
    let sx = transform
        .scale_x
        .filter(|v| v.is_finite())
        .unwrap_or(base_scale)
        .max(0.001);
    let sy = transform
        .scale_y
        .filter(|v| v.is_finite())
        .unwrap_or(base_scale)
        .max(0.001);
    let rotation = if transform.rotation.is_finite() {
        transform.rotation
    } else {
        0.0
    };
    let opacity = if transform.opacity.is_finite() {
        transform.opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let anchor_x = transform
        .origin_x
        .filter(|v| v.is_finite())
        .unwrap_or(0.5);
    let anchor_y = transform
        .origin_y
        .filter(|v| v.is_finite())
        .unwrap_or(0.5);

    let cx = cw as f64 * 0.5 + dx;
    let cy = ch as f64 * 0.5 + dy;

    let (kind, x, y, layer_w, layer_h, scale_x, scale_y, corner_radius) = match shape.kind {
        ShapeKind::Rectangle => (
            LayerKind::Rect,
            cx - w * 0.5,
            cy - h * 0.5,
            w,
            h,
            sx,
            sy,
            0.0,
        ),
        ShapeKind::RoundedRectangle => {
            let max_r = 0.5 * w.min(h);
            let r = if shape.corner_radius.is_finite() {
                (shape.corner_radius as f64).clamp(0.0, max_r)
            } else {
                0.0
            };
            (
                LayerKind::RoundedRect,
                cx - w * 0.5,
                cy - h * 0.5,
                w,
                h,
                sx,
                sy,
                r,
            )
        }
        ShapeKind::Ellipse => {
            // `compositor.slang` renders `LayerKind::Circle` with radius = min(w, h) / 2
            // in local_px and applies (scale_x, scale_y) in `vs_main`. Use a square base
            // `max(w, h)` scaled by `(w / base, h / base)` so arbitrary ellipses render
            // accurately with crisp anti-aliasing and centered rotation.
            let base = w.max(h).max(MIN_SHAPE_DIM as f64);
            let lx = cx - base * anchor_x - w * (0.5 - anchor_x);
            let ly = cy - base * anchor_y - h * (0.5 - anchor_y);
            (
                LayerKind::Circle,
                lx,
                ly,
                base,
                base,
                (w / base) * sx,
                (h / base) * sy,
                0.0,
            )
        }
    };

    let fill_rgba = parse_optional_fill(shape.fill.as_deref());
    let stroke = parse_optional_stroke(shape.stroke.as_ref());

    let layer_id_str = layer_id.into();
    MotionScene {
        version: "1.0".to_string(),
        id: Some(format!("__transient_shape_{layer_id_str}__")),
        name: None,
        width: cw,
        height: ch,
        fps: safe_fps,
        duration: 1.0,
        background: ColorRgba::TRANSPARENT,
        layers: vec![MotionLayer {
            id: layer_id_str,
            name: None,
            kind,
            start_time: 0.0,
            end_time: None,
            x,
            y,
            width: layer_w,
            height: layer_h,
            anchor_x,
            anchor_y,
            scale_x,
            scale_y,
            rotation,
            opacity,
            corner_radius,
            fill: Some(fill_rgba),
            stroke,
            gradient: None,
            text: None,
            image_path: None,
            shader: None,
            blend_mode,
            keyframes: BTreeMap::new(),
        }],
    }
}

/// Build a transient single-layer [`MotionScene`] for a [`Clip`] at `local_time_sec`
/// (evaluating keyframed clip transform properties when present).
///
/// Returns `None` if `clip.shape` is `None`.
///
/// Clip transform (`x`, `y`, `scale`, `scaleX`/`scaleY`, `rotation`, `opacity`)
/// is baked into the returned layer, so callers (`renderer.rs` and `pipe_export.rs`)
/// should render this scene at `time_sec = 0.0` with identity transform (`[0.0, 0.0]`,
/// `[1.0, 1.0]`, `opacity = 1.0`) and `clear_background = false`.
pub fn build_shape_motion_scene(
    clip: &Clip,
    local_time_sec: f64,
    canvas_width: u32,
    canvas_height: u32,
    fps: f64,
) -> Option<MotionScene> {
    let shape = clip.shape.as_ref()?;
    let t = if local_time_sec.is_finite() {
        local_time_sec.max(0.0)
    } else {
        0.0
    };

    let base_scale = evaluate_clip_property_at(clip, "transform.scale", t)
        .unwrap_or(clip.transform.scale);
    let sx = evaluate_clip_property_at(clip, "transform.scaleX", t)
        .or_else(|| evaluate_clip_property_at(clip, "transform.scale_x", t))
        .or(clip.transform.scale_x)
        .unwrap_or(base_scale);
    let sy = evaluate_clip_property_at(clip, "transform.scaleY", t)
        .or_else(|| evaluate_clip_property_at(clip, "transform.scale_y", t))
        .or(clip.transform.scale_y)
        .unwrap_or(base_scale);

    let evaluated = ClipTransform {
        x: evaluate_clip_property_at(clip, "transform.x", t).unwrap_or(clip.transform.x),
        y: evaluate_clip_property_at(clip, "transform.y", t).unwrap_or(clip.transform.y),
        scale: base_scale,
        scale_x: Some(sx),
        scale_y: Some(sy),
        rotation: evaluate_clip_property_at(clip, "transform.rotation", t)
            .unwrap_or(clip.transform.rotation),
        opacity: evaluate_clip_property_at(clip, "transform.opacity", t)
            .unwrap_or(clip.transform.opacity),
        origin_x: clip.transform.origin_x,
        origin_y: clip.transform.origin_y,
        shear_x: clip.transform.shear_x,
        shear_y: clip.transform.shear_y,
    };

    let mut scene = shape_to_motion_scene(
        format!("shape-{}", clip.id),
        shape,
        &evaluated,
        canvas_width,
        canvas_height,
        fps,
        clip.blend_mode.unwrap_or(BlendMode::Normal),
    );
    scene.duration = clip.duration.max(t + 1.0).max(1.0);
    Some(scene)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion_scene::{evaluate_scene, EvaluatedPrimitiveKind};
    use crate::project::{EasingType, Keyframe, StripType, TrackKind};

    #[test]
    fn shape_strip_data_serialization_round_trip() {
        let with_fill_and_stroke = ShapeStripData {
            kind: ShapeKind::RoundedRectangle,
            width: 520.0,
            height: 240.0,
            corner_radius: 18.0,
            fill: Some("#3584e4".to_string()),
            stroke: Some(ShapeStroke {
                color: "#ffffff".to_string(),
                width: 6.0,
            }),
        };
        let json = serde_json::to_string(&with_fill_and_stroke).unwrap();
        let parsed: ShapeStripData = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, with_fill_and_stroke);

        // Explicit `fill: None` must survive a serialize -> deserialize round-trip
        // without snapping back to the default fill color.
        let stroke_only = ShapeStripData {
            kind: ShapeKind::Ellipse,
            width: 300.0,
            height: 150.0,
            corner_radius: 0.0,
            fill: None,
            stroke: Some(ShapeStroke::new("#ff5500", 5.0)),
        };
        let json_none = serde_json::to_string(&stroke_only).unwrap();
        let parsed_none: ShapeStripData = serde_json::from_str(&json_none).unwrap();
        assert_eq!(parsed_none, stroke_only);
        assert_eq!(parsed_none.fill, None);

        // Partial JSON fills in sensible defaults.
        let partial: ShapeStripData = serde_json::from_str("{}").unwrap();
        assert_eq!(partial.kind, ShapeKind::RoundedRectangle);
        assert_eq!(partial.width, DEFAULT_SHAPE_WIDTH);
        assert_eq!(partial.height, DEFAULT_SHAPE_HEIGHT);
        assert_eq!(partial.corner_radius, DEFAULT_SHAPE_CORNER_RADIUS);
        assert_eq!(partial.fill.as_deref(), Some(DEFAULT_SHAPE_FILL));
        assert_eq!(partial.stroke, None);
    }

    #[test]
    fn default_for_canvas_scales_proportionally_for_landscape_and_portrait() {
        let landscape = ShapeStripData::default_for_canvas(1920, 1080);
        assert_eq!(landscape.kind, ShapeKind::RoundedRectangle);
        assert_eq!(landscape.width, 480.0);
        assert_eq!(landscape.height, 270.0);
        assert_eq!(landscape.corner_radius, 24.0);
        assert_eq!(landscape.fill.as_deref(), Some(DEFAULT_SHAPE_FILL));
        assert_eq!(landscape.stroke, None);

        let portrait = ShapeStripData::default_for_canvas(1080, 1920);
        assert_eq!(portrait.width, 480.0);
        assert_eq!(portrait.height, 270.0);
        assert!(portrait.width < 1080.0);

        let small = ShapeStripData::default_for_canvas(320, 180);
        assert_eq!(small.width, 80.0);
        assert_eq!(small.height, 45.0);
        assert_eq!(small.corner_radius, 4.0);
    }

    #[test]
    fn transient_motion_scene_for_rectangle_rounded_rectangle_and_ellipse() {
        // 1. Rectangle: corner_radius forced to 0, centered in 1920x1080, with fill + stroke.
        let mut rect_clip = Clip::new("c-rect", "t-v1", TrackKind::Video, "Rect", 0.0, 4.0);
        rect_clip.strip_type = Some(StripType::Shape);
        rect_clip.shape = Some(ShapeStripData {
            kind: ShapeKind::Rectangle,
            width: 400.0,
            height: 200.0,
            corner_radius: 30.0, // ignored for Rectangle
            fill: Some("#ff0000".to_string()),
            stroke: Some(ShapeStroke::new("#00ff00", 8.0)),
        });
        rect_clip.transform.x = 50.0;
        rect_clip.transform.y = -20.0;
        rect_clip.transform.rotation = 15.0;
        rect_clip.transform.opacity = 0.75;

        let rect_scene = build_shape_motion_scene(&rect_clip, 0.5, 1920, 1080, 30.0).unwrap();
        assert_eq!(rect_scene.width, 1920);
        assert_eq!(rect_scene.height, 1080);
        assert_eq!(rect_scene.background, ColorRgba::TRANSPARENT);
        assert_eq!(rect_scene.layers.len(), 1);
        assert_eq!(rect_scene.layers[0].kind, LayerKind::Rect);

        let rect_frame = evaluate_scene(&rect_scene, 0.0);
        assert_eq!(rect_frame.primitives.len(), 1);
        let prim = &rect_frame.primitives[0];
        // Center = (960 + 50, 540 - 20) = (1010, 520) -> bounds = [810, 420, 400, 200]
        assert_eq!(prim.bounds, [810.0, 420.0, 400.0, 200.0]);
        assert!((prim.opacity - 0.75).abs() < 1e-5);
        assert!((prim.rotation_rad - 15.0_f32.to_radians()).abs() < 1e-5);
        match prim.kind {
            EvaluatedPrimitiveKind::Rect {
                color,
                corner_radius,
                border_color,
                border_width,
            } => {
                assert!((color[0] - 1.0).abs() < 1e-4 && color[1] < 1e-4 && color[3] > 0.99);
                assert_eq!(corner_radius, 0.0);
                assert!(border_color[1] > 0.99 && border_color[0] < 1e-4);
                assert_eq!(border_width, 8.0);
            }
            ref other => panic!("expected Rect primitive, got {other:?}"),
        }

        // 2. RoundedRectangle: preserves clamped corner_radius and transparent fill when fill is None.
        let mut rrect_clip = Clip::new("c-rr", "t-v1", TrackKind::Video, "RRect", 0.0, 4.0);
        rrect_clip.shape = Some(ShapeStripData {
            kind: ShapeKind::RoundedRectangle,
            width: 300.0,
            height: 100.0,
            corner_radius: 28.0,
            fill: None,
            stroke: Some(ShapeStroke::new("#ffffff", 4.0)),
        });
        let rrect_scene = build_shape_motion_scene(&rrect_clip, 0.0, 1280, 720, 30.0).unwrap();
        assert_eq!(rrect_scene.layers[0].kind, LayerKind::RoundedRect);
        assert_eq!(rrect_scene.layers[0].fill, Some(ColorRgba::TRANSPARENT));
        let rrect_frame = evaluate_scene(&rrect_scene, 0.0);
        match rrect_frame.primitives[0].kind {
            EvaluatedPrimitiveKind::Rect {
                color,
                corner_radius,
                border_width,
                ..
            } => {
                assert_eq!(color, [0.0, 0.0, 0.0, 0.0]);
                assert_eq!(corner_radius, 28.0);
                assert_eq!(border_width, 4.0);
            }
            ref other => panic!("expected Rect primitive for RoundedRectangle, got {other:?}"),
        }

        // 3. Ellipse: uses LayerKind::Circle with square base = max(w, h) and non-uniform scale.
        let mut ell_clip = Clip::new("c-ell", "t-v1", TrackKind::Video, "Ellipse", 0.0, 4.0);
        ell_clip.shape = Some(ShapeStripData {
            kind: ShapeKind::Ellipse,
            width: 400.0,
            height: 200.0,
            corner_radius: 16.0,
            fill: Some("#22aa44".to_string()),
            stroke: None,
        });
        ell_clip.transform.scale = 1.5;
        let ell_scene = build_shape_motion_scene(&ell_clip, 0.0, 1920, 1080, 30.0).unwrap();
        assert_eq!(ell_scene.layers[0].kind, LayerKind::Circle);
        let ell_frame = evaluate_scene(&ell_scene, 0.0);
        let ep = &ell_frame.primitives[0];
        // base = 400, center = (960, 540) -> bounds = [760, 340, 400, 400]
        assert_eq!(ep.bounds, [760.0, 340.0, 400.0, 400.0]);
        // scale = [(400/400)*1.5, (200/400)*1.5] = [1.5, 0.75]
        assert!((ep.scale[0] - 1.5).abs() < 1e-5);
        assert!((ep.scale[1] - 0.75).abs() < 1e-5);
        match ep.kind {
            EvaluatedPrimitiveKind::Circle {
                color,
                border_width,
                ..
            } => {
                assert!(color[1] > 0.6);
                assert_eq!(border_width, 0.0);
            }
            ref other => panic!("expected Circle primitive for Ellipse, got {other:?}"),
        }
    }

    #[test]
    fn transient_motion_scene_respects_keyframed_clip_transform() {
        let mut clip = Clip::new("c-kf", "t-v1", TrackKind::Video, "Animated", 0.0, 4.0);
        clip.shape = Some(ShapeStripData::default_for_canvas(1920, 1080));
        let mut kf = BTreeMap::new();
        kf.insert(
            "transform.x".to_string(),
            vec![
                Keyframe {
                    id: "k1".into(),
                    time: 0.0,
                    value: 0.0,
                    easing: EasingType::Linear,
                },
                Keyframe {
                    id: "k2".into(),
                    time: 2.0,
                    value: 200.0,
                    easing: EasingType::Linear,
                },
            ],
        );
        clip.keyframes = Some(kf);

        let scene = build_shape_motion_scene(&clip, 1.0, 1920, 1080, 30.0).unwrap();
        let frame = evaluate_scene(&scene, 0.0);
        // At t=1.0, dx=100 -> cx = 960 + 100 = 1060, width = 480 -> x = 820.
        assert!((frame.primitives[0].bounds[0] - 820.0).abs() < 1e-3);
    }
}
