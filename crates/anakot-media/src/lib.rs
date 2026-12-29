//! Tauri-free media engine: FFprobe probing, waveform peak extraction, stereo
//! dB metering, reference-video storyboards, and asset import.

pub mod probe;
pub mod reference;
pub mod video_decoder;
pub mod waveform;

pub use video_decoder::{
    compute_preview_dimensions, decode_media_frame_rgba, is_image_path, probe_video_stream_info,
    DecodedVideoFrame, PreviewFrameLookup, PreviewMediaDecoder, VideoStreamInfo,
    DEFAULT_PREVIEW_MAX_DIM,
};

use anakot_core::{MediaMetadata, ReferenceVideoInfo, TrackKind};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Folder under a project root that holds imported media assets.
pub const ASSETS_DIR_NAME: &str = "assets";

#[derive(Debug, Error)]
pub enum MediaError {
    #[error("required binary not found on PATH: {0}")]
    ToolMissing(&'static str),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("ffprobe failed: {0}")]
    Probe(String),
    #[error("ffmpeg failed: {0}")]
    Ffmpeg(String),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Asset sub-folder for a track kind.
pub fn asset_subdir(kind: TrackKind) -> &'static str {
    match kind {
        TrackKind::Video => "video",
        TrackKind::Audio => "audio",
        TrackKind::Caption | TrackKind::Comment => "refs",
    }
}

/// Pick a non-colliding file name inside `dir`, appending `_1`, `_2`, ... when needed.
pub fn unique_destination(dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }

    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "media".to_string());
    let extension = path.extension().map(|s| s.to_string_lossy().into_owned());

    for counter in 1_u64.. {
        let name = match &extension {
            Some(ext) => format!("{stem}_{counter}.{ext}"),
            None => format!("{stem}_{counter}"),
        };
        let next = dir.join(name);
        if !next.exists() {
            return next;
        }
    }

    unreachable!("u64 counter space exhausted")
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Copy `source_path` into `<project>/assets/<subdir>/` without clobbering
/// existing files, probe streams with FFprobe, compute 200 waveform peaks when
/// audio exists, and return [`MediaMetadata`].
pub fn import_media_files(
    project_root: impl AsRef<Path>,
    source_path: impl AsRef<Path>,
    target_kind: TrackKind,
) -> Result<MediaMetadata, MediaError> {
    let project_root = project_root.as_ref();
    let source_path = source_path.as_ref();

    if !source_path.is_file() {
        return Err(MediaError::InvalidInput(format!(
            "media file not found: {}",
            source_path.display()
        )));
    }

    let subdir = asset_subdir(target_kind);
    let assets_dir = project_root.join(ASSETS_DIR_NAME).join(subdir);
    fs::create_dir_all(&assets_dir)?;

    let file_name = source_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "media.bin".to_string());

    let destination = unique_destination(&assets_dir, &file_name);
    if !same_file(source_path, &destination) {
        fs::copy(source_path, &destination)?;
    }

    let destination_file_name = destination
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or(file_name);

    let info = probe::probe_media(&destination)?;

    let waveform_peaks = if info.has_audio {
        Some(waveform::extract_waveform_peaks_for_duration(
            &destination,
            info.duration,
        )?)
    } else {
        None
    };

    Ok(MediaMetadata {
        asset_path: destination.to_string_lossy().into_owned(),
        relative_path: format!("{ASSETS_DIR_NAME}/{subdir}/{destination_file_name}"),
        file_name: destination_file_name,
        kind: target_kind,
        duration: info.duration,
        width: info.width,
        height: info.height,
        fps: info.fps,
        video_codec: info.video_codec,
        audio_codec: info.audio_codec,
        has_audio: info.has_audio,
        has_video: info.has_video,
        waveform_peaks,
    })
}

/// Extract an 8-frame storyboard from a reference video.
pub fn extract_reference_video(
    project_root: impl AsRef<Path>,
    video_path: impl AsRef<Path>,
) -> Result<ReferenceVideoInfo, MediaError> {
    reference::extract_reference_storyboard(project_root, video_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_destination_avoids_clobbering() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("clip.mp4"), b"one").unwrap();

        let next = unique_destination(dir.path(), "clip.mp4");
        assert_eq!(next.file_name().unwrap().to_string_lossy(), "clip_1.mp4");

        fs::write(&next, b"two").unwrap();
        let third = unique_destination(dir.path(), "clip.mp4");
        assert_eq!(third.file_name().unwrap().to_string_lossy(), "clip_2.mp4");
    }

    #[test]
    fn asset_subdirs_cover_all_track_kinds() {
        assert_eq!(asset_subdir(TrackKind::Video), "video");
        assert_eq!(asset_subdir(TrackKind::Audio), "audio");
        assert_eq!(asset_subdir(TrackKind::Caption), "refs");
        assert_eq!(asset_subdir(TrackKind::Comment), "refs");
    }
}
