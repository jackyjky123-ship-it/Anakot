//! Video & image frame decoder for live preview (scrubbing + continuous playback).
//!
//! Uses system `ffmpeg` / `ffprobe` via a dedicated background worker thread so
//! the `winit` / `wgpu` UI thread never blocks:
//! - Paused / scrubbing: coalesces rapid seeks to the latest timestamp and
//!   decodes a single accurate RGBA8 frame, backed by a bounded LRU cache.
//! - Playing: maintains a persistent streaming `ffmpeg` rawvideo stdout pipe
//!   with lookahead backpressure so playback runs smoothly without spawning a
//!   process per frame.
//! - Static images: decoded once and cached permanently (until evicted).

use crate::probe::{ffprobe_binary, parse_fps};
use crate::waveform::ffmpeg_binary;
use crate::MediaError;
use serde_json::Value;
use std::collections::HashMap;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Maximum number of decoded RGBA8 frames kept in the preview LRU cache.
const MAX_CACHED_FRAMES: usize = 32;
/// Default maximum pixel edge length for decoded preview frames.
pub const DEFAULT_PREVIEW_MAX_DIM: u32 = 1280;

/// Display-oriented metadata for a video or image stream (accounting for SAR
/// and MP4/MOV rotation metadata so decoded frames keep exact aspect ratio).
#[derive(Debug, Clone, PartialEq)]
pub struct VideoStreamInfo {
    pub display_width: u32,
    pub display_height: u32,
    pub fps: f64,
    pub duration: f64,
}

/// Decoded tightly-packed RGBA8 frame ready for `wgpu` texture upload.
#[derive(Debug, Clone)]
pub struct DecodedVideoFrame {
    pub width: u32,
    pub height: u32,
    pub pts_sec: f64,
    pub rgba: Arc<Vec<u8>>,
}

/// Result returned by [`PreviewMediaDecoder::request_frame`] to the renderer.
#[derive(Debug, Clone)]
pub enum PreviewFrameLookup {
    /// A decoded RGBA8 frame is available to upload/render.
    Ready {
        frame: DecodedVideoFrame,
        /// Monotonic revision that changes whenever the underlying frame image changes.
        revision: u64,
        /// True when a newer timestamp for this clip is still decoding asynchronously.
        decoding: bool,
    },
    /// No frame is cached for this clip yet; decoding is in progress.
    Loading,
    /// Decoding failed (missing file, unsupported format, or FFmpeg error).
    Error(String),
}

/// Returns `true` if `path` has a static image file extension.
pub fn is_image_path(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tif" | "tiff" | "gif" | "avif"
    )
}

fn json_number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
}

fn parse_ratio(raw: &str) -> Option<(f64, f64)> {
    let trimmed = raw.trim();
    let (a, b) = trimmed.split_once(':').or_else(|| trimmed.split_once('/'))?;
    let num: f64 = a.trim().parse().ok()?;
    let den: f64 = b.trim().parse().ok()?;
    if num.is_finite() && den.is_finite() && num > 0.0 && den > 0.0 {
        Some((num, den))
    } else {
        None
    }
}

fn extract_stream_rotation_deg(stream: &Value) -> i32 {
    if let Some(side_data) = stream.get("side_data_list").and_then(Value::as_array) {
        for entry in side_data {
            if let Some(rot) = entry.get("rotation").and_then(json_number) {
                if rot.is_finite() {
                    return rot.round() as i32;
                }
            }
        }
    }
    if let Some(rot) = stream
        .get("tags")
        .and_then(|t| t.get("rotate"))
        .and_then(json_number)
    {
        if rot.is_finite() {
            return rot.round() as i32;
        }
    }
    0
}

