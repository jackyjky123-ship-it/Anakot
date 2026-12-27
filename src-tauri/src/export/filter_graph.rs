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
//! - **Modifiers**: all enabled modifiers with non-zero `maskInfluence` are
//!   applied in array order before `saturation`, `multiply`, `multiplyAlpha`,
//!   and `transform.opacity`. Approximations: `brightness_contrast` -> `eq`
//!   (`brightness`, `contrast = max(0, 1 + contrast/100)`); `blur` ->
//!   `gblur` sigma `radius/2`; `color_balance` -> `colorbalance` shadow/mid/
//!   highlight offsets `(tuple - 1) * influence`; `curves` -> deterministic
//!   5-point RGB `curves` around `0.25/0.5/0.75`; `hue_correct` -> `hue`
//!   (`h`, `s = max(0, 1 + satShift)`) plus `eq=brightness` for value shift;
//!   `white_balance` -> `colorchannelmixer` from RGB normalized to its
//!   brightest channel, scaled by `influence`; `tone_map` -> heuristic
//!   `eq=brightness:contrast` derived from `0.18 / toneKey`. `sound_eq` is
//!   audio-only and is chained into the audio graph as peaking `equalizer`
//!   bands (`60/250/1000/4000/12000` Hz, or `100/1000/8000` Hz for 3 bands)
//!   with gains clamped to `-12..=12` dB and scaled by `maskInfluence`.
//!   Preview applies the 7 visual modifiers as simpler CSS/Canvas filters
//!   (tuple averages/heuristics) and ignores `sound_eq`, so parity is
//!   approximate rather than pixel-identical.
//! - **Meta strips**: `stripType: "meta"` clips recursively flatten their
//!   `metaClips` onto the container's channel, clipping children to the
//!   container window, remapping nested effect input ids, and inheriting
//!   container opacity/mute/blend/reverse state (meta `reverseFrames` toggles
//!   child reverse state).
//! - **Reverse, hold, strobe**: `reverseFrames` uses `reverse` on visual
//!   chains (and `areverse` on audio); `holdStart`/`holdEnd` trim the source
//!   head/tail and use `tpad` clone durations on video and `adelay`/`apad` on
//!   audio, with hold sums scaled/clamped to fit the strip duration; `strobe`
//!   holds every Nth visual frame with `select='not(mod(n,N))'` (rounded
//!   integer bucket, minimum 2; audio is not strobed).
//! - **Color strips & multiplyAlpha**: `colorWidth`/`colorHeight` create a
//!   centered custom-size `color` source padded onto the full frame; when
//!   `multiplyAlpha` is true, `multiply` also scales alpha via
//!   `colorchannelmixer=aa=<multiply clamped 0..1>`.
//! - **Audio extended fields**: exported audio applies `soundOffset` (positive
//!   delays placement and shortens the trimmed tail; negative skips the source
//!   head), `reverseFrames` (`areverse`), holds, `pan` (normalized `-2..2`
//!   clamped to `-1..1`), and `sound_eq`; preview audio is basic sync and
//!   ignores these fields.
//! - **Color management**: non-identity `manifest.colorManagement` adds a final
//!   `curves=master=...` pass on the composite approximating `2^exposure`,
//!   gentle smoothstep `agx`/`filmic` tone maps, and `x^(1/gamma)`; this is a
//!   deterministic 5-point approximation, not a linear color-managed pipeline.
//! - **Preview/UI-only metadata**: `previewRange` (preview transport range),
//!   `showWaveform` (timeline waveform visibility), and `connectedGroupId`
//!   (editor grouping) do not alter the graph (`connectedGroupId` only
//!   triggers the extended pipeline in `has_extended_sequences`).

