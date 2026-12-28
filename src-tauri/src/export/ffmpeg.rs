//! FFmpeg multi-track export argument builder and runner (Task 3).
//!
//! The export filter graph composites:
//! - a black project-resolution base canvas,
//! - A-cut clips then B-cut clips as timed video overlays (with trim/scale/pad),
//! - optional rendered motion-graphics PNG sequence (`frame_%06d.png`) as a
//!   full-frame overlay,
//! - A-cut/B-cut clip audio + Voice track audio trimmed, volume-adjusted,
//!   faded, delayed to their timeline positions, resampled and mixed.

use crate::export::ExportError;
use crate::export::filter_graph::{atempo_factors, build_extended_export_args, connected_group_id};
use crate::media::probe::probe_media;
use crate::models::project::{
    infer_strip_type, Clip, ExportProgress, ExportRequest, ExportStatus, ProjectManifest,
    StripFilter, StripModifier, StripModifierType, StripType, TrackKind,
};
use crate::project::workspace;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// CRF used when the export request does not specify one.
pub const DEFAULT_EXPORT_CRF: u8 = 20;
/// Fallback duration for an empty timeline (seconds).
pub const EMPTY_TIMELINE_DURATION: f64 = 1.0;
/// Overlay PNG sequence filename pattern relative to `overlay_dir`.
pub const OVERLAY_FRAME_PATTERN: &str = "frame_%06d.png";
/// Master audio sample-rate / format normalization applied to exported audio.
pub(super) const MASTER_AUDIO_RESAMPLE: &str =
    "aresample=48000,aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo";
/// Master lookahead limiter preventing clipping when summing overlapping tracks.
pub(super) const MASTER_AUDIO_LIMITER: &str =
    "alimiter=limit=0.95:level=false:attack=5:release=50";

pub(super) fn format_sec(value: f64) -> String {
    if value.is_finite() {
        format!("{:.3}", value.max(0.0))
    } else {
        "0.000".to_string()
    }
}

pub(super) fn format_rate(value: f64) -> String {
    if value.is_finite() && value > 0.0 {
        format!("{value:.3}")
    } else {
        "30.000".to_string()
    }
}

fn format_volume(value: f64) -> String {
    if value.is_finite() {
        format!("{:.3}", value.max(0.0))
    } else {
        "0.000".to_string()
    }
}

/// Inspect `dir` for an existing numbered non-empty PNG sequence and return
/// `(pattern, start_number, frame_count)`. Returns `None` when the directory
/// is missing or contains no non-empty numbered PNGs.
pub(super) fn inspect_overlay_sequence(dir: &Path) -> Option<(String, u32, usize)> {
    let entries = fs::read_dir(dir).ok()?;
    let mut best: Option<(u32, String)> = None;
    let mut count = 0_usize;

    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(sym_meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if sym_meta.file_type().is_symlink() || !sym_meta.is_file() || sym_meta.len() == 0 {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let lower = file_name.to_ascii_lowercase();
        if !lower.ends_with(".png") {
            continue;
        }
        let stem = &file_name[..file_name.len() - 4];
        let digit_start = stem
            .char_indices()
            .rev()
            .take_while(|(_, ch)| ch.is_ascii_digit())
            .last()
            .map(|(idx, _)| idx);
        let Some(digit_start) = digit_start else {
            continue;
        };
        let prefix = &stem[..digit_start];
        let digits = &stem[digit_start..];
        let Ok(number) = digits.parse::<u32>() else {
            continue;
        };
        count += 1;
        let width = digits.len();
        match &best {
            Some((best_number, _)) if *best_number <= number => {}
            _ => best = Some((number, format!("{prefix}%0{width}d.png"))),
        }
    }

    best.filter(|_| count > 0)
        .map(|(start, pattern)| (pattern, start, count))
}

/// Inspect `dir` for an existing numbered PNG sequence and return its input
/// pattern (e.g. `frame_%06d.png`) plus the first frame number. Falls back to
/// [`OVERLAY_FRAME_PATTERN`] starting at 0 when the directory is missing or
/// contains no numbered PNGs.
pub(super) fn detect_overlay_sequence(dir: &str) -> (String, u32) {
    inspect_overlay_sequence(Path::new(dir))
        .map(|(pattern, start, _)| (pattern, start))
        .unwrap_or_else(|| (OVERLAY_FRAME_PATTERN.to_string(), 0_u32))
}

fn clips_have_active_motion(
    manifest: &ProjectManifest,
    clips: &[Clip],
    parent_hidden: bool,
) -> bool {
    for clip in clips {
        if !clip.duration.is_finite() || clip.duration <= 0.0 {
            continue;
        }
        let (track_hidden, _) = track_flags(manifest, clip);
        let hidden = parent_hidden || track_hidden;
        if hidden {
            continue;
        }
        let strip_type = clip.strip_type.unwrap_or_else(|| infer_strip_type(clip));
        if strip_type == StripType::Motion {
            return true;
        }
        if strip_type == StripType::Meta {
            if let Some(nested) = clip.meta_clips.as_deref() {
                if clips_have_active_motion(manifest, nested, hidden) {
                    return true;
                }
            }
        }
    }
    false
}

/// Return `true` when `manifest` contains at least one visible, positive-duration
/// `Motion` strip (including inside visible `Meta` containers).
pub fn manifest_has_active_motion(manifest: &ProjectManifest) -> bool {
    clips_have_active_motion(manifest, &manifest.clips, false)
}

/// Validate motion overlay directory presence, path safety, and non-empty PNG
/// frames before spawning FFmpeg. Prevents silent black/missing-motion exports.
pub fn validate_export_overlays(request: &ExportRequest) -> Result<(), ExportError> {
    if !request.include_motion_overlays {
        return Ok(());
    }
    let overlay_dir = request
        .overlay_dir
        .as_deref()
        .map(str::trim)
        .filter(|dir| !dir.is_empty());

    let validated_dir = if let Some(dir) = overlay_dir {
        Some(
            workspace::validate_overlay_dir_path(Path::new(&request.project_root), dir)
                .map_err(|err| ExportError::InvalidRequest(format!("invalid overlayDir: {err}")))?,
        )
    } else {
        None
    };

    if manifest_has_active_motion(&request.manifest) {
        let Some(dir_path) = validated_dir else {
            return Err(ExportError::InvalidRequest(
                "Manifest contains active motion graphics clips and motion overlays were requested, \
but overlayDir is missing. Render motion overlay frames before exporting or disable motion overlays."
                    .to_string(),
            ));
        };
        if !dir_path.is_dir() {
            return Err(ExportError::InvalidRequest(format!(
                "Motion overlay directory does not exist: {}",
                dir_path.display()
            )));
        }
        if inspect_overlay_sequence(&dir_path).is_none() {
            return Err(ExportError::InvalidRequest(format!(
                "Motion graphics clips are active, but overlay directory '{}' contains no rendered PNG frames (expected {OVERLAY_FRAME_PATTERN}). Retry export to render motion overlays.",
                dir_path.display()
            )));
        }
    }
    Ok(())
}

/// Resolve a clip's `sourcePath` against the project root (absolute paths kept
/// as-is).
pub fn resolve_clip_path(project_root: &str, source_path: &str) -> PathBuf {
    let path = Path::new(source_path);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        Path::new(project_root).join(path)
    }
}

/// Resolve an `overlay_dir` against `project_root` (absolute paths kept as-is).
pub(super) fn resolve_overlay_dir(project_root: &str, overlay_dir: &str) -> PathBuf {
    let trimmed = overlay_dir.trim();
    let path = Path::new(trimmed);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        Path::new(project_root).join(path)
    }
}

/// Total timeline duration implied by the manifest clips (max of
/// `timelineStart + duration`). Returns `0.0` for an empty manifest.
pub fn timeline_duration(manifest: &ProjectManifest) -> f64 {
    manifest
        .clips
        .iter()
        .filter_map(|clip| {
            if clip.duration.is_finite() && clip.duration > 0.0 {
                let start = if clip.timeline_start.is_finite() {
                    clip.timeline_start.max(0.0)
                } else {
                    0.0
                };
                Some(start + clip.duration)
            } else {
                None
            }
        })
        .fold(0.0_f64, f64::max)
}

/// Timeline duration with a deterministic minimum so zero-clip exports still
/// produce a valid short MP4.
pub fn effective_timeline_duration(manifest: &ProjectManifest) -> f64 {
    let total = timeline_duration(manifest);
    if total.is_finite() && total > 0.0 {
        total
    } else {
        EMPTY_TIMELINE_DURATION
    }
}

fn track_flags(manifest: &ProjectManifest, clip: &Clip) -> (bool, bool) {
    match manifest.tracks.iter().find(|track| track.id == clip.track_id) {
        Some(track) => (track.hidden, track.muted),
        None => (false, false),
    }
}

fn has_source(clip: &Clip) -> bool {
    clip.source_path
        .as_deref()
        .map(|source| !source.trim().is_empty())
        .unwrap_or(false)
}

fn modifier_mask_influence(modifier: &StripModifier) -> f64 {
    modifier
        .mask_influence
        .filter(|value| value.is_finite())
        .map(|value| value.clamp(0.0, 1.0))
        .unwrap_or(1.0)
}

/// Deterministic frequency layout for the `sound_eq` modifier bands. The UI
/// exposes Low/Mid/High as bands 0..=2 and normalizes a 5-band default list.
fn sound_eq_frequencies(count: usize) -> Vec<f64> {
    match count {
        0 => Vec::new(),
        1 => vec![1000.0],
        2 => vec![250.0, 4000.0],
        3 => vec![100.0, 1000.0, 8000.0],
        4 => vec![100.0, 500.0, 2000.0, 8000.0],
        _ => vec![60.0, 250.0, 1000.0, 4000.0, 12000.0],
    }
}

/// Translate enabled `sound_eq` modifiers on a strip into chained FFmpeg
/// two-pole peaking `equalizer` filters. Band gains are in dB (clamped to
/// `-12..=12`) and scaled by `mask_influence`.
///
/// Must be applied **after** [`MASTER_AUDIO_RESAMPLE`] (48 kHz) so no band
/// frequency ever reaches or exceeds the stream's Nyquist frequency (e.g.
/// 12 kHz on a 24 kHz Gemini TTS WAV or 8 kHz on a 16 kHz source, which
/// produces a degenerate `a=[1,2,1], b=[1,2,1]` double pole at Nyquist and
/// causes runaway high-frequency oscillation in `fltp`).
pub(super) fn sound_eq_filters(clip: &Clip) -> Vec<String> {
    let Some(modifiers) = clip.modifiers.as_ref() else {
        return Vec::new();
    };
    let mut filters = Vec::new();
    for modifier in modifiers {
        if !modifier.enabled || modifier.modifier_type != StripModifierType::SoundEq {
            continue;
        }
        let influence = modifier_mask_influence(modifier);
        if influence <= 1e-6 {
            continue;
        }
        let Some(bands) = modifier.eq_bands.as_deref() else {
            continue;
        };
        let frequencies = sound_eq_frequencies(bands.len());
        for (index, band) in bands.iter().enumerate() {
            if !band.is_finite() {
                continue;
            }
            let gain = (band.clamp(-12.0, 12.0) * influence).clamp(-12.0, 12.0);
            if gain.abs() <= 1e-6 {
                continue;
            }
            let frequency = frequencies
                .get(index)
                .copied()
                .unwrap_or(1000.0)
                .clamp(20.0, 20_000.0);
            filters.push(format!(
                "equalizer=f={frequency:.3}:t=q:w=1.000:g={gain:.3}"
            ));
        }
    }
    filters
}

/// Clamp hold durations so their sum does not exceed the clip duration.
fn audio_hold_bounds(clip: &Clip, duration: f64) -> (f64, f64) {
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

/// Build an FFmpeg audio chain from `input_pad` (e.g. `"[0:a]"` or `"[asrc1]"`),
/// optionally scoped to a timeline sub-window `(win_start, win_end)` and/or a
/// speed factor (`atempo`).
///
/// When `speed` is active, `atempo` factors are applied immediately after
/// source `atrim` + `asetpts=PTS-STARTPTS` and trimmed to the exact effect
/// duration BEFORE `areverse`, `volume`, `afade`, holds, timeline `adelay`,
/// 48 kHz resample, `sound_eq`, and `pan`.
pub(super) fn build_audio_segment_chain(
    input_pad: &str,
    clip: &Clip,
    window: Option<(f64, f64)>,
    speed: Option<f64>,
) -> String {
    let clip_duration = if clip.duration.is_finite() {
        clip.duration.max(0.0)
    } else {
        0.0
    };
    let clip_source_in = if clip.source_in.is_finite() {
        clip.source_in.max(0.0)
    } else {
        0.0
    };
    let clip_start = if clip.timeline_start.is_finite() {
        clip.timeline_start.max(0.0)
    } else {
        0.0
    };
    let clip_end = clip_start + clip_duration;
    let reverse = clip.reverse_frames == Some(true);
    let offset = clip
        .sound_offset
        .filter(|value| value.is_finite())
        .unwrap_or(0.0)
        .clamp(-3600.0, 3600.0);
    let skip_head = (-offset).max(0.0);
    let effective_speed =
        speed.filter(|value| value.is_finite() && *value > 0.0 && (*value - 1.0).abs() > 1e-6);

    let (seg_start, seg_end, at_clip_start, at_clip_end) = match window {
        Some((win_start, win_end)) => {
            let s = win_start.max(0.0);
            let e = win_end.max(s);
            (s, e, (s - clip_start).abs() <= 1e-6, (e - clip_end).abs() <= 1e-6)
        }
        None => (clip_start, clip_end, true, true),
    };
    let seg_duration = (seg_end - seg_start).max(0.0);

    let (offset_duration, delay_sec, effective_source_in) = match window {
        None => {
            let offset_dur = if offset > 0.0 {
                (seg_duration - offset).max(0.0)
            } else {
                seg_duration
            };
            (
                offset_dur,
                (seg_start + offset).max(0.0),
                clip_source_in + skip_head,
            )
        }
        Some(_) => {
            if offset > 0.0 {
                let audio_origin = clip_start + offset;
                let active_start = seg_start.max(audio_origin);
                let offset_dur = (seg_end - active_start).max(0.0);
                let rel_source = (active_start - audio_origin).max(0.0);
                (offset_dur, active_start.max(0.0), clip_source_in + rel_source)
            } else {
                let rel_source = (seg_start - clip_start).max(0.0);
                let delay = if at_clip_start {
                    (seg_start + offset).max(0.0)
                } else {
                    seg_start.max(0.0)
                };
                (seg_duration, delay, clip_source_in + skip_head + rel_source)
            }
        }
    };

    let (raw_hold_start, raw_hold_end) = audio_hold_bounds(clip, offset_duration);
    let hold_start = if at_clip_start { raw_hold_start } else { 0.0 };
    let hold_end = if at_clip_end { raw_hold_end } else { 0.0 };
    let has_holds = hold_start > 1e-6 || hold_end > 1e-6;
    let mut trim_duration = if has_holds {
        (offset_duration - hold_start - hold_end).max(0.0)
    } else {
        offset_duration
    };
    if trim_duration <= 0.0 && seg_duration > 0.0 {
        trim_duration = 0.001;
    }

    let mut chain = if let Some(spd) = effective_speed {
        let source_trim_duration = (trim_duration * spd).max(0.001);
        let mut s = format!(
            "{input_pad}atrim=start={}:duration={},asetpts=PTS-STARTPTS",
            format_sec(effective_source_in),
            format_sec(source_trim_duration)
        );
        for factor in atempo_factors(spd) {
            s.push_str(&format!(",atempo={factor:.3}"));
        }
        s.push_str(&format!(
            ",atrim=duration={},asetpts=PTS-STARTPTS",
            format_sec(trim_duration)
        ));
        s
    } else {
        format!(
            "{input_pad}atrim=start={}:duration={},asetpts=PTS-STARTPTS",
            format_sec(effective_source_in),
            format_sec(trim_duration)
        )
    };

    if reverse {
        chain.push_str(",areverse");
    }
    chain.push_str(&format!(",volume={}", format_volume(clip.volume)));

    if at_clip_start {
        if let Some(fade_in) = clip.fade_in {
            let fade = if fade_in.is_finite() {
                fade_in.clamp(0.0, trim_duration)
            } else {
                0.0
            };
            if fade > 0.0 {
                chain.push_str(&format!(",afade=t=in:st=0.000:d={}", format_sec(fade)));
            }
        }
    }

    if at_clip_end {
        if let Some(fade_out) = clip.fade_out {
            let fade = if fade_out.is_finite() {
                fade_out.clamp(0.0, trim_duration)
            } else {
                0.0
            };
            if fade > 0.0 {
                let fade_start = (trim_duration - fade).max(0.0);
                chain.push_str(&format!(
                    ",afade=t=out:st={}:d={}",
                    format_sec(fade_start),
                    format_sec(fade)
                ));
            }
        }
    }

    if hold_start > 1e-6 {
        let hold_ms = (hold_start * 1000.0).round().max(0.0) as u64;
        chain.push_str(&format!(",adelay={hold_ms}:all=1"));
    }
    if hold_end > 1e-6 {
        chain.push_str(&format!(",apad=pad_dur={}", format_sec(hold_end)));
    }

    let delay_ms = if delay_sec.is_finite() {
        (delay_sec * 1000.0).round().max(0.0) as u64
    } else {
        0
    };
    chain.push_str(&format!(",adelay={delay_ms}:all=1"));
    chain.push(',');
    chain.push_str(MASTER_AUDIO_RESAMPLE);

    // Apply peaking EQ only after resampling to 48 kHz so high bands (e.g.
    // 12 kHz on 24 kHz TTS WAVs or 8 kHz on 16 kHz sources) stay strictly
    // below Nyquist (24 kHz) and never create an unstable Nyquist pole.
    for filter in sound_eq_filters(clip) {
        chain.push(',');
        chain.push_str(&filter);
    }

    if let Some(pan) = clip.pan.filter(|value| value.is_finite()) {
        let pan = pan.clamp(-1.0, 1.0);
        if pan.abs() > 1e-6 {
            let left = if pan > 0.0 { 1.0 - pan } else { 1.0 };
            let right = if pan < 0.0 { 1.0 + pan } else { 1.0 };
            chain.push_str(&format!(
                ",pan=stereo|c0={:.3}*c0|c1={:.3}*c1",
                left, right
            ));
        }
    }
    chain
}

pub(super) fn build_audio_chain(input_index: usize, clip: &Clip) -> String {
    build_audio_segment_chain(&format!("[{input_index}:a]"), clip, None, None)
}

/// Final master audio mix + consistent 48kHz stereo float resample + limiter.
pub(super) fn build_master_audio_mix(audio_labels: &[String]) -> Option<String> {
    match audio_labels.len() {
        0 => None,
        1 => Some(format!(
            "[{}]{MASTER_AUDIO_RESAMPLE},{MASTER_AUDIO_LIMITER}[aout]",
            audio_labels[0]
        )),
        count => {
            let mix_inputs: String = audio_labels
                .iter()
                .map(|label| format!("[{label}]"))
                .collect::<Vec<_>>()
                .join("");
            Some(format!(
                "{mix_inputs}amix=inputs={count}:duration=longest:dropout_transition=0:normalize=0,{MASTER_AUDIO_RESAMPLE},{MASTER_AUDIO_LIMITER}[aout]"
            ))
        }
    }
}

struct VideoEntry<'a> {
    clip: &'a Clip,
    input_index: usize,
    include_video: bool,
    include_audio: bool,
}

