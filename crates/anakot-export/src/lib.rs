//! Tauri-free multi-track FFmpeg exporter with offscreen `wgpu` RGBA8 frame
//! piping for native declarative [`anakot_core::MotionScene`] renders.

pub mod ffmpeg;
pub mod pipe_export;

pub use anakot_core::{ExportProgress, ExportRequest, ExportStatus};
pub use ffmpeg::{
    build_ffmpeg_export_args, effective_timeline_duration, export_video_blocking,
    parse_ffmpeg_progress_line, timeline_duration, DEFAULT_EXPORT_CRF, EMPTY_TIMELINE_DURATION,
};
pub use pipe_export::{
    build_rawvideo_pipe_args, export_timeline_with_wgpu_pipe, select_active_motion_clip,
    validate_pipe_export_options, PipeExportOptions,
};

use anakot_gpu::GpuError;
use anakot_media::MediaError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("required binary not found on PATH: {0}")]
    ToolMissing(&'static str),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid export request: {0}")]
    InvalidRequest(String),
    #[error("ffmpeg export failed: {0}")]
    Ffmpeg(String),
    #[error("media error: {0}")]
    Media(#[from] MediaError),
    #[error("gpu error: {0}")]
    Gpu(#[from] GpuError),
}
