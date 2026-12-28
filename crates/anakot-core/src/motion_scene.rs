//! Declarative JSON Motion Scene Graph (`motion/*.motion.json`) and pure evaluator.
//!
//! AI agents author scenes as plain JSON files rather than JS/DOM code, so the
//! native `wgpu` + Slang compositor evaluates and renders them directly at 60+ fps
//! both live in the preview stage and headlessly during export.

use crate::project::{eval_easing, BlendMode, Keyframe, TextAlign};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;

fn default_scene_version() -> String {
    "1.0".to_string()
}

fn default_width() -> u32 {
    1920
}

fn default_height() -> u32 {
    1080
}

fn default_fps() -> f64 {
    30.0
}

fn default_one() -> f64 {
    1.0
}

fn default_half() -> f64 {
    0.5
}

fn default_font_size() -> f64 {
    48.0
}

fn default_font_weight() -> u16 {
    600
}

fn default_line_height() -> f64 {
    1.25
}

/// Linear/sRGB RGBA color in `0.0..=1.0`, deserializable from hex strings
/// (`"#1e1e1e"`, `"#3584e4cc"`), `[r, g, b, a]` arrays, or `{ r, g, b, a }` objects.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorRgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl ColorRgba {
    pub const TRANSPARENT: Self = Self::new(0.0, 0.0, 0.0, 0.0);
    pub const BLACK: Self = Self::new(0.0, 0.0, 0.0, 1.0);
    pub const WHITE: Self = Self::new(1.0, 1.0, 1.0, 1.0);

    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub const fn to_array(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }

    /// Parse `#RGB`, `#RGBA`, `#RRGGBB`, or `#RRGGBBAA`.
    pub fn from_hex(hex: &str) -> Option<Self> {
        let digits = hex.trim().strip_prefix('#')?;
        let byte = |s: &str| u8::from_str_radix(s, 16).ok().map(|v| v as f32 / 255.0);
        match digits.len() {
            3 => {
                let chars: Vec<char> = digits.chars().collect();
                let expand = |c: char| byte(&format!("{c}{c}"));
                Some(Self::new(
                    expand(chars[0])?,
                    expand(chars[1])?,
                    expand(chars[2])?,
                    1.0,
                ))
            }
            4 => {
                let chars: Vec<char> = digits.chars().collect();
                let expand = |c: char| byte(&format!("{c}{c}"));
                Some(Self::new(
                    expand(chars[0])?,
                    expand(chars[1])?,
                    expand(chars[2])?,
                    expand(chars[3])?,
                ))
            }
            6 => Some(Self::new(
                byte(&digits[0..2])?,
                byte(&digits[2..4])?,
                byte(&digits[4..6])?,
                1.0,
            )),
            8 => Some(Self::new(
                byte(&digits[0..2])?,
                byte(&digits[2..4])?,
                byte(&digits[4..6])?,
                byte(&digits[6..8])?,
            )),
            _ => None,
        }
    }

    pub fn to_hex(self) -> String {
        let r = (self.r.clamp(0.0, 1.0) * 255.0).round() as u8;
        let g = (self.g.clamp(0.0, 1.0) * 255.0).round() as u8;
        let b = (self.b.clamp(0.0, 1.0) * 255.0).round() as u8;
        let a = (self.a.clamp(0.0, 1.0) * 255.0).round() as u8;
        if a == 255 {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
        }
    }
}

impl Default for ColorRgba {
    fn default() -> Self {
        Self::TRANSPARENT
    }
}

impl Serialize for ColorRgba {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for ColorRgba {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum ColorRepr {
            Hex(String),
            Array([f32; 4]),
            RgbArray([f32; 3]),
            Object {
                r: f32,
                g: f32,
                b: f32,
                #[serde(default = "default_alpha_f32")]
                a: f32,
            },
        }
        fn default_alpha_f32() -> f32 {
            1.0
        }

        match ColorRepr::deserialize(deserializer)? {
            ColorRepr::Hex(s) => Self::from_hex(&s)
                .ok_or_else(|| serde::de::Error::custom(format!("invalid hex color `{s}`"))),
            ColorRepr::Array([r, g, b, a]) => Ok(Self::new(r, g, b, a)),
            ColorRepr::RgbArray([r, g, b]) => Ok(Self::new(r, g, b, 1.0)),
            ColorRepr::Object { r, g, b, a } => Ok(Self::new(r, g, b, a)),
        }
    }
}

