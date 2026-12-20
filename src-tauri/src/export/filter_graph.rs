//! Extended (Blender-style VSE) FFmpeg filter graph builder for Task 05.
//!
//! This module is only used when [`crate::export::ffmpeg::has_extended_sequences`]
//! reports that a manifest uses features beyond the legacy A-cut/B-cut/Voice
//! model. Legacy manifests keep going through the byte-for-byte existing graph
//! builder in `ffmpeg.rs`.
//!
//! Pipeline overview:
//! 1. Gather inputs in channel order (bottom -> top), then by `timelineStart`.
//! 2. Build one full-frame RGBA chain per visual strip (local PTS starting at 0).
//! 3. Resolve and build effect-strip chains from lower-channel inputs.
//! 4. Composite channels bottom -> top onto an RGBA black base (overlay for
//!    normal/alpha-over; split + trim + blend + overlay for other blend modes).
//! 5. Mix audio from every sound/movie strip on any channel.
//! 6. Convert the accumulated composite to `yuv420p` as `[vout]`.
//!
//! ## Known approximations (parity with the preview compositor)
//! - **Text**: `drawtext` has no native wrapping, so text is pre-wrapped in
//!   Rust using the preview's default glyph-width estimate
//!   (`glyph_width = font_size * 0.55`) over `min(frame_width, wrap_width)` and
//!   joined with real newlines. `font=Sans` relies on fontconfig. Shadow blur is
//!   ignored (only `shadowx`/`shadowy`/`shadowcolor` are exported). Special
//!   characters `\`, `:`, `'` and `%` are backslash-escaped.
//! - **Gamma crossfade**: approximated with `xfade=transition=fade` in sRGB
//!   space, matching the preview compositor's documented sRGB lerp.
//! - **Wipe transitions**: mapped to `xfade` transition names; unmatched
//!   `single`/`double` angles snap to the nearest 90° quadrant:
//!   - `single`: 0° -> `wipeleft`, 90° -> `wipeup`, 180° -> `wiperight`,
//!     270° -> `wipedown`
//!   - `double`: 0° -> `slideleft`, 90° -> `slideup`, 180° -> `slideright`,
//!     270° -> `slidedown`
//!   - `iris` -> `circleopen`, `clock` -> `radial`
//! - **Rotation resampling**: `rotate` uses FFmpeg's default bilinear
//!   interpolation; `filter=nearest` sets `bilinear=0` on `rotate` and uses
//!   `scale=...:flags=neighbor` where supported.
//! - **Blur mapping**: preview blur radius in pixels maps to Gaussian
//!   `gblur` sigma = radius/2 for strip blur modifiers and `gaussian_blur`
//!   effects; `glow` uses sigma = `effect.blur` (default 8) and a per-channel
//!   `lutrgb` bright-pass threshold approximating the preview luma cutoff.
//! - **Color mix**: exported as a static `blend=all_mode=normal:all_opacity=<f>`
//!   using `effect.power` when present, else the midpoint `0.5` (preview varies
//!   the factor with effect progress when `power` is unset).
//! - **Crop**: applied after the legacy contain+pad fit, in the exporter's
//!   geometry order (crop -> mirror -> scale -> rotate -> appearance).
//! - **Motion overlays**: the rendered PNG sequence is full-timeline aligned.
//!   In the extended pipeline each motion strip's overlay copy is gated to its
//!   `[timelineStart, start + duration]` window at the strip's channel position.
//! - **Adjustment opacity** is applied on the filtered copy with
//!   `colorchannelmixer=aa=<opacity>`; non-normal blend modes blend the
//!   adjusted window against the original window before recombining.
//! - **Speed**: video uses `setpts=PTS/<speed>`; audio uses `atempo` steps,
//!   split into factors clamped to `0.5..=2.0` when outside that range.
//! - **Alpha/opacity & blend modes**: strip opacity is applied with
//!   `colorchannelmixer=aa=<opacity>` on the RGBA strip chain. Non-normal blend
//!   modes convert both inputs to planar `gbrap`, blend only the RGB planes
//!   (`c0_mode`/`c1_mode`/`c2_mode`) while passing through the top strip's
//!   alpha (`c3_expr=B`), and composite the result over the backdrop with
//!   `overlay=...:format=rgb` so opacity and transparent padding around
//!   rotated, scaled, or text strips are preserved without alpha saturation or
//!   padding bleed.
//! - **Effect input windows**: effect strips consume their input strips only
//!   during the effect's `[start, end]` window; any unconsumed portions of an
//!   input strip remain visible on its channel, and shared strip pads are split
//!   with `split=N` whenever multiple consumers (base layer segments and/or
//!   multiple effects) read the same chain.

use super::ffmpeg::{
    build_audio_chain, detect_overlay_sequence, format_rate, format_sec, resolve_clip_path,
    DEFAULT_EXPORT_CRF,
};
use crate::models::project::{
    channel_of_track, infer_strip_type, BlendMode, Clip, EffectStripType, ExportRequest,
    ProjectManifest, StripEffect, StripFilter, StripModifierType, StripType, TextAlign, TextValign,
    Track, TrackKind, WipeTransition,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;

const BOUNDARY_EPSILON: f64 = 1e-9;
/// Minimum duration (seconds) for a residual unconsumed strip window after
/// subtracting effect windows; avoids zero-duration `trim` segments after
/// 3-decimal formatting.
const MIN_REMAINING_WINDOW: f64 = 1e-3;

/// Format a finite number with fixed 3-decimal precision for filter arguments.
fn num(value: f64) -> String {
    if value.is_finite() {
        format!("{:.3}", value)
    } else {
        "0.000".to_string()
    }
}

fn safe_start(clip: &Clip) -> f64 {
    if clip.timeline_start.is_finite() {
        clip.timeline_start.max(0.0)
    } else {
        0.0
    }
}

fn safe_duration(clip: &Clip) -> f64 {
    if clip.duration.is_finite() {
        clip.duration.max(0.0)
    } else {
        0.0
    }
}

fn safe_source_in(clip: &Clip) -> f64 {
    if clip.source_in.is_finite() {
        clip.source_in.max(0.0)
    } else {
        0.0
    }
}

fn effective_strip_type(clip: &Clip) -> StripType {
    clip.strip_type.unwrap_or_else(|| infer_strip_type(clip))
}

fn legacy_kind_channel(kind: TrackKind) -> i32 {
    match kind {
        TrackKind::Voice => 1,
        TrackKind::ACut => 2,
        TrackKind::BCut => 3,
        TrackKind::MotionGfx => 4,
        TrackKind::Channel => 1,
    }
}

fn has_source(clip: &Clip) -> bool {
    clip.source_path
        .as_deref()
        .map(|source| !source.trim().is_empty())
        .unwrap_or(false)
}

fn track_for_clip<'a>(manifest: &'a ProjectManifest, clip: &Clip) -> Option<&'a Track> {
    manifest.tracks.iter().find(|track| track.id == clip.track_id)
}

fn channel_for_track(track: &Track, tracks: &[Track]) -> i32 {
    channel_of_track(track, tracks).max(1)
}

/// Map a Task 01 blend mode to an FFmpeg `blend` filter `all_mode` value.
///
/// Keep in sync with `BLEND_MODES` in `src/types/project.ts` (Task 10 parity).
pub(crate) fn ffmpeg_blend_mode(mode: BlendMode) -> &'static str {
    match mode {
        BlendMode::Normal | BlendMode::AlphaOver => "normal",
        BlendMode::Add => "addition",
        BlendMode::Multiply => "multiply",
        BlendMode::Screen => "screen",
        BlendMode::Overlay => "overlay",
        BlendMode::Darken => "darken",
        BlendMode::Lighten => "lighten",
        BlendMode::SoftLight => "softlight",
        BlendMode::HardLight => "hardlight",
        BlendMode::Difference => "difference",
        BlendMode::Exclusion => "exclusion",
        BlendMode::ColorDodge => "dodge",
        BlendMode::ColorBurn => "burn",
    }
}

