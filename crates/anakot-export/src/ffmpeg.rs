//! Multi-track FFmpeg filter graph builder, progress parser, and blocking runner.

use crate::ExportError;
use anakot_core::{
    channel_of_track, infer_strip_type, Clip, ExportProgress, ExportRequest, ExportStatus,
    ProjectManifest, StripType, TrackKind,
};
use anakot_media::probe::probe_media;
use anakot_media::waveform::ffmpeg_binary;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const DEFAULT_EXPORT_CRF: u8 = 20;
pub const EMPTY_TIMELINE_DURATION: f64 = 1.0;
pub const MASTER_AUDIO_RESAMPLE: &str =
    "aresample=48000,aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo";
pub const MASTER_AUDIO_LIMITER: &str = "alimiter=limit=0.95:level=false:attack=5:release=50";

pub(crate) fn format_sec(value: f64) -> String {
    if value.is_finite() {
        format!("{:.3}", value.max(0.0))
    } else {
        "0.000".to_string()
    }
}

pub(crate) fn format_rate(value: f64) -> String {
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

pub fn resolve_clip_path(project_root: &str, source_path: &str) -> PathBuf {
    let path = Path::new(source_path);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        Path::new(project_root).join(path)
    }
}

pub fn timeline_duration(manifest: &ProjectManifest) -> f64 {
    manifest.duration_sec()
}

pub fn effective_timeline_duration(manifest: &ProjectManifest) -> f64 {
    let total = timeline_duration(manifest);
    if total.is_finite() && total > 0.0 {
        total
    } else {
        EMPTY_TIMELINE_DURATION
    }
}

fn track_info(manifest: &ProjectManifest, clip: &Clip) -> (i32, bool, bool) {
    match manifest.tracks.iter().find(|t| t.id == clip.track_id) {
        Some(track) => (
            channel_of_track(track, &manifest.tracks),
            track.hidden,
            track.muted,
        ),
        None => (1, false, false),
    }
}

fn has_source(clip: &Clip) -> bool {
    clip.source_path
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
}

/// Build an FFmpeg audio chain for a single clip at `input_pad` (e.g. `"[0:a]"`).
pub(crate) fn build_audio_chain(input_pad: &str, clip: &Clip) -> String {
    let dur = if clip.duration.is_finite() {
        clip.duration.max(0.001)
    } else {
        0.001
    };
    let src_in = if clip.source_in.is_finite() {
        clip.source_in.max(0.0)
    } else {
        0.0
    };
    let start = if clip.timeline_start.is_finite() {
        clip.timeline_start.max(0.0)
    } else {
        0.0
    };

    let mut chain = format!(
        "{input_pad}atrim=start={}:duration={},asetpts=PTS-STARTPTS",
        format_sec(src_in),
        format_sec(dur)
    );
    if clip.reverse_frames == Some(true) {
        chain.push_str(",areverse");
    }
    chain.push_str(&format!(",volume={}", format_volume(clip.volume)));

    if let Some(fade_in) = clip.fade_in.filter(|v| v.is_finite() && *v > 0.0) {
        let fade = fade_in.clamp(0.0, dur);
        chain.push_str(&format!(",afade=t=in:st=0.000:d={}", format_sec(fade)));
    }
    if let Some(fade_out) = clip.fade_out.filter(|v| v.is_finite() && *v > 0.0) {
        let fade = fade_out.clamp(0.0, dur);
        let st = (dur - fade).max(0.0);
        chain.push_str(&format!(
            ",afade=t=out:st={}:d={}",
            format_sec(st),
            format_sec(fade)
        ));
    }

    let delay_ms = (start * 1000.0).round().max(0.0) as u64;
    chain.push_str(&format!(",adelay={delay_ms}:all=1,{MASTER_AUDIO_RESAMPLE}"));

    if let Some(pan) = clip.pan.filter(|v| v.is_finite()) {
        let pan = pan.clamp(-1.0, 1.0);
        if pan.abs() > 1e-6 {
            let left = if pan > 0.0 { 1.0 - pan } else { 1.0 };
            let right = if pan < 0.0 { 1.0 + pan } else { 1.0 };
            chain.push_str(&format!(",pan=stereo|c0={left:.3}*c0|c1={right:.3}*c1"));
        }
    }
    chain
}