use super::ffmpeg::{
    build_audio_chain, build_audio_segment_chain, build_master_audio_mix, detect_overlay_sequence,
    format_rate, format_sec, probe_has_audio_cached, resolve_clip_path, resolve_overlay_dir,
    DEFAULT_EXPORT_CRF,
};
use crate::models::project::{
    channel_of_track, infer_strip_type, BlendMode, Clip, ColorViewTransform, EffectStripType,
    ExportRequest, ProjectManifest, StripEffect, StripFilter, StripModifier, StripModifierType,
    StripType, TextAlign, TextValign, Track, TrackKind, WipeTransition,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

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

fn modifier_mask_influence(modifier: &StripModifier) -> f64 {
    modifier
        .mask_influence
        .filter(|value| value.is_finite())
        .map(|value| value.clamp(0.0, 1.0))
        .unwrap_or(1.0)
}

fn rgb_tuple(tuple: Option<[f64; 3]>, default: f64) -> [f64; 3] {
    tuple
        .map(|values| {
            values.map(|value| {
                if value.is_finite() {
                    value.clamp(0.0, 2.0)
                } else {
                    default
                }
            })
        })
        .unwrap_or([default; 3])
}

/// Parse the CSS-ish colors accepted by `whiteColor` into normalized RGB.
/// Alpha channels are ignored; invalid colors fall back to the supplied value.
fn parse_rgb_color(raw: &str, default: (f64, f64, f64)) -> (f64, f64, f64) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return default;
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
            return (
                (parts[0] / 255.0).clamp(0.0, 1.0),
                (parts[1] / 255.0).clamp(0.0, 1.0),
                (parts[2] / 255.0).clamp(0.0, 1.0),
            );
        }
    }
    if let Some(digits) = trimmed.strip_prefix('#') {
        if digits.chars().all(|ch| ch.is_ascii_hexdigit()) {
            let expand = |ch: char| -> Option<f64> {
                u8::from_str_radix(&format!("{ch}{ch}"), 16)
                    .ok()
                    .map(|value| value as f64 / 255.0)
            };
            match digits.len() {
                3 | 4 => {
                    let chars: Vec<char> = digits.chars().collect();
                    if let (Some(r), Some(g), Some(b)) =
                        (expand(chars[0]), expand(chars[1]), expand(chars[2]))
                    {
                        return (r, g, b);
                    }
                }
                6 | 8 => {
                    let parse_pair = |start: usize| -> Option<f64> {
                        u8::from_str_radix(&digits[start..start + 2], 16)
                            .ok()
                            .map(|value| value as f64 / 255.0)
                    };
                    if let (Some(r), Some(g), Some(b)) =
                        (parse_pair(0), parse_pair(2), parse_pair(4))
                    {
                        return (r, g, b);
                    }
                }
                _ => {}
            }
        }
    }
    default
}

/// Deterministic `curves` control points for one channel.
///
/// `lift` (black), `gamma` (midtones), and `gain` (white) default to `1.0`.
/// Identity maps the five sample points `(0,0) (0.25,0.25) (0.5,0.5)
/// (0.75,0.75) (1,1)`. Each control value shifts the matching point (shadow,
/// mid, highlight) by `(value - 1) * 0.5 * maskInfluence` for lift/gain and
/// `(value - 1) * 0.5 * maskInfluence` for gamma (categories clamped to
/// `[0, 1]` so the FFmpeg curve remains valid).
fn curve_channel_points(lift: f64, gamma: f64, gain: f64, influence: f64) -> String {
    let shadow = (0.25 + (lift.clamp(0.0, 2.0) - 1.0) * 0.5 * influence).clamp(0.0, 1.0);
    let mid = (0.5 + (gamma.clamp(0.0, 2.0) - 1.0) * 0.5 * influence).clamp(0.0, 1.0);
    let highlight = (0.75 + (gain.clamp(0.0, 2.0) - 1.0) * 0.5 * influence).clamp(0.0, 1.0);
    format!(
        "0.000/0.000 0.250/{} 0.500/{} 0.750/{} 1.000/1.000",
        num(shadow),
        num(mid),
        num(highlight)
    )
}

