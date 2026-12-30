//! Upgraded typography data enums (`TextDirection`, `TextFontStyle`),
//! backward-compatible `TextStripData` sanitization & resolution
//! (`resolve_text_for_clip`), keyframe evaluation across numeric, color, and
//! step tracks, and deterministic content hashing for GPU raster caching.

use crate::modifiers::{evaluate_clip_color_at, evaluate_clip_property_at, evaluate_clip_step_at};
use crate::motion_scene::ColorRgba;
use crate::project::{Clip, TextAlign, TextStripData, TextValign, TrackKind};
use serde::{Deserialize, Serialize};

/// Default font size in canvas pixels (1920×1080 coordinate space).
pub const DEFAULT_TEXT_FONT_SIZE: f32 = 48.0;
/// Default CSS-style numeric font weight (`100..=900`).
pub const DEFAULT_TEXT_FONT_WEIGHT: u16 = 400;
/// Default bold font weight when migrating legacy `bold: Some(true)`.
pub const BOLD_TEXT_FONT_WEIGHT: u16 = 700;
/// Default character tracking (extra letter spacing) in canvas pixels.
pub const DEFAULT_TEXT_TRACKING: f32 = 0.0;
/// Default line-height multiplier relative to font size.
pub const DEFAULT_TEXT_LINE_HEIGHT: f32 = 1.2;
/// Default foreground text RGBA color (`#f0f0f5`).
pub const DEFAULT_TEXT_COLOR: [f32; 4] = [0.941, 0.941, 0.961, 1.0];
/// Default background box RGBA color (`#181825d9`).
pub const DEFAULT_TEXT_BOX_COLOR: [f32; 4] = [0.094, 0.094, 0.145, 0.85];
/// Default background box padding in canvas pixels.
pub const DEFAULT_TEXT_BOX_MARGIN: f32 = 12.0;
/// Default background box corner radius in canvas pixels.
pub const DEFAULT_TEXT_BOX_ROUNDNESS: f32 = 8.0;
/// Default outline RGBA color (`#11111b`).
pub const DEFAULT_TEXT_OUTLINE_COLOR: [f32; 4] = [0.067, 0.067, 0.106, 1.0];
/// Default drop shadow RGBA color (`rgba(0, 0, 0, 0.72)`).
pub const DEFAULT_TEXT_SHADOW_COLOR: [f32; 4] = [0.0, 0.0, 0.0, 0.72];
/// Default shadow direction in degrees (down-right).
pub const DEFAULT_TEXT_SHADOW_DIRECTION: f32 = 45.0;
/// Generic fallback font family name.
pub const DEFAULT_TEXT_FONT_FAMILY: &str = "Sans-Serif";

/// Text layout flow direction (`Horizontal` left-to-right lines vs `Vertical` top-to-bottom columns).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextDirection {
    #[default]
    Horizontal,
    Vertical,
}

impl TextDirection {
    pub const ALL: [Self; 2] = [Self::Horizontal, Self::Vertical];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Horizontal => "Horizontal",
            Self::Vertical => "Vertical",
        }
    }

    pub const fn wire(self) -> &'static str {
        match self {
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        }
    }

    pub fn from_wire(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "horizontal" | "h" | "ltr" => Some(Self::Horizontal),
            "vertical" | "v" | "ttb" => Some(Self::Vertical),
            _ => None,
        }
    }
}

/// Font slant / style selection compatible with `cosmic-text` (`Normal`, `Italic`, `Oblique`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextFontStyle {
    #[default]
    Normal,
    Italic,
    Oblique,
}

impl TextFontStyle {
    pub const ALL: [Self; 3] = [Self::Normal, Self::Italic, Self::Oblique];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Italic => "Italic",
            Self::Oblique => "Oblique",
        }
    }

    pub const fn wire(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Italic => "italic",
            Self::Oblique => "oblique",
        }
    }

    pub fn from_wire(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "normal" | "regular" | "upright" => Some(Self::Normal),
            "italic" => Some(Self::Italic),
            "oblique" | "slanted" => Some(Self::Oblique),
            _ => None,
        }
    }
}

/// Fully resolved, sanitized, keyframe-evaluated typography snapshot ready for
/// CPU/GPU rasterization and content-hashed caching.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedText {
    pub content: String,
    pub font_families: Vec<String>,
    pub font_size: f32,
    pub font_weight: u16,
    pub font_style: TextFontStyle,
    pub tracking: f32,
    pub line_height: f32,
    pub align: TextAlign,
    pub valign: TextValign,
    pub direction: TextDirection,
    pub wrap_width: Option<f32>,
    pub color: [f32; 4],
    pub box_enabled: bool,
    pub box_color: [f32; 4],
    pub box_margin: f32,
    pub box_roundness: f32,
    pub outline_enabled: bool,
    pub outline_color: [f32; 4],
    pub outline_width: f32,
    pub shadow_enabled: bool,
    pub shadow_color: [f32; 4],
    pub shadow_offset: [f32; 2],
    pub shadow_distance: f32,
    pub shadow_direction_degrees: f32,
    pub shadow_width: f32,
    pub shadow_blur: f32,
    /// Deterministic FNV-1a 64-bit hash covering every field of this snapshot.
    pub content_hash: u64,
}