pub(crate) fn build_master_audio_mix(audio_labels: &[String]) -> Option<String> {
    match audio_labels.len() {
        0 => None,
        1 => Some(format!(
            "[{}]{MASTER_AUDIO_RESAMPLE},{MASTER_AUDIO_LIMITER}[aout]",
            audio_labels[0]
        )),
        count => {
            let inputs: String = audio_labels.iter().map(|l| format!("[{l}]")).collect();
            Some(format!(
                "{inputs}amix=inputs={count}:duration=longest:dropout_transition=0:normalize=0,\
                 {MASTER_AUDIO_RESAMPLE},{MASTER_AUDIO_LIMITER}[aout]"
            ))
        }
    }
}

/// Build deterministic FFmpeg export arguments (without the `ffmpeg` binary) for
/// a channel-ordered multi-track [`ExportRequest`].
pub fn build_ffmpeg_export_args(request: &ExportRequest) -> Vec<String> {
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
    let root = request.project_root.as_str();

    let mut inputs: Vec<String> = Vec::new();
    let mut input_count = 0usize;
    let mut filter_parts: Vec<String> = Vec::new();
    let mut audio_labels: Vec<String> = Vec::new();
    let mut probe_cache: HashMap<PathBuf, bool> = HashMap::new();

    // Base black canvas
    filter_parts.push(format!(
        "color=c=black:s={width}x{height}:r={fps_text}:d={}[base]",
        format_sec(total)
    ));
    let mut current_video = "base".to_string();

    // Sort clips bottom-to-top by channel, then timelineStart, then id.
    let mut sorted_clips: Vec<(&Clip, i32, bool, bool)> = manifest
        .clips
        .iter()
        .filter(|c| c.duration.is_finite() && c.duration > 0.0)
        .map(|c| {
            let (ch, hidden, muted) = track_info(manifest, c);
            (c, ch, hidden, muted)
        })
        .collect();
    sorted_clips.sort_by(|a, b| {
        a.1.cmp(&b.1)
            .then_with(|| a.0.timeline_start.total_cmp(&b.0.timeline_start))
            .then_with(|| a.0.id.cmp(&b.0.id))
    });

    for (idx, (clip, _channel, track_hidden, track_muted)) in sorted_clips.into_iter().enumerate() {
        let strip_type = clip.strip_type.unwrap_or_else(|| infer_strip_type(clip));
        let start = clip.timeline_start.max(0.0);
        let end = start + clip.duration;
        let clip_muted = clip.muted.unwrap_or(false);

        if strip_type == StripType::Color && !track_hidden {
            let color = clip.color.as_deref().unwrap_or("#1f62b8");
            let layer_lbl = format!("col_{idx}");
            let next_lbl = format!("comp_{idx}");
            filter_parts.push(format!(
                "color=c={color}:s={width}x{height}:r={fps_text}:d={},setpts=PTS-STARTPTS+{}/TB[{layer_lbl}]",
                format_sec(clip.duration),
                format_sec(start)
            ));
            filter_parts.push(format!(
                "[{current_video}][{layer_lbl}]overlay=0:0:enable='between(t,{},{})':eof_action=pass[{next_lbl}]",
                format_sec(start),
                format_sec(end)
            ));
            current_video = next_lbl;
            continue;
        }

        if !has_source(clip) {
            continue;
        }
        let source_path = resolve_clip_path(root, clip.source_path.as_deref().unwrap_or(""));

        let is_video_strip = matches!(strip_type, StripType::Movie | StripType::Image)
            && clip.kind == TrackKind::Video
            && !track_hidden;
        let is_audio_strip = matches!(strip_type, StripType::Sound | StripType::Movie)
            && !track_muted
            && !clip_muted;

        if !is_video_strip && !is_audio_strip {
            continue;
        }

        if strip_type == StripType::Image {
            inputs.push("-loop".to_string());
            inputs.push("1".to_string());
            inputs.push("-t".to_string());
            inputs.push(format_sec(clip.duration));
        }
        inputs.push("-i".to_string());
        inputs.push(source_path.to_string_lossy().into_owned());
        let in_idx = input_count;
        input_count += 1;

        if is_video_strip {
            let v_lbl = format!("v_{idx}");
            let next_lbl = format!("comp_{idx}");
            filter_parts.push(format!(
                "[{in_idx}:v]trim=start={}:duration={},setpts=PTS-STARTPTS+{}/TB,\
                 scale={width}:{height}:force_original_aspect_ratio=decrease,\
                 pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:black,fps={fps_text}[{v_lbl}]",
                format_sec(clip.source_in),
                format_sec(clip.duration),
                format_sec(start)
            ));
            filter_parts.push(format!(
                "[{current_video}][{v_lbl}]overlay=0:0:enable='between(t,{},{})':eof_action=pass[{next_lbl}]",
                format_sec(start),
                format_sec(end)
            ));
            current_video = next_lbl;
        }

        if is_audio_strip {
            let has_audio = if strip_type == StripType::Sound {
                true
            } else {
                *probe_cache.entry(source_path.clone()).or_insert_with(|| {
                    probe_media(&source_path)
                        .map(|info| info.has_audio)
                        .unwrap_or(false)
                })
            };
            if has_audio {
                let a_lbl = format!("a_{idx}");
                let chain = build_audio_chain(&format!("[{in_idx}:a]"), clip);
                filter_parts.push(format!("{chain}[{a_lbl}]"));
                audio_labels.push(a_lbl);
            }
        }
    }

    // Optional PNG motion overlay pass
    if request.include_motion_overlays {
        if let Some(dir) = request
            .overlay_dir
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty())
        {
            let pattern = Path::new(dir).join("frame_%06d.png");
            inputs.push("-framerate".to_string());
            inputs.push(fps_text.clone());
            inputs.push("-i".to_string());
            inputs.push(pattern.to_string_lossy().into_owned());
            let ov_idx = input_count;
            let next_lbl = "comp_motion".to_string();
            filter_parts.push(format!(
                "[{current_video}][{ov_idx}:v]overlay=0:0:shortest=0:eof_action=pass[{next_lbl}]"
            ));
            current_video = next_lbl;
        }
    }

    filter_parts.push(format!("[{current_video}]format=yuv420p[vout]"));
    let has_audio_mix = if let Some(mix) = build_master_audio_mix(&audio_labels) {
        filter_parts.push(mix);
        true
    } else {
        false
    };

    let crf = request.crf.unwrap_or(DEFAULT_EXPORT_CRF).clamp(0, 51);
    let mut args = vec!["-y".to_string(), "-hide_banner".to_string()];
    args.extend(inputs);
    args.push("-filter_complex".to_string());
    args.push(filter_parts.join(";"));
    args.push("-map".to_string());
    args.push("[vout]".to_string());
    if has_audio_mix {
        args.push("-map".to_string());
        args.push("[aout]".to_string());
    }
    args.extend([
        "-c:v".to_string(),
        "libx264".to_string(),
        "-preset".to_string(),
        "medium".to_string(),
        "-crf".to_string(),
        crf.to_string(),
        "-pix_fmt".to_string(),
        "yuv420p".to_string(),
        "-t".to_string(),
        format_sec(total),
    ]);
    if has_audio_mix {
        args.extend([
            "-c:a".to_string(),
            "aac".to_string(),
            "-b:a".to_string(),
            "192k".to_string(),
        ]);
    }
    args.extend([
        "-movflags".to_string(),
        "+faststart".to_string(),
        "-progress".to_string(),
        "pipe:1".to_string(),
        "-nostats".to_string(),
        request.output_path.clone(),
    ]);
    args
}

