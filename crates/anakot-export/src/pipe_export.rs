//! Offscreen `wgpu` RGBA8 frame capture piped directly into FFmpeg stdin
//! (`rawvideo` `-pix_fmt rgba -i pipe:0`), optionally muxed with timeline audio.

use crate::ffmpeg::{
    build_audio_chain, build_master_audio_mix, effective_timeline_duration, format_rate,
    format_sec, resolve_clip_path, DEFAULT_EXPORT_CRF,
};
use crate::ExportError;
use anakot_core::{
    infer_strip_type, Clip, ExportProgress, ExportStatus, MotionScene, ProjectManifest, StripType,
    TransitionPlacement,
};
use anakot_gpu::{ActiveTransition, GpuContext, StageCompositor};
use anakot_media::waveform::ffmpeg_binary;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// Options for piping headless `wgpu` frames into FFmpeg.
#[derive(Debug, Clone)]
pub struct PipeExportOptions {
    pub project_root: String,
    pub output_path: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub crf: u8,
}

impl PipeExportOptions {
    pub fn from_manifest(manifest: &ProjectManifest, output_path: impl Into<String>) -> Self {
        Self {
            project_root: manifest.root_dir.clone(),
            output_path: output_path.into(),
            width: manifest.width.max(2),
            height: manifest.height.max(2),
            fps: if manifest.fps.is_finite() && manifest.fps > 0.0 {
                manifest.fps
            } else {
                30.0
            },
            crf: DEFAULT_EXPORT_CRF,
        }
    }
}

/// Build FFmpeg arguments that read raw RGBA8 frames from stdin (`pipe:0`) and
/// optionally mix audio clips from `manifest`.
pub fn build_rawvideo_pipe_args(
    manifest: &ProjectManifest,
    options: &PipeExportOptions,
) -> Vec<String> {
    let width = options.width.max(2);
    let height = options.height.max(2);
    let fps_text = format_rate(options.fps);
    let total = effective_timeline_duration(manifest);
    let crf = options.crf.clamp(0, 51);

    let mut args = vec![
        "-y".to_string(),
        "-hide_banner".to_string(),
        "-f".to_string(),
        "rawvideo".to_string(),
        "-pix_fmt".to_string(),
        "rgba".to_string(),
        "-s".to_string(),
        format!("{width}x{height}"),
        "-r".to_string(),
        fps_text,
        "-i".to_string(),
        "pipe:0".to_string(),
    ];

    let mut filter_parts = Vec::new();
    let mut audio_labels = Vec::new();
    let mut input_idx = 1usize;

    for (idx, clip) in manifest.clips.iter().enumerate() {
        if !clip.duration.is_finite() || clip.duration <= 0.0 {
            continue;
        }
        let strip_type = clip.strip_type.unwrap_or_else(|| infer_strip_type(clip));
        let track_muted = manifest
            .tracks
            .iter()
            .find(|t| t.id == clip.track_id)
            .is_some_and(|t| t.muted);
        if strip_type != StripType::Sound || track_muted || clip.muted == Some(true) {
            continue;
        }
        let Some(src) = clip.source_path.as_deref().filter(|s| !s.trim().is_empty()) else {
            continue;
        };
        let resolved = resolve_clip_path(&options.project_root, src);
        if !resolved.is_file() {
            continue;
        }
        args.push("-i".to_string());
        args.push(resolved.to_string_lossy().into_owned());
        let lbl = format!("a_{idx}");
        filter_parts.push(format!(
            "{}[{lbl}]",
            build_audio_chain(&format!("[{input_idx}:a]"), clip)
        ));
        audio_labels.push(lbl);
        input_idx += 1;
    }

    let has_audio = if let Some(mix) = build_master_audio_mix(&audio_labels) {
        filter_parts.push(mix);
        true
    } else {
        false
    };

    if has_audio {
        args.push("-filter_complex".to_string());
        args.push(filter_parts.join(";"));
        args.push("-map".to_string());
        args.push("0:v".to_string());
        args.push("-map".to_string());
        args.push("[aout]".to_string());
    } else {
        args.push("-map".to_string());
        args.push("0:v".to_string());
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
    if has_audio {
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
        options.output_path.clone(),
    ]);
    args
}

fn active_transition_for_clip(clip: &Clip, local_time: f64) -> Option<ActiveTransition> {
    if let Some(intro) = &clip.intro_transition {
        if intro.duration > 1e-6 && local_time < intro.duration {
            return Some(ActiveTransition {
                kind: intro.kind,
                placement: TransitionPlacement::Intro,
                progress: (local_time / intro.duration).clamp(0.0, 1.0) as f32,
            });
        }
    }
    if let Some(outro) = &clip.outro_transition {
        let remaining = (clip.duration - local_time).max(0.0);
        if outro.duration > 1e-6 && remaining < outro.duration {
            return Some(ActiveTransition {
                kind: outro.kind,
                placement: TransitionPlacement::Outro,
                progress: (remaining / outro.duration).clamp(0.0, 1.0) as f32,
            });
        }
    }
    None
}