/// Top-level declarative JSON motion scene (`motion/<name>.motion.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionScene {
    #[serde(default = "default_scene_version")]
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default = "default_width")]
    pub width: u32,
    #[serde(default = "default_height")]
    pub height: u32,
    #[serde(default = "default_fps")]
    pub fps: f64,
    pub duration: f64,
    #[serde(default)]
    pub background: ColorRgba,
    #[serde(default)]
    pub layers: Vec<MotionLayer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerKind {
    Rect,
    RoundedRect,
    Circle,
    Text,
    Gradient,
    Image,
    ShaderQuad,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerStroke {
    pub color: ColorRgba,
    pub width: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerGradient {
    pub start_color: ColorRgba,
    pub end_color: ColorRgba,
    #[serde(default)]
    pub angle_deg: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerText {
    pub content: String,
    #[serde(default = "default_font_size")]
    pub font_size: f64,
    #[serde(default = "default_white")]
    pub color: ColorRgba,
    #[serde(default = "default_font_weight")]
    pub font_weight: u16,
    #[serde(default)]
    pub align: TextAlign,
    #[serde(default = "default_line_height")]
    pub line_height: f64,
}

fn default_white() -> ColorRgba {
    ColorRgba::WHITE
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShaderQuadParams {
    pub effect: String,
    #[serde(default)]
    pub params: [f32; 4],
    #[serde(default = "default_shader_color_a")]
    pub color_a: ColorRgba,
    #[serde(default = "default_shader_color_b")]
    pub color_b: ColorRgba,
}

fn default_shader_color_a() -> ColorRgba {
    ColorRgba::from_hex("#3584e4").unwrap()
}

fn default_shader_color_b() -> ColorRgba {
    ColorRgba::from_hex("#1e1e1e").unwrap()
}

/// One visual layer inside a [`MotionScene`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionLayer {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub kind: LayerKind,
    #[serde(default)]
    pub start_time: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_time: Option<f64>,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
    #[serde(default = "default_half")]
    pub anchor_x: f64,
    #[serde(default = "default_half")]
    pub anchor_y: f64,
    #[serde(default = "default_one")]
    pub scale_x: f64,
    #[serde(default = "default_one")]
    pub scale_y: f64,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default = "default_one")]
    pub opacity: f64,
    #[serde(default)]
    pub corner_radius: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<ColorRgba>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<LayerStroke>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<LayerGradient>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<LayerText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shader: Option<ShaderQuadParams>,
    #[serde(default)]
    pub blend_mode: BlendMode,
    #[serde(default)]
    pub keyframes: BTreeMap<String, Vec<Keyframe>>,
}

/// GPU-ready evaluated primitive produced by [`evaluate_scene`].
#[derive(Debug, Clone, PartialEq)]
pub enum EvaluatedPrimitiveKind {
    Rect {
        color: [f32; 4],
        corner_radius: f32,
        border_color: [f32; 4],
        border_width: f32,
    },
    Circle {
        color: [f32; 4],
        border_color: [f32; 4],
        border_width: f32,
    },
    Gradient {
        start_color: [f32; 4],
        end_color: [f32; 4],
        angle_rad: f32,
        corner_radius: f32,
    },
    Text {
        content: String,
        font_size: f32,
        color: [f32; 4],
        font_weight: u16,
        align: TextAlign,
        line_height: f32,
    },
    Image {
        path: String,
        corner_radius: f32,
    },
    ShaderQuad {
        effect: String,
        params: [f32; 4],
        color_a: [f32; 4],
        color_b: [f32; 4],
        time_sec: f32,
    },
}

/// One resolved draw primitive for the `wgpu` stage compositor.
#[derive(Debug, Clone, PartialEq)]
pub struct EvaluatedPrimitive {
    pub layer_id: String,
    pub kind: EvaluatedPrimitiveKind,
    /// `[x, y, width, height]` in scene pixel coordinates.
    pub bounds: [f32; 4],
    /// Normalized anchor inside bounds (`[0.5, 0.5]` = center).
    pub anchor: [f32; 2],
    pub scale: [f32; 2],
    pub rotation_rad: f32,
    pub opacity: f32,
    pub blend_mode: BlendMode,
}

/// Complete evaluated frame ready for `StageCompositor`.
#[derive(Debug, Clone, PartialEq)]
pub struct EvaluatedFrame {
    pub width: u32,
    pub height: u32,
    pub time_sec: f64,
    pub background: [f32; 4],
    pub primitives: Vec<EvaluatedPrimitive>,
}

/// Evaluate a sorted or unsorted keyframe track at `time_sec`, returning
/// `default_value` when no keyframes are present.
pub fn sample_keyframes(keyframes: Option<&Vec<Keyframe>>, time_sec: f64, default_value: f64) -> f64 {
    let Some(list) = keyframes else {
        return default_value;
    };
    if list.is_empty() {
        return default_value;
    }
    if list.len() == 1 {
        return list[0].value;
    }

    let mut sorted: Vec<&Keyframe> = list.iter().collect();
    sorted.sort_by(|a, b| a.time.total_cmp(&b.time));

    if time_sec <= sorted[0].time {
        return sorted[0].value;
    }
    let last = sorted[sorted.len() - 1];
    if time_sec >= last.time {
        return last.value;
    }

    for pair in sorted.windows(2) {
        let a = pair[0];
        let b = pair[1];
        if time_sec >= a.time && time_sec <= b.time {
            let span = b.time - a.time;
            if span <= 1e-9 {
                return b.value;
            }
            let raw_t = (time_sec - a.time) / span;
            let eased = eval_easing(b.easing, raw_t);
            return a.value + (b.value - a.value) * eased;
        }
    }

    last.value
}

/// Pure, deterministic evaluation of a [`MotionScene`] at `time_sec` (scene-local).
pub fn evaluate_scene(scene: &MotionScene, time_sec: f64) -> EvaluatedFrame {
    let clamped_time = if time_sec.is_finite() {
        time_sec.clamp(0.0, scene.duration.max(0.0))
    } else {
        0.0
    };

    let mut primitives = Vec::with_capacity(scene.layers.len());

    for layer in &scene.layers {
        let start = if layer.start_time.is_finite() {
            layer.start_time.max(0.0)
        } else {
            0.0
        };
        let end = layer
            .end_time
            .filter(|v| v.is_finite())
            .unwrap_or(scene.duration.max(start));

        if clamped_time < start || clamped_time > end {
            continue;
        }

        let local_t = (clamped_time - start).max(0.0);
        let kf = |key: &str, fallback: f64| sample_keyframes(layer.keyframes.get(key), local_t, fallback);

        let x = kf("x", layer.x);
        let y = kf("y", layer.y);
        let width = kf("width", layer.width).max(0.0);
        let height = kf("height", layer.height).max(0.0);
        let uniform_scale = kf("scale", 1.0);
        let scale_x = (kf("scaleX", layer.scale_x) * uniform_scale).max(0.001);
        let scale_y = (kf("scaleY", layer.scale_y) * uniform_scale).max(0.001);
        let rotation_deg = kf("rotation", layer.rotation);
        let opacity = kf("opacity", layer.opacity).clamp(0.0, 1.0);
        let corner_radius = kf("cornerRadius", layer.corner_radius).max(0.0);

        if opacity <= 0.0001 || width <= 0.0 || height <= 0.0 {
            continue;
        }

        let (border_color, border_width) = match &layer.stroke {
            Some(stroke) => (stroke.color.to_array(), stroke.width.max(0.0) as f32),
            None => ([0.0, 0.0, 0.0, 0.0], 0.0),
        };

        let kind = match layer.kind {
            LayerKind::Rect => EvaluatedPrimitiveKind::Rect {
                color: layer.fill.unwrap_or(ColorRgba::WHITE).to_array(),
                corner_radius: 0.0,
                border_color,
                border_width,
            },
            LayerKind::RoundedRect => EvaluatedPrimitiveKind::Rect {
                color: layer.fill.unwrap_or(ColorRgba::WHITE).to_array(),
                corner_radius: corner_radius as f32,
                border_color,
                border_width,
            },
            LayerKind::Circle => EvaluatedPrimitiveKind::Circle {
                color: layer.fill.unwrap_or(ColorRgba::WHITE).to_array(),
                border_color,
                border_width,
            },
            LayerKind::Gradient => {
                let grad = layer.gradient.clone().unwrap_or(LayerGradient {
                    start_color: ColorRgba::from_hex("#1f62b8").unwrap(),
                    end_color: ColorRgba::from_hex("#161616").unwrap(),
                    angle_deg: 135.0,
                });
                EvaluatedPrimitiveKind::Gradient {
                    start_color: grad.start_color.to_array(),
                    end_color: grad.end_color.to_array(),
                    angle_rad: (grad.angle_deg as f32).to_radians(),
                    corner_radius: corner_radius as f32,
                }
            }
            LayerKind::Text => {
                let text = layer.text.clone().unwrap_or(LayerText {
                    content: String::new(),
                    font_size: default_font_size(),
                    color: ColorRgba::WHITE,
                    font_weight: default_font_weight(),
                    align: TextAlign::Left,
                    line_height: default_line_height(),
                });
                EvaluatedPrimitiveKind::Text {
                    content: text.content,
                    font_size: text.font_size.max(1.0) as f32,
                    color: text.color.to_array(),
                    font_weight: text.font_weight,
                    align: text.align,
                    line_height: text.line_height.max(0.5) as f32,
                }
            }
            LayerKind::Image => EvaluatedPrimitiveKind::Image {
                path: layer.image_path.clone().unwrap_or_default(),
                corner_radius: corner_radius as f32,
            },
            LayerKind::ShaderQuad => {
                let shader = layer.shader.clone().unwrap_or(ShaderQuadParams {
                    effect: "glow".to_string(),
                    params: [0.5, 0.5, 1.0, 0.0],
                    color_a: default_shader_color_a(),
                    color_b: default_shader_color_b(),
                });
                let params = [
                    kf("param0", shader.params[0] as f64) as f32,
                    kf("param1", shader.params[1] as f64) as f32,
                    kf("param2", shader.params[2] as f64) as f32,
                    kf("param3", shader.params[3] as f64) as f32,
                ];
                EvaluatedPrimitiveKind::ShaderQuad {
                    effect: shader.effect,
                    params,
                    color_a: shader.color_a.to_array(),
                    color_b: shader.color_b.to_array(),
                    time_sec: local_t as f32,
                }
            }
        };

        primitives.push(EvaluatedPrimitive {
            layer_id: layer.id.clone(),
            kind,
            bounds: [x as f32, y as f32, width as f32, height as f32],
            anchor: [layer.anchor_x as f32, layer.anchor_y as f32],
            scale: [scale_x as f32, scale_y as f32],
            rotation_rad: (rotation_deg as f32).to_radians(),
            opacity: opacity as f32,
            blend_mode: layer.blend_mode,
        });
    }

    EvaluatedFrame {
        width: scene.width.max(2),
        height: scene.height.max(2),
        time_sec: clamped_time,
        background: scene.background.to_array(),
        primitives,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_rgba_deserializes_hex_arrays_and_objects() {
        let hex: ColorRgba = serde_json::from_str("\"#3584e4\"").unwrap();
        assert!((hex.r - 0x35 as f32 / 255.0).abs() < 1e-4);
        assert_eq!(hex.a, 1.0);
        assert_eq!(hex.to_hex(), "#3584e4");

        let arr: ColorRgba = serde_json::from_str("[0.5, 0.25, 1.0, 0.8]").unwrap();
        assert!((arr.a - 0.8).abs() < 1e-5);

        let obj: ColorRgba = serde_json::from_str("{\"r\":1.0,\"g\":0.0,\"b\":0.5}").unwrap();
        assert_eq!(obj.a, 1.0);
    }

    #[test]
    fn evaluates_keyframed_motion_scene_deterministically() {
        let json = r##"{
            "version": "1.0",
            "id": "scene-1",
            "name": "Hero Card",
            "width": 1920,
            "height": 1080,
            "fps": 30,
            "duration": 4.0,
            "background": "#161616",
            "layers": [
                {
                    "id": "card",
                    "kind": "rounded_rect",
                    "startTime": 0.5,
                    "endTime": 3.5,
                    "x": 100,
                    "y": 200,
                    "width": 600,
                    "height": 180,
                    "cornerRadius": 16,
                    "fill": "#3584e4",
                    "keyframes": {
                        "x": [
                            { "id": "k1", "time": 0.0, "value": 0.0, "easing": "linear" },
                            { "id": "k2", "time": 1.0, "value": 200.0, "easing": "easeOut" }
                        ],
                        "opacity": [
                            { "id": "o1", "time": 0.0, "value": 0.0, "easing": "linear" },
                            { "id": "o2", "time": 0.5, "value": 1.0, "easing": "linear" }
                        ]
                    }
                }
            ]
        }"##;

        let scene: MotionScene = serde_json::from_str(json).unwrap();

        // Before startTime: layer hidden.
        let f0 = evaluate_scene(&scene, 0.2);
        assert!(f0.primitives.is_empty());

        // Mid-transition at t=1.0 (local_t = 0.5): opacity=1.0, easeOut(0.5)=0.875 -> x=175.
        let f1 = evaluate_scene(&scene, 1.0);
        assert_eq!(f1.primitives.len(), 1);
        assert!((f1.primitives[0].bounds[0] - 175.0).abs() < 1e-3);
        assert!((f1.primitives[0].opacity - 1.0).abs() < 1e-4);

        // After endTime: layer hidden.
        let f2 = evaluate_scene(&scene, 3.8);
        assert!(f2.primitives.is_empty());
    }
}