/// Parse one line of FFmpeg `-progress pipe:1` output into an elapsed time (seconds).
pub fn parse_ffmpeg_progress_line(line: &str) -> Option<f64> {
    let trimmed = line.trim();
    if let Some(us) = trimmed.strip_prefix("out_time_us=") {
        return us.trim().parse::<f64>().ok().map(|v| (v / 1_000_000.0).max(0.0));
    }
    if let Some(ms) = trimmed.strip_prefix("out_time_ms=") {
        return ms.trim().parse::<f64>().ok().map(|v| (v / 1_000_000.0).max(0.0));
    }
    None
}

/// Run the FFmpeg export synchronously, reporting progress via `on_progress`.
pub fn export_video_blocking<F>(
    request: &ExportRequest,
    mut on_progress: F,
) -> Result<String, ExportError>
where
    F: FnMut(ExportProgress),
{
    if request.output_path.trim().is_empty() {
        return Err(ExportError::InvalidRequest(
            "outputPath cannot be empty".to_string(),
        ));
    }
    let ffmpeg = ffmpeg_binary()?;
    let total = effective_timeline_duration(&request.manifest);

    on_progress(ExportProgress {
        percent: 0.0,
        current_time_sec: 0.0,
        total_duration_sec: total,
        status: ExportStatus::Preparing,
        message: Some("Preparing FFmpeg export graph".to_string()),
        output_path: None,
    });

    if let Some(parent) = Path::new(&request.output_path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let args = build_ffmpeg_export_args(request);
    let mut child = Command::new(ffmpeg)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stderr_thread = std::thread::spawn(move || {
        let mut buf = String::new();
        if let Some(mut err) = stderr {
            use std::io::Read;
            let _ = err.read_to_string(&mut buf);
        }
        buf
    });

    if let Some(out) = stdout {
        let reader = BufReader::new(out);
        for line in reader.lines().map_while(Result::ok) {
            if let Some(sec) = parse_ffmpeg_progress_line(&line) {
                let pct = ((sec / total) * 100.0).clamp(0.0, 99.5);
                on_progress(ExportProgress {
                    percent: pct,
                    current_time_sec: sec,
                    total_duration_sec: total,
                    status: ExportStatus::Encoding,
                    message: None,
                    output_path: None,
                });
            }
        }
    }

    let status = child.wait()?;
    let stderr_output = stderr_thread.join().unwrap_or_default();
    if !status.success() {
        on_progress(ExportProgress {
            percent: 0.0,
            current_time_sec: 0.0,
            total_duration_sec: total,
            status: ExportStatus::Failed,
            message: Some(stderr_output.trim().to_string()),
            output_path: None,
        });
        return Err(ExportError::Ffmpeg(stderr_output.trim().to_string()));
    }

    on_progress(ExportProgress {
        percent: 100.0,
        current_time_sec: total,
        total_duration_sec: total,
        status: ExportStatus::Completed,
        message: Some("Export complete".to_string()),
        output_path: Some(request.output_path.clone()),
    });
    Ok(request.output_path.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use anakot_core::create_demo_project;

    #[test]
    fn builds_valid_ffmpeg_args_and_parses_progress_lines() {
        let demo = create_demo_project();
        let req = ExportRequest {
            project_root: "/tmp/demo".into(),
            manifest: demo.manifest,
            output_path: "/tmp/out.mp4".into(),
            overlay_dir: None,
            include_motion_overlays: false,
            crf: Some(18),
        };
        let args = build_ffmpeg_export_args(&req);
        assert!(args.contains(&"-filter_complex".to_string()));
        assert!(args.contains(&"18".to_string()));
        assert!(args.contains(&"/tmp/out.mp4".to_string()));

        assert!((parse_ffmpeg_progress_line("out_time_us=2500000").unwrap() - 2.5).abs() < 1e-6);
        assert!(parse_ffmpeg_progress_line("frame=42").is_none());
    }
}