/// Render all timeline frames headlessly via `anakot-gpu`'s [`StageCompositor`]
/// and pipe raw RGBA8 frames directly into FFmpeg to produce an H.264 MP4.
pub fn export_timeline_with_wgpu_pipe<F>(
    manifest: &ProjectManifest,
    scenes: &BTreeMap<String, MotionScene>,
    options: &PipeExportOptions,
    mut on_progress: F,
) -> Result<String, ExportError>
where
    F: FnMut(ExportProgress),
{
    let ffmpeg = ffmpeg_binary()?;
    let ctx = GpuContext::new_headless()?;
    let mut compositor = StageCompositor::new(&ctx, ctx.surface_format());

    let total = effective_timeline_duration(manifest);
    let fps = options.fps.max(1.0);
    let total_frames = ((total * fps).ceil() as usize).max(1);
    let width = options.width.max(2);
    let height = options.height.max(2);

    if let Some(parent) = Path::new(&options.output_path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    on_progress(ExportProgress {
        percent: 0.0,
        current_time_sec: 0.0,
        total_duration_sec: total,
        status: ExportStatus::Preparing,
        message: Some("Starting offscreen wgpu -> FFmpeg pipe".to_string()),
        output_path: None,
    });

    let args = build_rawvideo_pipe_args(manifest, options);
    let mut child = Command::new(ffmpeg)
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| ExportError::Ffmpeg("failed to open ffmpeg stdin pipe".to_string()))?;

    let black_frame = vec![0u8; (width * height * 4) as usize];

    for frame_idx in 0..total_frames {
        let t = frame_idx as f64 / fps;

        // Find the top-most visible MotionScene clip at time `t`.
        let active_motion = manifest
            .clips
            .iter()
            .filter(|c| t >= c.timeline_start && t < c.timeline_end())
            .filter_map(|c| {
                let path = c.motion_path()?;
                let scene = scenes.get(path)?;
                Some((c, scene))
            })
            .next();

        let rgba = match active_motion {
            Some((clip, scene)) => {
                let local_t = (t - clip.timeline_start).max(0.0);
                let transition = active_transition_for_clip(clip, local_t);
                compositor.render_scene_to_rgba8(&ctx, scene, local_t, width, height, transition)?
            }
            None => black_frame.clone(),
        };

        stdin.write_all(&rgba)?;

        let pct = (((frame_idx + 1) as f64 / total_frames as f64) * 99.0).clamp(0.0, 99.0);
        on_progress(ExportProgress {
            percent: pct,
            current_time_sec: t,
            total_duration_sec: total,
            status: ExportStatus::Encoding,
            message: None,
            output_path: None,
        });
    }

    drop(stdin);
    let output = child.wait_with_output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        on_progress(ExportProgress {
            percent: 0.0,
            current_time_sec: 0.0,
            total_duration_sec: total,
            status: ExportStatus::Failed,
            message: Some(stderr.clone()),
            output_path: None,
        });
        return Err(ExportError::Ffmpeg(stderr));
    }

    on_progress(ExportProgress {
        percent: 100.0,
        current_time_sec: total,
        total_duration_sec: total,
        status: ExportStatus::Completed,
        message: Some("wgpu pipe export complete".to_string()),
        output_path: Some(options.output_path.clone()),
    });
    Ok(options.output_path.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use anakot_core::create_demo_project;

    #[test]
    fn builds_rawvideo_pipe_args_for_wgpu_export() {
        let demo = create_demo_project();
        let opts = PipeExportOptions::from_manifest(&demo.manifest, "/tmp/wgpu_pipe.mp4");
        let args = build_rawvideo_pipe_args(&demo.manifest, &opts);
        assert!(args.contains(&"rawvideo".to_string()));
        assert!(args.contains(&"rgba".to_string()));
        assert!(args.contains(&"pipe:0".to_string()));
        assert!(args.contains(&"1920x1080".to_string()));
    }

    #[test]
    fn end_to_end_wgpu_pipe_produces_valid_mp4_when_gpu_and_ffmpeg_available() {
        if ffmpeg_binary().is_err() || GpuContext::new_headless().is_err() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let out_mp4 = tmp.path().join("pipe_test.mp4");

        let mut demo = create_demo_project();
        // Keep duration very short (0.3s @ 10 fps = 3 frames) for fast test execution.
        demo.manifest.clips.retain(|c| c.id == "clip-scene-1");
        demo.manifest.clips[0].duration = 0.3;

        let opts = PipeExportOptions {
            project_root: tmp.path().to_string_lossy().into_owned(),
            output_path: out_mp4.to_string_lossy().into_owned(),
            width: 160,
            height: 90,
            fps: 10.0,
            crf: 28,
        };

        let mut finished = false;
        let path = export_timeline_with_wgpu_pipe(&demo.manifest, &demo.motion_scenes, &opts, |p| {
            if p.status == ExportStatus::Completed {
                finished = true;
            }
        })
        .expect("wgpu -> ffmpeg pipe export should succeed");

        assert!(finished);
        assert_eq!(path, out_mp4.to_string_lossy());
        assert!(out_mp4.is_file());
        assert!(std::fs::metadata(&out_mp4).unwrap().len() > 500);
    }
}