/// `normal` and `alpha_over` composite onto the running accumulator with
/// `overlay` (alpha-aware); every other mode uses `blend`.
pub(crate) fn blend_uses_overlay(mode: BlendMode) -> bool {
    matches!(mode, BlendMode::Normal | BlendMode::AlphaOver)
}

fn clip_blend_mode(clip: &Clip) -> BlendMode {
    clip.blend_mode.unwrap_or_default()
}

fn scale_flags(filter: StripFilter) -> &'static str {
    match filter {
        StripFilter::Nearest => "neighbor",
        StripFilter::Bilinear => "bilinear",
        StripFilter::Bicubic => "bicubic",
    }
}

fn escape_drawtext(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            ':' => out.push_str("\\:"),
            '\'' => out.push_str("\\'"),
            '%' => out.push_str("\\%"),
            other => out.push(other),
        }
    }
    out
}

/// Normalize a CSS-ish color (`#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`)
/// into syntax FFmpeg accepts (`#rrggbb` / `#rrggbb@alpha`).
pub(crate) fn ffmpeg_color(raw: &str, default: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return default.to_string();
    }

    let lower = trimmed.to_ascii_lowercase();
    if let Some(inner) = lower
        .strip_prefix("rgba(")
        .or_else(|| lower.strip_prefix("rgb("))
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let parts: Vec<f64> = inner
            .split(',')
            .filter_map(|part| part.trim().parse::<f64>().ok())
            .collect();
        if parts.len() >= 3 {
            let r = parts[0].clamp(0.0, 255.0).round() as u8;
            let g = parts[1].clamp(0.0, 255.0).round() as u8;
            let b = parts[2].clamp(0.0, 255.0).round() as u8;
            if let Some(alpha) = parts.get(3).copied() {
                let alpha = alpha.clamp(0.0, 1.0);
                if alpha < 0.999 {
                    return format!("#{r:02x}{g:02x}{b:02x}@{}", num(alpha));
                }
            }
            return format!("#{r:02x}{g:02x}{b:02x}");
        }
    }

    if let Some(digits) = trimmed.strip_prefix('#') {
        if digits.chars().all(|ch| ch.is_ascii_hexdigit()) {
            match digits.len() {
                3 => {
                    let mut expanded = String::from("#");
                    for ch in digits.chars() {
                        expanded.push(ch);
                        expanded.push(ch);
                    }
                    return expanded;
                }
                4 => {
                    let mut expanded = String::from("#");
                    let chars: Vec<char> = digits.chars().collect();
                    for ch in &chars[..3] {
                        expanded.push(*ch);
                        expanded.push(*ch);
                    }
                    let alpha = u8::from_str_radix(&format!("{}{}", chars[3], chars[3]), 16)
                        .unwrap_or(255) as f64
                        / 255.0;
                    if alpha < 0.999 {
                        expanded.push('@');
                        expanded.push_str(&num(alpha));
                    }
                    return expanded;
                }
                6 => return trimmed.to_string(),
                8 => {
                    let rgb = &digits[..6];
                    let alpha = u8::from_str_radix(&digits[6..], 16).unwrap_or(255) as f64 / 255.0;
                    return if alpha < 0.999 {
                        format!("#{rgb}@{}", num(alpha))
                    } else {
                        format!("#{rgb}")
                    };
                }
                _ => {}
            }
        }
    }

    trimmed.to_string()
}