impl ResolvedText {
    /// Returns `true` when there is no visible text content to rasterize.
    pub fn is_empty(&self) -> bool {
        self.content.is_empty()
    }

    /// Extra padding `[left, top, right, bottom]` in canvas pixels required
    /// around the core text/box bounds so outline and blurred drop shadow never
    /// clip at texture edges.
    pub fn decoration_outset(&self) -> [f32; 4] {
        let mut left = 2.0_f32;
        let mut top = 2.0_f32;
        let mut right = 2.0_f32;
        let mut bottom = 2.0_f32;

        if self.outline_enabled && self.outline_width > 0.0 {
            let ow = self.outline_width.ceil() + 2.0;
            left = left.max(ow);
            top = top.max(ow);
            right = right.max(ow);
            bottom = bottom.max(ow);
        }

        if self.shadow_enabled {
            let spread = (self.shadow_width + self.shadow_blur * 2.5).ceil() + 2.0;
            let dx = self.shadow_offset[0];
            let dy = self.shadow_offset[1];
            left = left.max(spread + (-dx).max(0.0));
            right = right.max(spread + dx.max(0.0));
            top = top.max(spread + (-dy).max(0.0));
            bottom = bottom.max(spread + dy.max(0.0));
        }

        [left.ceil(), top.ceil(), right.ceil(), bottom.ceil()]
    }

    /// Recompute the deterministic FNV-1a 64-bit content hash from all fields.
    pub fn compute_content_hash(&self) -> u64 {
        let mut h = Fnv1a::new();
        h.write_str(&self.content);
        h.write_u64(self.font_families.len() as u64);
        for fam in &self.font_families {
            h.write_str(fam);
        }
        h.write_f32(self.font_size);
        h.write_u16(self.font_weight);
        h.write_u8(match self.font_style {
            TextFontStyle::Normal => 0,
            TextFontStyle::Italic => 1,
            TextFontStyle::Oblique => 2,
        });
        h.write_f32(self.tracking);
        h.write_f32(self.line_height);
        h.write_u8(match self.align {
            TextAlign::Left => 0,
            TextAlign::Center => 1,
            TextAlign::Right => 2,
        });
        h.write_u8(match self.valign {
            TextValign::Top => 0,
            TextValign::Middle => 1,
            TextValign::Bottom => 2,
        });
        h.write_u8(match self.direction {
            TextDirection::Horizontal => 0,
            TextDirection::Vertical => 1,
        });
        match self.wrap_width {
            Some(w) => {
                h.write_u8(1);
                h.write_f32(w);
            }
            None => h.write_u8(0),
        }
        h.write_rgba(self.color);
        h.write_u8(u8::from(self.box_enabled));
        if self.box_enabled {
            h.write_rgba(self.box_color);
            h.write_f32(self.box_margin);
            h.write_f32(self.box_roundness);
        }
        h.write_u8(u8::from(self.outline_enabled));
        if self.outline_enabled {
            h.write_rgba(self.outline_color);
            h.write_f32(self.outline_width);
        }
        h.write_u8(u8::from(self.shadow_enabled));
        if self.shadow_enabled {
            h.write_rgba(self.shadow_color);
            h.write_f32(self.shadow_offset[0]);
            h.write_f32(self.shadow_offset[1]);
            h.write_f32(self.shadow_width);
            h.write_f32(self.shadow_blur);
        }
        h.finish()
    }
}

/// Parse `#RGB`, `#RGBA`, `#RRGGBB`, or `#RRGGBBAA` color strings into `[r, g, b, a]` in `0.0..=1.0`.
pub fn parse_text_color(raw: &str, fallback: [f32; 4]) -> [f32; 4] {
    ColorRgba::from_hex(raw)
        .map(|c| sanitize_rgba(c.to_array(), fallback))
        .unwrap_or(fallback)
}

/// Format normalized RGBA `[r, g, b, a]` as `#rrggbb` (when opaque) or `#rrggbbaa`.
pub fn rgba_to_hex(rgba: [f32; 4]) -> String {
    let c = sanitize_rgba(rgba, DEFAULT_TEXT_COLOR);
    ColorRgba::new(c[0], c[1], c[2], c[3]).to_hex()
}

/// Convert polar shadow `(distance_px, direction_degrees)` to screen-space `[dx, dy]`.
/// `0°` points right (`+x`), `90°` points down (`+y`), `45°` points down-right.
pub fn shadow_polar_to_offset(distance: f32, direction_degrees: f32) -> [f32; 2] {
    let d = sanitize_f32(distance, 0.0, 0.0, 200.0);
    let deg = sanitize_f32(direction_degrees, DEFAULT_TEXT_SHADOW_DIRECTION, -3600.0, 3600.0);
    let rad = deg.to_radians();
    [d * rad.cos(), d * rad.sin()]
}