struct VoiceEntry<'a> {
    clip: &'a Clip,
    input_index: usize,
}

/// Detect whether `manifest` uses Blender-VSE features beyond the legacy
/// A-cut/B-cut/Voice/Motion model and therefore needs the extended
/// channel-ordered export pipeline.
///
/// Inferred legacy `stripType` values (from `infer_strip_type`) and normalized
/// `track.channel` values matching the legacy `order`-derived channels do not
/// count as extended, so normalized legacy manifests keep the legacy graph.
pub fn has_extended_sequences(manifest: &ProjectManifest) -> bool {
    // Compute the legacy channel derivation (sorted by order, top track gets
    // the highest channel) to compare explicit `track.channel` values.
    let mut indexed: Vec<(usize, &crate::models::project::Track)> =
        manifest.tracks.iter().enumerate().collect();
    indexed.sort_by(|(idx_a, a), (idx_b, b)| {
        a.order.cmp(&b.order).then_with(|| idx_a.cmp(idx_b))
    });
    let total = indexed.len() as i32;
    let mut legacy_channels: HashMap<String, i32> = HashMap::new();
    for (pos, (_, track)) in indexed.into_iter().enumerate() {
        legacy_channels.insert(track.id.clone(), total - pos as i32);
    }

    for track in &manifest.tracks {
        if track.kind == TrackKind::Channel {
            return true;
        }
        if let Some(channel) = track.channel {
            let legacy = legacy_channels
                .get(&track.id)
                .copied()
                .unwrap_or(total.max(1));
            if channel != legacy {
                return true;
            }
        }
    }

    for clip in &manifest.clips {
        if clip.kind == TrackKind::Channel {
            return true;
        }
        let inferred = infer_strip_type(clip);
        let effective = clip.strip_type.unwrap_or(inferred);
        if matches!(
            effective,
            StripType::Image
                | StripType::Color
                | StripType::Text
                | StripType::Adjustment
                | StripType::Effect
                | StripType::Meta
        ) {
            return true;
        }
        if clip.strip_type.is_some_and(|strip| strip != inferred) {
            return true;
        }
        if clip.blend_mode.is_some() || clip.effect.is_some() || clip.text.is_some() {
            return true;
        }
        if clip.modifiers.as_ref().is_some_and(|mods| !mods.is_empty()) {
            return true;
        }
        if clip.crop.is_some() {
            return true;
        }
        if clip.flip_x == Some(true) || clip.flip_y == Some(true) {
            return true;
        }
        if clip.filter.is_some_and(|filter| filter != StripFilter::Bilinear) {
            return true;
        }
        if clip.saturation.is_some_and(|value| (value - 1.0).abs() > 1e-9) {
            return true;
        }
        if clip.multiply.is_some_and(|value| (value - 1.0).abs() > 1e-9) {
            return true;
        }
        if clip.strip_type == Some(StripType::Meta) || clip.meta_clips.is_some() {
            return true;
        }
        if connected_group_id(clip).is_some() {
            return true;
        }
        if clip.reverse_frames == Some(true) {
            return true;
        }
        if clip
            .pan
            .is_some_and(|value| value.is_finite() && value.abs() > 1e-9)
        {
            return true;
        }
        if clip
            .sound_offset
            .is_some_and(|value| value.is_finite() && value.abs() > 1e-9)
        {
            return true;
        }
        if clip
            .hold_start
            .is_some_and(|value| value.is_finite() && value > 1e-9)
            || clip
                .hold_end
                .is_some_and(|value| value.is_finite() && value > 1e-9)
        {
            return true;
        }
        if clip.color_width.is_some() || clip.color_height.is_some() {
            return true;
        }
        if clip.multiply_alpha == Some(true) {
            return true;
        }
        if clip
            .strobe
            .is_some_and(|value| value.is_finite() && value > 1.0 + 1e-9)
        {
            return true;
        }
    }

    manifest.color_management.is_some()
}