/// Word-wrap text using the preview's default glyph-width estimate
/// (`chars * font_size * 0.55`). Mirrors `wrapTextLines` in
/// `src/engine/compositor.ts`.
pub(crate) fn wrap_text_lines(text: &str, max_width: f64, font_size: f64) -> Vec<String> {
    let width = if max_width.is_finite() && max_width > 0.0 {
        max_width
    } else {
        1.0
    };
    let size = if font_size.is_finite() && font_size > 0.0 {
        font_size
    } else {
        1.0
    };
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let paragraph = paragraph.strip_suffix('\r').unwrap_or(paragraph);
        let words: Vec<&str> = paragraph.split_whitespace().collect();
        if words.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut current = String::new();
        for word in words {
            let next = if current.is_empty() {
                word.to_string()
            } else {
                format!("{current} {word}")
            };
            let measured = next.chars().count() as f64 * size * 0.55;
            if current.is_empty() || measured <= width {
                current = next;
            } else {
                lines.push(current);
                current = word.to_string();
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn build_text_filter(clip: &Clip, width: u32, height: u32) -> String {
    let data = clip.text.as_ref();
    let raw_text = data.map(|d| d.text.as_str()).unwrap_or("");
    let size = data
        .map(|d| d.size)
        .filter(|size| size.is_finite() && *size > 0.0)
        .unwrap_or(height as f64 * 0.05);
    let color = ffmpeg_color(
        data.map(|d| d.color.as_str()).unwrap_or(""),
        "#FFFFFF",
    );
    let align = data.map(|d| d.align).unwrap_or(TextAlign::Left);
    let valign = data.and_then(|d| d.valign).unwrap_or(TextValign::Top);
    let wrap_width = data
        .and_then(|d| d.wrap_width)
        .filter(|width| width.is_finite() && *width > 0.0);

    let frame_width = width as f64;
    let box_width = match wrap_width {
        Some(wrap) => wrap.min(frame_width),
        None => frame_width,
    };
    let margin_x = ((frame_width - box_width) / 2.0).max(0.0);
    let lines = wrap_text_lines(raw_text, box_width, size);
    let escaped = escape_drawtext(&lines.join("\n"));

    let x = match align {
        TextAlign::Left => num(margin_x),
        TextAlign::Center => "(w-text_w)/2".to_string(),
        TextAlign::Right => format!("w-text_w-{}", num(margin_x)),
    };
    let y = match valign {
        TextValign::Top => "0".to_string(),
        TextValign::Middle => "(h-text_h)/2".to_string(),
        TextValign::Bottom => "h-text_h".to_string(),
    };
    let font_size = size.round().max(1.0) as i64;
    let line_spacing = num(size * 0.2);

    let mut filter = format!(
        "drawtext=text='{}':font=Sans:fontsize={}:fontcolor={}:x={}:y={}:line_spacing={}",
        escaped, font_size, color, x, y, line_spacing
    );

    if let Some(outline) = data.and_then(|d| d.outline.as_ref()) {
        let border = outline.width.max(0.0).round() as i64;
        if border > 0 {
            filter.push_str(&format!(
                ":borderw={}:bordercolor={}",
                border,
                ffmpeg_color(&outline.color, "black")
            ));
        }
    }

    if let Some(shadow) = data.and_then(|d| d.shadow.as_ref()) {
        let dx = if shadow.dx.is_finite() {
            shadow.dx.round() as i64
        } else {
            0
        };
        let dy = if shadow.dy.is_finite() {
            shadow.dy.round() as i64
        } else {
            0
        };
        filter.push_str(&format!(
            ":shadowx={}:shadowy={}:shadowcolor={}",
            dx,
            dy,
            ffmpeg_color(&shadow.color, "black@0.5")
        ));
    }

    filter
}

fn geometry_filters(clip: &Clip) -> Vec<String> {
    let mut filters = Vec::new();
    let strip_filter = clip.filter.unwrap_or_default();
    let flags = scale_flags(strip_filter);

    if let Some(crop) = &clip.crop {
        let left = if crop.left.is_finite() {
            crop.left.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let right = if crop.right.is_finite() {
            crop.right.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let top = if crop.top.is_finite() {
            crop.top.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let bottom = if crop.bottom.is_finite() {
            crop.bottom.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if left > 1e-6 || right > 1e-6 || top > 1e-6 || bottom > 1e-6 {
            filters.push(format!(
                "crop=iw*(1-{}-{}):ih*(1-{}-{}):iw*{}:ih*{}",
                num(left),
                num(right),
                num(top),
                num(bottom),
                num(left),
                num(top)
            ));
        }
    }

    if clip.flip_x == Some(true) {
        filters.push("hflip".to_string());
    }
    if clip.flip_y == Some(true) {
        filters.push("vflip".to_string());
    }

    let scale = if clip.transform.scale.is_finite() && clip.transform.scale > 0.0 {
        clip.transform.scale
    } else {
        1.0
    };
    if (scale - 1.0).abs() > 1e-6 {
        filters.push(format!(
            "scale=iw*{}:ih*{}:flags={}",
            num(scale),
            num(scale),
            flags
        ));
    }

    let rotation = if clip.transform.rotation.is_finite() {
        clip.transform.rotation
    } else {
        0.0
    };
    if rotation.abs() > 1e-6 {
        let mut rotate = format!(
            "rotate={}:ow=rotw(iw):oh=roth(ih):c=black@0",
            num(rotation.to_radians())
        );
        if strip_filter == StripFilter::Nearest {
            rotate.push_str(":bilinear=0");
        }
        filters.push(rotate);
    }

    filters
}

fn needs_placement(clip: &Clip) -> bool {
    let x = if clip.transform.x.is_finite() {
        clip.transform.x
    } else {
        0.0
    };
    let y = if clip.transform.y.is_finite() {
        clip.transform.y
    } else {
        0.0
    };
    let scale = if clip.transform.scale.is_finite() && clip.transform.scale > 0.0 {
        clip.transform.scale
    } else {
        1.0
    };
    let rotation = if clip.transform.rotation.is_finite() {
        clip.transform.rotation
    } else {
        0.0
    };
    x.abs() > 1e-6 || y.abs() > 1e-6 || (scale - 1.0).abs() > 1e-6 || rotation.abs() > 1e-6
}

fn signed_offset(value: f64) -> String {
    if value >= 0.0 {
        format!("+{}", num(value))
    } else {
        format!("-{}", num(value.abs()))
    }
}

fn appearance_filters(clip: &Clip) -> Vec<String> {
    let mut filters = Vec::new();

    if let Some(modifiers) = &clip.modifiers {
        for modifier in modifiers {
            if !modifier.enabled {
                continue;
            }
            match modifier.modifier_type {
                StripModifierType::BrightnessContrast => {
                    let brightness = modifier
                        .brightness
                        .filter(|value| value.is_finite())
                        .unwrap_or(0.0)
                        .clamp(-1.0, 1.0);
                    let contrast = modifier
                        .contrast
                        .filter(|value| value.is_finite())
                        .unwrap_or(0.0)
                        .clamp(-100.0, 100.0);
                    let mut parts = Vec::new();
                    if brightness.abs() > 1e-6 {
                        parts.push(format!("brightness={}", num(brightness)));
                    }
                    if contrast.abs() > 1e-6 {
                        parts.push(format!("contrast={}", num(1.0 + contrast / 100.0)));
                    }
                    if !parts.is_empty() {
                        filters.push(format!("eq={}", parts.join(":")));
                    }
                }
                StripModifierType::Blur => {
                    let radius = modifier
                        .blur
                        .filter(|value| value.is_finite())
                        .unwrap_or(0.0)
                        .clamp(0.0, 100.0);
                    if radius > 1e-6 {
                        filters.push(format!("gblur=sigma={}", num(radius / 2.0)));
                    }
                }
                StripModifierType::ColorBalance
                | StripModifierType::Curves
                | StripModifierType::HueCorrect
                | StripModifierType::WhiteBalance
                | StripModifierType::ToneMap
                | StripModifierType::SoundEq => {}
            }
        }
    }

    let saturation = clip
        .saturation
        .filter(|value| value.is_finite())
        .map(|value| value.max(0.0))
        .unwrap_or(1.0);
    if (saturation - 1.0).abs() > 1e-6 {
        filters.push(format!("eq=saturation={}", num(saturation)));
    }

    let multiply = clip
        .multiply
        .filter(|value| value.is_finite())
        .map(|value| value.max(0.0))
        .unwrap_or(1.0);
    if (multiply - 1.0).abs() > 1e-6 {
        let m = num(multiply);
        filters.push(format!(
            "lutrgb=r='val*{m}':g='val*{m}':b='val*{m}'"
        ));
    }

    let opacity = if clip.transform.opacity.is_finite() {
        clip.transform.opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if opacity < 1.0 - 1e-9 {
        filters.push(format!("colorchannelmixer=aa={}", num(opacity)));
    }

    filters
}

fn glow_threshold(power: Option<f64>) -> f64 {
    match power {
        Some(value) if value.is_finite() && value > 1.0 => (1.0 - 1.0 / value).clamp(0.05, 0.95),
        _ => 0.5,
    }
}

/// Wipe transition mapping to FFmpeg `xfade` transition names.
///
/// Documented quadrant table (see module docs):
/// `single`: wipeleft/wipeup/wiperight/wipedown for 0/90/180/270°;
/// `double`: slideleft/slideup/slideright/slidedown for 0/90/180/270°;
/// `iris`: circleopen; `clock`: radial. Angles snap to the nearest quadrant.
pub(crate) fn wipe_xfade_transition(effect: &StripEffect) -> &'static str {
    let transition = effect.transition.unwrap_or(WipeTransition::Single);
    let raw_angle = effect.angle.filter(|value| value.is_finite()).unwrap_or(0.0);
    let normalized = ((raw_angle % 360.0) + 360.0) % 360.0;
    let quadrant = (((normalized + 45.0) / 90.0).floor() as i64).rem_euclid(4) as usize;
    match transition {
        WipeTransition::Single => {
            ["wipeleft", "wipeup", "wiperight", "wipedown"][quadrant]
        }
        WipeTransition::Double => {
            ["slideleft", "slideup", "slideright", "slidedown"][quadrant]
        }
        WipeTransition::Iris => "circleopen",
        WipeTransition::Clock => "radial",
    }
}

/// Split an audio speed factor into `atempo` factors in `0.5..=2.0`.
pub(crate) fn atempo_factors(speed: f64) -> Vec<f64> {
    if !speed.is_finite() || speed <= 0.0 || (speed - 1.0).abs() < 1e-6 {
        return Vec::new();
    }
    let mut remaining = speed;
    let mut factors = Vec::new();
    while remaining > 2.0 {
        factors.push(2.0);
        remaining /= 2.0;
    }
    while remaining < 0.5 {
        factors.push(0.5);
        remaining /= 0.5;
    }
    if (remaining - 1.0).abs() > 1e-6 || factors.is_empty() {
        factors.push(remaining);
    }
    factors
}

struct Graph {
    lines: Vec<String>,
    seq: usize,
}

impl Graph {
    fn new() -> Self {
        Self {
            lines: Vec::new(),
            seq: 0,
        }
    }

    fn push(&mut self, line: String) {
        self.lines.push(line);
    }

    fn label(&mut self, prefix: &str) -> String {
        self.seq += 1;
        format!("{prefix}{}", self.seq)
    }
}

struct RenderCtx {
    width: u32,
    height: u32,
    fps_text: String,
}

struct ClipMeta<'a> {
    clip: &'a Clip,
    strip_type: StripType,
    channel: i32,
    hidden: bool,
    muted: bool,
}

fn audio_allowed(meta: &ClipMeta<'_>) -> bool {
    matches!(meta.strip_type, StripType::Sound | StripType::Movie)
        && !meta.muted
        && !meta.clip.muted.unwrap_or(false)
}

fn image_file_exists(project_root: &str, clip: &Clip) -> bool {
    let Some(source) = clip.source_path.as_deref().map(str::trim) else {
        return false;
    };
    if source.is_empty() {
        return false;
    }
    let path = resolve_clip_path(project_root, source);
    Path::new(&path).is_file()
}

fn build_visual_chain(
    graph: &mut Graph,
    meta: &ClipMeta<'_>,
    input_index: Option<usize>,
    ctx: &RenderCtx,
) -> Option<String> {
    let clip = meta.clip;
    let duration = safe_duration(clip);
    if duration <= 0.0 {
        return None;
    }

    let (input_prefix, mut filters): (String, Vec<String>) = match meta.strip_type {
        StripType::Movie | StripType::Image => {
            let index = input_index?;
            let flags = scale_flags(clip.filter.unwrap_or_default());
            let filters = vec![
                format!(
                    "trim=start={}:duration={}",
                    num(safe_source_in(clip)),
                    num(duration)
                ),
                "setpts=PTS-STARTPTS".to_string(),
                format!(
                    "scale={}:{}:force_original_aspect_ratio=decrease:flags={}",
                    ctx.width, ctx.height, flags
                ),
                format!(
                    "pad={}:{}:(ow-iw)/2:(oh-ih)/2:color=black",
                    ctx.width, ctx.height
                ),
                "setsar=1".to_string(),
                "format=rgba".to_string(),
            ];
            (format!("[{index}:v]"), filters)
        }
        StripType::Color => {
            let color = ffmpeg_color(clip.color.as_deref().unwrap_or(""), "black");
            let filters = vec![
                format!(
                    "color=c={}:s={}x{}:r={}:d={}",
                    color,
                    ctx.width,
                    ctx.height,
                    ctx.fps_text,
                    num(duration)
                ),
                "format=rgba".to_string(),
                "setpts=PTS-STARTPTS".to_string(),
            ];
            (String::new(), filters)
        }
        StripType::Text => {
            let filters = vec![
                format!(
                    "color=c=black@0.0:s={}x{}:r={}:d={}",
                    ctx.width, ctx.height, ctx.fps_text, num(duration)
                ),
                "format=rgba".to_string(),
                "setpts=PTS-STARTPTS".to_string(),
                build_text_filter(clip, ctx.width, ctx.height),
            ];
            (String::new(), filters)
        }
        _ => return None,
    };

    filters.extend(geometry_filters(clip));

    let pre_label = graph.label("st");
    graph.push(format!(
        "{}{}[{}]",
        input_prefix,
        filters.join(","),
        pre_label
    ));
    let mut current = pre_label;

    if needs_placement(clip) {
        let bg = graph.label("bg");
        graph.push(format!(
            "color=c=black@0.0:s={}x{}:r={}:d={},format=rgba,setpts=PTS-STARTPTS[{}]",
            ctx.width,
            ctx.height,
            ctx.fps_text,
            num(duration),
            bg
        ));
        let placed = graph.label("pl");
        let x = if clip.transform.x.is_finite() {
            clip.transform.x
        } else {
            0.0
        };
        let y = if clip.transform.y.is_finite() {
            clip.transform.y
        } else {
            0.0
        };
        graph.push(format!(
            "[{}][{}]overlay=x=(W-w)/2{}:y=(H-h)/2{}:eof_action=pass:shortest=0:format=rgb[{}]",
            bg,
            current,
            signed_offset(x),
            signed_offset(y),
            placed
        ));
        current = placed;
    }

    let mut tail = vec![
        format!("fps={}", ctx.fps_text),
        "setsar=1".to_string(),
        "format=rgba".to_string(),
        "setpts=PTS-STARTPTS".to_string(),
    ];
    tail.extend(appearance_filters(clip));

    let final_label = graph.label("seg");
    graph.push(format!(
        "[{}]{}[{}]",
        current,
        tail.join(","),
        final_label
    ));
    Some(final_label)
}

/// Subtract `consumed` time intervals from `[clip_start, clip_end]`, returning
/// the sorted, non-overlapping residual intervals during which the strip should
/// still composite directly on its own channel.
pub(crate) fn subtract_windows(
    clip_start: f64,
    clip_end: f64,
    consumed: &[(f64, f64)],
) -> Vec<(f64, f64)> {
    if clip_end - clip_start <= BOUNDARY_EPSILON {
        return Vec::new();
    }
    let mut clipped: Vec<(f64, f64)> = consumed
        .iter()
        .filter_map(|&(s, e)| {
            let start = s.max(clip_start);
            let end = e.min(clip_end);
            if end - start > BOUNDARY_EPSILON {
                Some((start, end))
            } else {
                None
            }
        })
        .collect();
    if clipped.is_empty() {
        return vec![(clip_start, clip_end)];
    }
    clipped.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));

    let mut merged: Vec<(f64, f64)> = Vec::with_capacity(clipped.len());
    for (s, e) in clipped {
        if let Some(last) = merged.last_mut() {
            if s <= last.1 + BOUNDARY_EPSILON {
                if e > last.1 {
                    last.1 = e;
                }
                continue;
            }
        }
        merged.push((s, e));
    }

    let mut remaining = Vec::new();
    let mut cursor = clip_start;
    for (s, e) in merged {
        if s - cursor >= MIN_REMAINING_WINDOW {
            remaining.push((cursor, s));
        }
        cursor = cursor.max(e);
    }
    if clip_end - cursor >= MIN_REMAINING_WINDOW {
        remaining.push((cursor, clip_end));
    }
    remaining
}

/// Manages one-to-one FFmpeg pad fan-out for each strip chain, emitting
/// `split=N` only when a chain has more than one consumer.
struct PadPool {
    pads: HashMap<String, VecDeque<String>>,
}

impl PadPool {
    fn new() -> Self {
        Self {
            pads: HashMap::new(),
        }
    }

    fn register(
        &mut self,
        graph: &mut Graph,
        clip_id: &str,
        raw_label: String,
        consumers: usize,
    ) {
        if consumers == 0 {
            graph.push(format!("[{raw_label}]nullsink"));
            return;
        }
        if consumers == 1 {
            let mut queue = VecDeque::with_capacity(1);
            queue.push_back(raw_label);
            self.pads.insert(clip_id.to_string(), queue);
            return;
        }
        let mut queue = VecDeque::with_capacity(consumers);
        let mut out_spec = String::new();
        for _ in 0..consumers {
            let split_label = graph.label("sp");
            out_spec.push('[');
            out_spec.push_str(&split_label);
            out_spec.push(']');
            queue.push_back(split_label);
        }
        graph.push(format!("[{raw_label}]split={consumers}{out_spec}"));
        self.pads.insert(clip_id.to_string(), queue);
    }

    fn take(&mut self, clip_id: &str) -> Option<String> {
        self.pads.get_mut(clip_id)?.pop_front()
    }
}

/// Blend `top_label` onto `base_label` in planar RGBA (`gbrap`) using RGB-only
/// `c0_mode`/`c1_mode`/`c2_mode` while preserving the top layer's alpha via
/// `c3_expr=B`. Compositing the resulting RGBA frame onto the backdrop with
/// `overlay=...:format=rgb` preserves top-layer `opacity` and prevents
/// transparent padding around rotated, scaled, or text strips from bleeding.
fn emit_rgb_blend(
    graph: &mut Graph,
    base_label: &str,
    top_label: &str,
    mode: &str,
    prefix: &str,
) -> String {
    let base_gbr = graph.label(&format!("{prefix}bg"));
    let top_gbr = graph.label(&format!("{prefix}tg"));
    graph.push(format!("[{base_label}]format=gbrap[{base_gbr}]"));
    graph.push(format!("[{top_label}]format=gbrap[{top_gbr}]"));
    let blended = graph.label(prefix);
    graph.push(format!(
        "[{base_gbr}][{top_gbr}]blend=c0_mode={mode}:c1_mode={mode}:c2_mode={mode}:c3_expr=B:shortest=1,format=rgba[{blended}]"
    ));
    blended
}

fn trim_input_to_effect(
    graph: &mut Graph,
    input_label: &str,
    input_clip: &Clip,
    effect_start: f64,
    trim_duration: f64,
    ctx: &RenderCtx,
    prefix: &str,
) -> String {
    let offset = (effect_start - safe_start(input_clip)).max(0.0);
    let label = graph.label(prefix);
    graph.push(format!(
        "[{}]trim=start={}:duration={},setpts=PTS-STARTPTS,fps={},format=rgba[{}]",
        input_label,
        num(offset),
        num(trim_duration),
        ctx.fps_text,
        label
    ));
    label
}

struct EffectResolution {
    input1: usize,
    input2: Option<usize>,
}

fn resolve_effect_inputs(
    effect_meta: &ClipMeta<'_>,
    ordered: &[ClipMeta<'_>],
    available_chains: &HashSet<String>,
) -> Option<EffectResolution> {
    let effect = effect_meta.clip.effect.as_ref()?;
    let required_two = !matches!(
        effect.effect_type,
        EffectStripType::Glow | EffectStripType::GaussianBlur | EffectStripType::Speed
    );
    let effect_channel = effect_meta.channel;

    let is_candidate = |meta: &ClipMeta<'_>, require_chain: bool| -> bool {
        !meta.hidden
            && meta.channel < effect_channel
            && meta.clip.id != effect_meta.clip.id
            && meta.strip_type != StripType::Sound
            && (!require_chain || available_chains.contains(&meta.clip.id))
    };

    let mut lower: Vec<usize> = ordered
        .iter()
        .enumerate()
        .filter(|(_, meta)| is_candidate(meta, true))
        .map(|(index, _)| index)
        .collect();
    lower.sort_by(|&a, &b| {
        let meta_a = &ordered[a];
        let meta_b = &ordered[b];
        meta_b
            .channel
            .cmp(&meta_a.channel)
            .then_with(|| safe_start(meta_a.clip).total_cmp(&safe_start(meta_b.clip)))
            .then_with(|| meta_a.clip.id.cmp(&meta_b.clip.id))
    });

    let explicit1 = effect
        .input1
        .as_deref()
        .filter(|value| !value.trim().is_empty());
    let explicit2 = if required_two {
        effect
            .input2
            .as_deref()
            .filter(|value| !value.trim().is_empty())
    } else {
        None
    };

    let find_by_id = |id: &str| -> Option<usize> {
        ordered.iter().position(|meta| {
            meta.clip.id == id && is_candidate(meta, true)
        })
    };

    let mut input1 = explicit1.and_then(find_by_id);
    let mut input2 = explicit2.and_then(find_by_id);

    let need_auto1 = explicit1.is_none() && input1.is_none();
    let need_auto2 = required_two && explicit2.is_none() && input2.is_none();

    if need_auto1 || need_auto2 {
        let effect_start = safe_start(effect_meta.clip);
        let effect_end = effect_start + safe_duration(effect_meta.clip);
        let probe = effect_start + safe_duration(effect_meta.clip) * 0.5;
        let is_active = |meta: &ClipMeta<'_>, time: f64| -> bool {
            let start = safe_start(meta.clip);
            let end = start + safe_duration(meta.clip);
            time >= start - BOUNDARY_EPSILON && time < end - BOUNDARY_EPSILON
        };
        let overlaps = |meta: &ClipMeta<'_>| -> bool {
            let start = safe_start(meta.clip);
            let end = start + safe_duration(meta.clip);
            start < effect_end - BOUNDARY_EPSILON && end > effect_start + BOUNDARY_EPSILON
        };

        let mut candidates: Vec<usize> = lower
            .iter()
            .copied()
            .filter(|&index| is_active(&ordered[index], probe))
            .collect();
        if candidates.is_empty() {
            candidates = lower
                .iter()
                .copied()
                .filter(|&index| overlaps(&ordered[index]))
                .collect();
        }
        if candidates.is_empty() {
            candidates = lower;
        }

        let mut used: HashSet<String> = HashSet::new();
        if let Some(index) = input1 {
            used.insert(ordered[index].clip.id.clone());
        }
        if let Some(index) = input2 {
            used.insert(ordered[index].clip.id.clone());
        }
        let pick_next = |used: &mut HashSet<String>| -> Option<usize> {
            for &index in &candidates {
                let id = &ordered[index].clip.id;
                if !used.contains(id) {
                    used.insert(id.clone());
                    return Some(index);
                }
            }
            None
        };
        if need_auto1 {
            input1 = pick_next(&mut used);
        }
        if need_auto2 {
            input2 = pick_next(&mut used);
        }
    }

    let input1 = input1?;
    if required_two && input2.is_none() {
        return None;
    }
    Some(EffectResolution { input1, input2 })
}

fn build_effect_chain(
    graph: &mut Graph,
    effect_meta: &ClipMeta<'_>,
    input1_meta: &ClipMeta<'_>,
    label1: &str,
    input2_meta: Option<&ClipMeta<'_>>,
    label2: Option<&str>,
    ctx: &RenderCtx,
) -> Option<String> {
    let clip = effect_meta.clip;
    let effect = clip.effect.as_ref()?;
    let effect_type = effect.effect_type;
    let start = safe_start(clip);
    let duration = safe_duration(clip);
    if duration <= 0.0 {
        return None;
    }

    let required_two = !matches!(
        effect_type,
        EffectStripType::Glow | EffectStripType::GaussianBlur | EffectStripType::Speed
    );

    let trimmed_a = if effect_type == EffectStripType::Speed {
        let speed = effect
            .speed
            .filter(|value| value.is_finite() && *value > 0.0)
            .unwrap_or(1.0);
        let offset = (start - safe_start(input1_meta.clip)).max(0.0);
        let label = graph.label("fxa");
        graph.push(format!(
            "[{}]trim=start={}:duration={},setpts=PTS-STARTPTS,setpts=PTS/{},fps={},format=rgba[{}]",
            label1,
            num(offset),
            num(duration * speed),
            num(speed),
            ctx.fps_text,
            label
        ));
        label
    } else {
        trim_input_to_effect(graph, label1, input1_meta.clip, start, duration, ctx, "fxa")
    };

    let trimmed_b = if required_two {
        let meta2 = input2_meta?;
        let label2 = label2?;
        Some(trim_input_to_effect(
            graph,
            label2,
            meta2.clip,
            start,
            duration,
            ctx,
            "fxb",
        ))
    } else {
        None
    };

    let raw_label = graph.label("fxr");
    match effect_type {
        EffectStripType::Crossfade | EffectStripType::GammaCross => {
            let b = trimmed_b?;
            graph.push(format!(
                "[{}][{}]xfade=transition=fade:duration={}:offset=0[{}]",
                trimmed_a,
                b,
                num(duration),
                raw_label
            ));
        }
        EffectStripType::Wipe => {
            let b = trimmed_b?;
            let transition = wipe_xfade_transition(effect);
            graph.push(format!(
                "[{}][{}]xfade=transition={}:duration={}:offset=0[{}]",
                trimmed_a,
                b,
                transition,
                num(duration),
                raw_label
            ));
        }
        EffectStripType::Add | EffectStripType::Subtract | EffectStripType::Multiply => {
            let b = trimmed_b?;
            let mode = match effect_type {
                EffectStripType::Add => "addition",
                EffectStripType::Subtract => "subtract",
                EffectStripType::Multiply => "multiply",
                _ => "normal",
            };
            let base_keep = graph.label("fxk");
            let base_win = graph.label("fxw");
            graph.push(format!("[{}]split=2[{}][{}]", trimmed_a, base_keep, base_win));
            let blended = emit_rgb_blend(graph, &base_win, &b, mode, "fxbl");
            graph.push(format!(
                "[{}][{}]overlay=0:0:eof_action=pass:shortest=1:format=rgb[{}]",
                base_keep, blended, raw_label
            ));
        }
        EffectStripType::AlphaOver => {
            let b = trimmed_b?;
            graph.push(format!(
                "[{}][{}]overlay=0:0:eof_action=pass:shortest=1:format=rgb[{}]",
                trimmed_a, b, raw_label
            ));
        }
        EffectStripType::AlphaUnder => {
            let b = trimmed_b?;
            graph.push(format!(
                "[{}][{}]overlay=0:0:eof_action=pass:shortest=1:format=rgb[{}]",
                b, trimmed_a, raw_label
            ));
        }
        EffectStripType::ColorMix => {
            let b = trimmed_b?;
            let factor = effect
                .power
                .filter(|value| value.is_finite())
                .map(|value| value.clamp(0.0, 1.0))
                .unwrap_or(0.5);
            graph.push(format!(
                "[{}][{}]blend=all_mode=normal:all_opacity={}:shortest=1[{}]",
                trimmed_a,
                b,
                num(factor),
                raw_label
            ));
        }
        EffectStripType::Glow => {
            let base = graph.label("glowb");
            let bright = graph.label("glowa");
            graph.push(format!("[{}]split=2[{}][{}]", trimmed_a, base, bright));
            let threshold = glow_threshold(effect.power);
            let cutoff = num(threshold * 255.0);
            let lut = format!(
                "lutrgb=r='if(gt(val,{}),val,0)':g='if(gt(val,{}),val,0)':b='if(gt(val,{}),val,0)'",
                cutoff, cutoff, cutoff
            );
            let blur = effect
                .blur
                .filter(|value| value.is_finite() && *value >= 0.0)
                .unwrap_or(8.0);
            let glow_label = graph.label("glowg");
            if blur > 1e-6 {
                graph.push(format!(
                    "[{}]{},gblur=sigma={}[{}]",
                    bright,
                    lut,
                    num(blur),
                    glow_label
                ));
            } else {
                graph.push(format!("[{}]{}[{}]", bright, lut, glow_label));
            }
            graph.push(format!(
                "[{}][{}]blend=all_mode=addition:all_opacity=1:shortest=1[{}]",
                base, glow_label, raw_label
            ));
        }
        EffectStripType::GaussianBlur => {
            let blur = effect
                .blur
                .filter(|value| value.is_finite() && *value >= 0.0)
                .unwrap_or(8.0);
            let sigma = blur / 2.0;
            let base = graph.label("gbb");
            let source = graph.label("gbs");
            graph.push(format!("[{}]split=2[{}][{}]", trimmed_a, base, source));
            let blurred = if sigma > 1e-6 {
                let blurred = graph.label("gbg");
                graph.push(format!(
                    "[{}]gblur=sigma={}[{}]",
                    source,
                    num(sigma),
                    blurred
                ));
                blurred
            } else {
                source
            };
            graph.push(format!(
                "[{}][{}]blend=all_mode=normal:all_opacity=1:shortest=1[{}]",
                base, blurred, raw_label
            ));
        }
        EffectStripType::Speed => {
            return Some(finish_effect_appearance(graph, clip, &trimmed_a));
        }
    }

    Some(finish_effect_appearance(graph, clip, &raw_label))
}

fn finish_effect_appearance(graph: &mut Graph, clip: &Clip, label: &str) -> String {
    let appearance = appearance_filters(clip);
    if appearance.is_empty() {
        return label.to_string();
    }
    let styled = graph.label("fxs");
    graph.push(format!("[{}]{}[{}]", label, appearance.join(","), styled));
    styled
}

fn composite_strip(
    graph: &mut Graph,
    current: &str,
    strip_label: &str,
    clip: &Clip,
    window_range: (f64, f64),
    step: usize,
    ctx: &RenderCtx,
) -> String {
    let (start, end) = window_range;
    let duration = (end - start).max(0.0);
    let blend_mode = clip_blend_mode(clip);
    let next_label = format!("v{}", step + 1);

    if blend_uses_overlay(blend_mode) {
        let shifted = graph.label("sft");
        graph.push(format!(
            "[{}]setpts=PTS-STARTPTS+{}/TB[{}]",
            strip_label,
            num(start),
            shifted
        ));
        graph.push(format!(
            "[{}][{}]overlay=0:0:eof_action=pass:shortest=0:format=rgb:enable='between(t,{},{})'[{}]",
            current,
            shifted,
            num(start),
            num(end),
            next_label
        ));
    } else {
        let keep = graph.label("keep");
        let src = graph.label("blsrc");
        graph.push(format!("[{}]split=2[{}][{}]", current, keep, src));
        let window = graph.label("blwin");
        graph.push(format!(
            "[{}]trim=start={}:duration={},setpts=PTS-STARTPTS,fps={},format=rgba[{}]",
            src,
            num(start),
            num(duration),
            ctx.fps_text,
            window
        ));
        let blended = emit_rgb_blend(
            graph,
            &window,
            strip_label,
            ffmpeg_blend_mode(blend_mode),
            "blend",
        );
        let shifted = graph.label("blts");
        graph.push(format!(
            "[{}]setpts=PTS-STARTPTS+{}/TB[{}]",
            blended,
            num(start),
            shifted
        ));
        graph.push(format!(
            "[{}][{}]overlay=0:0:eof_action=pass:shortest=0:format=rgb:enable='between(t,{},{})'[{}]",
            keep,
            shifted,
            num(start),
            num(end),
            next_label
        ));
    }

    next_label
}

fn apply_adjustment(
    graph: &mut Graph,
    current: &str,
    clip: &Clip,
    start: f64,
    duration: f64,
    step: usize,
    ctx: &RenderCtx,
) -> String {
    let end = start + duration;
    let next_label = format!("v{}", step + 1);
    let keep = graph.label("adjk");
    let src = graph.label("adjs");
    graph.push(format!("[{}]split=2[{}][{}]", current, keep, src));
    let window = graph.label("adjw");
    graph.push(format!(
        "[{}]trim=start={}:duration={},setpts=PTS-STARTPTS,fps={},format=rgba[{}]",
        src,
        num(start),
        num(duration),
        ctx.fps_text,
        window
    ));

    let appearance = appearance_filters(clip);
    let blend_mode = clip_blend_mode(clip);

    let adjusted = if blend_uses_overlay(blend_mode) {
        if appearance.is_empty() {
            window
        } else {
            let filtered = graph.label("adjf");
            graph.push(format!(
                "[{}]{}[{}]",
                window,
                appearance.join(","),
                filtered
            ));
            filtered
        }
    } else {
        let original = graph.label("adjo");
        let filter_src = graph.label("adjfs");
        graph.push(format!("[{}]split=2[{}][{}]", window, original, filter_src));
        let filtered = graph.label("adjf");
        if appearance.is_empty() {
            graph.push(format!("[{}]null[{}]", filter_src, filtered));
        } else {
            graph.push(format!(
                "[{}]{}[{}]",
                filter_src,
                appearance.join(","),
                filtered
            ));
        }
        emit_rgb_blend(
            graph,
            &original,
            &filtered,
            ffmpeg_blend_mode(blend_mode),
            "adjr",
        )
    };

    let shifted = graph.label("adjt");
    graph.push(format!(
        "[{}]setpts=PTS-STARTPTS+{}/TB[{}]",
        adjusted,
        num(start),
        shifted
    ));
    graph.push(format!(
        "[{}][{}]overlay=0:0:eof_action=pass:shortest=0:format=rgb:enable='between(t,{},{})'[{}]",
        keep,
        shifted,
        num(start),
        num(end),
        next_label
    ));
    next_label
}

/// Build the full FFmpeg CLI argument vector for an extended manifest.
pub(crate) fn build_extended_export_args(request: &ExportRequest) -> Vec<String> {
    let manifest = &request.manifest;
    let width = manifest.width.max(2);
    let height = manifest.height.max(2);
    let fps = if manifest.fps.is_finite() && manifest.fps > 0.0 {
        manifest.fps
    } else {
        30.0
    };
    let fps_text = format_rate(fps);
    let total = super::ffmpeg::effective_timeline_duration(manifest);
    let project_root = request.project_root.as_str();
    let ctx = RenderCtx {
        width,
        height,
        fps_text: fps_text.clone(),
    };

    let mut ordered: Vec<ClipMeta<'_>> = manifest
        .clips
        .iter()
        .map(|clip| {
            let track = track_for_clip(manifest, clip);
            let channel = track
                .map(|track| channel_for_track(track, &manifest.tracks))
                .unwrap_or_else(|| legacy_kind_channel(clip.kind));
            ClipMeta {
                clip,
                strip_type: effective_strip_type(clip),
                channel,
                hidden: track.map(|track| track.hidden).unwrap_or(false),
                muted: track.map(|track| track.muted).unwrap_or(false),
            }
        })
        .collect();
    ordered.sort_by(|a, b| {
        a.channel
            .cmp(&b.channel)
            .then_with(|| safe_start(a.clip).total_cmp(&safe_start(b.clip)))
            .then_with(|| a.clip.id.cmp(&b.clip.id))
    });

    // 1. Input gathering in channel order.
    let mut inputs: Vec<String> = Vec::new();
    let mut input_count = 0_usize;
    let mut input_index_by_clip: HashMap<String, usize> = HashMap::new();

    for meta in &ordered {
        let clip = meta.clip;
        if !has_source(clip) {
            continue;
        }
        let audio_ok = audio_allowed(meta);
        let is_image = meta.strip_type == StripType::Image;
        let wants_input = match meta.strip_type {
            StripType::Movie => !meta.hidden || audio_ok,
            StripType::Image => {
                !meta.hidden && image_file_exists(project_root, clip)
            }
            StripType::Sound => audio_ok,
            _ => false,
        };
        if !wants_input {
            continue;
        }
        let source = clip.source_path.as_deref().unwrap_or("").trim();
        let path = resolve_clip_path(project_root, source);
        if is_image {
            inputs.push("-loop".to_string());
            inputs.push("1".to_string());
            inputs.push("-framerate".to_string());
            inputs.push(fps_text.clone());
            inputs.push("-t".to_string());
            inputs.push(format_sec(safe_duration(clip)));
        }
        inputs.push("-i".to_string());
        inputs.push(path.to_string_lossy().into_owned());
        input_index_by_clip.insert(clip.id.clone(), input_count);
        input_count += 1;
    }

    let overlay_dir = request
        .overlay_dir
        .as_deref()
        .map(str::trim)
        .filter(|dir| !dir.is_empty());
    let has_overlay = request.include_motion_overlays && overlay_dir.is_some();
    let overlay_input_index = if has_overlay {
        let dir = overlay_dir.unwrap_or("").trim_end_matches(['/', '\\']);
        let (pattern, start_number) = detect_overlay_sequence(dir);
        inputs.push("-framerate".to_string());
        inputs.push(fps_text.clone());
        inputs.push("-start_number".to_string());
        inputs.push(start_number.to_string());
        inputs.push("-i".to_string());
        inputs.push(format!("{dir}/{pattern}"));
        Some(input_count)
    } else {
        None
    };

    let mut graph = Graph::new();

    // 2. Per-strip chains for visual non-effect, non-adjustment strips.
    let mut raw_chain_labels: HashMap<String, String> = HashMap::new();
    let mut available_chains: HashSet<String> = HashSet::new();
    for meta in &ordered {
        if meta.hidden || meta.clip.id.is_empty() {
            continue;
        }
        if !matches!(
            meta.strip_type,
            StripType::Movie | StripType::Image | StripType::Color | StripType::Text
        ) {
            continue;
        }
        if matches!(meta.strip_type, StripType::Movie | StripType::Image)
            && !input_index_by_clip.contains_key(&meta.clip.id)
        {
            continue;
        }
        let input_index = input_index_by_clip.get(&meta.clip.id).copied();
        if let Some(label) = build_visual_chain(&mut graph, meta, input_index, &ctx) {
            raw_chain_labels.insert(meta.clip.id.clone(), label);
            available_chains.insert(meta.clip.id.clone());
        }
    }

    // 3a. Plan effect resolutions in channel order so we know every consumer
    //     of every strip pad and every consumed time window before emitting
    //     splits or effect chains.
    struct PlannedEffect {
        meta_idx: usize,
        input1_idx: usize,
        input2_idx: Option<usize>,
    }

    let mut planned_effects: Vec<PlannedEffect> = Vec::new();
    let mut consumed_windows: HashMap<String, Vec<(f64, f64)>> = HashMap::new();
    let mut consumer_counts: HashMap<String, usize> = HashMap::new();

    for (meta_idx, meta) in ordered.iter().enumerate() {
        if meta.hidden || meta.strip_type != StripType::Effect {
            continue;
        }
        let duration = safe_duration(meta.clip);
        if duration <= 0.0 || meta.clip.effect.is_none() {
            continue;
        }
        let Some(resolution) = resolve_effect_inputs(meta, &ordered, &available_chains) else {
            continue;
        };
        let fx_start = safe_start(meta.clip);
        let fx_end = fx_start + duration;

        let id1 = &ordered[resolution.input1].clip.id;
        consumed_windows
            .entry(id1.clone())
            .or_default()
            .push((fx_start, fx_end));
        *consumer_counts.entry(id1.clone()).or_insert(0) += 1;

        if let Some(idx2) = resolution.input2 {
            let id2 = &ordered[idx2].clip.id;
            consumed_windows
                .entry(id2.clone())
                .or_default()
                .push((fx_start, fx_end));
            *consumer_counts.entry(id2.clone()).or_insert(0) += 1;
        }

        available_chains.insert(meta.clip.id.clone());
        planned_effects.push(PlannedEffect {
            meta_idx,
            input1_idx: resolution.input1,
            input2_idx: resolution.input2,
        });
    }

    // Compute residual (unconsumed) timeline windows for every reachable strip
    // and include them in the pad consumer counts.
    let mut remaining_windows: HashMap<String, Vec<(f64, f64)>> = HashMap::new();
    for meta in &ordered {
        if !available_chains.contains(&meta.clip.id)
            || remaining_windows.contains_key(&meta.clip.id)
        {
            continue;
        }
        let start = safe_start(meta.clip);
        let end = start + safe_duration(meta.clip);
        let windows = match consumed_windows.get(&meta.clip.id) {
            Some(consumed) if !consumed.is_empty() => subtract_windows(start, end, consumed),
            _ => vec![(start, end)],
        };
        if !windows.is_empty() {
            *consumer_counts.entry(meta.clip.id.clone()).or_insert(0) += windows.len();
        }
        remaining_windows.insert(meta.clip.id.clone(), windows);
    }

    // Register visual chains into the pad pool (splitting shared pads).
    let mut pad_pool = PadPool::new();
    for meta in &ordered {
        if let Some(raw_label) = raw_chain_labels.remove(&meta.clip.id) {
            let count = consumer_counts.get(&meta.clip.id).copied().unwrap_or(0);
            pad_pool.register(&mut graph, &meta.clip.id, raw_label, count);
        }
    }

    // 3b. Emit planned effect chains in channel order.
    let mut speed_inputs: HashMap<String, f64> = HashMap::new();
    for planned in &planned_effects {
        let meta = &ordered[planned.meta_idx];
        let input1_meta = &ordered[planned.input1_idx];
        let input2_meta = planned.input2_idx.map(|index| &ordered[index]);
        let Some(label1) = pad_pool.take(&input1_meta.clip.id) else {
            continue;
        };
        let label2 = match input2_meta {
            Some(meta2) => match pad_pool.take(&meta2.clip.id) {
                Some(label) => Some(label),
                None => continue,
            },
            None => None,
        };
        if let Some(fx_label) = build_effect_chain(
            &mut graph,
            meta,
            input1_meta,
            &label1,
            input2_meta,
            label2.as_deref(),
            &ctx,
        ) {
            let count = consumer_counts.get(&meta.clip.id).copied().unwrap_or(0);
            pad_pool.register(&mut graph, &meta.clip.id, fx_label, count);
            if let Some(effect) = meta.clip.effect.as_ref() {
                if effect.effect_type == EffectStripType::Speed {
                    let speed = effect
                        .speed
                        .filter(|value| value.is_finite() && *value > 0.0)
                        .unwrap_or(1.0);
                    speed_inputs.insert(input1_meta.clip.id.clone(), speed);
                }
            }
        }
    }

    // Overlay PNG sequence (motion strips) copies.
    let mut overlay_labels: HashMap<String, String> = HashMap::new();
    let mut trailing_overlay: Option<String> = None;
    if let Some(overlay_idx) = overlay_input_index {
        let visible_motions: Vec<&ClipMeta<'_>> = ordered
            .iter()
            .filter(|meta| {
                meta.strip_type == StripType::Motion
                    && !meta.hidden
                    && safe_duration(meta.clip) > 0.0
            })
            .collect();
        if visible_motions.is_empty() {
            let label = graph.label("ov");
            graph.push(format!(
                "[{overlay_idx}:v]setpts=PTS-STARTPTS,format=rgba[{label}]"
            ));
            trailing_overlay = Some(label);
        } else {
            let labels: Vec<String> = visible_motions
                .iter()
                .map(|_| graph.label("ov"))
                .collect();
            if labels.len() == 1 {
                graph.push(format!(
                    "[{overlay_idx}:v]setpts=PTS-STARTPTS,format=rgba[{}]",
                    labels[0]
                ));
            } else {
                let outputs: String = labels
                    .iter()
                    .map(|label| format!("[{label}]"))
                    .collect::<Vec<_>>()
                    .join("");
                graph.push(format!(
                    "[{overlay_idx}:v]setpts=PTS-STARTPTS,format=rgba,split={}{}",
                    labels.len(),
                    outputs
                ));
            }
            for (meta, label) in visible_motions.iter().zip(labels) {
                overlay_labels.insert(meta.clip.id.clone(), label);
            }
        }
    }

    // 4. Composite channels bottom -> top.
    graph.push(format!(
        "color=c=black:s={}x{}:r={}:d={},format=rgba[v0]",
        width,
        height,
        fps_text,
        format_sec(total)
    ));
    let mut current = "v0".to_string();
    let mut step = 0_usize;

    for meta in &ordered {
        if meta.hidden || meta.strip_type == StripType::Sound {
            continue;
        }
        let clip = meta.clip;
        let duration = safe_duration(clip);
        if duration <= 0.0 {
            continue;
        }
        let start = safe_start(clip);

        match meta.strip_type {
            StripType::Motion => {
                if let Some(overlay_label) = overlay_labels.remove(&clip.id) {
                    let end = start + duration;
                    let next_label = format!("v{}", step + 1);
                    graph.push(format!(
                        "[{}][{}]overlay=0:0:eof_action=pass:shortest=0:format=rgb:enable='between(t,{},{})'[{}]",
                        current,
                        overlay_label,
                        num(start),
                        num(end),
                        next_label
                    ));
                    current = next_label;
                    step += 1;
                }
            }
            StripType::Adjustment => {
                current = apply_adjustment(
                    &mut graph, &current, clip, start, duration, step, &ctx,
                );
                step += 1;
            }
            StripType::Effect
            | StripType::Movie
            | StripType::Image
            | StripType::Color
            | StripType::Text => {
                let Some(windows) = remaining_windows.remove(&clip.id) else {
                    continue;
                };
                let clip_end = start + duration;
                for (win_start, win_end) in windows {
                    let win_dur = win_end - win_start;
                    if win_dur <= 0.0 {
                        continue;
                    }
                    let Some(pad) = pad_pool.take(&clip.id) else {
                        break;
                    };
                    let is_full_clip = (win_start - start).abs() <= BOUNDARY_EPSILON
                        && (win_end - clip_end).abs() <= BOUNDARY_EPSILON;
                    let seg_label = if is_full_clip {
                        pad
                    } else {
                        let offset = (win_start - start).max(0.0);
                        let trimmed = graph.label("rem");
                        graph.push(format!(
                            "[{}]trim=start={}:duration={},setpts=PTS-STARTPTS,fps={},format=rgba[{}]",
                            pad,
                            num(offset),
                            num(win_dur),
                            ctx.fps_text,
                            trimmed
                        ));
                        trimmed
                    };
                    current = composite_strip(
                        &mut graph,
                        &current,
                        &seg_label,
                        clip,
                        (win_start, win_end),
                        step,
                        &ctx,
                    );
                    step += 1;
                }
            }
            StripType::Sound | StripType::Meta => {}
        }
    }

    if let Some(overlay_label) = trailing_overlay {
        let next_label = format!("v{}", step + 1);
        graph.push(format!(
            "[{}][{}]overlay=0:0:eof_action=pass:shortest=0:format=rgb[{}]",
            current, overlay_label, next_label
        ));
        current = next_label;
        step += 1;
    }
    let _ = step;

    graph.push(format!("[{current}]format=yuv420p[vout]"));

    // 5. Audio: all sound strips and movie strips with audio, any channel.
    let mut audio_labels: Vec<String> = Vec::new();
    let mut audio_index = 0_usize;
    for meta in &ordered {
        let clip = meta.clip;
        if !audio_allowed(meta) {
            continue;
        }
        let Some(&input_index) = input_index_by_clip.get(&clip.id) else {
            continue;
        };
        let mut chain = build_audio_chain(input_index, clip);
        if let Some(&speed) = speed_inputs.get(&clip.id) {
            for factor in atempo_factors(speed) {
                chain.push_str(&format!(",atempo={}", num(factor)));
            }
        }
        let label = format!("aud{audio_index}");
        graph.push(format!("{}[{}]", chain, label));
        audio_labels.push(label);
        audio_index += 1;
    }

    let has_audio_output = !audio_labels.is_empty();
    if audio_labels.len() == 1 {
        graph.push(format!("[{}]anull[aout]", audio_labels[0]));
    } else if audio_labels.len() > 1 {
        let mix_inputs: String = audio_labels
            .iter()
            .map(|label| format!("[{label}]"))
            .collect::<Vec<_>>()
            .join("");
        graph.push(format!(
            "{mix_inputs}amix=inputs={}:duration=longest:dropout_transition=0:normalize=0[aout]",
            audio_labels.len()
        ));
    }

    // 6. Output arguments (same tail as the legacy builder).
    let mut args: Vec<String> = Vec::new();
    args.extend(
        [
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostats",
            "-progress",
            "pipe:1",
            "-y",
        ]
        .into_iter()
        .map(str::to_string),
    );
    args.extend(inputs);
    args.push("-filter_complex".to_string());
    args.push(graph.lines.join(";"));
    args.push("-map".to_string());
    args.push("[vout]".to_string());
    if has_audio_output {
        args.push("-map".to_string());
        args.push("[aout]".to_string());
    }

    args.push("-c:v".to_string());
    args.push("libx264".to_string());
    args.push("-preset".to_string());
    args.push("veryfast".to_string());
    args.push("-crf".to_string());
    args.push(request.crf.unwrap_or(DEFAULT_EXPORT_CRF).to_string());
    args.push("-pix_fmt".to_string());
    args.push("yuv420p".to_string());
    args.push("-r".to_string());
    args.push(fps_text);
    if has_audio_output {
        args.push("-c:a".to_string());
        args.push("aac".to_string());
        args.push("-b:a".to_string());
        args.push("192k".to_string());
        args.push("-ar".to_string());
        args.push("48000".to_string());
    }
    args.push("-t".to_string());
    args.push(format_sec(total));
    args.push("-movflags".to_string());
    args.push("+faststart".to_string());
    args.push(request.output_path.clone());
    args
}