/// Convert Cartesian shadow `[dx, dy]` to polar `(distance_px, direction_degrees in 0..360)`.
pub fn shadow_offset_to_polar(dx: f32, dy: f32) -> (f32, f32) {
    let x = sanitize_f32(dx, 0.0, -200.0, 200.0);
    let y = sanitize_f32(dy, 0.0, -200.0, 200.0);
    let dist = x.hypot(y);
    if dist <= 1e-4 {
        (0.0, DEFAULT_TEXT_SHADOW_DIRECTION)
    } else {
        (dist, y.atan2(x).to_degrees().rem_euclid(360.0))
    }
}

fn push_unique_family(out: &mut Vec<String>, name: &str) {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return;
    }
    if !out.iter().any(|existing| existing.eq_ignore_ascii_case(trimmed)) {
        out.push(trimmed.to_string());
    }
}

/// Build the ordered font-family fallback chain from `TextStripData` + optional project default.
pub fn resolve_font_families(
    data: &TextStripData,
    default_font_family: Option<&str>,
) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(list) = &data.font_families {
        for fam in list {
            push_unique_family(&mut out, fam);
        }
    }
    if out.is_empty() {
        if let Some(fam) = data.font_family.as_deref() {
            push_unique_family(&mut out, fam);
        }
    }
    if let Some(df) = default_font_family {
        push_unique_family(&mut out, df);
    }
    if out.is_empty() {
        out.push(DEFAULT_TEXT_FONT_FAMILY.to_string());
    }
    out
}

/// Sanitize all numeric and optional fields of a [`TextStripData`] in place so
/// NaN/Inf or out-of-range values can never destabilize shaping or rasterization.
pub fn sanitize_text_strip_data(data: &mut TextStripData) {
    data.size = if data.size.is_finite() {
        data.size.clamp(1.0, 512.0)
    } else {
        DEFAULT_TEXT_FONT_SIZE as f64
    };
    if let Some(w) = data.wrap_width {
        data.wrap_width = if w.is_finite() && w >= 20.0 {
            Some(w.clamp(20.0, 8192.0))
        } else {
            None
        };
    }
    if let Some(w) = data.font_weight {
        data.font_weight = Some(w.clamp(100, 900));
    }
    if let Some(t) = data.tracking {
        data.tracking = Some(sanitize_f32(t, DEFAULT_TEXT_TRACKING, -100.0, 200.0));
    }
    if let Some(lh) = data.line_height {
        data.line_height = Some(sanitize_f32(lh, DEFAULT_TEXT_LINE_HEIGHT, 0.5, 4.0));
    }
    if let Some(m) = data.box_margin {
        data.box_margin = Some(if m.is_finite() {
            m.clamp(0.0, 200.0)
        } else {
            DEFAULT_TEXT_BOX_MARGIN as f64
        });
    }
    if let Some(r) = data.background_roundness {
        data.background_roundness = Some(sanitize_f32(r, DEFAULT_TEXT_BOX_ROUNDNESS, 0.0, 200.0));
    }
    if let Some(out) = &mut data.outline {
        out.width = if out.width.is_finite() {
            out.width.clamp(0.0, 64.0)
        } else {
            0.0
        };
    }
    if let Some(sh) = &mut data.shadow {
        sh.dx = if sh.dx.is_finite() {
            sh.dx.clamp(-200.0, 200.0)
        } else {
            0.0
        };
        sh.dy = if sh.dy.is_finite() {
            sh.dy.clamp(-200.0, 200.0)
        } else {
            0.0
        };
        sh.blur = if sh.blur.is_finite() {
            sh.blur.clamp(0.0, 64.0)
        } else {
            0.0
        };
    }
    if let Some(d) = data.shadow_distance {
        data.shadow_distance = Some(sanitize_f32(d, 0.0, 0.0, 200.0));
    }
    if let Some(deg) = data.shadow_direction_degrees {
        data.shadow_direction_degrees = Some(sanitize_f32(
            deg,
            DEFAULT_TEXT_SHADOW_DIRECTION,
            -3600.0,
            3600.0,
        ));
    }
    if let Some(sw) = data.shadow_width {
        data.shadow_width = Some(sanitize_f32(sw, 0.0, 0.0, 64.0));
    }
    if let Some(fams) = &mut data.font_families {
        fams.retain(|f| !f.trim().is_empty());
        if fams.is_empty() {
            data.font_families = None;
        }
    }
}

/// Reset visual appearance properties on a [`TextStripData`] back to clean defaults
/// while preserving text content, font family chain, alignment, and direction.
pub fn reset_text_appearance(data: &mut TextStripData) {
    data.size = DEFAULT_TEXT_FONT_SIZE as f64;
    data.color = rgba_to_hex(DEFAULT_TEXT_COLOR);
    data.font_weight = Some(DEFAULT_TEXT_FONT_WEIGHT);
    data.bold = Some(false);
    data.font_style = Some(TextFontStyle::Normal);
    data.italic = Some(false);
    data.tracking = Some(DEFAULT_TEXT_TRACKING);
    data.line_height = Some(DEFAULT_TEXT_LINE_HEIGHT);
    data.box_enabled = Some(false);
    data.box_color = Some(rgba_to_hex(DEFAULT_TEXT_BOX_COLOR));
    data.box_margin = Some(DEFAULT_TEXT_BOX_MARGIN as f64);
    data.background_roundness = Some(DEFAULT_TEXT_BOX_ROUNDNESS);
    data.outline = None;
    data.shadow = None;
    data.shadow_distance = None;
    data.shadow_direction_degrees = None;
    data.shadow_width = None;
}