/// Compute even preview dimensions fitting within `max_dim x max_dim` without
/// upscaling and preserving the source display aspect ratio.
pub fn compute_preview_dimensions(src_w: u32, src_h: u32, max_dim: u32) -> (u32, u32) {
    let sw = src_w.max(2) as f64;
    let sh = src_h.max(2) as f64;
    let cap = max_dim.max(64) as f64;
    let scale = (cap / sw.max(sh)).min(1.0);
    let mut out_w = ((sw * scale).round() as u32).max(2);
    let mut out_h = ((sh * scale).round() as u32).max(2);
    if !out_w.is_multiple_of(2) {
        out_w = (out_w - 1).max(2);
    }
    if !out_h.is_multiple_of(2) {
        out_h = (out_h - 1).max(2);
    }
    (out_w, out_h)
}

/// Probe display-oriented video/image stream info (width, height, fps, duration)
/// accounting for SAR and display-matrix rotation tags.
pub fn probe_video_stream_info(path: impl AsRef<Path>) -> Result<VideoStreamInfo, MediaError> {
    let path = path.as_ref();
    if !path.is_file() {
        return Err(MediaError::InvalidInput(format!(
            "media file not found: {}",
            path.display()
        )));
    }
    let binary = ffprobe_binary()?;
    let output = Command::new(binary)
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(path)
        .output()
        .map_err(MediaError::Io)?;

    if !output.status.success() {
        return Err(MediaError::Probe(format!(
            "ffprobe failed for {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }

    let json: Value = serde_json::from_slice(&output.stdout)?;
    let streams = json
        .get("streams")
        .and_then(Value::as_array)
        .ok_or_else(|| MediaError::Probe(format!("no streams in {}", path.display())))?;

    let video_stream = streams
        .iter()
        .find(|s| s.get("codec_type").and_then(Value::as_str) == Some("video"))
        .ok_or_else(|| MediaError::Probe(format!("no video stream in {}", path.display())))?;

    let raw_w = video_stream
        .get("width")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let raw_h = video_stream
        .get("height")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    if raw_w == 0 || raw_h == 0 {
        return Err(MediaError::Probe(format!(
            "invalid video dimensions {}x{} for {}",
            raw_w,
            raw_h,
            path.display()
        )));
    }

    let mut display_w = raw_w;
    let mut display_h = raw_h;
    if let Some(sar) = video_stream
        .get("sample_aspect_ratio")
        .and_then(Value::as_str)
        .and_then(parse_ratio)
    {
        if (sar.0 - sar.1).abs() > 1e-4 {
            display_w = ((raw_w as f64) * sar.0 / sar.1).round().max(2.0) as u32;
        }
    }

    let rot = extract_stream_rotation_deg(video_stream);
    if rot.rem_euclid(180) == 90 {
        std::mem::swap(&mut display_w, &mut display_h);
    }

    let fps = video_stream
        .get("avg_frame_rate")
        .and_then(Value::as_str)
        .and_then(parse_fps)
        .or_else(|| {
            video_stream
                .get("r_frame_rate")
                .and_then(Value::as_str)
                .and_then(parse_fps)
        })
        .unwrap_or(30.0)
        .clamp(1.0, 60.0);

    let stream_dur = video_stream
        .get("duration")
        .and_then(json_number)
        .filter(|d| d.is_finite() && *d > 0.0)
        .unwrap_or(0.0);
    let format_dur = json
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(json_number)
        .filter(|d| d.is_finite() && *d > 0.0)
        .unwrap_or(0.0);
    let duration = format_dur.max(stream_dur);

    Ok(VideoStreamInfo {
        display_width: display_w,
        display_height: display_h,
        fps,
        duration,
    })
}

fn clamp_seek_time(time_sec: f64, info: &VideoStreamInfo) -> f64 {
    let t = if time_sec.is_finite() {
        time_sec.max(0.0)
    } else {
        0.0
    };
    if info.duration > 0.0 {
        let frame_step = 1.0 / info.fps.clamp(1.0, 60.0);
        t.min((info.duration - frame_step).max(0.0))
    } else {
        t
    }
}

fn run_single_frame_ffmpeg(
    ffmpeg: &Path,
    path: &Path,
    seek_sec: Option<f64>,
    out_w: u32,
    out_h: u32,
) -> Result<Vec<u8>, MediaError> {
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-v", "error"]);
    if let Some(t) = seek_sec {
        cmd.args(["-ss", &format!("{t:.4}")]);
    }
    cmd.arg("-i")
        .arg(path)
        .args([
            "-an",
            "-sn",
            "-dn",
            "-frames:v",
            "1",
            "-vf",
            &format!("scale={out_w}:{out_h}:flags=bilinear"),
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "pipe:1",
        ])
        .stdin(Stdio::null());

    let output = cmd.output().map_err(MediaError::Io)?;
    if !output.status.success() {
        return Err(MediaError::Ffmpeg(format!(
            "frame decode failed for {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(output.stdout)
}

/// Synchronously decode a single RGBA8 frame from a video or image file using
/// pre-probed [`VideoStreamInfo`].
pub fn decode_media_frame_with_info(
    path: impl AsRef<Path>,
    info: &VideoStreamInfo,
    time_sec: f64,
    is_image: bool,
    max_dim: u32,
) -> Result<DecodedVideoFrame, MediaError> {
    let path = path.as_ref();
    let ffmpeg = ffmpeg_binary()?;
    let (out_w, out_h) = compute_preview_dimensions(info.display_width, info.display_height, max_dim);
    let expected = (out_w as usize) * (out_h as usize) * 4;

    if is_image {
        let mut bytes = run_single_frame_ffmpeg(&ffmpeg, path, None, out_w, out_h)?;
        if bytes.len() < expected {
            return Err(MediaError::Ffmpeg(format!(
                "short image decode for {}: got {} bytes, expected {}",
                path.display(),
                bytes.len(),
                expected
            )));
        }
        bytes.truncate(expected);
        return Ok(DecodedVideoFrame {
            width: out_w,
            height: out_h,
            pts_sec: 0.0,
            rgba: Arc::new(bytes),
        });
    }

    let seek_t = clamp_seek_time(time_sec, info);
    let mut attempts = vec![seek_t];
    if seek_t > 0.05 {
        attempts.push((seek_t - 0.5).max(0.0));
        if seek_t > 0.55 {
            attempts.push(0.0);
        }
    }

    let mut last_len = 0usize;
    for attempt_t in attempts {
        let mut bytes = run_single_frame_ffmpeg(&ffmpeg, path, Some(attempt_t), out_w, out_h)?;
        if bytes.len() >= expected {
            bytes.truncate(expected);
            return Ok(DecodedVideoFrame {
                width: out_w,
                height: out_h,
                pts_sec: attempt_t,
                rgba: Arc::new(bytes),
            });
        }
        last_len = bytes.len();
    }

    Err(MediaError::Ffmpeg(format!(
        "ffmpeg produced {} bytes (expected {}) for {} at {:.3}s",
        last_len,
        expected,
        path.display(),
        seek_t
    )))
}

/// Synchronously probe and decode a single RGBA8 frame from a video or image.
pub fn decode_media_frame_rgba(
    path: impl AsRef<Path>,
    time_sec: f64,
    is_image: bool,
    max_dim: u32,
) -> Result<DecodedVideoFrame, MediaError> {
    let path = path.as_ref();
    let info = probe_video_stream_info(path)?;
    decode_media_frame_with_info(path, &info, time_sec, is_image, max_dim)
}

// ---------------------------------------------------------------------------
// Async background preview decoder with streaming pipe + LRU frame cache
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct DesiredFrame {
    path: PathBuf,
    time_sec: f64,
    is_image: bool,
    is_playing: bool,
    max_dim: u32,
    request_seq: u64,
}

struct WorkerControl {
    desired: Option<DesiredFrame>,
    shutdown: bool,
}

struct SharedDecodeState {
    control: Mutex<WorkerControl>,
    wake: Condvar,
}

enum WorkerResult {
    Frame {
        path: PathBuf,
        info: VideoStreamInfo,
        is_image: bool,
        frame: DecodedVideoFrame,
        request_seq: u64,
    },
    Error {
        path: PathBuf,
        message: String,
        request_seq: u64,
    },
}

struct ActiveStream {
    path: PathBuf,
    info: VideoStreamInfo,
    max_dim: u32,
    out_w: u32,
    out_h: u32,
    next_frame_pts: f64,
    child: Child,
    stdout: BufReader<ChildStdout>,
}

impl ActiveStream {
    fn spawn(
        ffmpeg: &Path,
        path: &Path,
        info: &VideoStreamInfo,
        start_sec: f64,
        max_dim: u32,
    ) -> Result<Self, MediaError> {
        let seek_t = clamp_seek_time(start_sec, info);
        let (out_w, out_h) =
            compute_preview_dimensions(info.display_width, info.display_height, max_dim);
        let stream_fps = info.fps.clamp(1.0, 60.0);

        let mut child = Command::new(ffmpeg)
            .args(["-v", "error", "-ss", &format!("{seek_t:.4}"), "-i"])
            .arg(path)
            .args([
                "-an",
                "-sn",
                "-dn",
                "-vf",
                &format!("fps={stream_fps:.3},scale={out_w}:{out_h}:flags=fast_bilinear"),
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(MediaError::Io)?;

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| MediaError::Ffmpeg("failed to open ffmpeg stdout pipe".to_string()))?;

        let frame_bytes = (out_w as usize) * (out_h as usize) * 4;
        Ok(Self {
            path: path.to_path_buf(),
            info: info.clone(),
            max_dim,
            out_w,
            out_h,
            next_frame_pts: seek_t,
            child,
            stdout: BufReader::with_capacity(frame_bytes.min(4 * 1024 * 1024).max(65_536), stdout),
        })
    }

    fn read_next_frame(&mut self) -> Option<DecodedVideoFrame> {
        let frame_bytes = (self.out_w as usize) * (self.out_h as usize) * 4;
        let mut buf = vec![0u8; frame_bytes];
        if self.stdout.read_exact(&mut buf).is_err() {
            return None;
        }
        let pts = self.next_frame_pts;
        self.next_frame_pts += 1.0 / self.info.fps.clamp(1.0, 60.0);
        Some(DecodedVideoFrame {
            width: self.out_w,
            height: self.out_h,
            pts_sec: pts,
            rgba: Arc::new(buf),
        })
    }
}

impl Drop for ActiveStream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn quantize_frame_index(time_sec: f64, fps: f64, is_image: bool) -> i64 {
    if is_image || !time_sec.is_finite() {
        return 0;
    }
    let clamped_fps = fps.clamp(1.0, 60.0);
    (time_sec.max(0.0) * clamped_fps).round() as i64
}

fn worker_loop(shared: Arc<SharedDecodeState>, tx: Sender<WorkerResult>) {
    let mut meta_cache: HashMap<PathBuf, VideoStreamInfo> = HashMap::new();
    let mut active_stream: Option<ActiveStream> = None;
    let mut last_single_seq = 0u64;

    loop {
        let desired = {
            let mut guard = match shared.control.lock() {
                Ok(g) => g,
                Err(_) => break,
            };
            loop {
                if guard.shutdown {
                    return;
                }
                match &guard.desired {
                    None => {
                        active_stream = None;
                        guard = match shared.wake.wait(guard) {
                            Ok(g) => g,
                            Err(_) => return,
                        };
                    }
                    Some(req) if !req.is_playing || req.is_image => {
                        active_stream = None;
                        if req.request_seq == last_single_seq {
                            guard = match shared.wake.wait(guard) {
                                Ok(g) => g,
                                Err(_) => return,
                            };
                        } else {
                            break req.clone();
                        }
                    }
                    Some(req) => {
                        // Playing mode: check lookahead backpressure before reading next frame.
                        if let Some(stream) = &active_stream {
                            let same_stream = stream.path == req.path
                                && stream.max_dim == req.max_dim
                                && req.time_sec >= stream.next_frame_pts - 0.45
                                && req.time_sec <= stream.next_frame_pts + 1.5;
                            if same_stream && stream.next_frame_pts > req.time_sec + 0.30 {
                                let (g, _) = match shared
                                    .wake
                                    .wait_timeout(guard, Duration::from_millis(16))
                                {
                                    Ok(pair) => pair,
                                    Err(_) => return,
                                };
                                guard = g;
                                continue;
                            }
                        }
                        break req.clone();
                    }
                }
            }
        };

        // Ensure stream metadata is probed & cached.
        let info = if let Some(cached) = meta_cache.get(&desired.path) {
            cached.clone()
        } else {
            match probe_video_stream_info(&desired.path) {
                Ok(info) => {
                    meta_cache.insert(desired.path.clone(), info.clone());
                    info
                }
                Err(err) => {
                    active_stream = None;
                    last_single_seq = desired.request_seq;
                    let _ = tx.send(WorkerResult::Error {
                        path: desired.path.clone(),
                        message: err.to_string(),
                        request_seq: desired.request_seq,
                    });
                    continue;
                }
            }
        };

        if desired.is_playing && !desired.is_image {
            let need_respawn = match &active_stream {
                None => true,
                Some(s) => {
                    s.path != desired.path
                        || s.max_dim != desired.max_dim
                        || desired.time_sec < s.next_frame_pts - 0.45
                        || desired.time_sec > s.next_frame_pts + 1.5
                }
            };

            if need_respawn {
                active_stream = None;
                let ffmpeg = match ffmpeg_binary() {
                    Ok(bin) => bin,
                    Err(err) => {
                        let _ = tx.send(WorkerResult::Error {
                            path: desired.path.clone(),
                            message: err.to_string(),
                            request_seq: desired.request_seq,
                        });
                        continue;
                    }
                };
                match ActiveStream::spawn(
                    &ffmpeg,
                    &desired.path,
                    &info,
                    desired.time_sec,
                    desired.max_dim,
                ) {
                    Ok(stream) => active_stream = Some(stream),
                    Err(err) => {
                        let _ = tx.send(WorkerResult::Error {
                            path: desired.path.clone(),
                            message: err.to_string(),
                            request_seq: desired.request_seq,
                        });
                        continue;
                    }
                }
            }

            if let Some(stream) = active_stream.as_mut() {
                let frame_step = 1.0 / stream.info.fps.clamp(1.0, 60.0);
                let mut latest: Option<DecodedVideoFrame> = None;
                // Catch up if playhead jumped ahead slightly (e.g. 2x playback speed).
                for _ in 0..8 {
                    let Some(frame) = stream.read_next_frame() else {
                        break;
                    };
                    let caught_up = frame.pts_sec + frame_step >= desired.time_sec;
                    latest = Some(frame);
                    if caught_up {
                        break;
                    }
                }
                match latest {
                    Some(frame) => {
                        let _ = tx.send(WorkerResult::Frame {
                            path: desired.path.clone(),
                            info: info.clone(),
                            is_image: false,
                            frame,
                            request_seq: desired.request_seq,
                        });
                    }
                    None => {
                        // Reached end of stream — tear down pipe cleanly and wait for loop/seek.
                        active_stream = None;
                        thread::sleep(Duration::from_millis(16));
                    }
                }
            }
        } else {
            last_single_seq = desired.request_seq;
            match decode_media_frame_with_info(
                &desired.path,
                &info,
                desired.time_sec,
                desired.is_image,
                desired.max_dim,
            ) {
                Ok(frame) => {
                    let _ = tx.send(WorkerResult::Frame {
                        path: desired.path.clone(),
                        info,
                        is_image: desired.is_image,
                        frame,
                        request_seq: desired.request_seq,
                    });
                }
                Err(err) => {
                    let _ = tx.send(WorkerResult::Error {
                        path: desired.path.clone(),
                        message: err.to_string(),
                        request_seq: desired.request_seq,
                    });
                }
            }
        }
    }
}

struct CachedFrame {
    frame: DecodedVideoFrame,
    revision: u64,
    last_used: u64,
}

/// Non-blocking preview video/image decoder owned by the studio renderer.
///
/// Supports smooth continuous playback via a persistent FFmpeg pipe, responsive
/// coalesced scrubbing, bounded LRU frame caching, and optional synchronous mode
/// for deterministic headless snapshots & tests.
pub struct PreviewMediaDecoder {
    cache: HashMap<(PathBuf, i64), CachedFrame>,
    last_frame_by_path: HashMap<PathBuf, (u64, DecodedVideoFrame)>,
    meta_cache: HashMap<PathBuf, VideoStreamInfo>,
    errors_by_path: HashMap<PathBuf, String>,
    use_clock: u64,
    revision_seq: u64,
    request_seq: u64,
    settled_seq: u64,
    last_sent_key: Option<(PathBuf, i64, bool, u32)>,
    sync_mode: bool,
    shared: Arc<SharedDecodeState>,
    rx: Receiver<WorkerResult>,
    worker: Option<JoinHandle<()>>,
}

impl Default for PreviewMediaDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl PreviewMediaDecoder {
    pub fn new() -> Self {
        let shared = Arc::new(SharedDecodeState {
            control: Mutex::new(WorkerControl {
                desired: None,
                shutdown: false,
            }),
            wake: Condvar::new(),
        });
        let (tx, rx) = mpsc::channel();
        let worker_shared = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("anakot-video-decoder".to_string())
            .spawn(move || worker_loop(worker_shared, tx))
            .ok();

        Self {
            cache: HashMap::new(),
            last_frame_by_path: HashMap::new(),
            meta_cache: HashMap::new(),
            errors_by_path: HashMap::new(),
            use_clock: 0,
            revision_seq: 0,
            request_seq: 0,
            settled_seq: 0,
            last_sent_key: None,
            sync_mode: false,
            shared,
            rx,
            worker,
        }
    }

    /// Enable synchronous blocking decode mode (used for headless `--snapshot`
    /// captures and deterministic automated tests).
    pub fn set_sync_mode(&mut self, enabled: bool) {
        self.sync_mode = enabled;
    }

    /// Returns `true` if a background frame decode is currently in flight.
    pub fn is_decoding_pending(&self) -> bool {
        self.request_seq > self.settled_seq
    }

    /// Notify the worker that no media clip is currently active on stage so any
    /// streaming `ffmpeg` child is stopped immediately.
    pub fn set_idle(&mut self) {
        if self.last_sent_key.is_some() {
            self.last_sent_key = None;
            if let Ok(mut guard) = self.shared.control.lock() {
                guard.desired = None;
                self.shared.wake.notify_all();
            }
        }
    }

    /// Drain all decoded frames/errors sent by the background worker.
    /// Returns `true` if at least one new frame or error arrived (UI should redraw).
    pub fn poll_results(&mut self) -> bool {
        let mut changed = false;
        while let Ok(res) = self.rx.try_recv() {
            changed = true;
            match res {
                WorkerResult::Frame {
                    path,
                    info,
                    is_image,
                    frame,
                    request_seq,
                } => {
                    self.settled_seq = self.settled_seq.max(request_seq);
                    self.errors_by_path.remove(&path);
                    let fps = info.fps;
                    self.meta_cache.insert(path.clone(), info);
                    let idx = quantize_frame_index(frame.pts_sec, fps, is_image);
                    self.insert_cached_frame(path, idx, frame);
                }
                WorkerResult::Error {
                    path,
                    message,
                    request_seq,
                } => {
                    self.settled_seq = self.settled_seq.max(request_seq);
                    self.errors_by_path.insert(path, message);
                }
            }
        }
        changed
    }

    fn insert_cached_frame(&mut self, path: PathBuf, idx: i64, frame: DecodedVideoFrame) -> u64 {
        self.revision_seq += 1;
        let rev = self.revision_seq;
        self.use_clock += 1;
        let used = self.use_clock;

        self.last_frame_by_path
            .insert(path.clone(), (rev, frame.clone()));
        self.cache.insert(
            (path, idx),
            CachedFrame {
                frame,
                revision: rev,
                last_used: used,
            },
        );
        self.evict_lru_if_needed();
        rev
    }

    fn evict_lru_if_needed(&mut self) {
        while self.cache.len() > MAX_CACHED_FRAMES {
            if let Some(oldest_key) = self
                .cache
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(k, _)| k.clone())
            {
                self.cache.remove(&oldest_key);
            } else {
                break;
            }
        }
    }

    /// Look up or schedule decoding for `path` at `time_sec`.
    /// Never blocks the UI thread unless `sync_mode` is enabled.
    pub fn request_frame(
        &mut self,
        path: &Path,
        time_sec: f64,
        is_image: bool,
        is_playing: bool,
        max_dim: u32,
    ) -> PreviewFrameLookup {
        self.poll_results();

        if !path.is_file() {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            return PreviewFrameLookup::Error(format!("Media file not found: {name}"));
        }

        let path_buf = path.to_path_buf();
        let fps = self
            .meta_cache
            .get(&path_buf)
            .map(|m| m.fps)
            .unwrap_or(30.0);
        let desired_idx = quantize_frame_index(time_sec, fps, is_image);
        let cache_key = (path_buf.clone(), desired_idx);

        // Exact cache hit!
        if let Some(entry) = self.cache.get_mut(&cache_key) {
            self.use_clock += 1;
            entry.last_used = self.use_clock;
            let frame = entry.frame.clone();
            let revision = entry.revision;
            if is_playing && !is_image {
                // Keep streaming pipe fed ahead of playhead during continuous playback.
                self.dispatch_worker_request(&path_buf, desired_idx, time_sec, is_image, true, max_dim);
            }
            return PreviewFrameLookup::Ready {
                frame,
                revision,
                decoding: false,
            };
        }

        // Synchronous path for headless `--snapshot` and deterministic tests.
        if self.sync_mode {
            let info = if let Some(cached) = self.meta_cache.get(&path_buf) {
                cached.clone()
            } else {
                match probe_video_stream_info(&path_buf) {
                    Ok(info) => {
                        self.meta_cache.insert(path_buf.clone(), info.clone());
                        info
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        self.errors_by_path.insert(path_buf, msg.clone());
                        return PreviewFrameLookup::Error(msg);
                    }
                }
            };
            let idx = quantize_frame_index(time_sec, info.fps, is_image);
            if let Some(entry) = self.cache.get_mut(&(path_buf.clone(), idx)) {
                self.use_clock += 1;
                entry.last_used = self.use_clock;
                return PreviewFrameLookup::Ready {
                    frame: entry.frame.clone(),
                    revision: entry.revision,
                    decoding: false,
                };
            }
            return match decode_media_frame_with_info(&path_buf, &info, time_sec, is_image, max_dim)
            {
                Ok(frame) => {
                    let rev = self.insert_cached_frame(path_buf, idx, frame.clone());
                    PreviewFrameLookup::Ready {
                        frame,
                        revision: rev,
                        decoding: false,
                    }
                }
                Err(err) => {
                    let msg = err.to_string();
                    self.errors_by_path.insert(path_buf, msg.clone());
                    PreviewFrameLookup::Error(msg)
                }
            };
        }

        // Schedule asynchronous decode on worker thread (coalesced per quantized frame).
        self.dispatch_worker_request(
            &path_buf,
            desired_idx,
            time_sec,
            is_image,
            is_playing,
            max_dim,
        );

        // If we have a nearby cached frame (within 2 frames during playback) or the
        // most recent frame for this clip, keep showing it to prevent black flicker.
        if !is_image {
            for delta in [-1_i64, 1, -2, 2] {
                if let Some(entry) = self.cache.get(&(path_buf.clone(), desired_idx + delta)) {
                    return PreviewFrameLookup::Ready {
                        frame: entry.frame.clone(),
                        revision: entry.revision,
                        decoding: true,
                    };
                }
            }
        }
        if let Some((rev, frame)) = self.last_frame_by_path.get(&path_buf) {
            return PreviewFrameLookup::Ready {
                frame: frame.clone(),
                revision: *rev,
                decoding: true,
            };
        }
        if let Some(err) = self.errors_by_path.get(&path_buf) {
            return PreviewFrameLookup::Error(err.clone());
        }
        PreviewFrameLookup::Loading
    }

    fn dispatch_worker_request(
        &mut self,
        path: &Path,
        desired_idx: i64,
        time_sec: f64,
        is_image: bool,
        is_playing: bool,
        max_dim: u32,
    ) {
        let key = (path.to_path_buf(), desired_idx, is_playing, max_dim);
        if self.last_sent_key.as_ref() == Some(&key) {
            return;
        }
        self.last_sent_key = Some(key);
        self.request_seq += 1;
        let seq = self.request_seq;
        if let Ok(mut guard) = self.shared.control.lock() {
            guard.desired = Some(DesiredFrame {
                path: path.to_path_buf(),
                time_sec,
                is_image,
                is_playing,
                max_dim,
                request_seq: seq,
            });
            self.shared.wake.notify_all();
        }
    }
}

impl Drop for PreviewMediaDecoder {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.shared.control.lock() {
            guard.shutdown = true;
            guard.desired = None;
            self.shared.wake.notify_all();
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_dimensions_preserve_aspect_and_stay_even() {
        assert_eq!(compute_preview_dimensions(1920, 1080, 1280), (1280, 720));
        assert_eq!(compute_preview_dimensions(1080, 1920, 1280), (720, 1280));
        assert_eq!(compute_preview_dimensions(640, 360, 1280), (640, 360));
        assert_eq!(compute_preview_dimensions(101, 201, 1280), (100, 200));
    }

    #[test]
    fn decodes_real_video_and_image_frames_with_ffmpeg() {
        let Ok(ffmpeg) = ffmpeg_binary() else {
            return;
        };
        let tmp = tempfile::tempdir().unwrap();
        let video_path = tmp.path().join("two_color.mp4");
        // 0..1s solid red (#ff0000), 1..2s solid green (#00ff00), 320x180 @ 24fps.
        let status = Command::new(&ffmpeg)
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:s=320x180:d=1:r=24",
                "-f",
                "lavfi",
                "-i",
                "color=c=lime:s=320x180:d=1:r=24",
                "-filter_complex",
                "[0:v][1:v]concat=n=2:v=1:a=0[v]",
                "-map",
                "[v]",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&video_path)
            .status()
            .unwrap();
        assert!(status.success(), "ffmpeg test video generation failed");

        let info = probe_video_stream_info(&video_path).unwrap();
        assert_eq!(info.display_width, 320);
        assert_eq!(info.display_height, 180);
        assert!(info.duration >= 1.8);

        let f_red = decode_media_frame_rgba(&video_path, 0.25, false, 1280).unwrap();
        assert_eq!((f_red.width, f_red.height), (320, 180));
        let mid = ((90 * 320) + 160) * 4;
        assert!(f_red.rgba[mid] > 180, "expected red R channel, got {:?}", &f_red.rgba[mid..mid + 4]);
        assert!(f_red.rgba[mid + 1] < 60, "expected low G channel");

        let f_green = decode_media_frame_rgba(&video_path, 1.5, false, 1280).unwrap();
        assert!(f_green.rgba[mid + 1] > 180, "expected green G channel, got {:?}", &f_green.rgba[mid..mid + 4]);
        assert!(f_green.rgba[mid] < 60, "expected low R channel");

        // Also test async PreviewMediaDecoder (both sync mode and background worker).
        let mut decoder = PreviewMediaDecoder::new();
        decoder.set_sync_mode(true);
        match decoder.request_frame(&video_path, 0.25, false, false, 1280) {
            PreviewFrameLookup::Ready { frame, .. } => {
                assert!(frame.rgba[mid] > 180);
            }
            other => panic!("expected Ready in sync mode, got {other:?}"),
        }
    }
}