/// Build the deterministic FFmpeg CLI argument vector (without the `ffmpeg`
/// binary itself) for an [`ExportRequest`].
///
/// Handles zero clips gracefully (short black video with no audio stream),
/// muted tracks/clips, volume/fade adjustments, and an optional overlay PNG
/// sequence when `include_motion_overlays` is set and `overlay_dir` is present.
///
/// Legacy manifests (see [`has_extended_sequences`]) use the original filter
/// graph unchanged; extended manifests use the channel-ordered Blender-VSE
/// pipeline in [`crate::export::filter_graph`].
pub fn build_ffmpeg_export_args(request: &ExportRequest) -> Vec<String> {
    if has_extended_sequences(&request.manifest) {
        return build_extended_export_args(request);
    }
    let manifest = &request.manifest;
    let width = manifest.width.max(2);
    let height = manifest.height.max(2);
    let fps = if manifest.fps.is_finite() && manifest.fps > 0.0 {
        manifest.fps
    } else {
        30.0
    };
    let fps_text = format_rate(fps);
    let total = effective_timeline_duration(manifest);
    let project_root = request.project_root.as_str();

    let mut inputs: Vec<String> = Vec::new();
    let mut input_count = 0_usize;
    let mut video_entries: Vec<VideoEntry<'_>> = Vec::new();
    let mut voice_entries: Vec<VoiceEntry<'_>> = Vec::new();

    // Assign inputs in a deterministic, layer-aware order: A-cut first, then
    // B-cut (so B-cut composites on top), sorted by timeline start then id.
    let mut video_clips: Vec<&Clip> = manifest
        .clips
        .iter()
        .filter(|clip| {
            matches!(clip.kind, TrackKind::ACut | TrackKind::BCut)
                && clip.duration.is_finite()
                && clip.duration > 0.0
                && has_source(clip)
        })
        .collect();
    video_clips.sort_by(|a, b| {
        let layer_a = if a.kind == TrackKind::ACut { 0 } else { 1 };
        let layer_b = if b.kind == TrackKind::ACut { 0 } else { 1 };
        layer_a
            .cmp(&layer_b)
            .then_with(|| a.timeline_start.total_cmp(&b.timeline_start))
            .then_with(|| a.id.cmp(&b.id))
    });

    for clip in video_clips {
        let (track_hidden, track_muted) = track_flags(manifest, clip);
        let clip_muted = clip.muted.unwrap_or(false);
        let include_video = !track_hidden;
        let include_audio = !track_muted && !clip_muted;
        if !include_video && !include_audio {
            continue;
        }

        let source = clip.source_path.as_deref().unwrap_or("").trim();
        let path = resolve_clip_path(project_root, source);
        inputs.push("-i".to_string());
        inputs.push(path.to_string_lossy().into_owned());
        let input_index = input_count;
        input_count += 1;

        video_entries.push(VideoEntry {
            clip,
            input_index,
            include_video,
            include_audio,
        });
    }

    let mut voice_clips: Vec<&Clip> = manifest
        .clips
        .iter()
        .filter(|clip| {
            clip.kind == TrackKind::Voice
                && clip.duration.is_finite()
                && clip.duration > 0.0
                && has_source(clip)
        })
        .collect();
    voice_clips.sort_by(|a, b| {
        a.timeline_start
            .total_cmp(&b.timeline_start)
            .then_with(|| a.id.cmp(&b.id))
    });

    for clip in voice_clips {
        let (_track_hidden, track_muted) = track_flags(manifest, clip);
        if track_muted || clip.muted.unwrap_or(false) {
            continue;
        }

        let source = clip.source_path.as_deref().unwrap_or("").trim();
        let path = resolve_clip_path(project_root, source);
        inputs.push("-i".to_string());
        inputs.push(path.to_string_lossy().into_owned());
        voice_entries.push(VoiceEntry {
            clip,
            input_index: input_count,
        });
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

    let mut graph: Vec<String> = Vec::new();
    graph.push(format!(
        "color=c=black:s={width}x{height}:r={fps_text}:d={},format=yuv420p[v0]",
        format_sec(total)
    ));
    let mut current_label = "v0".to_string();
    let mut step = 0_usize;

    for entry in &video_entries {
        if !entry.include_video {
            continue;
        }
        let clip = entry.clip;
        let start = if clip.timeline_start.is_finite() {
            clip.timeline_start.max(0.0)
        } else {
            0.0
        };
        let duration = clip.duration.max(0.0);
        let end = start + duration;
        let source_in = if clip.source_in.is_finite() {
            clip.source_in.max(0.0)
        } else {
            0.0
        };

        let clip_label = format!("vclip{step}");
        graph.push(format!(
            "[{idx}:v]trim=start={src_in}:duration={dur},setpts=PTS-STARTPTS+{start}/TB,scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:color=black,setsar=1,fps={fps_text},format=yuv420p[{clip_label}]",
            idx = entry.input_index,
            src_in = format_sec(source_in),
            dur = format_sec(duration),
            start = format_sec(start),
        ));

        let next_label = format!("v{}", step + 1);
        graph.push(format!(
            "[{current_label}][{clip_label}]overlay=0:0:eof_action=pass:shortest=0:enable='between(t,{start},{end})'[{next_label}]",
            start = format_sec(start),
            end = format_sec(end),
        ));
        current_label = next_label;
        step += 1;
    }

    if let Some(overlay_idx) = overlay_input_index {
        graph.push(format!(
            "[{overlay_idx}:v]setpts=PTS-STARTPTS,format=rgba[ov]"
        ));
        let next_label = format!("v{}", step + 1);
        graph.push(format!(
            "[{current_label}][ov]overlay=0:0:eof_action=pass:shortest=0[{next_label}]"
        ));
        current_label = next_label;
    }

    graph.push(format!("[{current_label}]format=yuv420p[vout]"));

    let mut audio_labels: Vec<String> = Vec::new();
    let mut audio_index = 0_usize;

    for entry in &video_entries {
        if !entry.include_audio {
            continue;
        }
        let label = format!("aud{audio_index}");
        graph.push(format!(
            "{}[{label}]",
            build_audio_chain(entry.input_index, entry.clip)
        ));
        audio_labels.push(label);
        audio_index += 1;
    }

    for entry in &voice_entries {
        let label = format!("aud{audio_index}");
        graph.push(format!(
            "{}[{label}]",
            build_audio_chain(entry.input_index, entry.clip)
        ));
        audio_labels.push(label);
        audio_index += 1;
    }

    let has_audio_output = !audio_labels.is_empty();
    if let Some(master_audio) = build_master_audio_mix(&audio_labels) {
        graph.push(master_audio);
    }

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
    args.push(graph.join(";"));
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

fn emit_progress<F: FnMut(ExportProgress)>(on_progress: &mut F, progress: ExportProgress) {
    on_progress(progress);
}

fn parse_hms_time(value: &str) -> Option<f64> {
    let mut parts = value.split(':');
    let hours: f64 = parts.next()?.trim().parse().ok()?;
    let minutes: f64 = parts.next()?.trim().parse().ok()?;
    let seconds: f64 = parts.next()?.trim().parse().ok()?;
    let total = hours * 3600.0 + minutes * 60.0 + seconds;
    total.is_finite().then_some(total.max(0.0))
}

/// Parse one `-progress pipe:1` output line. `out_time_us`/`out_time_ms` are
/// both emitted in microseconds by FFmpeg; `out_time` is `HH:MM:SS.micro`.
pub fn parse_progress_line(line: &str, last_time_us: &mut Option<i64>) -> Option<f64> {
    let (key, value) = line.split_once('=')?;
    match key.trim() {
        "out_time_us" | "out_time_ms" => {
            let micros = value.trim().parse::<i64>().ok()?;
            if micros < 0 {
                return None;
            }
            *last_time_us = Some(micros);
            Some(micros as f64 / 1_000_000.0)
        }
        "out_time" => parse_hms_time(value.trim()),
        _ => None,
    }
}

/// Probe and cache `has_audio` for a clip's resolved media path. Returns
/// `None` when the file does not exist on disk (e.g. offline filter-graph unit
/// tests) or probing fails, `Some(true)` when audio is present, and
/// `Some(false)` when the file has no audio stream.
pub(super) fn probe_has_audio_cached(
    project_root: &str,
    clip: &Clip,
    cache: &mut HashMap<PathBuf, Option<bool>>,
) -> Option<bool> {
    let source = clip.source_path.as_deref()?.trim();
    if source.is_empty() {
        return None;
    }
    let path = resolve_clip_path(project_root, source);
    if let Some(cached) = cache.get(&path) {
        return *cached;
    }
    let result = if path.is_file() {
        probe_media(&path).ok().map(|info| info.has_audio)
    } else {
        None
    };
    cache.insert(path, result);
    result
}

fn mute_audioless_clips_recursive(
    project_root: &str,
    tracks: &[crate::models::project::Track],
    clips: &mut [Clip],
    cache: &mut HashMap<PathBuf, Option<bool>>,
) {
    for clip in clips.iter_mut() {
        let strip_type = clip.strip_type.unwrap_or_else(|| infer_strip_type(clip));
        if strip_type == StripType::Meta {
            if let Some(nested) = clip.meta_clips.as_mut() {
                mute_audioless_clips_recursive(project_root, tracks, nested, cache);
            }
            continue;
        }
        let may_produce_audio = matches!(strip_type, StripType::Movie | StripType::Sound)
            || matches!(clip.kind, TrackKind::ACut | TrackKind::BCut | TrackKind::Voice);
        if !may_produce_audio || strip_type == StripType::Image {
            continue;
        }
        if clip.muted == Some(true) {
            continue;
        }
        let track_muted = tracks
            .iter()
            .find(|track| track.id == clip.track_id)
            .map(|track| track.muted)
            .unwrap_or(false);
        if track_muted {
            continue;
        }
        if probe_has_audio_cached(project_root, clip, cache) == Some(false) {
            clip.muted = Some(true);
        }
    }
}

/// Prevent FFmpeg filter failures when a movie or sound clip has no audio
/// stream by caching `ffprobe` results per source path and marking silent
/// sources as muted (including nested meta children) before building the graph.
fn prepare_request(request: &ExportRequest) -> ExportRequest {
    let mut prepared = request.clone();
    let tracks = prepared.manifest.tracks.clone();
    let mut cache: HashMap<PathBuf, Option<bool>> = HashMap::new();
    mute_audioless_clips_recursive(
        &request.project_root,
        &tracks,
        &mut prepared.manifest.clips,
        &mut cache,
    );
    // If no active motion strips exist and an empty/missing overlay_dir was
    // passed alongside include_motion_overlays, clear overlay_dir so FFmpeg
    // does not fail trying to open a nonexistent PNG sequence.
    if prepared.include_motion_overlays && !manifest_has_active_motion(&prepared.manifest) {
        if let Some(dir) = prepared.overlay_dir.as_deref().map(str::trim) {
            let resolved = resolve_overlay_dir(&request.project_root, dir);
            if dir.is_empty() || inspect_overlay_sequence(&resolved).is_none() {
                prepared.overlay_dir = None;
            }
        }
    }
    prepared
}

fn run_export_inner<F: FnMut(ExportProgress)>(
    request: &ExportRequest,
    total: f64,
    on_progress: &mut F,
) -> Result<String, ExportError> {
    if request.output_path.trim().is_empty() {
        return Err(ExportError::InvalidRequest(
            "output path cannot be empty".to_string(),
        ));
    }

    validate_export_overlays(request)?;

    if let Some(parent) = Path::new(&request.output_path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let prepared = prepare_request(request);
    let args = build_ffmpeg_export_args(&prepared);
    let binary = which::which("ffmpeg").map_err(|_| ExportError::ToolMissing("ffmpeg"))?;

    let mut child = Command::new(binary)
        .args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(ExportError::Io)?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| ExportError::Ffmpeg("failed to capture ffmpeg stdout".to_string()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| ExportError::Ffmpeg("failed to capture ffmpeg stderr".to_string()))?;

    let stderr_handle = std::thread::spawn(move || {
        let mut reader = BufReader::new(stderr);
        let mut buffer = String::new();
        let _ = reader.read_to_string(&mut buffer);
        buffer
    });

    let reader = BufReader::new(stdout);
    let mut last_time_us: Option<i64> = None;
    let mut current_time = 0.0_f64;

    for line in reader.lines() {
        let line = match line {
            Ok(line) => line,
            Err(_) => break,
        };
        if let Some(time) = parse_progress_line(&line, &mut last_time_us) {
            current_time = time;
        }
        if line.trim_start().starts_with("progress=") {
            let clamped_time = current_time.clamp(0.0, total.max(0.0));
            let percent = if total > 0.0 {
                (clamped_time / total * 100.0).clamp(0.0, 100.0)
            } else {
                0.0
            };
            emit_progress(
                on_progress,
                ExportProgress {
                    percent,
                    current_time_sec: clamped_time,
                    total_duration_sec: total,
                    status: ExportStatus::Encoding,
                    message: Some(format!("Encoding {:.0}%", percent)),
                    output_path: None,
                },
            );
        }
    }

    let status = child.wait().map_err(ExportError::Io)?;
    let stderr_text = stderr_handle.join().unwrap_or_default();

    if !status.success() {
        let detail = if stderr_text.trim().is_empty() {
            format!("ffmpeg exited with status {status}")
        } else {
            stderr_text.trim().to_string()
        };
        return Err(ExportError::Ffmpeg(detail));
    }

    if !Path::new(&request.output_path).is_file() {
        return Err(ExportError::Ffmpeg(format!(
            "ffmpeg reported success but did not create {}",
            request.output_path
        )));
    }

    Ok(request.output_path.clone())
}

/// Blocking export entry point used by the `export_video` command and tests.
/// Emits `Preparing`, `Encoding`, and terminal `Completed`/`Failed` progress
/// payloads through `on_progress`.
pub fn export_video_blocking<F>(
    request: &ExportRequest,
    mut on_progress: F,
) -> Result<String, ExportError>
where
    F: FnMut(ExportProgress),
{
    let total = effective_timeline_duration(&request.manifest);
    emit_progress(
        &mut on_progress,
        ExportProgress {
            percent: 0.0,
            current_time_sec: 0.0,
            total_duration_sec: total,
            status: ExportStatus::Preparing,
            message: Some("Preparing export".to_string()),
            output_path: None,
        },
    );

    match run_export_inner(request, total, &mut on_progress) {
        Ok(output) => {
            emit_progress(
                &mut on_progress,
                ExportProgress {
                    percent: 100.0,
                    current_time_sec: total,
                    total_duration_sec: total,
                    status: ExportStatus::Completed,
                    message: Some("Export complete".to_string()),
                    output_path: Some(output.clone()),
                },
            );
            Ok(output)
        }
        Err(err) => {
            emit_progress(
                &mut on_progress,
                ExportProgress {
                    percent: 0.0,
                    current_time_sec: 0.0,
                    total_duration_sec: total,
                    status: ExportStatus::Failed,
                    message: Some(err.to_string()),
                    output_path: None,
                },
            );
            Err(err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::filter_graph::{
        atempo_factors, ffmpeg_blend_mode, subtract_windows, wipe_xfade_transition, wrap_text_lines,
    };
    use crate::models::project::{
        BlendMode, ClipTransform, ColorManagementSettings, ColorViewTransform, EffectStripType,
        PreviewRange, ProjectManifest, StripEffect, StripModifier, StripModifierType, StripType,
        TextAlign, TextOutline, TextShadow, TextStripData, TextValign, Track, WipeTransition,
    };
    use std::path::Path;
    use std::process::Command;

    fn make_manifest(clips: Vec<Clip>) -> ProjectManifest {
        ProjectManifest {
            version: "1.0.0".to_string(),
            id: "proj-test".to_string(),
            name: "Test".to_string(),
            root_dir: "/tmp/project".to_string(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            tracks: vec![
                Track {
                    id: "track-motion".to_string(),
                    kind: TrackKind::MotionGfx,
                    name: "Motion GFX".to_string(),
                    muted: false,
                    hidden: false,
                    locked: false,
                    order: 0,
                    channel: None,
                },
                Track {
                    id: "track-bcut".to_string(),
                    kind: TrackKind::BCut,
                    name: "B-Cut".to_string(),
                    muted: false,
                    hidden: false,
                    locked: false,
                    order: 1,
                    channel: None,
                },
                Track {
                    id: "track-acut".to_string(),
                    kind: TrackKind::ACut,
                    name: "A-Cut".to_string(),
                    muted: false,
                    hidden: false,
                    locked: false,
                    order: 2,
                    channel: None,
                },
                Track {
                    id: "track-voice".to_string(),
                    kind: TrackKind::Voice,
                    name: "Voice".to_string(),
                    muted: false,
                    hidden: false,
                    locked: false,
                    order: 3,
                    channel: None,
                },
            ],
            clips,
            templates: Vec::new(),
            markers: None,
            start_frame: None,
            end_frame: None,
            preview_range: None,
            color_management: None,
            created_at: "2026-12-17T00:00:00Z".to_string(),
            updated_at: "2026-12-17T00:00:00Z".to_string(),
        }
    }

    fn make_clip(
        id: &str,
        track_id: &str,
        kind: TrackKind,
        source_path: &str,
        timeline_start: f64,
        duration: f64,
    ) -> Clip {
        Clip {
            id: id.to_string(),
            track_id: track_id.to_string(),
            kind,
            name: id.to_string(),
            timeline_start,
            duration,
            source_path: Some(source_path.to_string()),
            source_in: 0.0,
            source_duration: None,
            motion_module: None,
            props: None,
            transform: ClipTransform::default(),
            volume: 1.0,
            muted: None,
            fade_in: None,
            fade_out: None,
            waveform_peaks: None,
            keyframes: None,
            color: None,
            notes: None,
            strip_type: None,
            blend_mode: None,
            locked: None,
            color_tag: None,
            effect: None,
            text: None,
            modifiers: None,
            filter: None,
            flip_x: None,
            flip_y: None,
            crop: None,
            saturation: None,
            multiply: None,
            meta_clips: None,
            connected_group_id: None,
            reverse_frames: None,
            pan: None,
            show_waveform: None,
            sound_offset: None,
            hold_start: None,
            hold_end: None,
            color_width: None,
            color_height: None,
            multiply_alpha: None,
            strobe: None,
        }
    }

    fn filter_complex_arg(args: &[String]) -> String {
        let idx = args
            .iter()
            .position(|arg| arg == "-filter_complex")
            .expect("filter_complex present");
        args[idx + 1].clone()
    }

    #[test]
    fn builds_a_b_voice_mix_and_overlay_overlay_args() {
        let mut a_clip = make_clip(
            "a1",
            "track-acut",
            TrackKind::ACut,
            "/tmp/a.mp4",
            0.0,
            5.0,
        );
        a_clip.source_in = 1.0;
        a_clip.volume = 0.8;
        a_clip.fade_in = Some(0.5);
        a_clip.fade_out = Some(1.0);
        a_clip.muted = Some(false);

        let mut b_clip = make_clip(
            "b1",
            "track-bcut",
            TrackKind::BCut,
            "/tmp/b.mp4",
            2.0,
            3.0,
        );
        b_clip.volume = 0.5;
        b_clip.fade_in = Some(0.2);
        b_clip.muted = Some(false);

        let mut voice = make_clip(
            "v1",
            "track-voice",
            TrackKind::Voice,
            "/tmp/voice.wav",
            0.5,
            4.0,
        );
        voice.fade_in = Some(0.1);
        voice.fade_out = Some(0.25);
        voice.muted = Some(false);

        let mut muted_voice = make_clip(
            "v2",
            "track-voice",
            TrackKind::Voice,
            "/tmp/muted.wav",
            0.0,
            1.0,
        );
        muted_voice.muted = Some(true);

        let request = ExportRequest {
            project_root: "/tmp/project".to_string(),
            manifest: make_manifest(vec![b_clip, voice, a_clip, muted_voice]),
            output_path: "/tmp/out/final.mp4".to_string(),
            overlay_dir: Some("/tmp/overlays/".to_string()),
            include_motion_overlays: true,
            crf: Some(18),
        };

        let args = build_ffmpeg_export_args(&request);
        let filter = filter_complex_arg(&args);

        // Inputs: A-cut (0), B-cut (1), voice (2), overlay sequence (3).
        let input_positions: Vec<usize> = args
            .iter()
            .enumerate()
            .filter_map(|(i, arg)| (arg == "-i").then_some(i))
            .collect();
        assert_eq!(input_positions.len(), 4);
        assert_eq!(args[input_positions[0] + 1], "/tmp/a.mp4");
        assert_eq!(args[input_positions[1] + 1], "/tmp/b.mp4");
        assert_eq!(args[input_positions[2] + 1], "/tmp/voice.wav");
        assert_eq!(args[input_positions[3] + 1], "/tmp/overlays/frame_%06d.png");
        assert!(args.contains(&"-framerate".to_string()));
        assert!(args.windows(2).any(|w| w[0] == "-framerate" && w[1] == "30.000"));
        assert!(args.windows(2).any(|w| w[0] == "-start_number" && w[1] == "0"));
        assert!(!args.iter().any(|arg| arg.contains("muted.wav")));

        // Base canvas sized to the manifest and timeline duration.
        assert!(filter.contains("color=c=black:s=1920x1080:r=30.000:d=5.000"));
        // A-cut trimmed source_in 1.0 and composited first.
        assert!(filter.contains(
            "[0:v]trim=start=1.000:duration=5.000,setpts=PTS-STARTPTS+0.000/TB"
        ));
        assert!(filter.contains("scale=1920:1080:force_original_aspect_ratio=decrease"));
        assert!(filter.contains("enable='between(t,0.000,5.000)'"));
        // B-cut composited on top of the A-cut result.
        assert!(filter.contains(
            "[1:v]trim=start=0.000:duration=3.000,setpts=PTS-STARTPTS+2.000/TB"
        ));
        assert!(filter.contains("enable='between(t,2.000,5.000)'"));
        // Overlay PNG sequence frame and pass-through EOF behavior.
        assert!(filter.contains("[3:v]setpts=PTS-STARTPTS,format=rgba[ov]"));
        assert!(filter.contains("overlay=0:0:eof_action=pass:shortest=0"));

        // Audio chains: volume + fades + delay + resample + amix.
        assert!(filter.contains(
            "[0:a]atrim=start=1.000:duration=5.000,asetpts=PTS-STARTPTS,volume=0.800,afade=t=in:st=0.000:d=0.500,afade=t=out:st=4.000:d=1.000,adelay=0:all=1"
        ));
        assert!(filter.contains(
            "[1:a]atrim=start=0.000:duration=3.000,asetpts=PTS-STARTPTS,volume=0.500,afade=t=in:st=0.000:d=0.200,adelay=2000:all=1"
        ));
        assert!(filter.contains(
            "[2:a]atrim=start=0.000:duration=4.000,asetpts=PTS-STARTPTS,volume=1.000,afade=t=in:st=0.000:d=0.100,afade=t=out:st=3.750:d=0.250,adelay=500:all=1"
        ));
        assert!(filter.contains(
            "amix=inputs=3:duration=longest:dropout_transition=0:normalize=0,aresample=48000,aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo,alimiter=limit=0.95:level=false:attack=5:release=50[aout]"
        ));

        // Output arguments.
        assert!(args.windows(2).any(|w| w[0] == "-map" && w[1] == "[vout]"));
        assert!(args.windows(2).any(|w| w[0] == "-map" && w[1] == "[aout]"));
        assert!(args.windows(2).any(|w| w[0] == "-c:v" && w[1] == "libx264"));
        assert!(args.windows(2).any(|w| w[0] == "-crf" && w[1] == "18"));
        assert!(args.windows(2).any(|w| w[0] == "-c:a" && w[1] == "aac"));
        assert!(args.windows(2).any(|w| w[0] == "-t" && w[1] == "5.000"));
        assert_eq!(args.last().map(String::as_str), Some("/tmp/out/final.mp4"));
    }

    #[test]
    fn omits_overlay_audio_and_muted_clips_when_appropriate() {
        let mut muted_a = make_clip(
            "a1",
            "track-acut",
            TrackKind::ACut,
            "assets/a-cut/clip.mp4",
            0.0,
            2.0,
        );
        muted_a.muted = Some(true);

        let mut muted_voice = make_clip(
            "v1",
            "track-voice",
            TrackKind::Voice,
            "/tmp/ignored.wav",
            0.0,
            2.0,
        );
        muted_voice.muted = Some(true);

        let request = ExportRequest {
            project_root: "/tmp/project".to_string(),
            manifest: make_manifest(vec![muted_a, muted_voice]),
            output_path: "/tmp/out.mp4".to_string(),
            overlay_dir: Some("/tmp/overlays".to_string()),
            include_motion_overlays: false,
            crf: None,
        };

        let args = build_ffmpeg_export_args(&request);
        let filter = filter_complex_arg(&args);

        // Relative clip paths resolve against project_root.
        assert!(args
            .iter()
            .any(|arg| arg == "/tmp/project/assets/a-cut/clip.mp4"));
        assert!(!args.iter().any(|arg| arg.contains("ignored.wav")));
        assert!(!args.iter().any(|arg| arg.contains("frame_%06d.png")));
        assert!(!filter.contains("[ov]"));
        assert!(!filter.contains("amix"));
        assert!(!filter.contains("volume="));
        assert!(!args.iter().any(|arg| arg == "[aout]"));
        assert!(!args.iter().any(|arg| arg == "aac"));
        assert!(args.windows(2).any(|w| w[0] == "-map" && w[1] == "[vout]"));
        assert!(args.windows(2).any(|w| w[0] == "-crf" && w[1] == "20"));
        assert_eq!(args.last().map(String::as_str), Some("/tmp/out.mp4"));
    }

    #[test]
    fn zero_clips_produce_graceful_deterministic_args() {
        let request = ExportRequest {
            project_root: "/tmp/project".to_string(),
            manifest: make_manifest(Vec::new()),
            output_path: "/tmp/empty.mp4".to_string(),
            overlay_dir: None,
            include_motion_overlays: false,
            crf: None,
        };

        let first = build_ffmpeg_export_args(&request);
        let second = build_ffmpeg_export_args(&request);
        assert_eq!(first, second);

        let filter = filter_complex_arg(&first);
        assert!(filter.contains("color=c=black:s=1920x1080:r=30.000:d=1.000,format=yuv420p[v0]"));
        assert!(filter.contains("[v0]format=yuv420p[vout]"));
        assert!(first.windows(2).any(|w| w[0] == "-map" && w[1] == "[vout]"));
        assert!(!first.iter().any(|arg| arg == "[aout]"));
        assert!(first.windows(2).any(|w| w[0] == "-t" && w[1] == "1.000"));
        assert_eq!(first.last().map(String::as_str), Some("/tmp/empty.mp4"));
    }

    #[test]
    fn parses_progress_lines() {
        let mut last = None;
        assert_eq!(parse_progress_line("out_time_us=1500000", &mut last), Some(1.5));
        assert_eq!(last, Some(1_500_000));
        assert_eq!(parse_progress_line("out_time_ms=2500000", &mut last), Some(2.5));
        assert_eq!(parse_progress_line("out_time=00:00:03.250000", &mut last), Some(3.25));
        assert_eq!(parse_progress_line("progress=continue", &mut last), None);
        assert_eq!(parse_progress_line("out_time_us=N/A", &mut last), None);
    }

    fn tools_available() -> bool {
        which::which("ffmpeg").is_ok() && which::which("ffprobe").is_ok()
    }

    #[test]
    fn synthetic_clip_end_to_end_probe_waveform_storyboard_and_export() {
        if !tools_available() {
            eprintln!("skipping integration test: ffmpeg/ffprobe not on PATH");
            return;
        }

        let dir = tempfile::tempdir().expect("tempdir");
        let project_root = dir.path().join("project");
        fs::create_dir_all(project_root.join("assets/a-cut")).unwrap();
        fs::create_dir_all(project_root.join("assets/voice")).unwrap();

        let source_path = dir.path().join("source.mp4");
        let generate = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x180:rate=30:duration=1",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000:duration=1",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
            ])
            .arg(&source_path)
            .status()
            .expect("spawn ffmpeg synthetic clip");
        assert!(generate.success(), "synthetic clip generation failed");
        assert!(source_path.is_file());

        // 1. Import (copy + probe + waveform).
        let metadata = crate::media::import_media_files(
            &project_root,
            &source_path,
            TrackKind::ACut,
        )
        .expect("import media");
        assert_eq!(metadata.relative_path, "assets/a-cut/source.mp4");
        assert_eq!(metadata.file_name, "source.mp4");
        assert_eq!(metadata.kind, TrackKind::ACut);
        assert!(metadata.has_video);
        assert!(metadata.has_audio);
        assert_eq!(metadata.width, Some(320));
        assert_eq!(metadata.height, Some(180));
        assert!(
            (metadata.duration - 1.0).abs() < 0.25,
            "duration={}",
            metadata.duration
        );
        assert!(metadata.fps.unwrap_or(0.0) > 29.0);
        let peaks = metadata.waveform_peaks.as_ref().expect("waveform peaks");
        assert_eq!(peaks.len(), 200);
        assert!(peaks.iter().all(|p| (0.0..=1.0).contains(p)));
        assert!(peaks.iter().any(|p| *p > 0.05), "expected audible peaks");

        // Confirm re-importing the same file does not clobber the first copy.
        let second = crate::media::import_media_files(
            &project_root,
            &source_path,
            TrackKind::ACut,
        )
        .expect("second import");
        assert_eq!(second.relative_path, "assets/a-cut/source_1.mp4");
        assert_eq!(metadata.relative_path, "assets/a-cut/source.mp4");

        // 2. Direct waveform helper check.
        let direct_peaks = crate::media::waveform::extract_waveform_peaks_default(
            project_root.join(&metadata.relative_path),
        )
        .expect("direct waveform extraction");
        assert_eq!(direct_peaks.len(), 200);

        // 3. Reference storyboard extraction (8 frames).
        let reference = crate::media::reference::extract_reference_storyboard(
            &project_root,
            &source_path,
        )
        .expect("extract reference storyboard");
        assert_eq!(reference.frame_paths.len(), 8);
        assert_eq!(reference.width, 320);
        assert_eq!(reference.height, 180);
        assert!(reference.duration > 0.75);
        for relative in &reference.frame_paths {
            assert!(relative.starts_with(".ai-editor/reference_frames/"));
            let frame_path = project_root.join(relative);
            let size = fs::metadata(&frame_path)
                .unwrap_or_else(|e| panic!("missing frame {}: {e}", frame_path.display()))
                .len();
            assert!(size > 0, "empty storyboard frame {}", frame_path.display());
        }

        // 4. Full multi-track export with A-cut video + Voice audio + overlay.
        let overlay_dir = project_root
            .join(".ai-editor")
            .join("export_overlays")
            .join("e2e");
        fs::create_dir_all(&overlay_dir).unwrap();
        let overlay_status = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=red@0.5:size=320x180:rate=30:duration=5",
                "-frames:v",
                "1",
            ])
            .arg(overlay_dir.join("frame_%06d.png"))
            .status()
            .expect("spawn overlay generation");
        assert!(overlay_status.success());
        let has_overlay_png = fs::read_dir(&overlay_dir)
            .unwrap()
            .flatten()
            .any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .ends_with(".png")
            });
        assert!(has_overlay_png);

        let clip_duration = metadata.duration.max(0.5);
        let a_clip = make_clip(
            "a1",
            "track-acut",
            TrackKind::ACut,
            &metadata.relative_path,
            0.0,
            clip_duration,
        );
        let mut b_clip = make_clip(
            "b1",
            "track-bcut",
            TrackKind::BCut,
            &metadata.relative_path,
            0.4,
            0.5,
        );
        b_clip.volume = 0.5;
        b_clip.muted = Some(false);

        let mut voice_clip = make_clip(
            "v1",
            "track-voice",
            TrackKind::Voice,
            &metadata.relative_path,
            0.0,
            clip_duration,
        );
        voice_clip.volume = 0.7;
        voice_clip.fade_in = Some(0.1);
        voice_clip.fade_out = Some(0.1);

        let mut manifest = make_manifest(vec![a_clip, voice_clip, b_clip]);
        manifest.width = 320;
        manifest.height = 180;
        manifest.fps = 30.0;
        manifest.root_dir = project_root.to_string_lossy().into_owned();

        let output_path = dir.path().join("out").join("final.mp4");
        let request = ExportRequest {
            project_root: project_root.to_string_lossy().into_owned(),
            manifest,
            output_path: output_path.to_string_lossy().into_owned(),
            overlay_dir: Some(overlay_dir.to_string_lossy().into_owned()),
            include_motion_overlays: true,
            crf: Some(28),
        };

        let mut statuses = Vec::new();
        let exported = export_video_blocking(&request, |progress| {
            statuses.push(progress.status);
        })
        .expect("export video");
        assert_eq!(exported, request.output_path);
        assert!(output_path.is_file());
        assert!(fs::metadata(&output_path).unwrap().len() > 1_000);
        assert_eq!(statuses.first(), Some(&ExportStatus::Preparing));
        assert_eq!(statuses.last(), Some(&ExportStatus::Completed));

        let exported_info =
            probe_media(&output_path).expect("probe exported mp4");
        assert!(exported_info.has_video);
        assert!(exported_info.has_audio);
        assert_eq!(exported_info.width, Some(320));
        assert_eq!(exported_info.height, Some(180));
        assert!(
            (exported_info.duration - clip_duration).abs() < 0.35,
            "exported duration={} expected~={}",
            exported_info.duration,
            clip_duration
        );
        assert!(
            Path::new(&request.output_path).is_file(),
            "output path should exist"
        );
    }

    fn channel_track(id: &str, order: i32, channel: i32) -> Track {
        Track {
            id: id.to_string(),
            kind: TrackKind::Channel,
            name: id.to_string(),
            muted: false,
            hidden: false,
            locked: false,
            order,
            channel: Some(channel),
        }
    }

    fn extended_manifest(tracks: Vec<Track>, clips: Vec<Clip>) -> ProjectManifest {
        let mut manifest = make_manifest(clips);
        manifest.tracks = tracks;
        manifest
    }

    fn build_args_for(manifest: ProjectManifest) -> Vec<String> {
        let request = ExportRequest {
            project_root: "/tmp/project".to_string(),
            manifest,
            output_path: "/tmp/out/extended.mp4".to_string(),
            overlay_dir: None,
            include_motion_overlays: false,
            crf: None,
        };
        build_ffmpeg_export_args(&request)
    }

    #[test]
    fn has_extended_sequences_ignores_legacy_and_normalized_legacy_manifests() {
        let legacy = make_manifest(vec![make_clip(
            "a1",
            "track-acut",
            TrackKind::ACut,
            "/tmp/a.mp4",
            0.0,
            2.0,
        )]);
        assert!(!has_extended_sequences(&legacy));

        // Normalized legacy: track channels match the legacy order derivation
        // and strip type equals the inferred type.
        let mut normalized = legacy.clone();
        normalized.tracks[0].channel = Some(4);
        normalized.tracks[1].channel = Some(3);
        normalized.tracks[2].channel = Some(2);
        normalized.tracks[3].channel = Some(1);
        normalized.clips[0].strip_type = Some(StripType::Movie);
        assert!(!has_extended_sequences(&normalized));

        let mut with_blend = legacy.clone();
        with_blend.clips[0].blend_mode = Some(BlendMode::Multiply);
        assert!(has_extended_sequences(&with_blend));

        let mut with_explicit_channel = legacy.clone();
        with_explicit_channel.tracks[2].channel = Some(9);
        assert!(has_extended_sequences(&with_explicit_channel));

        let mut with_color = legacy.clone();
        with_color.clips[0].strip_type = Some(StripType::Color);
        assert!(has_extended_sequences(&with_color));

        let mut with_filter = legacy.clone();
        with_filter.clips[0].filter = Some(StripFilter::Bicubic);
        assert!(has_extended_sequences(&with_filter));

        let mut with_crop = legacy;
        with_crop.clips[0].crop = Some(crate::models::project::StripCrop {
            left: 0.1,
            right: 0.0,
            top: 0.0,
            bottom: 0.0,
        });
        assert!(has_extended_sequences(&with_crop));
    }

    #[test]
    fn extended_pipeline_orders_channels_and_composites_mul_with_opacity() {
        let mut lower = make_clip(
            "lower",
            "ch-1",
            TrackKind::Channel,
            "/tmp/a.mp4",
            0.0,
            3.0,
        );
        lower.strip_type = Some(StripType::Movie);
        let mut upper = make_clip(
            "upper",
            "ch-2",
            TrackKind::Channel,
            "/tmp/b.mp4",
            0.0,
            3.0,
        );
        upper.strip_type = Some(StripType::Movie);
        upper.blend_mode = Some(BlendMode::Multiply);
        upper.transform.opacity = 0.5;

        let manifest = extended_manifest(
            vec![channel_track("ch-2", 1, 2), channel_track("ch-1", 0, 1)],
            vec![upper, lower],
        );
        let args = build_args_for(manifest);
        let filter = filter_complex_arg(&args);

        // Lower channel input comes first.
        let input_positions: Vec<usize> = args
            .iter()
            .enumerate()
            .filter_map(|(i, arg)| (arg == "-i").then_some(i))
            .collect();
        assert_eq!(input_positions.len(), 2);
        assert_eq!(args[input_positions[0] + 1], "/tmp/a.mp4");
        assert_eq!(args[input_positions[1] + 1], "/tmp/b.mp4");

        // Lower clip composites with overlay, upper with blend multiply.
        let lower_chain = filter.find("[0:v]").expect("lower chain");
        let upper_chain = filter.find("[1:v]").expect("upper chain");
        assert!(lower_chain < upper_chain);
        assert!(filter.contains("overlay=0:0:eof_action=pass:shortest=0:format=rgb"));
        assert!(filter.contains(
            "blend=c0_mode=multiply:c1_mode=multiply:c2_mode=multiply:c3_expr=B:shortest=1"
        ));
        assert!(filter.contains("format=gbrap"));
        assert!(filter.contains("colorchannelmixer=aa=0.500"));
        // Non-normal blend is gated to the strip window via enable=between.
        assert!(filter.contains("enable='between(t,0.000,3.000)'"));
        // Final output conversion is still yuv420p[vout].
        assert!(filter.contains("format=yuv420p[vout]"));
    }

    #[test]
    fn extended_color_strip_chain_is_emitted_in_channel_order() {
        let movie = make_clip(
            "movie",
            "ch-1",
            TrackKind::Channel,
            "/tmp/a.mp4",
            0.0,
            3.0,
        );
        let mut color = make_clip("color", "ch-2", TrackKind::Channel, "", 1.0, 2.0);
        color.source_path = None;
        color.strip_type = Some(StripType::Color);
        color.color = Some("#ff8800".to_string());

        let manifest = extended_manifest(
            vec![channel_track("ch-1", 0, 1), channel_track("ch-2", 1, 2)],
            vec![movie, color],
        );
        let args = build_args_for(manifest);
        let filter = filter_complex_arg(&args);

        let color_pos = filter
            .find("color=c=#ff8800:s=1920x1080:r=30.000:d=2.000")
            .expect("color strip chain");
        let overlay_pos = filter
            .find("enable='between(t,1.000,3.000)'")
            .expect("color strip window");
        assert!(color_pos < overlay_pos);
        assert!(filter.contains("t,1.000,3.000"));
    }

    #[test]
    fn extended_text_strip_escapes_special_chars_and_wraps_lines() {
        let mut text_clip = make_clip("text", "ch-1", TrackKind::Channel, "", 0.0, 2.0);
        text_clip.source_path = None;
        text_clip.strip_type = Some(StripType::Text);
        text_clip.text = Some(TextStripData {
            text: "It's 50%: a long sentence that wraps".to_string(),
            size: 40.0,
            color: "#FFFFFF".to_string(),
            align: TextAlign::Center,
            valign: Some(TextValign::Middle),
            wrap_width: Some(220.0),
            outline: Some(TextOutline {
                width: 2.0,
                color: "#000000".to_string(),
            }),
            shadow: Some(TextShadow {
                dx: 2.0,
                dy: 2.0,
                blur: 4.0,
                color: "rgba(0,0,0,0.5)".to_string(),
            }),
            font_family: None,
            bold: None,
            italic: None,
            box_enabled: None,
            box_color: None,
            box_margin: None,
        });

        let manifest = extended_manifest(
            vec![channel_track("ch-1", 0, 1)],
            vec![text_clip],
        );
        let args = build_args_for(manifest);
        let filter = filter_complex_arg(&args);

        assert!(filter.contains("color=c=black@0.0:s=1920x1080:r=30.000:d=2.000"));
        assert!(filter.contains("drawtext="));
        assert!(filter.contains("font=Sans"));
        assert!(filter.contains("fontsize=40"));
        assert!(filter.contains("fontcolor=#FFFFFF"));
        // Escaped characters: colon, apostrophe, percent.
        assert!(filter.contains("\\:"), "missing escaped colon in {filter}");
        assert!(filter.contains("\\'"), "missing escaped quote in {filter}");
        assert!(filter.contains("\\%"), "missing escaped percent in {filter}");
        // Wrapped lines joined with real newlines.
        assert!(filter.contains('\n'));
        assert!(filter.contains("x=(w-text_w)/2"));
        assert!(filter.contains("y=(h-text_h)/2"));
        assert!(filter.contains("line_spacing=8.000"));
        assert!(filter.contains("borderw=2:bordercolor=#000000"));
        assert!(filter.contains("shadowx=2:shadowy=2:shadowcolor=#000000@0.500"));

        let lines = wrap_text_lines("It's 50%: a long sentence that wraps", 220.0, 40.0);
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|line| !line.is_empty()));
    }

    #[test]
    fn extended_image_strip_uses_loop_input_and_skips_missing_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let image_path = dir.path().join("photo.png");
        fs::write(&image_path, b"not-a-real-png").expect("write image placeholder");

        let mut image = make_clip(
            "img",
            "ch-1",
            TrackKind::Channel,
            "photo.png",
            0.0,
            2.5,
        );
        image.strip_type = Some(StripType::Image);
        let request = ExportRequest {
            project_root: dir.path().to_string_lossy().into_owned(),
            manifest: extended_manifest(
                vec![channel_track("ch-1", 0, 1)],
                vec![image.clone()],
            ),
            output_path: "/tmp/out/image.mp4".to_string(),
            overlay_dir: None,
            include_motion_overlays: false,
            crf: None,
        };
        let args = build_ffmpeg_export_args(&request);
        let filter = filter_complex_arg(&args);

        assert!(args.windows(2).any(|w| w[0] == "-loop" && w[1] == "1"));
        assert!(args
            .windows(2)
            .any(|w| w[0] == "-framerate" && w[1] == "30.000"));
        assert!(args.windows(2).any(|w| w[0] == "-t" && w[1] == "2.500"));
        assert!(args.iter().any(|arg| arg.ends_with("photo.png")));
        assert!(filter.contains("[0:v]trim=start=0.000:duration=2.500"));

        image.source_path = Some("missing.png".to_string());
        let missing_args = build_args_for(extended_manifest(
            vec![channel_track("ch-1", 0, 1)],
            vec![image],
        ));
        assert!(!missing_args.iter().any(|arg| arg == "-loop"));
        assert!(!missing_args.iter().any(|arg| arg.ends_with("missing.png")));
    }

    #[test]
    fn extended_effect_crossfade_and_wipe_and_glow_and_blur_and_speed() {
        let make_pair = || {
            let mut a = make_clip("a", "ch-1", TrackKind::Channel, "/tmp/a.mp4", 0.0, 2.0);
            a.strip_type = Some(StripType::Movie);
            let mut b = make_clip("b", "ch-2", TrackKind::Channel, "/tmp/b.mp4", 0.0, 2.0);
            b.strip_type = Some(StripType::Movie);
            (a, b)
        };
        let make_effect = |id: &str, effect: StripEffect| {
            let mut clip = make_clip(id, "ch-3", TrackKind::Channel, "", 0.0, 1.0);
            clip.source_path = None;
            clip.strip_type = Some(StripType::Effect);
            clip.effect = Some(effect);
            clip
        };
        let tracks = || {
            vec![
                channel_track("ch-1", 0, 1),
                channel_track("ch-2", 1, 2),
                channel_track("ch-3", 2, 3),
            ]
        };

        // Crossfade
        let (a, b) = make_pair();
        let cross = make_effect(
            "fx",
            StripEffect {
                effect_type: EffectStripType::Crossfade,
                power: None,
                angle: None,
                transition: None,
                blur: None,
                speed: None,
                input1: Some("a".to_string()),
                input2: Some("b".to_string()),
            },
        );
        let args = build_args_for(extended_manifest(tracks(), vec![a, b, cross]));
        let filter = filter_complex_arg(&args);
        assert!(filter.contains("xfade=transition=fade:duration=1.000:offset=0"));

        // Wipe with iris -> circleopen
        let (a, b) = make_pair();
        let wipe = make_effect(
            "fx",
            StripEffect {
                effect_type: EffectStripType::Wipe,
                power: None,
                angle: Some(45.0),
                transition: Some(WipeTransition::Iris),
                blur: None,
                speed: None,
                input1: Some("a".to_string()),
                input2: Some("b".to_string()),
            },
        );
        let args = build_args_for(extended_manifest(tracks(), vec![a, b, wipe]));
        assert!(filter_complex_arg(&args).contains("xfade=transition=circleopen"));

        // Glow single input -> bright pass + gblur + addition blend
        let (a, _) = make_pair();
        let glow = make_effect(
            "fx",
            StripEffect {
                effect_type: EffectStripType::Glow,
                power: Some(2.0),
                angle: None,
                transition: None,
                blur: Some(6.0),
                speed: None,
                input1: Some("a".to_string()),
                input2: None,
            },
        );
        let args = build_args_for(extended_manifest(tracks(), vec![a, glow]));
        let filter = filter_complex_arg(&args);
        assert!(filter.contains("gblur=sigma=6.000"));
        assert!(filter.contains("blend=all_mode=addition:all_opacity=1:shortest=1"));
        assert!(filter.contains("lutrgb="));

        // Gaussian blur -> split + gblur(sigma = blur/2) + normal blend
        let (a, _) = make_pair();
        let gaussian = make_effect(
            "fx",
            StripEffect {
                effect_type: EffectStripType::GaussianBlur,
                power: None,
                angle: None,
                transition: None,
                blur: Some(8.0),
                speed: None,
                input1: Some("a".to_string()),
                input2: None,
            },
        );
        let args = build_args_for(extended_manifest(tracks(), vec![a, gaussian]));
        let filter = filter_complex_arg(&args);
        assert!(filter.contains("gblur=sigma=4.000"));
        assert!(filter.contains("blend=all_mode=normal:all_opacity=1:shortest=1"));

        // Speed -> setpts video + atempo audio
        let (a, _) = make_pair();
        let speed = make_effect(
            "fx",
            StripEffect {
                effect_type: EffectStripType::Speed,
                power: None,
                angle: None,
                transition: None,
                blur: None,
                speed: Some(2.0),
                input1: Some("a".to_string()),
                input2: None,
            },
        );
        let args = build_args_for(extended_manifest(tracks(), vec![a, speed]));
        let filter = filter_complex_arg(&args);
        assert!(filter.contains("setpts=PTS/2.000"));
        assert!(filter.contains("atempo=2.000"));
    }

    #[test]
    fn wipe_transition_mapping_covers_transitions_and_angles() {
        let make = |transition, angle| StripEffect {
            effect_type: EffectStripType::Wipe,
            power: None,
            angle: Some(angle),
            transition: Some(transition),
            blur: None,
            speed: None,
            input1: None,
            input2: None,
        };
        assert_eq!(
            wipe_xfade_transition(&make(WipeTransition::Single, 0.0)),
            "wipeleft"
        );
        assert_eq!(
            wipe_xfade_transition(&make(WipeTransition::Single, 90.0)),
            "wipeup"
        );
        assert_eq!(
            wipe_xfade_transition(&make(WipeTransition::Single, 180.0)),
            "wiperight"
        );
        assert_eq!(
            wipe_xfade_transition(&make(WipeTransition::Single, 270.0)),
            "wipedown"
        );
        assert_eq!(
            wipe_xfade_transition(&make(WipeTransition::Single, 100.0)),
            "wipeup"
        );
        assert_eq!(
            wipe_xfade_transition(&make(WipeTransition::Double, 0.0)),
            "slideleft"
        );
        assert_eq!(
            wipe_xfade_transition(&make(WipeTransition::Double, 90.0)),
            "slideup"
        );
        assert_eq!(
            wipe_xfade_transition(&make(WipeTransition::Iris, 0.0)),
            "circleopen"
        );
        assert_eq!(
            wipe_xfade_transition(&make(WipeTransition::Clock, 0.0)),
            "radial"
        );
    }

    #[test]
    fn extended_adjustment_and_modifiers_emit_eq_gblur_and_color_filters() {
        let mut movie = make_clip(
            "movie",
            "ch-1",
            TrackKind::Channel,
            "/tmp/a.mp4",
            0.0,
            3.0,
        );
        movie.strip_type = Some(StripType::Movie);
        movie.modifiers = Some(vec![
            StripModifier {
                id: "m1".to_string(),
                modifier_type: StripModifierType::BrightnessContrast,
                enabled: true,
                name: None,
                mask_influence: None,
                brightness: Some(0.2),
                contrast: Some(15.0),
                blur: None,
                lift: None,
                gamma: None,
                gain: None,
                hue_shift: None,
                sat_shift: None,
                val_shift: None,
                white_color: None,
                tone_key: None,
                eq_bands: None,
            },
            StripModifier {
                id: "m2".to_string(),
                modifier_type: StripModifierType::Blur,
                enabled: true,
                name: None,
                mask_influence: None,
                brightness: None,
                contrast: None,
                blur: Some(6.0),
                lift: None,
                gamma: None,
                gain: None,
                hue_shift: None,
                sat_shift: None,
                val_shift: None,
                white_color: None,
                tone_key: None,
                eq_bands: None,
            },
            StripModifier {
                id: "m3".to_string(),
                modifier_type: StripModifierType::BrightnessContrast,
                enabled: false,
                name: None,
                mask_influence: None,
                brightness: Some(0.9),
                contrast: Some(90.0),
                blur: None,
                lift: None,
                gamma: None,
                gain: None,
                hue_shift: None,
                sat_shift: None,
                val_shift: None,
                white_color: None,
                tone_key: None,
                eq_bands: None,
            },
        ]);
        movie.saturation = Some(1.2);
        movie.multiply = Some(0.9);

        let mut adjustment = make_clip("adj", "ch-2", TrackKind::Channel, "", 1.0, 1.0);
        adjustment.source_path = None;
        adjustment.strip_type = Some(StripType::Adjustment);
        adjustment.modifiers = Some(vec![StripModifier {
            id: "a1".to_string(),
            modifier_type: StripModifierType::BrightnessContrast,
            enabled: true,
            name: None,
            mask_influence: None,
            brightness: Some(0.1),
            contrast: Some(20.0),
            blur: None,
            lift: None,
            gamma: None,
            gain: None,
            hue_shift: None,
            sat_shift: None,
            val_shift: None,
            white_color: None,
            tone_key: None,
            eq_bands: None,
        }]);

        let manifest = extended_manifest(
            vec![channel_track("ch-1", 0, 1), channel_track("ch-2", 1, 2)],
            vec![movie, adjustment],
        );
        let args = build_args_for(manifest);
        let filter = filter_complex_arg(&args);

        // Strip modifiers + colour matrix.
        assert!(filter.contains("eq=brightness=0.200:contrast=1.150"));
        assert!(filter.contains("gblur=sigma=3.000"));
        assert!(filter.contains("eq=saturation=1.200"));
        assert!(filter.contains("lutrgb=r='val*0.900':g='val*0.900':b='val*0.900'"));
        // Disabled modifier is not applied.
        assert!(!filter.contains("brightness=0.900"));
        // Adjustment applies eq over the accumulated composite window.
        assert!(filter.contains("eq=brightness=0.100:contrast=1.200"));
        assert!(filter.contains("trim=start=1.000:duration=1.000"));
        assert!(filter.contains("enable='between(t,1.000,2.000)'"));
    }

    #[test]
    fn extended_sound_strip_on_non_voice_channel_reaches_amix() {
        let movie = make_clip(
            "movie",
            "track-acut",
            TrackKind::ACut,
            "/tmp/a.mp4",
            0.0,
            2.0,
        );
        let mut sound = make_clip(
            "snd",
            "track-bcut",
            TrackKind::BCut,
            "/tmp/b.wav",
            0.0,
            2.0,
        );
        sound.strip_type = Some(StripType::Sound);

        let manifest = make_manifest(vec![movie, sound]);
        assert!(has_extended_sequences(&manifest));
        let args = build_args_for(manifest);
        let filter = filter_complex_arg(&args);

        // Inputs ordered by channel: A-cut (channel 2) index 0, B-cut sound
        // (channel 3) index 1.
        let input_positions: Vec<usize> = args
            .iter()
            .enumerate()
            .filter_map(|(i, arg)| (arg == "-i").then_some(i))
            .collect();
        assert_eq!(input_positions.len(), 2);
        assert_eq!(args[input_positions[0] + 1], "/tmp/a.mp4");
        assert_eq!(args[input_positions[1] + 1], "/tmp/b.wav");
        assert!(filter.contains("[1:a]atrim=start=0.000:duration=2.000"));
        assert!(!filter.contains("[1:v]"));
        assert!(filter.contains(
            "amix=inputs=2:duration=longest:dropout_transition=0:normalize=0,aresample=48000,aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo,alimiter=limit=0.95:level=false:attack=5:release=50[aout]"
        ));
        assert!(args.windows(2).any(|w| w[0] == "-map" && w[1] == "[aout]"));
    }

    #[test]
    fn blend_mode_mapping_is_exhaustive() {
        // Duplicated from `BLEND_MODES` in `src/types/project.ts` (Task 10
        // parity check): all 14 blend modes map to an FFmpeg blend mode.
        let expected: [(BlendMode, &str); 14] = [
            (BlendMode::Normal, "normal"),
            (BlendMode::AlphaOver, "normal"),
            (BlendMode::Add, "addition"),
            (BlendMode::Multiply, "multiply"),
            (BlendMode::Screen, "screen"),
            (BlendMode::Overlay, "overlay"),
            (BlendMode::Darken, "darken"),
            (BlendMode::Lighten, "lighten"),
            (BlendMode::SoftLight, "softlight"),
            (BlendMode::HardLight, "hardlight"),
            (BlendMode::Difference, "difference"),
            (BlendMode::Exclusion, "exclusion"),
            (BlendMode::ColorDodge, "dodge"),
            (BlendMode::ColorBurn, "burn"),
        ];
        assert_eq!(expected.len(), 14);
        for (mode, ffmpeg_mode) in expected {
            assert_eq!(ffmpeg_blend_mode(mode), ffmpeg_mode);
        }
    }

    #[test]
    fn atempo_factors_clamp_and_chain_beyond_range() {
        assert!(atempo_factors(1.0).is_empty());
        assert_eq!(atempo_factors(2.0), vec![2.0]);
        assert_eq!(atempo_factors(4.0), vec![2.0, 2.0]);
        let slow = atempo_factors(0.25);
        assert_eq!(slow.len(), 2);
        assert!(slow.iter().all(|f| (*f - 0.5).abs() < 1e-9));
    }

    #[test]
    fn extended_manifest_export_produces_valid_mp4() {
        if !tools_available() {
            eprintln!("skipping integration test: ffmpeg/ffprobe not on PATH");
            return;
        }

        let dir = tempfile::tempdir().expect("tempdir");
        let source_path = dir.path().join("source.mp4");
        let generated = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x180:rate=30:duration=1",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000:duration=1",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
            ])
            .arg(&source_path)
            .status()
            .expect("spawn ffmpeg synthetic clip");
        assert!(generated.success());
        let source = source_path.to_string_lossy().into_owned();

        // 1. Color strip + blend/opacity + modifiers + adjustment layer.
        let mut movie = make_clip("movie", "ch-1", TrackKind::Channel, &source, 0.0, 1.0);
        movie.strip_type = Some(StripType::Movie);

        let mut color = make_clip("color", "ch-2", TrackKind::Channel, "", 0.2, 0.6);
        color.source_path = None;
        color.strip_type = Some(StripType::Color);
        color.color = Some("#3366ff".to_string());
        color.blend_mode = Some(BlendMode::Add);
        color.transform.opacity = 0.5;
        color.modifiers = Some(vec![
            StripModifier {
                id: "m-bc".to_string(),
                modifier_type: StripModifierType::BrightnessContrast,
                enabled: true,
                name: None,
                mask_influence: None,
                brightness: Some(0.1),
                contrast: Some(10.0),
                blur: None,
                lift: None,
                gamma: None,
                gain: None,
                hue_shift: None,
                sat_shift: None,
                val_shift: None,
                white_color: None,
                tone_key: None,
                eq_bands: None,
            },
            StripModifier {
                id: "m-blur".to_string(),
                modifier_type: StripModifierType::Blur,
                enabled: true,
                name: None,
                mask_influence: None,
                brightness: None,
                contrast: None,
                blur: Some(2.0),
                lift: None,
                gamma: None,
                gain: None,
                hue_shift: None,
                sat_shift: None,
                val_shift: None,
                white_color: None,
                tone_key: None,
                eq_bands: None,
            },
        ]);

        let mut adjustment = make_clip("adj", "ch-3", TrackKind::Channel, "", 0.4, 0.5);
        adjustment.source_path = None;
        adjustment.strip_type = Some(StripType::Adjustment);
        adjustment.modifiers = Some(vec![StripModifier {
            id: "a-bc".to_string(),
            modifier_type: StripModifierType::BrightnessContrast,
            enabled: true,
            name: None,
            mask_influence: None,
            brightness: Some(0.05),
            contrast: Some(5.0),
            blur: None,
            lift: None,
            gamma: None,
            gain: None,
            hue_shift: None,
            sat_shift: None,
            val_shift: None,
            white_color: None,
            tone_key: None,
            eq_bands: None,
        }]);

        let mut manifest = extended_manifest(
            vec![
                channel_track("ch-1", 0, 1),
                channel_track("ch-2", 1, 2),
                channel_track("ch-3", 2, 3),
            ],
            vec![movie.clone(), color, adjustment],
        );
        manifest.width = 320;
        manifest.height = 180;
        let output_path = dir.path().join("out-extended.mp4");
        let request = ExportRequest {
            project_root: dir.path().to_string_lossy().into_owned(),
            manifest,
            output_path: output_path.to_string_lossy().into_owned(),
            overlay_dir: None,
            include_motion_overlays: false,
            crf: Some(28),
        };
        let exported =
            export_video_blocking(&request, |_| {}).expect("extended export video");
        assert_eq!(exported, request.output_path);
        assert!(output_path.is_file());
        assert!(fs::metadata(&output_path).unwrap().len() > 1_000);
        let info = probe_media(&output_path).expect("probe extended mp4");
        assert!(info.has_video);
        assert!(info.has_audio);
        assert_eq!(info.width, Some(320));
        assert_eq!(info.height, Some(180));

        // 2. Crossfade between two overlapping movie clips.
        let mut clip_a = make_clip("a", "ch-1", TrackKind::Channel, &source, 0.0, 1.0);
        clip_a.strip_type = Some(StripType::Movie);
        let mut clip_b = make_clip("b", "ch-2", TrackKind::Channel, &source, 0.0, 1.0);
        clip_b.strip_type = Some(StripType::Movie);
        let mut crossfade = make_clip("fx", "ch-3", TrackKind::Channel, "", 0.0, 0.5);
        crossfade.source_path = None;
        crossfade.strip_type = Some(StripType::Effect);
        crossfade.effect = Some(StripEffect {
            effect_type: EffectStripType::Crossfade,
            power: None,
            angle: None,
            transition: None,
            blur: None,
            speed: None,
            input1: Some("a".to_string()),
            input2: Some("b".to_string()),
        });
        let mut manifest2 = extended_manifest(
            vec![
                channel_track("ch-1", 0, 1),
                channel_track("ch-2", 1, 2),
                channel_track("ch-3", 2, 3),
            ],
            vec![clip_a, clip_b, crossfade],
        );
        manifest2.width = 320;
        manifest2.height = 180;
        let output2 = dir.path().join("out-crossfade.mp4");
        let request2 = ExportRequest {
            project_root: dir.path().to_string_lossy().into_owned(),
            manifest: manifest2,
            output_path: output2.to_string_lossy().into_owned(),
            overlay_dir: None,
            include_motion_overlays: false,
            crf: Some(28),
        };
        export_video_blocking(&request2, |_| {}).expect("crossfade export video");
        assert!(output2.is_file());
        let info2 = probe_media(&output2).expect("probe crossfade mp4");
        assert!(info2.has_video);
        assert_eq!(info2.width, Some(320));
    }

    #[test]
    fn subtract_windows_handles_partial_multiple_and_full_coverage() {
        let approx = |actual: Vec<(f64, f64)>, expected: &[(f64, f64)]| {
            assert_eq!(actual.len(), expected.len(), "actual={actual:?} expected={expected:?}");
            for ((a0, a1), (e0, e1)) in actual.iter().zip(expected.iter()) {
                assert!((a0 - e0).abs() < 1e-6 && (a1 - e1).abs() < 1e-6);
            }
        };

        // Partial overlap at tail (clip A 0..3, crossfade 2..3).
        approx(subtract_windows(0.0, 3.0, &[(2.0, 3.0)]), &[(0.0, 2.0)]);
        // Partial overlap at head (clip B 2..5, crossfade 2..3).
        approx(subtract_windows(2.0, 5.0, &[(2.0, 3.0)]), &[(3.0, 5.0)]);
        // Middle cutout.
        approx(
            subtract_windows(0.0, 5.0, &[(2.0, 3.0)]),
            &[(0.0, 2.0), (3.0, 5.0)],
        );
        // Overlapping consumed windows merge before subtraction.
        approx(
            subtract_windows(0.0, 5.0, &[(2.0, 4.0), (1.0, 3.0)]),
            &[(0.0, 1.0), (4.0, 5.0)],
        );
        // Fully consumed strip leaves no residual windows.
        approx(subtract_windows(0.0, 2.0, &[(0.0, 2.0)]), &[]);
        approx(subtract_windows(0.0, 2.0, &[(0.0, 3.0)]), &[]);
        // Disjoint consumed window leaves the full strip intact.
        approx(subtract_windows(0.0, 3.0, &[(4.0, 5.0)]), &[(0.0, 3.0)]);
    }

    #[test]
    fn extended_partial_overlap_crossfade_and_shared_input_split_pads() {
        // 1. Partial-overlap crossfade: A (0..3s), B (2..5s), crossfade (2..3s).
        let mut a = make_clip("a", "ch-1", TrackKind::Channel, "/tmp/a.mp4", 0.0, 3.0);
        a.strip_type = Some(StripType::Movie);
        let mut b = make_clip("b", "ch-2", TrackKind::Channel, "/tmp/b.mp4", 2.0, 3.0);
        b.strip_type = Some(StripType::Movie);
        let mut cross = make_clip("fx", "ch-3", TrackKind::Channel, "", 2.0, 1.0);
        cross.source_path = None;
        cross.strip_type = Some(StripType::Effect);
        cross.effect = Some(StripEffect {
            effect_type: EffectStripType::Crossfade,
            power: None,
            angle: None,
            transition: None,
            blur: None,
            speed: None,
            input1: Some("a".to_string()),
            input2: Some("b".to_string()),
        });
        let args = build_args_for(extended_manifest(
            vec![
                channel_track("ch-1", 0, 1),
                channel_track("ch-2", 1, 2),
                channel_track("ch-3", 2, 3),
            ],
            vec![a, b, cross],
        ));
        let filter = filter_complex_arg(&args);

        // Both A and B are split into 2 pads (effect + unconsumed residual).
        assert_eq!(
            filter.matches("split=2").count(),
            2,
            "expected split=2 for both A and B in {filter}"
        );
        assert!(filter.contains("xfade=transition=fade:duration=1.000:offset=0"));
        // Clip A renders 0..2s, crossfade renders 2..3s, Clip B renders 3..5s.
        assert!(filter.contains("enable='between(t,0.000,2.000)'"));
        assert!(filter.contains("enable='between(t,2.000,3.000)'"));
        assert!(filter.contains("enable='between(t,3.000,5.000)'"));
        // B's residual segment trims starting at local offset 1.000s (3.0 - 2.0).
        assert!(filter.contains("trim=start=1.000:duration=2.000"));

        // 2. Two effects sharing one input strip (0..4s) with gaps:
        //    glow (0.5..1.5s) and gaussian_blur (2.0..3.0s).
        let mut base = make_clip("base", "ch-1", TrackKind::Channel, "", 0.0, 4.0);
        base.source_path = None;
        base.strip_type = Some(StripType::Color);
        base.color = Some("#4488cc".to_string());
        let mut fx1 = make_clip("fx1", "ch-2", TrackKind::Channel, "", 0.5, 1.0);
        fx1.source_path = None;
        fx1.strip_type = Some(StripType::Effect);
        fx1.effect = Some(StripEffect {
            effect_type: EffectStripType::Glow,
            power: Some(2.0),
            angle: None,
            transition: None,
            blur: Some(4.0),
            speed: None,
            input1: Some("base".to_string()),
            input2: None,
        });
        let mut fx2 = make_clip("fx2", "ch-3", TrackKind::Channel, "", 2.0, 1.0);
        fx2.source_path = None;
        fx2.strip_type = Some(StripType::Effect);
        fx2.effect = Some(StripEffect {
            effect_type: EffectStripType::GaussianBlur,
            power: None,
            angle: None,
            transition: None,
            blur: Some(6.0),
            speed: None,
            input1: Some("base".to_string()),
            input2: None,
        });
        let shared_args = build_args_for(extended_manifest(
            vec![
                channel_track("ch-1", 0, 1),
                channel_track("ch-2", 1, 2),
                channel_track("ch-3", 2, 3),
            ],
            vec![base, fx1, fx2],
        ));
        let shared_filter = filter_complex_arg(&shared_args);
        // 2 effects + 3 residual base windows (0..0.5, 1.5..2.0, 3.0..4.0) = split=5.
        assert!(
            shared_filter.contains("split=5"),
            "expected split=5 for shared input strip in {shared_filter}"
        );
        assert!(shared_filter.contains("enable='between(t,0.000,0.500)'"));
        assert!(shared_filter.contains("enable='between(t,0.500,1.500)'"));
        assert!(shared_filter.contains("enable='between(t,1.500,2.000)'"));
        assert!(shared_filter.contains("enable='between(t,2.000,3.000)'"));
        assert!(shared_filter.contains("enable='between(t,3.000,4.000)'"));
    }

    fn sample_mp4_rgb_pixel(
        video_path: &Path,
        time_sec: f64,
        width: usize,
        height: usize,
        x: usize,
        y: usize,
    ) -> (u8, u8, u8) {
        let output = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-ss",
                &format!("{time_sec:.3}"),
                "-i",
            ])
            .arg(video_path)
            .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
            .output()
            .expect("decode sample frame with ffmpeg");
        assert!(
            output.status.success(),
            "ffmpeg frame decode failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            output.stdout.len() >= width * height * 3,
            "decoded frame too small: {} bytes",
            output.stdout.len()
        );
        let idx = (y * width + x) * 3;
        (output.stdout[idx], output.stdout[idx + 1], output.stdout[idx + 2])
    }

    #[test]
    fn extended_partial_overlap_crossfade_renders_clips_and_transition_pixels() {
        if !tools_available() {
            eprintln!("skipping integration test: ffmpeg/ffprobe not on PATH");
            return;
        }
        let dir = tempfile::tempdir().expect("tempdir");

        // Clip A (red, 0..3s), Clip B (blue, 2..5s), Crossfade (2..3s).
        let mut clip_a = make_clip("a", "ch-1", TrackKind::Channel, "", 0.0, 3.0);
        clip_a.source_path = None;
        clip_a.strip_type = Some(StripType::Color);
        clip_a.color = Some("#ff0000".to_string());

        let mut clip_b = make_clip("b", "ch-2", TrackKind::Channel, "", 2.0, 3.0);
        clip_b.source_path = None;
        clip_b.strip_type = Some(StripType::Color);
        clip_b.color = Some("#0000ff".to_string());

        let mut crossfade = make_clip("fx", "ch-3", TrackKind::Channel, "", 2.0, 1.0);
        crossfade.source_path = None;
        crossfade.strip_type = Some(StripType::Effect);
        crossfade.effect = Some(StripEffect {
            effect_type: EffectStripType::Crossfade,
            power: None,
            angle: None,
            transition: None,
            blur: None,
            speed: None,
            input1: Some("a".to_string()),
            input2: Some("b".to_string()),
        });

        let mut manifest = extended_manifest(
            vec![
                channel_track("ch-1", 0, 1),
                channel_track("ch-2", 1, 2),
                channel_track("ch-3", 2, 3),
            ],
            vec![clip_a, clip_b, crossfade],
        );
        manifest.width = 160;
        manifest.height = 90;
        manifest.fps = 10.0;

        let out_path = dir.path().join("partial-crossfade.mp4");
        let request = ExportRequest {
            project_root: dir.path().to_string_lossy().into_owned(),
            manifest,
            output_path: out_path.to_string_lossy().into_owned(),
            overlay_dir: None,
            include_motion_overlays: false,
            crf: Some(18),
        };
        export_video_blocking(&request, |_| {}).expect("partial-overlap crossfade export");

        // t=0.5s: Clip A (red), NOT black.
        let (r0, g0, b0) = sample_mp4_rgb_pixel(&out_path, 0.5, 160, 90, 80, 45);
        assert!(
            r0 > 200 && g0 < 40 && b0 < 40,
            "expected red Clip A at t=0.5s, got ({r0}, {g0}, {b0})"
        );
        // t=2.5s: Crossfade midpoint (purple: both red and blue present).
        let (rm, gm, bm) = sample_mp4_rgb_pixel(&out_path, 2.5, 160, 90, 80, 45);
        assert!(
            rm > 80 && bm > 80 && gm < 40,
            "expected purple crossfade midpoint at t=2.5s, got ({rm}, {gm}, {bm})"
        );
        // t=4.0s: Clip B (blue), NOT black.
        let (r1, g1, b1) = sample_mp4_rgb_pixel(&out_path, 4.0, 160, 90, 80, 45);
        assert!(
            b1 > 200 && r1 < 40 && g1 < 40,
            "expected blue Clip B at t=4.0s, got ({r1}, {g1}, {b1})"
        );

        // Two effects sharing one input strip must also export cleanly via split.
        let mut shared = make_clip("s", "ch-1", TrackKind::Channel, "", 0.0, 2.5);
        shared.source_path = None;
        shared.strip_type = Some(StripType::Color);
        shared.color = Some("#22aa44".to_string());
        let mut fx1 = make_clip("fx1", "ch-2", TrackKind::Channel, "", 0.5, 0.5);
        fx1.source_path = None;
        fx1.strip_type = Some(StripType::Effect);
        fx1.effect = Some(StripEffect {
            effect_type: EffectStripType::Glow,
            power: Some(2.0),
            angle: None,
            transition: None,
            blur: Some(4.0),
            speed: None,
            input1: Some("s".to_string()),
            input2: None,
        });
        let mut fx2 = make_clip("fx2", "ch-3", TrackKind::Channel, "", 1.5, 0.5);
        fx2.source_path = None;
        fx2.strip_type = Some(StripType::Effect);
        fx2.effect = Some(StripEffect {
            effect_type: EffectStripType::GaussianBlur,
            power: None,
            angle: None,
            transition: None,
            blur: Some(4.0),
            speed: None,
            input1: Some("s".to_string()),
            input2: None,
        });
        let mut shared_manifest = extended_manifest(
            vec![
                channel_track("ch-1", 0, 1),
                channel_track("ch-2", 1, 2),
                channel_track("ch-3", 2, 3),
            ],
            vec![shared, fx1, fx2],
        );
        shared_manifest.width = 160;
        shared_manifest.height = 90;
        shared_manifest.fps = 10.0;
        let shared_out = dir.path().join("shared-input-effects.mp4");
        let shared_req = ExportRequest {
            project_root: dir.path().to_string_lossy().into_owned(),
            manifest: shared_manifest,
            output_path: shared_out.to_string_lossy().into_owned(),
            overlay_dir: None,
            include_motion_overlays: false,
            crf: Some(22),
        };
        export_video_blocking(&shared_req, |_| {}).expect("shared-input effects export");
        assert!(shared_out.is_file());
        // Outside both effects (t=0.2s and t=2.2s), base green strip renders.
        let (sr, sg, sb) = sample_mp4_rgb_pixel(&shared_out, 0.2, 160, 90, 80, 45);
        assert!(
            sg > 140 && sr < 80 && sb < 100,
            "expected green base strip outside effects, got ({sr}, {sg}, {sb})"
        );
    }

    #[test]
    fn extended_blend_mode_respects_opacity_and_preserves_transparent_padding() {
        if !tools_available() {
            eprintln!("skipping integration test: ffmpeg/ffprobe not on PATH");
            return;
        }
        let dir = tempfile::tempdir().expect("tempdir");

        // 1. Add / Screen / Lighten blends with opacity=0.5 must NOT saturate
        //    alpha to 255. Base=(128, 64, 32), Top=(128, 128, 128) @ opacity=0.5:
        //    - Add:     blended=(255, 192, 160) -> @0.5 ~(192, 128, 96)
        //    - Screen:  blended=(191, 159, 143) -> @0.5 ~(160, 112, 88)
        //    - Lighten: blended=(128, 128, 128) -> @0.5 ~(128,  96, 80)
        let mut base = make_clip("base", "ch-1", TrackKind::Channel, "", 0.0, 0.5);
        base.source_path = None;
        base.strip_type = Some(StripType::Color);
        base.color = Some("#804020".to_string());

        let opacity_cases = [
            (BlendMode::Add, "add", (170..=215, 105..=150, 75..=120)),
            (BlendMode::Screen, "screen", (140..=180, 92..=132, 68..=108)),
            (BlendMode::Lighten, "lighten", (108..=148, 76..=114, 60..=98)),
        ];
        for (mode, slug, (r_range, g_range, b_range)) in opacity_cases {
            let mut top = make_clip("top", "ch-2", TrackKind::Channel, "", 0.0, 0.5);
            top.source_path = None;
            top.strip_type = Some(StripType::Color);
            top.color = Some("#808080".to_string());
            top.blend_mode = Some(mode);
            top.transform.opacity = 0.5;

            let mut manifest = extended_manifest(
                vec![channel_track("ch-1", 0, 1), channel_track("ch-2", 1, 2)],
                vec![base.clone(), top],
            );
            manifest.width = 160;
            manifest.height = 90;
            manifest.fps = 10.0;
            let out = dir.path().join(format!("{slug}-opacity.mp4"));
            let req = ExportRequest {
                project_root: dir.path().to_string_lossy().into_owned(),
                manifest,
                output_path: out.to_string_lossy().into_owned(),
                overlay_dir: None,
                include_motion_overlays: false,
                crf: Some(18),
            };
            export_video_blocking(&req, |_| {}).expect("blend opacity export");
            let (ar, ag, ab) = sample_mp4_rgb_pixel(&out, 0.2, 160, 90, 80, 45);
            assert!(
                r_range.contains(&ar) && g_range.contains(&ag) && b_range.contains(&ab),
                "{mode:?} blend with opacity=0.5 out of range ({r_range:?}, {g_range:?}, {b_range:?}), got ({ar}, {ag}, {ab})"
            );
        }

        // 2. Scaled + rotated strip with Difference/Darken/Overlay and opacity=0.5:
        //    transparent padding in corners must preserve the backdrop untouched.
        for mode in [BlendMode::Difference, BlendMode::Darken, BlendMode::Overlay] {
            let mut bg = make_clip("bg", "ch-1", TrackKind::Channel, "", 0.0, 0.5);
            bg.source_path = None;
            bg.strip_type = Some(StripType::Color);
            bg.color = Some("#c86432".to_string()); // (200, 100, 50)

            let mut fg = make_clip("fg", "ch-2", TrackKind::Channel, "", 0.0, 0.5);
            fg.source_path = None;
            fg.strip_type = Some(StripType::Color);
            fg.color = Some("#646464".to_string()); // (100, 100, 100)
            fg.blend_mode = Some(mode);
            fg.transform.scale = 0.4;
            fg.transform.rotation = 45.0;
            fg.transform.opacity = 0.5;

            let mut pad_manifest = extended_manifest(
                vec![channel_track("ch-1", 0, 1), channel_track("ch-2", 1, 2)],
                vec![bg, fg],
            );
            pad_manifest.width = 160;
            pad_manifest.height = 90;
            pad_manifest.fps = 10.0;
            let pad_out = dir.path().join(format!("pad-{:?}.mp4", mode));
            let pad_req = ExportRequest {
                project_root: dir.path().to_string_lossy().into_owned(),
                manifest: pad_manifest,
                output_path: pad_out.to_string_lossy().into_owned(),
                overlay_dir: None,
                include_motion_overlays: false,
                crf: Some(18),
            };
            export_video_blocking(&pad_req, |_| {}).expect("padded blend export");

            // Corner (8, 8) is in transparent padding -> backdrop (200, 100, 50) untouched.
            let (cr, cg, cb) = sample_mp4_rgb_pixel(&pad_out, 0.2, 160, 90, 8, 8);
            assert!(
                (180..=220).contains(&cr) && (80..=120).contains(&cg) && (30..=70).contains(&cb),
                "{mode:?} transparent padding bled into corner: expected ~(200, 100, 50), got ({cr}, {cg}, {cb})"
            );

            // Center (80, 45) is inside the rotated strip -> blended at opacity=0.5.
            let (mr, _mg, _mb) = sample_mp4_rgb_pixel(&pad_out, 0.2, 160, 90, 80, 45);
            if mode == BlendMode::Overlay {
                assert!(
                    (175..=215).contains(&mr),
                    "Overlay center expected R~194 at opacity=0.5, got R={mr}"
                );
            } else {
                assert!(
                    (130..=170).contains(&mr),
                    "{mode:?} center expected R~150 at opacity=0.5, got R={mr}"
                );
            }
        }
    }

    fn make_modifier(id: &str, modifier_type: StripModifierType) -> StripModifier {
        StripModifier {
            id: id.to_string(),
            modifier_type,
            enabled: true,
            name: None,
            mask_influence: None,
            brightness: None,
            contrast: None,
            blur: None,
            lift: None,
            gamma: None,
            gain: None,
            hue_shift: None,
            sat_shift: None,
            val_shift: None,
            white_color: None,
            tone_key: None,
            eq_bands: None,
        }
    }

    fn color_clip(id: &str, track_id: &str, color: &str, start: f64, duration: f64) -> Clip {
        let mut clip = make_clip(id, track_id, TrackKind::Channel, "", start, duration);
        clip.source_path = None;
        clip.strip_type = Some(StripType::Color);
        clip.color = Some(color.to_string());
        clip
    }

    #[test]
    fn has_extended_sequences_detects_all_vse_fields() {
        let mut base = make_manifest(vec![make_clip(
            "a1",
            "track-acut",
            TrackKind::ACut,
            "/tmp/a.mp4",
            0.0,
            2.0,
        )]);
        base.tracks[0].channel = Some(4);
        base.tracks[1].channel = Some(3);
        base.tracks[2].channel = Some(2);
        base.tracks[3].channel = Some(1);
        base.clips[0].strip_type = Some(StripType::Movie);
        assert!(!has_extended_sequences(&base));

        let mut meta = base.clone();
        meta.clips[0].meta_clips = Some(Vec::new());
        assert!(has_extended_sequences(&meta), "metaClips should trigger extended");

        let mut connected = base.clone();
        connected.clips[0].connected_group_id = Some("grp-1".to_string());
        assert!(
            has_extended_sequences(&connected),
            "connectedGroupId should trigger extended"
        );

        let mut reverse = base.clone();
        reverse.clips[0].reverse_frames = Some(true);
        assert!(
            has_extended_sequences(&reverse),
            "reverseFrames should trigger extended"
        );

        let mut pan = base.clone();
        pan.clips[0].pan = Some(-0.5);
        assert!(has_extended_sequences(&pan), "pan should trigger extended");

        let mut sound_offset = base.clone();
        sound_offset.clips[0].sound_offset = Some(0.25);
        assert!(
            has_extended_sequences(&sound_offset),
            "soundOffset should trigger extended"
        );

        let mut hold_start = base.clone();
        hold_start.clips[0].hold_start = Some(0.5);
        assert!(
            has_extended_sequences(&hold_start),
            "holdStart should trigger extended"
        );

        let mut hold_end = base.clone();
        hold_end.clips[0].hold_end = Some(0.5);
        assert!(
            has_extended_sequences(&hold_end),
            "holdEnd should trigger extended"
        );

        let mut color_size = base.clone();
        color_size.clips[0].color_width = Some(640.0);
        assert!(
            has_extended_sequences(&color_size),
            "colorWidth should trigger extended"
        );

        let mut multiply_alpha = base.clone();
        multiply_alpha.clips[0].multiply_alpha = Some(true);
        assert!(
            has_extended_sequences(&multiply_alpha),
            "multiplyAlpha should trigger extended"
        );

        let mut strobe = base.clone();
        strobe.clips[0].strobe = Some(3.0);
        assert!(
            has_extended_sequences(&strobe),
            "strobe should trigger extended"
        );

        let mut color_mgmt = base.clone();
        color_mgmt.color_management = Some(ColorManagementSettings {
            view_transform: ColorViewTransform::Agx,
            exposure: 0.0,
            gamma: 1.0,
        });
        assert!(
            has_extended_sequences(&color_mgmt),
            "colorManagement should trigger extended"
        );

        // Preview-range and waveform display flags are UI-only metadata and
        // must not force the extended export pipeline by themselves.
        let mut metadata_only = base.clone();
        metadata_only.preview_range = Some(PreviewRange {
            enabled: true,
            start: 0.0,
            end: 1.0,
        });
        metadata_only.clips[0].show_waveform = Some(true);
        assert!(
            !has_extended_sequences(&metadata_only),
            "preview-range/show-waveform metadata should stay on the legacy path"
        );
    }

    #[test]
    fn extended_export_emits_filters_for_all_visual_modifiers() {
        let mut clip = color_clip("c", "ch-1", "#804020", 0.0, 0.5);
        let mut bc = make_modifier("m-bc", StripModifierType::BrightnessContrast);
        bc.brightness = Some(0.4);
        bc.contrast = Some(40.0);
        bc.mask_influence = Some(0.5);

        let mut blur = make_modifier("m-blur", StripModifierType::Blur);
        blur.blur = Some(10.0);

        let mut balance = make_modifier("m-balance", StripModifierType::ColorBalance);
        balance.lift = Some([1.2, 0.8, 1.0]);
        balance.gamma = Some([0.9, 1.1, 1.0]);
        balance.gain = Some([1.1, 1.0, 0.9]);

        let mut curves = make_modifier("m-curves", StripModifierType::Curves);
        curves.lift = Some([1.2, 0.8, 1.0]);
        curves.gamma = Some([0.9, 1.1, 1.0]);
        curves.gain = Some([1.1, 1.0, 0.9]);

        let mut hue = make_modifier("m-hue", StripModifierType::HueCorrect);
        hue.hue_shift = Some(90.0);
        hue.sat_shift = Some(0.5);
        hue.val_shift = Some(0.3);

        let mut white = make_modifier("m-white", StripModifierType::WhiteBalance);
        white.white_color = Some("#ff8800".to_string());

        let mut tone = make_modifier("m-tone", StripModifierType::ToneMap);
        tone.tone_key = Some(0.5);

        let mut sound = make_modifier("m-sound", StripModifierType::SoundEq);
        sound.eq_bands = Some(vec![3.0, -2.0, 4.0]);

        // Disabled/zero-influence modifiers must be skipped entirely.
        let mut disabled_blur = make_modifier("m-disabled", StripModifierType::Blur);
        disabled_blur.enabled = false;
        disabled_blur.blur = Some(20.0);
        let mut muted_hue = make_modifier("m-muted", StripModifierType::HueCorrect);
        muted_hue.mask_influence = Some(0.0);
        muted_hue.hue_shift = Some(45.0);

        clip.modifiers = Some(vec![
            bc,
            disabled_blur,
            blur,
            balance,
            curves,
            hue,
            muted_hue,
            white,
            tone,
            sound,
        ]);

        let mut manifest = extended_manifest(vec![channel_track("ch-1", 0, 1)], vec![clip]);
        manifest.width = 160;
        manifest.height = 90;
        manifest.fps = 10.0;
        let graph = filter_complex_arg(&build_args_for(manifest));

        assert!(
            graph.contains("eq=brightness=0.200:contrast=1.200"),
            "influence-scaled brightness/contrast missing: {graph}"
        );
        assert!(graph.contains("gblur=sigma=5.000"), "blur missing: {graph}");
        assert!(!graph.contains("sigma=10.000"), "disabled blur leaked: {graph}");
        assert!(
            graph.contains("colorbalance=rs=0.200:gs=-0.200:bs=0.000:rm=-0.100:gm=0.100:bm=0.000:rh=0.100:gh=0.000:bh=-0.100"),
            "color balance missing: {graph}"
        );
        assert!(
            graph.contains("curves=red='0.000/0.000"),
            "curves missing: {graph}"
        );
        assert!(
            graph.contains("hue=h=90.000:s=1.500"),
            "hue correct missing: {graph}"
        );
        assert!(
            graph.contains("eq=brightness=0.300"),
            "hue value shift missing: {graph}"
        );
        assert!(!graph.contains("hue=h=45.000"), "zero-influence hue leaked: {graph}");
        assert!(
            graph.contains("colorchannelmixer=rr=1.000:gg=0.533:bb=0.000"),
            "white balance missing: {graph}"
        );
        assert!(
            graph.contains("eq=brightness=-0.096:contrast=1.100"),
            "tone map missing: {graph}"
        );
        assert!(
            !graph.contains("equalizer="),
            "sound_eq must stay out of visual chains: {graph}"
        );
    }

    #[test]
    fn audio_chain_applies_vse_fields_and_sound_eq() {
        let mut clip = make_clip("s", "track-voice", TrackKind::Voice, "/tmp/a.wav", 1.0, 2.0);
        clip.reverse_frames = Some(true);
        clip.pan = Some(0.5);
        clip.sound_offset = Some(0.25);
        clip.hold_start = Some(0.5);
        clip.hold_end = Some(0.25);
        let mut eq = make_modifier("m-eq", StripModifierType::SoundEq);
        eq.mask_influence = Some(0.5);
        eq.eq_bands = Some(vec![3.0, -2.0, 4.0]);
        clip.modifiers = Some(vec![eq]);

        let chain = build_audio_chain(0, &clip);
        assert!(
            chain.contains("atrim=start=0.000:duration=1.000"),
            "hold/offset disabled trim wrong: {chain}"
        );
        assert!(chain.contains(",areverse"), "reverse missing: {chain}");
        assert!(
            chain.contains("equalizer=f=100.000:t=q:w=1.000:g=1.500"),
            "low eq band missing: {chain}"
        );
        assert!(
            chain.contains("equalizer=f=1000.000:t=q:w=1.000:g=-1.000"),
            "mid eq band missing: {chain}"
        );
        assert!(
            chain.contains("equalizer=f=8000.000:t=q:w=1.000:g=2.000"),
            "high eq band missing: {chain}"
        );
        let resample_idx = chain
            .find(MASTER_AUDIO_RESAMPLE)
            .expect("master resample missing");
        let eq_idx = chain
            .find("equalizer=f=100.000")
            .expect("equalizer missing");
        let pan_idx = chain.find(",pan=stereo").expect("pan missing");
        assert!(
            resample_idx < eq_idx && eq_idx < pan_idx,
            "sound_eq must run after 48kHz resample (and before pan) to prevent Nyquist oscillation on 24kHz/16kHz sources: {chain}"
        );
        assert!(
            chain.contains("adelay=500:all=1"),
            "start hold missing: {chain}"
        );
        assert!(
            chain.contains("apad=pad_dur=0.250"),
            "end hold missing: {chain}"
        );
        assert!(
            chain.contains("adelay=1250:all=1"),
            "sound offset delay missing: {chain}"
        );
        assert!(
            chain.contains("pan=stereo|c0=0.500*c0|c1=1.000*c1"),
            "pan missing: {chain}"
        );

        // Negative sound offset trims the source head instead of delaying.
        let mut negative = make_clip("s", "track-voice", TrackKind::Voice, "/tmp/a.wav", 0.0, 2.0);
        negative.sound_offset = Some(-0.5);
        let chain = build_audio_chain(0, &negative);
        assert!(
            chain.contains("atrim=start=0.500:duration=2.000"),
            "negative sound offset should skip source head: {chain}"
        );
        assert!(
            chain.contains("adelay=0:all=1"),
            "negative offset should not delay placement: {chain}"
        );
    }

    #[test]
    fn extended_export_flattens_meta_and_applies_strip_fields_and_color_management() {
        let mut child_a = color_clip("red", "ch-1", "#ff0000", 0.0, 1.0);
        child_a.reverse_frames = Some(true);
        child_a.hold_start = Some(0.1);
        child_a.strobe = Some(3.0);
        child_a.transform.opacity = 0.5;

        let mut child_b = color_clip("blue", "ch-1", "#0000ff", 1.0, 1.0);
        child_b.color_width = Some(64.0);
        child_b.color_height = Some(48.0);
        child_b.multiply = Some(0.8);
        child_b.multiply_alpha = Some(true);

        let mut meta = make_clip("meta1", "ch-1", TrackKind::Channel, "", 1.0, 2.0);
        meta.source_path = None;
        meta.strip_type = Some(StripType::Meta);
        meta.meta_clips = Some(vec![child_a, child_b]);

        let mut manifest = extended_manifest(vec![channel_track("ch-1", 0, 1)], vec![meta]);
        manifest.width = 160;
        manifest.height = 90;
        manifest.fps = 10.0;
        manifest.color_management = Some(ColorManagementSettings {
            view_transform: ColorViewTransform::Agx,
            exposure: 0.5,
            gamma: 1.2,
        });
        let graph = filter_complex_arg(&build_args_for(manifest));

        // Meta children are offset by the meta strip's timelineStart.
        assert!(
            graph.contains("between(t,1.000,2.000)"),
            "first meta child window missing: {graph}"
        );
        assert!(
            graph.contains("between(t,2.000,3.000)"),
            "second meta child window missing: {graph}"
        );
        // Child A: reverse + start hold + strobe + inherited opacity.
        assert!(graph.contains(",reverse"), "reverse filter missing: {graph}");
        assert!(
            graph.contains("tpad=start_duration=0.100:start_mode=clone"),
            "hold filter missing: {graph}"
        );
        assert!(
            graph.contains("select='not(mod(n\\,3))'"),
            "strobe filter missing: {graph}"
        );
        assert!(
            graph.contains("colorchannelmixer=aa=0.500"),
            "strip opacity missing: {graph}"
        );
        // Child B: custom color dimensions + multiply/multiplyAlpha.
        assert!(
            graph.contains(":s=64x48:"),
            "custom color dimensions missing: {graph}"
        );
        assert!(
            graph.contains("lutrgb=r='val*0.800':g='val*0.800':b='val*0.800'"),
            "multiply missing: {graph}"
        );
        assert!(
            graph.contains("colorchannelmixer=aa=0.800"),
            "multiplyAlpha missing: {graph}"
        );
        // Color management tone map at the final output stage.
        assert!(
            graph.contains("curves=master='0.000/0.000"),
            "color management curves missing: {graph}"
        );
        assert!(
            graph.contains(",format=yuv420p[vout]"),
            "final yuv420p conversion missing: {graph}"
        );
    }

    #[test]
    fn extended_vse_pipeline_renders_with_ffmpeg() {
        if !tools_available() {
            eprintln!("skipping integration test: ffmpeg/ffprobe not on PATH");
            return;
        }
        let dir = tempfile::tempdir().expect("tempdir");
        let source_path = dir.path().join("source.mp4");
        let generated = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=160x90:rate=10:duration=2",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000:duration=2",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
            ])
            .arg(&source_path)
            .status()
            .expect("spawn ffmpeg synthetic clip");
        assert!(generated.success());
        let source = source_path.to_string_lossy().into_owned();

        let mut movie = make_clip("movie", "ch-1", TrackKind::Channel, &source, 0.0, 2.0);
        movie.strip_type = Some(StripType::Movie);
        movie.reverse_frames = Some(true);
        movie.hold_start = Some(0.1);
        movie.strobe = Some(2.0);
        movie.pan = Some(0.4);
        movie.sound_offset = Some(0.1);
        let mut eq = make_modifier("m-eq", StripModifierType::SoundEq);
        eq.eq_bands = Some(vec![3.0, -2.0, 4.0]);
        movie.modifiers = Some(vec![eq]);

        let mut color = color_clip("color", "ch-2", "#ff0000", 0.0, 1.0);
        let mut hue = make_modifier("m-hue", StripModifierType::HueCorrect);
        hue.hue_shift = Some(20.0);
        hue.sat_shift = Some(0.1);
        color.modifiers = Some(vec![hue]);

        let mut child = color_clip("child", "ch-2", "#00ff00", 0.0, 1.0);
        child.hold_end = Some(0.1);
        color.color_width = Some(80.0);
        color.color_height = Some(45.0);
        let mut meta = make_clip("meta", "ch-2", TrackKind::Channel, "", 1.0, 1.0);
        meta.source_path = None;
        meta.strip_type = Some(StripType::Meta);
        meta.meta_clips = Some(vec![child]);

        let mut manifest = extended_manifest(
            vec![channel_track("ch-1", 0, 1), channel_track("ch-2", 1, 2)],
            vec![movie, color, meta],
        );
        manifest.width = 160;
        manifest.height = 90;
        manifest.fps = 10.0;
        manifest.color_management = Some(ColorManagementSettings {
            view_transform: ColorViewTransform::Filmic,
            exposure: 0.1,
            gamma: 1.1,
        });

        let out_path = dir.path().join("vse-pipeline.mp4");
        let request = ExportRequest {
            project_root: dir.path().to_string_lossy().into_owned(),
            manifest,
            output_path: out_path.to_string_lossy().into_owned(),
            overlay_dir: None,
            include_motion_overlays: false,
            crf: Some(24),
        };
        export_video_blocking(&request, |_| {}).expect("extended VSE export");
        let metadata = fs::metadata(&out_path).expect("output exists");
        assert!(metadata.len() > 1_000, "output too small: {}", metadata.len());
    }

    #[test]
    fn master_audio_chain_applies_limiter_for_single_and_multi_streams() {
        let single = make_clip("v1", "track-voice", TrackKind::Voice, "/tmp/v.wav", 0.0, 2.0);
        let request = ExportRequest {
            project_root: "/tmp/project".to_string(),
            manifest: make_manifest(vec![single]),
            output_path: "/tmp/out.mp4".to_string(),
            overlay_dir: None,
            include_motion_overlays: false,
            crf: None,
        };
        let filter = filter_complex_arg(&build_ffmpeg_export_args(&request));
        assert!(
            filter.contains(
                "[aud0]aresample=48000,aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo,alimiter=limit=0.95:level=false:attack=5:release=50[aout]"
            ),
            "single stream missing master resample + limiter: {filter}"
        );
    }

    #[test]
    fn speed_audio_places_atempo_before_volume_fades_holds_and_adelay_and_keeps_unconsumed_windows() {
        let mut movie = make_clip("m1", "ch-1", TrackKind::Channel, "/tmp/m.mp4", 0.0, 4.0);
        movie.strip_type = Some(StripType::Movie);
        movie.volume = 0.8;
        movie.fade_in = Some(0.2);
        movie.fade_out = Some(0.2);
        movie.hold_start = Some(0.1);
        movie.hold_end = Some(0.1);
        movie.pan = Some(0.3);

        // Speed effect covers middle window [1.0, 2.0] at 2.0x; unconsumed
        // windows [0.0, 1.0] and [2.0, 4.0] must keep original 1.0x speed.
        let mut speed_fx = make_clip("fx-spd", "ch-2", TrackKind::Channel, "", 1.0, 1.0);
        speed_fx.source_path = None;
        speed_fx.strip_type = Some(StripType::Effect);
        speed_fx.effect = Some(StripEffect {
            effect_type: EffectStripType::Speed,
            power: None,
            angle: None,
            transition: None,
            blur: None,
            speed: Some(2.0),
            input1: Some("m1".to_string()),
            input2: None,
        });

        let manifest = extended_manifest(
            vec![channel_track("ch-1", 0, 1), channel_track("ch-2", 1, 2)],
            vec![movie, speed_fx],
        );
        let filter = filter_complex_arg(&build_args_for(manifest));

        // Splits source audio into 3 non-overlapping chronological segments.
        assert!(filter.contains("[0:a]asplit=3"), "missing asplit=3: {filter}");

        // Find the speed segment containing atempo=2.000.
        let speed_seg = filter
            .split(';')
            .find(|seg| seg.contains("atempo=2.000"))
            .expect("speed audio segment present");
        let idx_src_trim = speed_seg
            .find("atrim=start=1.000:duration=2.000,asetpts=PTS-STARTPTS")
            .expect("source trim scaled by speed");
        let idx_atempo = speed_seg.find(",atempo=2.000").expect("atempo present");
        let idx_effect_trim = speed_seg
            .find(",atrim=duration=1.000,asetpts=PTS-STARTPTS")
            .expect("effect duration trim after atempo");
        let idx_volume = speed_seg.find(",volume=0.800").expect("volume present");
        let idx_delay = speed_seg.find(",adelay=1000:all=1").expect("timeline delay present");
        let idx_resample = speed_seg.find(",aresample=48000").expect("resample present");
        let idx_pan = speed_seg.find(",pan=stereo").expect("pan present");

        assert!(idx_src_trim < idx_atempo, "atempo must follow source trim: {speed_seg}");
        assert!(idx_atempo < idx_effect_trim, "effect trim must follow atempo: {speed_seg}");
        assert!(idx_effect_trim < idx_volume, "volume must follow effect trim: {speed_seg}");
        assert!(idx_volume < idx_delay, "adelay must follow volume: {speed_seg}");
        assert!(idx_delay < idx_resample, "resample must follow adelay: {speed_seg}");
        assert!(idx_resample < idx_pan, "pan must follow resample: {speed_seg}");

        // Unconsumed windows [0..1] and [2..4] must NOT have atempo.
        let normal_segs: Vec<&str> = filter
            .split(';')
            .filter(|seg| seg.contains("atrim=start=") && !seg.contains("atempo="))
            .collect();
        assert_eq!(
            normal_segs.len(),
            2,
            "expected 2 unconsumed 1x windows, got {normal_segs:?}"
        );
        assert!(normal_segs[0].contains("adelay=0:all=1"));
        assert!(normal_segs[1].contains("adelay=2000:all=1"));
        assert!(filter.contains("alimiter=limit=0.95:level=false:attack=5:release=50[aout]"));
    }

    #[test]
    fn image_strip_on_legacy_track_routes_to_extended_pipeline() {
        let img = make_clip("img1", "track-bcut", TrackKind::BCut, "assets/b-cut/slide.png", 0.0, 3.0);
        let manifest = make_manifest(vec![img]);
        assert!(has_extended_sequences(&manifest));
    }

    #[test]
    fn validate_export_overlays_rejects_missing_or_empty_overlay_dir_when_motion_active() {
        let dir = tempfile::tempdir().unwrap();
        let mut motion = make_clip("m1", "track-motion", TrackKind::MotionGfx, "", 0.0, 2.0);
        motion.source_path = None;
        motion.motion_module = Some("motion/title-reveal.ts".to_string());
        let manifest = make_manifest(vec![motion]);

        // Missing overlay_dir fails clearly.
        let req_missing = ExportRequest {
            project_root: dir.path().to_string_lossy().into_owned(),
            manifest: manifest.clone(),
            output_path: dir.path().join("out.mp4").to_string_lossy().into_owned(),
            overlay_dir: None,
            include_motion_overlays: true,
            crf: None,
        };
        let err = validate_export_overlays(&req_missing).unwrap_err();
        assert!(err.to_string().contains("overlayDir is missing"));

        // Empty existing directory fails clearly.
        let empty_dir = dir.path().join("empty_overlays");
        fs::create_dir_all(&empty_dir).unwrap();
        let req_empty = ExportRequest {
            overlay_dir: Some(empty_dir.to_string_lossy().into_owned()),
            ..req_missing.clone()
        };
        let err = validate_export_overlays(&req_empty).unwrap_err();
        assert!(err.to_string().contains("no rendered PNG frames"));

        // Path traversal fails clearly.
        let req_traversal = ExportRequest {
            overlay_dir: Some("../escape".to_string()),
            ..req_missing.clone()
        };
        assert!(validate_export_overlays(&req_traversal).is_err());

        // Non-empty PNG frame passes validation.
        fs::write(empty_dir.join("frame_000000.png"), b"\x89PNG\r\n\x1a\nfake").unwrap();
        assert!(validate_export_overlays(&req_empty).is_ok());

        // Disabled motion overlays passes even without overlay_dir.
        let req_disabled = ExportRequest {
            include_motion_overlays: false,
            ..req_missing
        };
        assert!(validate_export_overlays(&req_disabled).is_ok());
    }

    #[test]
    fn extended_pipeline_skips_audio_for_silent_movie_sources_including_meta() {
        if !tools_available() {
            eprintln!("skipping integration test: ffmpeg/ffprobe not on PATH");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let silent_mp4 = dir.path().join("silent.mp4");
        let status = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=blue:size=160x90:rate=10:duration=1",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&silent_mp4)
            .status()
            .unwrap();
        assert!(status.success());

        let mut nested = make_clip(
            "silent-child",
            "ch-1",
            TrackKind::Channel,
            &silent_mp4.to_string_lossy(),
            0.0,
            1.0,
        );
        nested.strip_type = Some(StripType::Movie);
        let mut meta = make_clip("meta-wrap", "ch-1", TrackKind::Channel, "", 0.0, 1.0);
        meta.source_path = None;
        meta.strip_type = Some(StripType::Meta);
        meta.meta_clips = Some(vec![nested]);

        let mut manifest = extended_manifest(vec![channel_track("ch-1", 0, 1)], vec![meta]);
        manifest.width = 160;
        manifest.height = 90;
        manifest.fps = 10.0;
        let out_path = dir.path().join("silent-out.mp4");
        let request = ExportRequest {
            project_root: dir.path().to_string_lossy().into_owned(),
            manifest,
            output_path: out_path.to_string_lossy().into_owned(),
            overlay_dir: None,
            include_motion_overlays: false,
            crf: Some(28),
        };

        // Direct build_ffmpeg_export_args skips [0:a] even before prepare_request.
        let direct_filter = filter_complex_arg(&build_ffmpeg_export_args(&request));
        assert!(
            !direct_filter.contains(":a]"),
            "silent movie must not emit audio chain: {direct_filter}"
        );

        export_video_blocking(&request, |_| {}).expect("silent meta movie export should succeed");
        let probed = probe_media(&out_path).unwrap();
        assert!(probed.has_video);
        assert!(!probed.has_audio);
    }

    #[test]
    fn live_ffmpeg_motion_only_non_black_unclipped_audio_and_speed_alignment() {
        if !tools_available() {
            eprintln!("skipping integration test: ffmpeg/ffprobe not on PATH");
            return;
        }
        let dir = tempfile::tempdir().unwrap();

        // 1. Motion-only timeline with bright green RGBA overlay PNGs -> non-black frame.
        let overlay_dir = workspace::create_export_overlay_dir(dir.path(), "live-motion").unwrap();
        let gen_ov = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=0x00ff00:size=160x90:rate=10:duration=1,format=rgba",
                "-start_number",
                "0",
            ])
            .arg(overlay_dir.join("frame_%06d.png"))
            .status()
            .unwrap();
        assert!(gen_ov.success());

        // Generate two full-scale (0 dBFS) sine WAV files to test master limiter headroom.
        let tone1 = dir.path().join("tone1.wav");
        let tone2 = dir.path().join("tone2.wav");
        for (path, freq) in [(&tone1, "440"), (&tone2, "660")] {
            let st = Command::new("ffmpeg")
                .args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    &format!("sine=frequency={freq}:sample_rate=48000:duration=1"),
                ])
                .arg(path)
                .status()
                .unwrap();
            assert!(st.success());
        }

        let mut motion_clip = make_clip("m-only", "track-motion", TrackKind::MotionGfx, "", 0.0, 1.0);
        motion_clip.source_path = None;
        motion_clip.motion_module = Some("motion/title-reveal.ts".to_string());
        // FFmpeg `sine` defaults to -18 dBFS (~0.125 amplitude); drive both
        // overlapping tracks at volume=8.0 so the pre-limiter sum exceeds
        // +6 dBFS and genuinely exercises `alimiter=limit=0.95`.
        let mut v1 = make_clip("v1", "track-voice", TrackKind::Voice, &tone1.to_string_lossy(), 0.0, 1.0);
        v1.volume = 8.0;
        let mut v2 = make_clip("v2", "track-voice", TrackKind::Voice, &tone2.to_string_lossy(), 0.0, 1.0);
        v2.volume = 8.0;

        let mut manifest = make_manifest(vec![motion_clip, v1, v2]);
        manifest.width = 160;
        manifest.height = 90;
        manifest.fps = 10.0;
        let out_motion = dir.path().join("motion-audio.mp4");
        let req = ExportRequest {
            project_root: dir.path().to_string_lossy().into_owned(),
            manifest,
            output_path: out_motion.to_string_lossy().into_owned(),
            overlay_dir: Some(overlay_dir.to_string_lossy().into_owned()),
            include_motion_overlays: true,
            crf: Some(23),
        };
        export_video_blocking(&req, |_| {}).expect("motion-only + overlapping audio export");

        let (r, g, b) = sample_mp4_rgb_pixel(&out_motion, 0.5, 160, 90, 80, 45);
        assert!(
            g > 180 && r < 60 && b < 60,
            "expected bright green motion frame (non-black), got rgb=({r},{g},{b})"
        );

        // Measure audio max_volume with FFmpeg volumedetect -> must engage
        // limiter ceiling (~ -0.45 dBFS) without exceeding 0.0 dBFS.
        let vol_out = Command::new("ffmpeg")
            .args(["-hide_banner", "-i"])
            .arg(&out_motion)
            .args(["-af", "volumedetect", "-f", "null", "-"])
            .output()
            .unwrap();
        let vol_stderr = String::from_utf8_lossy(&vol_out.stderr);
        let max_db: f64 = vol_stderr
            .lines()
            .find_map(|line| {
                let idx = line.find("max_volume:")?;
                let rest = line[idx + "max_volume:".len()..].trim();
                rest.split_whitespace().next()?.parse::<f64>().ok()
            })
            .unwrap_or_else(|| panic!("could not parse max_volume from:\n{vol_stderr}"));
        assert!(
            (-2.0..=0.0).contains(&max_db),
            "expected hot overlapping audio limited near -0.45 dB (in -2.0..=0.0 dB), got {max_db} dB"
        );

        // 2. Speed-effect audio alignment integration check (3s movie, 2x speed on [1..2]).
        let movie_src = dir.path().join("movie_audio.mp4");
        let gen_mov = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=160x90:rate=10:duration=4",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000:duration=4",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
            ])
            .arg(&movie_src)
            .status()
            .unwrap();
        assert!(gen_mov.success());

        let mut movie = make_clip(
            "mov",
            "ch-1",
            TrackKind::Channel,
            &movie_src.to_string_lossy(),
            0.0,
            3.0,
        );
        movie.strip_type = Some(StripType::Movie);
        let mut speed_fx = make_clip("spd", "ch-2", TrackKind::Channel, "", 1.0, 1.0);
        speed_fx.source_path = None;
        speed_fx.strip_type = Some(StripType::Effect);
        speed_fx.effect = Some(StripEffect {
            effect_type: EffectStripType::Speed,
            power: None,
            angle: None,
            transition: None,
            blur: None,
            speed: Some(2.0),
            input1: Some("mov".to_string()),
            input2: None,
        });
        let mut spd_manifest = extended_manifest(
            vec![channel_track("ch-1", 0, 1), channel_track("ch-2", 1, 2)],
            vec![movie, speed_fx],
        );
        spd_manifest.width = 160;
        spd_manifest.height = 90;
        spd_manifest.fps = 10.0;
        let out_speed = dir.path().join("speed-aligned.mp4");
        let spd_req = ExportRequest {
            project_root: dir.path().to_string_lossy().into_owned(),
            manifest: spd_manifest,
            output_path: out_speed.to_string_lossy().into_owned(),
            overlay_dir: None,
            include_motion_overlays: false,
            crf: Some(28),
        };
        export_video_blocking(&spd_req, |_| {}).expect("speed-effect audio export should succeed");
        let spd_info = probe_media(&out_speed).unwrap();
        assert!(spd_info.has_video);
        assert!(spd_info.has_audio);
        assert!(
            (spd_info.duration - 3.0).abs() < 0.25,
            "expected ~3.0s speed-aligned output, got {}s",
            spd_info.duration
        );

        workspace::cleanup_export_overlay_dir(dir.path(), &overlay_dir).unwrap();
        assert!(!overlay_dir.exists());
    }

    #[test]
    fn live_ffmpeg_exports_with_relative_overlay_dir_from_different_cwd() {
        if !tools_available() {
            eprintln!("skipping integration test: ffmpeg/ffprobe not on PATH");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let project_root = dir.path().join("proj-rel-overlay");
        fs::create_dir_all(&project_root).unwrap();
        assert_ne!(
            std::env::current_dir().unwrap().canonicalize().unwrap(),
            project_root.canonicalize().unwrap(),
            "test requires project_root to differ from process CWD"
        );

        let rel_overlay = ".ai-editor/export_overlays/rel-motion";
        let abs_overlay = project_root.join(rel_overlay);
        fs::create_dir_all(&abs_overlay).unwrap();
        let gen_ov = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=0x00ff00:size=160x90:rate=10:duration=1,format=rgba",
                "-start_number",
                "0",
            ])
            .arg(abs_overlay.join("frame_%06d.png"))
            .status()
            .unwrap();
        assert!(gen_ov.success());

        // 1. Legacy path with relative overlay_dir.
        let mut motion = make_clip("m-rel", "track-motion", TrackKind::MotionGfx, "", 0.0, 1.0);
        motion.source_path = None;
        motion.motion_module = Some("motion/title-reveal.ts".to_string());
        let mut legacy_manifest = make_manifest(vec![motion.clone()]);
        legacy_manifest.width = 160;
        legacy_manifest.height = 90;
        legacy_manifest.fps = 10.0;
        let legacy_out = project_root.join("legacy-rel.mp4");
        let legacy_req = ExportRequest {
            project_root: project_root.to_string_lossy().into_owned(),
            manifest: legacy_manifest,
            output_path: legacy_out.to_string_lossy().into_owned(),
            overlay_dir: Some(rel_overlay.to_string()),
            include_motion_overlays: true,
            crf: Some(23),
        };
        export_video_blocking(&legacy_req, |_| {}).expect("legacy export with relative overlay_dir");
        let (r, g, b) = sample_mp4_rgb_pixel(&legacy_out, 0.5, 160, 90, 80, 45);
        assert!(
            g > 180 && r < 60 && b < 60,
            "expected green motion frame in legacy relative overlay export, got rgb=({r},{g},{b})"
        );

        // 2. Extended path (color strip + motion strip) with relative overlay_dir.
        let bg = color_clip("bg-blue", "ch-1", "#0000ff", 0.0, 1.0);
        let mut ext_motion = make_clip("m-ext", "ch-2", TrackKind::Channel, "", 0.0, 1.0);
        ext_motion.source_path = None;
        ext_motion.strip_type = Some(StripType::Motion);
        ext_motion.motion_module = Some("motion/title-reveal.ts".to_string());
        let mut ext_manifest = extended_manifest(
            vec![channel_track("ch-1", 0, 1), channel_track("ch-2", 1, 2)],
            vec![bg, ext_motion],
        );
        ext_manifest.width = 160;
        ext_manifest.height = 90;
        ext_manifest.fps = 10.0;
        let ext_out = project_root.join("extended-rel.mp4");
        let ext_req = ExportRequest {
            project_root: project_root.to_string_lossy().into_owned(),
            manifest: ext_manifest,
            output_path: ext_out.to_string_lossy().into_owned(),
            overlay_dir: Some(rel_overlay.to_string()),
            include_motion_overlays: true,
            crf: Some(23),
        };
        export_video_blocking(&ext_req, |_| {}).expect("extended export with relative overlay_dir");
        let (r2, g2, b2) = sample_mp4_rgb_pixel(&ext_out, 0.5, 160, 90, 80, 45);
        assert!(
            g2 > 180 && r2 < 60 && b2 < 60,
            "expected green motion frame in extended relative overlay export, got rgb=({r2},{g2},{b2})"
        );
    }

    #[test]
    fn live_ffmpeg_24khz_tts_with_5band_sound_eq_does_not_oscillate_at_12khz() {
        if !tools_available() {
            eprintln!("skipping integration test: ffmpeg/ffprobe not on PATH");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let wav_path = dir.path().join("voice_24k.wav");

        // Synthesize a 10s 24kHz mono 16-bit PCM WAV (matching Gemini TTS format)
        // with a speech-band tone plus light broadband noise.
        let sr = 24_000_usize;
        let dur_sec = 10_usize;
        let mut samples = Vec::with_capacity(sr * dur_sec);
        let mut rng_state: u64 = 0x1234_5678_9abc_def0;
        for n in 0..(sr * dur_sec) {
            let t = n as f64 / sr as f64;
            // Simple deterministic xorshift64 noise in [-1, 1]
            rng_state ^= rng_state << 13;
            rng_state ^= rng_state >> 7;
            rng_state ^= rng_state << 17;
            let noise = ((rng_state >> 11) as f64 / ((1_u64 << 53) as f64)) * 2.0 - 1.0;
            let val = 0.25 * (2.0 * std::f64::consts::PI * 300.0 * t).sin() + 0.04 * noise;
            samples.push((val.clamp(-1.0, 1.0) * 32767.0) as i16);
        }
        let wav_bytes = crate::tts::wav_stitcher::encode_wav(&samples, sr as u32, 1);
        fs::write(&wav_path, wav_bytes).unwrap();

        let mut voice = make_clip(
            "tts-1",
            "track-voice",
            TrackKind::Voice,
            &wav_path.to_string_lossy(),
            0.0,
            dur_sec as f64,
        );
        voice.volume = 0.85;
        let mut eq = make_modifier("m-eq", StripModifierType::SoundEq);
        // 5-band EQ includes the 12kHz band (exact Nyquist of 24kHz audio).
        eq.eq_bands = Some(vec![2.0, 0.0, 1.0, 0.0, 3.0]);
        voice.modifiers = Some(vec![eq]);

        let mut manifest = make_manifest(vec![voice]);
        manifest.width = 160;
        manifest.height = 90;
        manifest.fps = 10.0;

        let out_path = dir.path().join("voice_eq_24k.mp4");
        let req = ExportRequest {
            project_root: dir.path().to_string_lossy().into_owned(),
            manifest,
            output_path: out_path.to_string_lossy().into_owned(),
            overlay_dir: None,
            include_motion_overlays: false,
            crf: Some(28),
        };
        export_video_blocking(&req, |_| {}).expect("24kHz sound_eq export should succeed");

        // Decode exported audio to 48kHz mono s16le and inspect the final 2 seconds
        // for any runaway 12kHz (fs/4) Nyquist oscillation.
        let decoded = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-i"])
            .arg(&out_path)
            .args(["-f", "s16le", "-ac", "1", "-ar", "48000", "-"])
            .output()
            .expect("decode exported audio");
        assert!(decoded.status.success(), "ffmpeg decode failed");
        let pcm: Vec<f64> = decoded
            .stdout
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes(*b) as f64)
            .collect();
        assert!(pcm.len() >= 48_000 * 9, "decoded audio too short: {}", pcm.len());

        let tail = &pcm[(48_000 * 7)..(48_000 * 9)];
        let count = (tail.len() / 4) as f64;
        let mut cos_sum = 0.0_f64;
        let mut sin_sum = 0.0_f64;
        for chunk in tail.as_chunks::<4>().0 {
            cos_sum += chunk[0] - chunk[2];
            sin_sum += chunk[1] - chunk[3];
        }
        let amp_12khz = (cos_sum / count).hypot(sin_sum / count);
        let rms = (tail.iter().map(|v| v * v).sum::<f64>() / tail.len() as f64).sqrt();

        assert!(
            amp_12khz < 500.0,
            "runaway 12kHz Nyquist oscillation detected in exported 24kHz audio: amp_12khz={amp_12khz:.1}, rms={rms:.1}"
        );
        assert!(
            rms > 1_000.0,
            "expected normal speech-band signal to survive export, got rms={rms:.1}"
        );
    }
}