/// Resolve all typography properties, legacy compatibility fields, and numeric/color/step
/// keyframes for a `Clip` at clip-local time `local_t` (seconds).
///
/// Returns `None` if `clip.text` is `None`.
pub fn resolve_text_for_clip(
    clip: &Clip,
    local_t: f64,
    default_font_family: Option<&str>,
) -> Option<ResolvedText> {
    let data = clip.text.as_ref()?;
    let fallback_valign = if clip.kind == TrackKind::Caption {
        TextValign::Bottom
    } else {
        TextValign::Middle
    };
    Some(resolve_text_data(
        data,
        Some(clip),
        local_t,
        default_font_family,
        fallback_valign,
    ))
}

/// Resolve a [`TextStripData`] with optional owning [`Clip`] keyframes at `local_t`.
pub fn resolve_text_data(
    data: &TextStripData,
    clip: Option<&Clip>,
    local_t: f64,
    default_font_family: Option<&str>,
    fallback_valign: TextValign,
) -> ResolvedText {
    let eval_num = |key: &str| -> Option<f32> {
        clip.and_then(|c| evaluate_clip_property_at(c, key, local_t))
            .map(|v| v as f32)
            .filter(|v| v.is_finite())
    };
    let eval_col = |key: &str| -> Option<[f32; 4]> {
        clip.and_then(|c| evaluate_clip_color_at(c, key, local_t))
    };
    let eval_step = |key: &str| -> Option<String> {
        clip.and_then(|c| evaluate_clip_step_at(c, key, local_t))
            .map(str::to_string)
    };

    let content = eval_step("text.content").unwrap_or_else(|| data.text.clone());
    let font_families = resolve_font_families(data, default_font_family);

    let base_size = if data.size.is_finite() {
        data.size as f32
    } else {
        DEFAULT_TEXT_FONT_SIZE
    };
    let font_size = eval_num("text.fontSize")
        .or_else(|| eval_num("text.size"))
        .unwrap_or(base_size)
        .clamp(1.0, 512.0);

    let base_weight = data.font_weight.unwrap_or_else(|| {
        if data.bold == Some(true) {
            BOLD_TEXT_FONT_WEIGHT
        } else {
            DEFAULT_TEXT_FONT_WEIGHT
        }
    });
    let font_weight = eval_num("text.fontWeight")
        .map(|v| v.round().clamp(100.0, 900.0) as u16)
        .unwrap_or_else(|| base_weight.clamp(100, 900));

    let base_style = data.font_style.unwrap_or_else(|| {
        if data.italic == Some(true) {
            TextFontStyle::Italic
        } else {
            TextFontStyle::Normal
        }
    });
    let font_style = eval_step("text.fontStyle")
        .and_then(|s| TextFontStyle::from_wire(&s))
        .unwrap_or(base_style);

    let base_dir = data.direction.unwrap_or(TextDirection::Horizontal);
    let direction = eval_step("text.direction")
        .and_then(|s| TextDirection::from_wire(&s))
        .unwrap_or(base_dir);

    let tracking = sanitize_f32(
        eval_num("text.tracking")
            .unwrap_or_else(|| data.tracking.unwrap_or(DEFAULT_TEXT_TRACKING)),
        DEFAULT_TEXT_TRACKING,
        -100.0,
        200.0,
    );

    let line_height = sanitize_f32(
        eval_num("text.lineHeight")
            .unwrap_or_else(|| data.line_height.unwrap_or(DEFAULT_TEXT_LINE_HEIGHT)),
        DEFAULT_TEXT_LINE_HEIGHT,
        0.5,
        4.0,
    );

    let wrap_width = data
        .wrap_width
        .filter(|w| w.is_finite() && *w >= 20.0)
        .map(|w| (w as f32).clamp(20.0, 8192.0));

    let color = sanitize_rgba(
        eval_col("text.color")
            .unwrap_or_else(|| parse_text_color(&data.color, DEFAULT_TEXT_COLOR)),
        DEFAULT_TEXT_COLOR,
    );

    let box_enabled = data.box_enabled.unwrap_or(false);
    let box_color = sanitize_rgba(
        eval_col("text.boxColor").unwrap_or_else(|| {
            data.box_color
                .as_deref()
                .map(|c| parse_text_color(c, DEFAULT_TEXT_BOX_COLOR))
                .unwrap_or(DEFAULT_TEXT_BOX_COLOR)
        }),
        DEFAULT_TEXT_BOX_COLOR,
    );
    let box_margin = sanitize_f32(
        eval_num("text.boxMargin").unwrap_or_else(|| {
            data.box_margin
                .map(|v| v as f32)
                .unwrap_or(DEFAULT_TEXT_BOX_MARGIN)
        }),
        DEFAULT_TEXT_BOX_MARGIN,
        0.0,
        200.0,
    );
    let box_roundness = sanitize_f32(
        eval_num("text.boxRoundness")
            .unwrap_or_else(|| data.background_roundness.unwrap_or(DEFAULT_TEXT_BOX_ROUNDNESS)),
        DEFAULT_TEXT_BOX_ROUNDNESS,
        0.0,
        200.0,
    );

    let base_outline_w = data
        .outline
        .as_ref()
        .map(|o| o.width as f32)
        .unwrap_or(0.0);
    let outline_width = sanitize_f32(
        eval_num("text.outlineWidth").unwrap_or(base_outline_w),
        0.0,
        0.0,
        64.0,
    );
    let outline_color = sanitize_rgba(
        eval_col("text.outlineColor").unwrap_or_else(|| {
            data.outline
                .as_ref()
                .map(|o| parse_text_color(&o.color, DEFAULT_TEXT_OUTLINE_COLOR))
                .unwrap_or(DEFAULT_TEXT_OUTLINE_COLOR)
        }),
        DEFAULT_TEXT_OUTLINE_COLOR,
    );
    let outline_enabled = outline_width > 0.01 && outline_color[3] > 0.001;

    // Shadow: support both polar (distance/direction/width) and legacy Cartesian (dx/dy/blur).
    let (legacy_dx, legacy_dy, legacy_blur) = data
        .shadow
        .as_ref()
        .map(|s| (s.dx as f32, s.dy as f32, s.blur as f32))
        .unwrap_or((0.0, 0.0, 0.0));
    let (legacy_dist, legacy_deg) = shadow_offset_to_polar(legacy_dx, legacy_dy);

    let kf_shadow_dist = eval_num("text.shadowDistance");
    let kf_shadow_dir = eval_num("text.shadowDirection");
    let kf_shadow_dx = eval_num("text.shadowDx");
    let kf_shadow_dy = eval_num("text.shadowDy");

    let use_polar = data.shadow_distance.is_some()
        || data.shadow_direction_degrees.is_some()
        || kf_shadow_dist.is_some()
        || kf_shadow_dir.is_some();

    let (shadow_offset, shadow_distance, shadow_direction_degrees) = if use_polar {
        let dist = sanitize_f32(
            kf_shadow_dist.unwrap_or_else(|| data.shadow_distance.unwrap_or(legacy_dist)),
            0.0,
            0.0,
            200.0,
        );
        let deg = sanitize_f32(
            kf_shadow_dir
                .unwrap_or_else(|| data.shadow_direction_degrees.unwrap_or(legacy_deg)),
            DEFAULT_TEXT_SHADOW_DIRECTION,
            -3600.0,
            3600.0,
        );
        (shadow_polar_to_offset(dist, deg), dist, deg)
    } else {
        let dx = sanitize_f32(kf_shadow_dx.unwrap_or(legacy_dx), 0.0, -200.0, 200.0);
        let dy = sanitize_f32(kf_shadow_dy.unwrap_or(legacy_dy), 0.0, -200.0, 200.0);
        let (dist, deg) = shadow_offset_to_polar(dx, dy);
        ([dx, dy], dist, deg)
    };

    let shadow_width = sanitize_f32(
        eval_num("text.shadowWidth").unwrap_or_else(|| data.shadow_width.unwrap_or(0.0)),
        0.0,
        0.0,
        64.0,
    );
    let shadow_blur = sanitize_f32(
        eval_num("text.shadowBlur").unwrap_or(legacy_blur),
        0.0,
        0.0,
        64.0,
    );
    let shadow_color = sanitize_rgba(
        eval_col("text.shadowColor").unwrap_or_else(|| {
            data.shadow
                .as_ref()
                .map(|s| parse_text_color(&s.color, DEFAULT_TEXT_SHADOW_COLOR))
                .unwrap_or(DEFAULT_TEXT_SHADOW_COLOR)
        }),
        DEFAULT_TEXT_SHADOW_COLOR,
    );
    let shadow_active_geometry =
        shadow_distance > 0.01 || shadow_width > 0.01 || shadow_blur > 0.01;
    let shadow_enabled = shadow_active_geometry
        && shadow_color[3] > 0.001
        && (data.shadow.is_some()
            || data.shadow_distance.is_some()
            || data.shadow_width.is_some()
            || kf_shadow_dist.is_some()
            || eval_num("text.shadowWidth").is_some()
            || eval_num("text.shadowBlur").is_some());

    let mut resolved = ResolvedText {
        content,
        font_families,
        font_size,
        font_weight,
        font_style,
        tracking,
        line_height,
        align: data.align,
        valign: data.valign.unwrap_or(fallback_valign),
        direction,
        wrap_width,
        color,
        box_enabled,
        box_color,
        box_margin,
        box_roundness,
        outline_enabled,
        outline_color,
        outline_width,
        shadow_enabled,
        shadow_color,
        shadow_offset,
        shadow_distance,
        shadow_direction_degrees,
        shadow_width,
        shadow_blur,
        content_hash: 0,
    };
    resolved.content_hash = resolved.compute_content_hash();
    resolved
}