fn appearance_filters(clip: &Clip) -> Vec<String> {
    let mut filters = Vec::new();

    if let Some(modifiers) = &clip.modifiers {
        for modifier in modifiers {
            if !modifier.enabled {
                continue;
            }
            let influence = modifier_mask_influence(modifier);
            if influence <= 1e-6 {
                continue;
            }
            match modifier.modifier_type {
                StripModifierType::BrightnessContrast => {
                    let brightness = modifier
                        .brightness
                        .filter(|value| value.is_finite())
                        .unwrap_or(0.0)
                        .clamp(-1.0, 1.0)
                        * influence;
                    let contrast = modifier
                        .contrast
                        .filter(|value| value.is_finite())
                        .unwrap_or(0.0)
                        .clamp(-100.0, 100.0)
                        * influence;
                    let mut parts = Vec::new();
                    if brightness.abs() > 1e-6 {
                        parts.push(format!("brightness={}", num(brightness)));
                    }
                    if contrast.abs() > 1e-6 {
                        parts.push(format!(
                            "contrast={}",
                            num((1.0 + contrast / 100.0).max(0.0))
                        ));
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
                        .clamp(0.0, 100.0)
                        * influence;
                    if radius > 1e-6 {
                        filters.push(format!("gblur=sigma={}", num(radius / 2.0)));
                    }
                }
                StripModifierType::ColorBalance => {
                    let lift = rgb_tuple(modifier.lift, 1.0);
                    let gamma = rgb_tuple(modifier.gamma, 1.0);
                    let gain = rgb_tuple(modifier.gain, 1.0);
                    let delta = |value: f64| ((value - 1.0) * influence).clamp(-1.0, 1.0);
                    let (rs, gs, bs) = (delta(lift[0]), delta(lift[1]), delta(lift[2]));
                    let (rm, gm, bm) = (delta(gamma[0]), delta(gamma[1]), delta(gamma[2]));
                    let (rh, gh, bh) = (delta(gain[0]), delta(gain[1]), delta(gain[2]));
                    let values = [rs, gs, bs, rm, gm, bm, rh, gh, bh];
                    if values.iter().any(|value| value.abs() > 1e-6) {
                        filters.push(format!(
                            "colorbalance=rs={}:gs={}:bs={}:rm={}:gm={}:bm={}:rh={}:gh={}:bh={}",
                            num(rs),
                            num(gs),
                            num(bs),
                            num(rm),
                            num(gm),
                            num(bm),
                            num(rh),
                            num(gh),
                            num(bh)
                        ));
                    }
                }
                StripModifierType::Curves => {
                    let lift = rgb_tuple(modifier.lift, 1.0);
                    let gamma = rgb_tuple(modifier.gamma, 1.0);
                    let gain = rgb_tuple(modifier.gain, 1.0);
                    let neutral = [lift, gamma, gain].iter().all(|tuple| {
                        tuple
                            .iter()
                            .all(|value| (value - 1.0).abs() <= 1e-6)
                    });
                    if !neutral {
                        let red = curve_channel_points(lift[0], gamma[0], gain[0], influence);
                        let green = curve_channel_points(lift[1], gamma[1], gain[1], influence);
                        let blue = curve_channel_points(lift[2], gamma[2], gain[2], influence);
                        filters.push(format!(
                            "curves=red='{red}':green='{green}':blue='{blue}'"
                        ));
                    }
                }
                StripModifierType::HueCorrect => {
                    let hue = modifier
                        .hue_shift
                        .filter(|value| value.is_finite())
                        .unwrap_or(0.0)
                        .clamp(-180.0, 180.0)
                        * influence;
                    let sat_shift = modifier
                        .sat_shift
                        .filter(|value| value.is_finite())
                        .unwrap_or(0.0)
                        .clamp(-1.0, 2.0)
                        * influence;
                    let val_shift = modifier
                        .val_shift
                        .filter(|value| value.is_finite())
                        .unwrap_or(0.0)
                        .clamp(-1.0, 2.0)
                        * influence;
                    if hue.abs() > 1e-6 || sat_shift.abs() > 1e-6 {
                        let saturation = (1.0 + sat_shift).max(0.0);
                        filters.push(format!(
                            "hue=h={}:s={}",
                            num(hue),
                            num(saturation)
                        ));
                    }
                    if val_shift.abs() > 1e-6 {
                        filters.push(format!(
                            "eq=brightness={}",
                            num(val_shift.clamp(-1.0, 1.0))
                        ));
                    }
                }
                StripModifierType::WhiteBalance => {
                    let (r, g, b) = parse_rgb_color(
                        modifier.white_color.as_deref().unwrap_or(""),
                        (1.0, 1.0, 1.0),
                    );
                    let max = r.max(g).max(b);
                    if max > 1e-6 {
                        let channel = |value: f64| {
                            (1.0 + (value / max - 1.0) * influence).clamp(0.0, 2.0)
                        };
                        let (rr, gg, bb) = (channel(r), channel(g), channel(b));
                        if (rr - 1.0).abs() > 1e-6
                            || (gg - 1.0).abs() > 1e-6
                            || (bb - 1.0).abs() > 1e-6
                        {
                            filters.push(format!(
                                "colorchannelmixer=rr={}:gg={}:bb={}",
                                num(rr),
                                num(gg),
                                num(bb)
                            ));
                        }
                    }
                }
                StripModifierType::ToneMap => {
                    // Approximation: map the tone key to an exposure-derived
                    // brightness offset around 0.18 and a fixed 10% S-curve
                    // contrast bump so the default key is never a no-op.
                    let key = modifier
                        .tone_key
                        .filter(|value| value.is_finite())
                        .map(|value| value.clamp(0.01, 1.0))
                        .unwrap_or(0.18);
                    let exposure = (0.18 / key).clamp(0.25, 4.0);
                    let brightness = ((exposure - 1.0) * 0.15).clamp(-0.5, 0.5) * influence;
                    let contrast = 1.0 + 0.10 * influence;
                    let mut parts = Vec::new();
                    if brightness.abs() > 1e-6 {
                        parts.push(format!("brightness={}", num(brightness)));
                    }
                    parts.push(format!("contrast={}", num(contrast)));
                    filters.push(format!("eq={}", parts.join(":")));
                }
                StripModifierType::SoundEq => {
                    // Audio-only modifier; applied in `build_audio_chain`.
                }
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
        if clip.multiply_alpha == Some(true) {
            filters.push(format!(
                "colorchannelmixer=aa={}",
                num(multiply.clamp(0.0, 1.0))
            ));
        }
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
    /// Output/compositing channel. Nested meta strips are flattened onto
    /// their container's channel.
    channel: i32,
    /// Original (nested) channel used for effect input resolution inside a
    /// meta strip; identical to `channel` for top-level strips.
    source_channel: i32,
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

fn hold_bounds(clip: &Clip, duration: f64) -> (f64, f64) {
    if !(duration.is_finite() && duration > 0.0) {
        return (0.0, 0.0);
    }
    let mut hold_start = clip
        .hold_start
        .filter(|value| value.is_finite())
        .map(|value| value.max(0.0))
        .unwrap_or(0.0);
    let mut hold_end = clip
        .hold_end
        .filter(|value| value.is_finite())
        .map(|value| value.max(0.0))
        .unwrap_or(0.0);
    let total = hold_start + hold_end;
    if total > duration && total > 0.0 {
        let scale = duration / total;
        hold_start *= scale;
        hold_end *= scale;
    }
    (hold_start, hold_end)
}

fn tpad_filter(hold_start: f64, hold_end: f64) -> Option<String> {
    if hold_start <= 1e-6 && hold_end <= 1e-6 {
        return None;
    }
    let mut parts = Vec::new();
    if hold_start > 1e-6 {
        parts.push(format!(
            "start_duration={}:start_mode=clone",
            num(hold_start)
        ));
    }
    if hold_end > 1e-6 {
        parts.push(format!("stop_duration={}:stop_mode=clone", num(hold_end)));
    }
    Some(format!("tpad={}", parts.join(":")))
}

fn strobe_filter(strobe: Option<f64>) -> Option<String> {
    let value = strobe.filter(|value| value.is_finite())?;
    let step = value.max(1.0).round() as i64;
    if step <= 1 {
        return None;
    }
    Some(format!("select='not(mod(n\\,{step}))'"))
}

fn color_dimension(value: Option<f64>, fallback: u32) -> u32 {
    value
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| value.round().clamp(1.0, 16384.0) as u32)
        .unwrap_or(fallback)
}

/// Non-empty `connectedGroupId` metadata helper. Connected groups drive
/// editor selection/grouping only; export renders the strips normally.
pub(crate) fn connected_group_id(clip: &Clip) -> Option<&str> {
    clip.connected_group_id
        .as_deref()
        .map(str::trim)
        .filter(|group| !group.is_empty())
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

    let (hold_start, hold_end) = hold_bounds(clip, duration);
    let has_holds = hold_start > 1e-6 || hold_end > 1e-6;
    let source_duration = if has_holds {
        (duration - hold_start - hold_end).max(0.001)
    } else {
        duration
    };
    let reverse = clip.reverse_frames == Some(true);
    let tpad = tpad_filter(hold_start, hold_end);
    let strobe = strobe_filter(clip.strobe);
    let color_size = match meta.strip_type {
        StripType::Color => Some((
            color_dimension(clip.color_width, ctx.width),
            color_dimension(clip.color_height, ctx.height),
        )),
        _ => None,
    };

    let (input_prefix, mut filters): (String, Vec<String>) = match meta.strip_type {
        StripType::Movie | StripType::Image => {
            let index = input_index?;
            let flags = scale_flags(clip.filter.unwrap_or_default());
            let mut filters = vec![
                format!(
                    "trim=start={}:duration={}",
                    num(safe_source_in(clip)),
                    num(source_duration)
                ),
                "setpts=PTS-STARTPTS".to_string(),
            ];
            if reverse {
                filters.push("reverse".to_string());
            }
            if let Some(tpad) = tpad.as_ref() {
                filters.push(tpad.clone());
            }
            if let Some(strobe) = strobe.as_ref() {
                filters.push(strobe.clone());
            }
            filters.extend([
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
            ]);
            (format!("[{index}:v]"), filters)
        }
        StripType::Color => {
            let color = ffmpeg_color(clip.color.as_deref().unwrap_or(""), "black");
            let (color_width, color_height) = color_size.unwrap_or((ctx.width, ctx.height));
            let mut filters = vec![
                format!(
                    "color=c={}:s={}x{}:r={}:d={}",
                    color,
                    color_width,
                    color_height,
                    ctx.fps_text,
                    num(source_duration)
                ),
                "format=rgba".to_string(),
                "setpts=PTS-STARTPTS".to_string(),
            ];
            if reverse {
                filters.push("reverse".to_string());
            }
            if let Some(tpad) = tpad.as_ref() {
                filters.push(tpad.clone());
            }
            if let Some(strobe) = strobe.as_ref() {
                filters.push(strobe.clone());
            }
            (String::new(), filters)
        }
        StripType::Text => {
            let mut filters = vec![
                format!(
                    "color=c=black@0.0:s={}x{}:r={}:d={}",
                    ctx.width,
                    ctx.height,
                    ctx.fps_text,
                    num(source_duration)
                ),
                "format=rgba".to_string(),
                "setpts=PTS-STARTPTS".to_string(),
            ];
            if reverse {
                filters.push("reverse".to_string());
            }
            if let Some(tpad) = tpad.as_ref() {
                filters.push(tpad.clone());
            }
            if let Some(strobe) = strobe.as_ref() {
                filters.push(strobe.clone());
            }
            filters.push(build_text_filter(clip, ctx.width, ctx.height));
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

    let custom_color_size = matches!(
        color_size,
        Some((width, height)) if width != ctx.width || height != ctx.height
    );
    if needs_placement(clip) || custom_color_size {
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
    let effect_channel = effect_meta.source_channel;

    let is_candidate = |meta: &ClipMeta<'_>, require_chain: bool| -> bool {
        !meta.hidden
            && meta.source_channel < effect_channel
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
            .source_channel
            .cmp(&meta_a.source_channel)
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

struct ExpandedClip {
    clip: Clip,
    channel: i32,
    source_channel: i32,
}

fn clip_opacity(clip: &Clip) -> f64 {
    if clip.transform.opacity.is_finite() {
        clip.transform.opacity.clamp(0.0, 1.0)
    } else {
        1.0
    }
}

/// Recursively flatten a meta strip's `meta_clips` into ordinary clips on the
/// container's output channel, mirroring `flattenMetaStripLayers` in
/// `src/engine/sequencer.ts`: nested timings are relative to the meta strip
/// and offset by its `timelineStart`, `reverseFrames` mirrors child time and
/// flips child reverse state, opacity multiplies through nested containers,
/// muted state is inherited, and normal-blend children inherit a non-normal
/// meta blend mode.
#[allow(clippy::too_many_arguments)]
fn flatten_meta_children(
    meta: &Clip,
    meta_start: f64,
    meta_duration: f64,
    meta_channel: i32,
    output_track_id: &str,
    meta_opacity: f64,
    meta_muted: bool,
    meta_blend: Option<BlendMode>,
    meta_reverse: bool,
    manifest: &ProjectManifest,
    channel_by_track: &HashMap<String, i32>,
    id_prefix: &str,
    depth: usize,
    out: &mut Vec<ExpandedClip>,
) {
    if depth > 16 || !(meta_duration.is_finite() && meta_duration > 0.0) {
        return;
    }
    let nested = meta.meta_clips.as_deref().unwrap_or(&[]);
    if nested.is_empty() {
        return;
    }
    let meta_end = meta_start + meta_duration;

    let child_ids: Vec<String> = nested
        .iter()
        .enumerate()
        .map(|(index, child)| format!("{id_prefix}::m{index}::{}", child.id))
        .collect();
    let id_map: HashMap<String, String> = nested
        .iter()
        .zip(&child_ids)
        .map(|(child, new_id)| (child.id.clone(), new_id.clone()))
        .collect();

    for (index, child) in nested.iter().enumerate() {
        let child_duration = safe_duration(child);
        if child_duration <= 0.0 {
            continue;
        }
        let local_start = if child.timeline_start.is_finite() {
            child.timeline_start.max(0.0)
        } else {
            0.0
        };
        let effective_local_start = if meta_reverse {
            meta_duration - (local_start + child_duration)
        } else {
            local_start
        };
        let absolute_start = meta_start + effective_local_start;
        let absolute_end = absolute_start + child_duration;
        let clipped_start = absolute_start.max(meta_start);
        let clipped_end = absolute_end.min(meta_end);
        if clipped_end - clipped_start <= BOUNDARY_EPSILON {
            continue;
        }
        let clipped_head = (clipped_start - absolute_start).max(0.0);
        let child_reverse = (child.reverse_frames == Some(true)) ^ meta_reverse;
        let child_type = effective_strip_type(child);
        let child_opacity = clip_opacity(child) * meta_opacity;
        let child_track = manifest.tracks.iter().find(|track| track.id == child.track_id);
        let child_track_muted = child_track.map(|track| track.muted).unwrap_or(false);
        let child_source_channel = child_track
            .and_then(|track| channel_by_track.get(&track.id).copied())
            .unwrap_or((index as i32) + 1);
        let child_muted = meta_muted || child.muted.unwrap_or(false) || child_track_muted;
        let child_blend = clip_blend_mode(child);
        let effective_child_blend = if child_blend == BlendMode::Normal {
            meta_blend
        } else {
            Some(child_blend)
        };
        let child_new_id = &child_ids[index];

        if child_type == StripType::Meta
            && child.meta_clips.as_deref().is_some_and(|nested| !nested.is_empty())
        {
            let nested_blend = match child_blend {
                BlendMode::Normal => meta_blend,
                other => Some(other),
            };
            flatten_meta_children(
                child,
                clipped_start,
                clipped_end - clipped_start,
                meta_channel,
                output_track_id,
                child_opacity,
                child_muted,
                nested_blend,
                child_reverse,
                manifest,
                channel_by_track,
                child_new_id,
                depth + 1,
                out,
            );
            continue;
        }

        let mut flattened = child.clone();
        flattened.id = child_new_id.clone();
        flattened.track_id = output_track_id.to_string();
        flattened.timeline_start = clipped_start;
        flattened.duration = clipped_end - clipped_start;
        if clipped_head > BOUNDARY_EPSILON && !child_reverse {
            flattened.source_in = (safe_source_in(child) + clipped_head).max(0.0);
        }
        flattened.reverse_frames = if child_reverse { Some(true) } else { None };
        flattened.transform.opacity = child_opacity.clamp(0.0, 1.0);
        if child_muted {
            flattened.muted = Some(true);
        }
        flattened.blend_mode = effective_child_blend;
        if let Some(effect) = flattened.effect.as_mut() {
            if let Some(input) = effect.input1.as_mut() {
                if let Some(mapped) = id_map.get(input.as_str()) {
                    *input = mapped.clone();
                }
            }
            if let Some(input) = effect.input2.as_mut() {
                if let Some(mapped) = id_map.get(input.as_str()) {
                    *input = mapped.clone();
                }
            }
        }
        flattened.meta_clips = None;
        out.push(ExpandedClip {
            clip: flattened,
            channel: meta_channel,
            source_channel: child_source_channel,
        });
    }
}

/// Approximate `manifest.colorManagement` at the final composite stage with a
/// deterministic FFmpeg `curves=master=...` filter. Exposure is applied as a
/// linear `2^exposure` scale, AgX/Filmic are approximated with gentle
/// smoothstep/mixed filmic tone curves, and gamma is applied as
/// `x^(1/gamma)` before clamping to `[0, 1]`.
fn color_management_filter(manifest: &ProjectManifest) -> Option<String> {
    let settings = manifest.color_management.as_ref()?;
    let exposure = if settings.exposure.is_finite() {
        settings.exposure.clamp(-10.0, 10.0)
    } else {
        0.0
    };
    let gamma = if settings.gamma.is_finite() {
        settings.gamma.clamp(0.1, 5.0)
    } else {
        1.0
    };
    let identity = matches!(settings.view_transform, ColorViewTransform::Standard)
        && exposure.abs() <= 1e-9
        && (gamma - 1.0).abs() <= 1e-9;
    if identity {
        return None;
    }
    let scale = 2.0_f64.powf(exposure).clamp(0.001, 1024.0);
    let map = |x: f64| -> f64 {
        let exposed = (x * scale).clamp(0.0, 1.0);
        let viewed = match settings.view_transform {
            ColorViewTransform::Standard => exposed,
            ColorViewTransform::Agx => {
                let smooth = exposed * exposed * (3.0 - 2.0 * exposed);
                0.65 * smooth + 0.35 * exposed
            }
            ColorViewTransform::Filmic => {
                let smooth = exposed * exposed * (3.0 - 2.0 * exposed);
                0.5 * smooth + 0.5 * exposed.powf(0.85)
            }
        };
        viewed.clamp(0.0, 1.0).powf(1.0 / gamma).clamp(0.0, 1.0)
    };
    let points = [0.0, 0.25, 0.5, 0.75, 1.0]
        .iter()
        .map(|x| format!("{}/{}", num(*x), num(map(*x))))
        .collect::<Vec<_>>()
        .join(" ");
    Some(format!("curves=master='{points}'"))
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

    let channel_by_track: HashMap<String, i32> = manifest
        .tracks
        .iter()
        .map(|track| (track.id.clone(), channel_for_track(track, &manifest.tracks)))
        .collect();
    let mut expanded_clips: Vec<ExpandedClip> = Vec::new();
    for clip in &manifest.clips {
        let track = track_for_clip(manifest, clip);
        let channel = track
            .map(|track| channel_for_track(track, &manifest.tracks))
            .unwrap_or_else(|| legacy_kind_channel(clip.kind));
        let strip_type = effective_strip_type(clip);
        let hidden = track.map(|track| track.hidden).unwrap_or(false);
        if strip_type == StripType::Meta {
            if hidden {
                continue;
            }
            let meta_start = safe_start(clip);
            let meta_duration = safe_duration(clip);
            let meta_track_muted = track.map(|track| track.muted).unwrap_or(false);
            let meta_muted = meta_track_muted || clip.muted.unwrap_or(false);
            let meta_blend = match clip_blend_mode(clip) {
                BlendMode::Normal => None,
                other => Some(other),
            };
            let id_prefix = format!("meta:{}", clip.id);
            flatten_meta_children(
                clip,
                meta_start,
                meta_duration,
                channel,
                &clip.track_id,
                clip_opacity(clip),
                meta_muted,
                meta_blend,
                clip.reverse_frames == Some(true),
                manifest,
                &channel_by_track,
                &id_prefix,
                0,
                &mut expanded_clips,
            );
            continue;
        }
        expanded_clips.push(ExpandedClip {
            clip: clip.clone(),
            channel,
            source_channel: channel,
        });
    }

    let mut ordered: Vec<ClipMeta<'_>> = expanded_clips
        .iter()
        .map(|expanded_clip| {
            let clip = &expanded_clip.clip;
            let track = track_for_clip(manifest, clip);
            ClipMeta {
                clip,
                strip_type: effective_strip_type(clip),
                channel: expanded_clip.channel,
                source_channel: expanded_clip.source_channel,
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

    // 1. Input gathering in channel order (probing and caching `has_audio` for
    //    existing movie/sound sources so silent files never add invalid `[idx:a]`).
    let mut inputs: Vec<String> = Vec::new();
    let mut input_count = 0_usize;
    let mut input_index_by_clip: HashMap<String, usize> = HashMap::new();
    let mut audio_probe_cache: HashMap<PathBuf, Option<bool>> = HashMap::new();
    let mut clip_has_audio: HashSet<String> = HashSet::new();

    for meta in &ordered {
        let clip = meta.clip;
        if !has_source(clip) {
            continue;
        }
        let audio_ok = audio_allowed(meta)
            && probe_has_audio_cached(project_root, clip, &mut audio_probe_cache) != Some(false);
        if audio_ok {
            clip_has_audio.insert(clip.id.clone());
        }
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
        let resolved = resolve_overlay_dir(project_root, overlay_dir.unwrap_or(""));
        let resolved_str = resolved.to_string_lossy();
        let dir = resolved_str.trim_end_matches(['/', '\\']);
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
    struct PlannedSpeedAudio {
        window: (f64, f64),
        speed: f64,
    }
    let mut speed_audio_by_clip: HashMap<String, Vec<PlannedSpeedAudio>> = HashMap::new();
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
                    let fx_start = safe_start(meta.clip);
                    let fx_end = fx_start + safe_duration(meta.clip);
                    if fx_end - fx_start > BOUNDARY_EPSILON {
                        speed_audio_by_clip
                            .entry(input1_meta.clip.id.clone())
                            .or_default()
                            .push(PlannedSpeedAudio {
                                window: (fx_start, fx_end),
                                speed,
                            });
                    }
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

    if let Some(color_management) = color_management_filter(manifest) {
        graph.push(format!(
            "[{current}]{color_management},format=yuv420p[vout]"
        ));
    } else {
        graph.push(format!("[{current}]format=yuv420p[vout]"));
    }

    // 5. Audio: all sound strips and movie strips with audio, any channel.
    //    Speed effects consume only their active timeline window (applying
    //    `atempo` immediately after source trim/asetpts and trimming to the
    //    effect duration before volume/fades/holds/adelay); original-speed
    //    audio is kept only for unconsumed movie windows.
    let mut audio_labels: Vec<String> = Vec::new();
    let mut audio_index = 0_usize;
    for meta in &ordered {
        let clip = meta.clip;
        if !clip_has_audio.contains(&clip.id) {
            continue;
        }
        let Some(&input_index) = input_index_by_clip.get(&clip.id) else {
            continue;
        };

        if let Some(speed_effects) = speed_audio_by_clip.get(&clip.id) {
            let clip_start = safe_start(clip);
            let clip_end = clip_start + safe_duration(clip);
            let consumed: Vec<(f64, f64)> = speed_effects
                .iter()
                .map(|effect| effect.window)
                .collect();
            let unconsumed = subtract_windows(clip_start, clip_end, &consumed);

            // Collect all audio segments (unconsumed 1x + speed-effect windows)
            // in deterministic chronological order.
            let mut segments: Vec<((f64, f64), Option<f64>)> = Vec::new();
            for win in unconsumed {
                segments.push((win, None));
            }
            for effect in speed_effects {
                let win_start = effect.window.0.max(clip_start);
                let win_end = effect.window.1.min(clip_end);
                if win_end - win_start >= MIN_REMAINING_WINDOW {
                    segments.push(((win_start, win_end), Some(effect.speed)));
                }
            }
            segments.sort_by(|a, b| {
                a.0 .0
                    .total_cmp(&b.0 .0)
                    .then_with(|| a.0 .1.total_cmp(&b.0 .1))
            });

            if segments.is_empty() {
                continue;
            }

            let input_pads: Vec<String> = if segments.len() == 1 {
                vec![format!("[{input_index}:a]")]
            } else {
                let labels: Vec<String> = (0..segments.len())
                    .map(|_| graph.label("asrc"))
                    .collect();
                let outputs: String = labels
                    .iter()
                    .map(|label| format!("[{label}]"))
                    .collect::<Vec<_>>()
                    .join("");
                graph.push(format!(
                    "[{input_index}:a]asplit={}{}",
                    segments.len(),
                    outputs
                ));
                labels
                    .into_iter()
                    .map(|label| format!("[{label}]"))
                    .collect()
            };

            for (pad, (win, speed)) in input_pads.iter().zip(segments) {
                let chain = build_audio_segment_chain(pad, clip, Some(win), speed);
                let label = format!("aud{audio_index}");
                graph.push(format!("{chain}[{label}]"));
                audio_labels.push(label);
                audio_index += 1;
            }
        } else {
            let chain = build_audio_chain(input_index, clip);
            let label = format!("aud{audio_index}");
            graph.push(format!("{chain}[{label}]"));
            audio_labels.push(label);
            audio_index += 1;
        }
    }

    let has_audio_output = !audio_labels.is_empty();
    if let Some(master_audio) = build_master_audio_mix(&audio_labels) {
        graph.push(master_audio);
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