fn sanitize_f32(v: f32, default: f32, min: f32, max: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        default
    }
}

fn sanitize_rgba(c: [f32; 4], default: [f32; 4]) -> [f32; 4] {
    [
        sanitize_f32(c[0], default[0], 0.0, 1.0),
        sanitize_f32(c[1], default[1], 0.0, 1.0),
        sanitize_f32(c[2], default[2], 0.0, 1.0),
        sanitize_f32(c[3], default[3], 0.0, 1.0),
    ]
}

/// Deterministic 64-bit FNV-1a hasher (independent of `std::hash::RandomState`).
struct Fnv1a(u64);

impl Fnv1a {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    fn new() -> Self {
        Self(Self::OFFSET_BASIS)
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(Self::PRIME);
        }
    }

    fn write_u8(&mut self, v: u8) {
        self.write_bytes(&[v]);
    }

    fn write_u16(&mut self, v: u16) {
        self.write_bytes(&v.to_le_bytes());
    }

    fn write_u64(&mut self, v: u64) {
        self.write_bytes(&v.to_le_bytes());
    }

    fn write_f32(&mut self, v: f32) {
        // Canonicalize -0.0 -> 0.0 and quantize to 1e-4 to avoid floating noise.
        let clean = if !v.is_finite() || v == 0.0 {
            0.0_f32
        } else {
            (v * 1000.0).round() / 1000.0
        };
        let canon = if clean == 0.0 { 0.0_f32 } else { clean };
        self.write_bytes(&canon.to_bits().to_le_bytes());
    }

    fn write_rgba(&mut self, c: [f32; 4]) {
        for ch in c {
            self.write_f32(ch);
        }
    }

    fn write_str(&mut self, s: &str) {
        self.write_u64(s.len() as u64);
        self.write_bytes(s.as_bytes());
    }

    fn finish(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{
        ColorKeyframe, EasingType, Keyframe, StepKeyframe, TextOutline, TextShadow, TrackKind,
    };
    use std::collections::BTreeMap;

    fn make_legacy_text_clip() -> Clip {
        let mut clip = Clip::new("txt-1", "v1", TrackKind::Video, "Title", 0.0, 5.0);
        clip.text = Some(TextStripData {
            text: "Hello Legacy".to_string(),
            size: 64.0,
            color: "#ff8844".to_string(),
            align: TextAlign::Center,
            valign: Some(TextValign::Middle),
            wrap_width: Some(900.0),
            outline: Some(TextOutline {
                width: 3.0,
                color: "#112233".to_string(),
            }),
            shadow: Some(TextShadow {
                dx: 4.0,
                dy: 3.0,
                blur: 6.0,
                color: "#000000cc".to_string(),
            }),
            font_family: Some("Inter".to_string()),
            bold: Some(true),
            italic: Some(true),
            box_enabled: Some(true),
            box_color: Some("#181825".to_string()),
            box_margin: Some(14.0),
            ..TextStripData::default()
        });
        clip
    }

    #[test]
    fn legacy_text_strip_data_resolves_backward_compatibly() {
        let clip = make_legacy_text_clip();
        let r = resolve_text_for_clip(&clip, 1.0, Some("DejaVu Sans")).expect("resolved text");
        assert_eq!(r.content, "Hello Legacy");
        assert_eq!(r.font_families, vec!["Inter".to_string(), "DejaVu Sans".to_string()]);
        assert_eq!(r.font_size, 64.0);
        assert_eq!(r.font_weight, 700, "bold: Some(true) maps to 700");
        assert_eq!(r.font_style, TextFontStyle::Italic, "italic: Some(true) maps to Italic");
        assert_eq!(r.direction, TextDirection::Horizontal);
        assert_eq!(r.tracking, 0.0);
        assert_eq!(r.line_height, DEFAULT_TEXT_LINE_HEIGHT);
        assert!(r.box_enabled);
        assert_eq!(r.box_margin, 14.0);
        assert_eq!(r.box_roundness, DEFAULT_TEXT_BOX_ROUNDNESS);
        assert!(r.outline_enabled);
        assert_eq!(r.outline_width, 3.0);
        assert!(r.shadow_enabled);
        assert!((r.shadow_offset[0] - 4.0).abs() < 1e-4);
        assert!((r.shadow_offset[1] - 3.0).abs() < 1e-4);
        assert!((r.shadow_distance - 5.0).abs() < 1e-3, "3-4-5 triangle distance");
        assert_eq!(r.shadow_blur, 6.0);
        assert_eq!(r.shadow_width, 0.0);
        assert!(r.shadow_color[3] > 0.79 && r.shadow_color[3] < 0.81);
    }

    #[test]
    fn polar_shadow_and_explicit_weight_style_override_legacy() {
        let mut clip = make_legacy_text_clip();
        let txt = clip.text.as_mut().unwrap();
        txt.font_families = Some(vec!["SF Pro Display".into(), "Roboto".into()]);
        txt.font_weight = Some(300);
        txt.font_style = Some(TextFontStyle::Oblique);
        txt.tracking = Some(4.5);
        txt.line_height = Some(1.5);
        txt.direction = Some(TextDirection::Vertical);
        txt.background_roundness = Some(18.0);
        txt.shadow_distance = Some(10.0);
        txt.shadow_direction_degrees = Some(90.0); // straight down
        txt.shadow_width = Some(2.5);

        let r = resolve_text_for_clip(&clip, 0.0, Some("Roboto")).unwrap();
        assert_eq!(r.font_families, vec!["SF Pro Display", "Roboto"]);
        assert_eq!(r.font_weight, 300);
        assert_eq!(r.font_style, TextFontStyle::Oblique);
        assert_eq!(r.tracking, 4.5);
        assert_eq!(r.line_height, 1.5);
        assert_eq!(r.direction, TextDirection::Vertical);
        assert_eq!(r.box_roundness, 18.0);
        assert!(r.shadow_offset[0].abs() < 1e-3);
        assert!((r.shadow_offset[1] - 10.0).abs() < 1e-3);
        assert_eq!(r.shadow_width, 2.5);
    }

    #[test]
    fn keyframes_resolve_numeric_color_and_step_tracks() {
        let mut clip = make_legacy_text_clip();
        let mut num_kfs = BTreeMap::new();
        let kf = |id: &str, time: f64, value: f64| Keyframe {
            id: id.into(),
            time,
            value,
            easing: EasingType::Linear,
        };
        num_kfs.insert("text.fontSize".into(), vec![kf("a", 0.0, 40.0), kf("b", 2.0, 80.0)]);
        num_kfs.insert("text.fontWeight".into(), vec![kf("a", 0.0, 200.0), kf("b", 2.0, 800.0)]);
        num_kfs.insert("text.tracking".into(), vec![kf("a", 0.0, 0.0), kf("b", 2.0, 10.0)]);
        num_kfs.insert("text.lineHeight".into(), vec![kf("a", 0.0, 1.0), kf("b", 2.0, 2.0)]);
        num_kfs.insert("text.boxMargin".into(), vec![kf("a", 0.0, 8.0), kf("b", 2.0, 24.0)]);
        num_kfs.insert("text.boxRoundness".into(), vec![kf("a", 0.0, 4.0), kf("b", 2.0, 20.0)]);
        num_kfs.insert("text.outlineWidth".into(), vec![kf("a", 0.0, 2.0), kf("b", 2.0, 10.0)]);
        num_kfs.insert("text.shadowDistance".into(), vec![kf("a", 0.0, 0.0), kf("b", 2.0, 20.0)]);
        num_kfs.insert("text.shadowDirection".into(), vec![kf("a", 0.0, 0.0), kf("b", 2.0, 180.0)]);
        num_kfs.insert("text.shadowWidth".into(), vec![kf("a", 0.0, 0.0), kf("b", 2.0, 6.0)]);
        num_kfs.insert("text.shadowBlur".into(), vec![kf("a", 0.0, 2.0), kf("b", 2.0, 14.0)]);
        clip.keyframes = Some(num_kfs);

        let mut col_kfs = BTreeMap::new();
        let ckf = |id: &str, time: f64, value: [f32; 4]| ColorKeyframe {
            id: id.into(),
            time,
            value,
            easing: EasingType::Linear,
        };
        col_kfs.insert(
            "text.color".into(),
            vec![ckf("c0", 0.0, [0.0, 0.0, 0.0, 1.0]), ckf("c1", 2.0, [1.0, 0.5, 0.0, 1.0])],
        );
        col_kfs.insert(
            "text.boxColor".into(),
            vec![ckf("b0", 0.0, [0.0, 0.0, 1.0, 1.0]), ckf("b1", 2.0, [0.0, 1.0, 0.0, 1.0])],
        );
        col_kfs.insert(
            "text.outlineColor".into(),
            vec![ckf("o0", 0.0, [1.0, 0.0, 0.0, 1.0]), ckf("o1", 2.0, [1.0, 1.0, 1.0, 1.0])],
        );
        col_kfs.insert(
            "text.shadowColor".into(),
            vec![ckf("s0", 0.0, [0.0, 0.0, 0.0, 0.2]), ckf("s1", 2.0, [0.0, 0.0, 0.0, 1.0])],
        );
        clip.color_keyframes = Some(col_kfs);

        let mut step_kfs = BTreeMap::new();
        step_kfs.insert(
            "text.content".into(),
            vec![
                StepKeyframe {
                    id: "t0".into(),
                    time: 0.0,
                    value: "First".into(),
                },
                StepKeyframe {
                    id: "t1".into(),
                    time: 1.0,
                    value: "Second".into(),
                },
            ],
        );
        step_kfs.insert(
            "text.direction".into(),
            vec![StepKeyframe {
                id: "d1".into(),
                time: 0.5,
                value: "vertical".into(),
            }],
        );
        clip.step_keyframes = Some(step_kfs);

        let mid = resolve_text_for_clip(&clip, 1.0, None).unwrap();
        assert_eq!(mid.content, "Second");
        assert_eq!(mid.direction, TextDirection::Vertical);
        assert!((mid.font_size - 60.0).abs() < 1e-3);
        assert_eq!(mid.font_weight, 500);
        assert!((mid.tracking - 5.0).abs() < 1e-3);
        assert!((mid.line_height - 1.5).abs() < 1e-3);
        assert!((mid.box_margin - 16.0).abs() < 1e-3);
        assert!((mid.box_roundness - 12.0).abs() < 1e-3);
        assert!((mid.outline_width - 6.0).abs() < 1e-3);
        assert!((mid.shadow_distance - 10.0).abs() < 1e-3);
        assert!((mid.shadow_direction_degrees - 90.0).abs() < 1e-3);
        assert!(mid.shadow_offset[0].abs() < 1e-3);
        assert!((mid.shadow_offset[1] - 10.0).abs() < 1e-3);
        assert!((mid.shadow_width - 3.0).abs() < 1e-3);
        assert!((mid.shadow_blur - 8.0).abs() < 1e-3);
        assert!((mid.color[0] - 0.5).abs() < 1e-3);
        assert!((mid.color[1] - 0.25).abs() < 1e-3);
        assert!((mid.box_color[1] - 0.5).abs() < 1e-3);
        assert!((mid.box_color[2] - 0.5).abs() < 1e-3);
        assert!((mid.outline_color[1] - 0.5).abs() < 1e-3);
        assert!((mid.shadow_color[3] - 0.6).abs() < 1e-3);
    }

    #[test]
    fn content_hash_is_deterministic_and_invalidates_on_any_change() {
        let clip_a = make_legacy_text_clip();
        let r1 = resolve_text_for_clip(&clip_a, 0.0, None).unwrap();
        let r2 = resolve_text_for_clip(&clip_a, 0.0, None).unwrap();
        assert_eq!(r1.content_hash, r2.content_hash);

        let mut clip_b = make_legacy_text_clip();
        clip_b.text.as_mut().unwrap().text = "Hello Changed".into();
        assert_ne!(
            r1.content_hash,
            resolve_text_for_clip(&clip_b, 0.0, None).unwrap().content_hash
        );

        let mut clip_c = make_legacy_text_clip();
        clip_c.text.as_mut().unwrap().tracking = Some(2.0);
        assert_ne!(
            r1.content_hash,
            resolve_text_for_clip(&clip_c, 0.0, None).unwrap().content_hash
        );

        let mut clip_d = make_legacy_text_clip();
        clip_d.text.as_mut().unwrap().background_roundness = Some(24.0);
        assert_ne!(
            r1.content_hash,
            resolve_text_for_clip(&clip_d, 0.0, None).unwrap().content_hash
        );

        let mut clip_e = make_legacy_text_clip();
        clip_e.text.as_mut().unwrap().direction = Some(TextDirection::Vertical);
        assert_ne!(
            r1.content_hash,
            resolve_text_for_clip(&clip_e, 0.0, None).unwrap().content_hash
        );
    }

    #[test]
    fn decoration_outset_accounts_for_outline_and_offset_shadow() {
        let clip = make_legacy_text_clip();
        let r = resolve_text_for_clip(&clip, 0.0, None).unwrap();
        let [l, t, ri, b] = r.decoration_outset();
        // shadow blur=6 -> spread = ceil(6*2.5)+2 = 17; dx=+4 -> right >= 21, dy=+3 -> bottom >= 20
        assert!(l >= 17.0, "left={l}");
        assert!(t >= 17.0, "top={t}");
        assert!(ri >= 21.0, "right={ri}");
        assert!(b >= 20.0, "bottom={b}");
    }

    #[test]
    fn sanitize_clamps_nan_and_out_of_range_values() {
        let mut data = TextStripData {
            text: "Test".into(),
            size: f64::NAN,
            color: "#ffffff".into(),
            align: TextAlign::Left,
            valign: None,
            wrap_width: Some(f64::INFINITY),
            outline: Some(TextOutline {
                width: -5.0,
                color: "#000000".into(),
            }),
            shadow: Some(TextShadow {
                dx: f64::NAN,
                dy: 9999.0,
                blur: -10.0,
                color: "#000000".into(),
            }),
            font_family: None,
            bold: None,
            italic: None,
            box_enabled: Some(true),
            box_color: None,
            box_margin: Some(f64::NEG_INFINITY),
            font_families: Some(vec!["  ".into(), "Inter".into()]),
            font_style: None,
            font_weight: Some(1200),
            tracking: Some(f32::NAN),
            line_height: Some(0.01),
            direction: None,
            background_roundness: Some(-20.0),
            shadow_distance: Some(999.0),
            shadow_direction_degrees: Some(f32::INFINITY),
            shadow_width: Some(100.0),
        };
        sanitize_text_strip_data(&mut data);
        assert_eq!(data.size, DEFAULT_TEXT_FONT_SIZE as f64);
        assert_eq!(data.wrap_width, None);
        assert_eq!(data.font_weight, Some(900));
        assert_eq!(data.tracking, Some(DEFAULT_TEXT_TRACKING));
        assert_eq!(data.line_height, Some(0.5));
        assert_eq!(data.background_roundness, Some(0.0));
        assert_eq!(data.shadow_distance, Some(200.0));
        assert_eq!(data.shadow_width, Some(64.0));
        assert_eq!(data.font_families, Some(vec!["Inter".to_string()]));
    }
}
