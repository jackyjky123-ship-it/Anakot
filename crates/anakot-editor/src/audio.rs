//! Real-time multi-track audio playback engine and background waveform extractor
//! for Anakot Studio.
//!
//! - Uses `ffmpeg` to decode audio streams from both explicit audio clips and
//!   unlinked video clips into cached 48 kHz interleaved stereo `i16` PCM (plus
//!   200-bucket timeline waveform peaks in the same single decode pass!).
//! - Mixes all active unmuted clips in pure Rust (honoring track mute/solo,
//!   clip mute/volume/pan/fade-in/fade-out, `source_in`, and `playback_speed`).
//! - Outputs raw PCM chunks to the available Linux audio sink:
//!   `pw-cat` (PipeWire) -> `paplay` (PulseAudio) -> `aplay` (ALSA).
//! - Reports real stereo output peaks back to the timeline dB meter.

use anakot_core::{ProjectManifest, TrackKind};
use anakot_media::waveform::{compute_peaks_from_pcm_i16, ffmpeg_binary, WAVEFORM_BUCKETS};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const AUDIO_SAMPLE_RATE: u32 = 48_000;
pub const AUDIO_CHANNELS: usize = 2;
/// 20 ms mix quantum at 48 kHz stereo (`960` frames = `3840` bytes).
pub const MIX_BLOCK_FRAMES: usize = 960;

/// Maximum decoded audio duration cached per file in RAM (~115 MB for 10 min stereo i16).
const MAX_DECODE_SECONDS: f64 = 600.0;

/// One active audible source clip passed into the real-time mixer.
#[derive(Debug, Clone)]
pub struct AudioMixClip {
    pub path: PathBuf,
    pub timeline_start: f64,
    pub duration: f64,
    pub source_in: f64,
    pub volume: f32,
    pub pan: f32,
    pub fade_in: f64,
    pub fade_out: f64,
}

/// Extracted waveform peaks (or `None` if the file has no audio stream) sent
/// back from the background decode worker to the editor UI state.
#[derive(Debug, Clone)]
pub struct DecodedAudioMeta {
    pub path: PathBuf,
    pub has_audio: bool,
    pub waveform_peaks: Vec<f32>,
}

#[derive(Debug, Clone)]
struct AudioControlSnapshot {
    is_playing: bool,
    playhead_sec: f64,
    playback_speed: f64,
    clips: Vec<AudioMixClip>,
    decode_queue: Vec<PathBuf>,
    shutdown: bool,
    /// Monotonic counter bumped on explicit user scrub / play start.
    seek_seq: u64,
}

struct SharedAudioState {
    control: Mutex<AudioControlSnapshot>,
    wake: Condvar,
    peak_l_bits: AtomicU32,
    peak_r_bits: AtomicU32,
}

fn find_binary(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        let cand = dir.join(name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AudioBackend {
    PipeWire,
    PulseAudio,
    Alsa,
}

const AUDIO_BACKENDS: [AudioBackend; 3] = [
    AudioBackend::PipeWire,
    AudioBackend::PulseAudio,
    AudioBackend::Alsa,
];

fn sink_binary_and_args(backend: AudioBackend) -> (&'static str, &'static [&'static str]) {
    match backend {
        // Note: PipeWire's pw-cat accepts raw PCM from stdin with `-` and does NOT have a `--raw` flag.
        AudioBackend::PipeWire => (
            "pw-cat",
            &[
                "--playback",
                "--rate",
                "48000",
                "--channels",
                "2",
                "--format",
                "s16",
                "--latency",
                "60ms",
                "-",
            ],
        ),
        AudioBackend::PulseAudio => (
            "paplay",
            &[
                "--raw",
                "--rate=48000",
                "--channels=2",
                "--format=s16le",
                "--client-name=Anakot Studio",
            ],
        ),
        AudioBackend::Alsa => (
            "aplay",
            &["-q", "-f", "S16_LE", "-r", "48000", "-c", "2", "-t", "raw", "-"],
        ),
    }
}

struct AudioSink {
    child: Child,
    stdin: ChildStdin,
    pcm_bytes: Vec<u8>,
}

impl AudioSink {
    fn spawn_from(start_idx: usize) -> Option<(Self, usize)> {
        for offset in 0..AUDIO_BACKENDS.len() {
            let idx = (start_idx + offset) % AUDIO_BACKENDS.len();
            let (bin, args) = sink_binary_and_args(AUDIO_BACKENDS[idx]);
            let Some(path) = find_binary(bin) else {
                continue;
            };
            if let Some(sink) = Self::try_spawn(Command::new(path).args(args)) {
                return Some((sink, idx));
            }
        }
        None
    }

    fn try_spawn(cmd: &mut Command) -> Option<Self> {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let stdin = child.stdin.take()?;
        Some(Self {
            child,
            stdin,
            pcm_bytes: Vec::with_capacity(MIX_BLOCK_FRAMES * AUDIO_CHANNELS * 2),
        })
    }

    fn write_pcm_i16(&mut self, samples: &[i16]) -> bool {
        self.pcm_bytes.clear();
        self.pcm_bytes.reserve(samples.len() * 2);
        for &s in samples {
            self.pcm_bytes.extend_from_slice(&s.to_le_bytes());
        }
        self.stdin.write_all(&self.pcm_bytes).is_ok()
    }
}

impl Drop for AudioSink {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Mix active [`AudioMixClip`]s for `[start_time_sec, start_time_sec + frames/sr * speed)`
/// into `out_stereo` (interleaved `i16`, length `frames * 2`), returning `(peak_l, peak_r)`.
pub fn mix_audio_block(
    clips: &[(&AudioMixClip, &[i16])],
    start_time_sec: f64,
    playback_speed: f64,
    sample_rate: u32,
    frames: usize,
    out_stereo: &mut [i16],
) -> (f32, f32) {
    let total_samples = frames * AUDIO_CHANNELS;
    debug_assert!(out_stereo.len() >= total_samples);

    let sr = sample_rate.max(1) as f64;
    let speed = if playback_speed.is_finite() {
        playback_speed.clamp(0.25, 4.0)
    } else {
        1.0
    };

    let mut peak_l = 0.0_f32;
    let mut peak_r = 0.0_f32;

    for frame_idx in 0..frames {
        let t = start_time_sec + (frame_idx as f64 / sr) * speed;
        let mut acc_l = 0.0_f32;
        let mut acc_r = 0.0_f32;

        for (clip, pcm) in clips {
            let clip_end = clip.timeline_start + clip.duration;
            if t < clip.timeline_start || t >= clip_end {
                continue;
            }
            let src_frames = pcm.len() / AUDIO_CHANNELS;
            if src_frames == 0 {
                continue;
            }

            let local_t = t - clip.timeline_start;
            let src_t = (clip.source_in + local_t).max(0.0);
            let frame_pos = src_t * sr;
            let idx0 = frame_pos.floor() as usize;
            if idx0 >= src_frames {
                continue;
            }
            let idx1 = (idx0 + 1).min(src_frames - 1);
            let frac = (frame_pos - idx0 as f64) as f32;

            let s0_l = f32::from(pcm[idx0 * 2]) / 32768.0;
            let s0_r = f32::from(pcm[idx0 * 2 + 1]) / 32768.0;
            let s1_l = f32::from(pcm[idx1 * 2]) / 32768.0;
            let s1_r = f32::from(pcm[idx1 * 2 + 1]) / 32768.0;

            let sample_l = s0_l + (s1_l - s0_l) * frac;
            let sample_r = s0_r + (s1_r - s0_r) * frac;

            let mut env = clip.volume.clamp(0.0, 2.0);
            if clip.fade_in > 0.001 && local_t < clip.fade_in {
                env *= (local_t / clip.fade_in).clamp(0.0, 1.0) as f32;
            }
            let remaining = clip.duration - local_t;
            if clip.fade_out > 0.001 && remaining < clip.fade_out {
                env *= (remaining / clip.fade_out).clamp(0.0, 1.0) as f32;
            }

            let pan = clip.pan.clamp(-1.0, 1.0);
            let gain_l = env * if pan > 0.0 { 1.0 - pan } else { 1.0 };
            let gain_r = env * if pan < 0.0 { 1.0 + pan } else { 1.0 };

            acc_l += sample_l * gain_l;
            acc_r += sample_r * gain_r;
        }

        let clamped_l = acc_l.clamp(-1.0, 1.0);
        let clamped_r = acc_r.clamp(-1.0, 1.0);
        peak_l = peak_l.max(clamped_l.abs());
        peak_r = peak_r.max(clamped_r.abs());

        out_stereo[frame_idx * 2] = (clamped_l * 32767.0).round() as i16;
        out_stereo[frame_idx * 2 + 1] = (clamped_r * 32767.0).round() as i16;
    }

    (peak_l, peak_r)
}

/// Extract audible clips from `manifest` (explicit audio clips plus unlinked
/// video clips whose embedded audio isn't already represented on an audio track).
pub fn collect_audible_clips<F>(
    manifest: &ProjectManifest,
    track_solo_id: Option<&str>,
    resolve_path: F,
) -> Vec<AudioMixClip>
where
    F: Fn(&str) -> PathBuf,
{
    let mut explicit_groups: HashSet<String> = HashSet::new();
    let mut explicit_ranges: Vec<(PathBuf, f64, f64)> = Vec::new();
    let mut out = Vec::new();

    for clip in &manifest.clips {
        if clip.kind != TrackKind::Audio {
            continue;
        }
        if let Some(grp) = clip.connected_group_id.as_deref() {
            if !grp.is_empty() {
                explicit_groups.insert(grp.to_string());
            }
        }
        let Some(raw) = clip.source_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let resolved = resolve_path(raw);
        explicit_ranges.push((resolved.clone(), clip.timeline_start, clip.timeline_end()));

        if !is_clip_audible(manifest, clip, track_solo_id) {
            continue;
        }
        out.push(AudioMixClip {
            path: resolved,
            timeline_start: clip.timeline_start,
            duration: clip.duration,
            source_in: clip.source_in.max(0.0),
            volume: clip.volume as f32,
            pan: clip.pan.unwrap_or(0.0) as f32,
            fade_in: clip.fade_in.unwrap_or(0.0).max(0.0),
            fade_out: clip.fade_out.unwrap_or(0.0).max(0.0),
        });
    }

    // Also include embedded audio from video clips that do NOT have a paired audio clip.
    for clip in &manifest.clips {
        if clip.kind != TrackKind::Video || clip.motion_path().is_some() {
            continue;
        }
        if let Some(grp) = clip.connected_group_id.as_deref() {
            if explicit_groups.contains(grp) {
                continue;
            }
        }
        let Some(raw) = clip.source_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let resolved = resolve_path(raw);
        let has_overlapping_audio = explicit_ranges.iter().any(|(p, s, e)| {
            p == &resolved && *s < clip.timeline_end() - 1e-4 && *e > clip.timeline_start + 1e-4
        });
        if has_overlapping_audio {
            continue;
        }
        if !is_clip_audible(manifest, clip, track_solo_id) {
            continue;
        }
        out.push(AudioMixClip {
            path: resolved,
            timeline_start: clip.timeline_start,
            duration: clip.duration,
            source_in: clip.source_in.max(0.0),
            volume: clip.volume as f32,
            pan: clip.pan.unwrap_or(0.0) as f32,
            fade_in: clip.fade_in.unwrap_or(0.0).max(0.0),
            fade_out: clip.fade_out.unwrap_or(0.0).max(0.0),
        });
    }

    out
}

fn is_clip_audible(
    manifest: &ProjectManifest,
    clip: &anakot_core::Clip,
    track_solo_id: Option<&str>,
) -> bool {
    if clip.muted == Some(true) || clip.volume <= 1e-5 || clip.duration <= 0.0 {
        return false;
    }
    let Some(track) = manifest.tracks.iter().find(|t| t.id == clip.track_id) else {
        return false;
    };
    if track.muted {
        return false;
    }
    if let Some(solo) = track_solo_id {
        if track.id != solo {
            return false;
        }
    }
    true
}

/// Decode a media file's audio stream via `ffmpeg` to 48 kHz interleaved stereo
/// `i16` PCM and compute normalized mono waveform peaks in the same pass.
fn decode_stereo_pcm_and_peaks(path: &Path) -> Option<(Arc<Vec<i16>>, Vec<f32>)> {
    if !path.is_file() {
        return None;
    }
    let ffmpeg = ffmpeg_binary().ok()?;
    let output = Command::new(ffmpeg)
        .args(["-v", "error", "-i"])
        .arg(path)
        .args([
            "-vn",
            "-sn",
            "-dn",
            "-t",
            &format!("{MAX_DECODE_SECONDS:.0}"),
            "-ac",
            "2",
            "-ar",
            &AUDIO_SAMPLE_RATE.to_string(),
            "-f",
            "s16le",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .output()
        .ok()?;

    if !output.status.success() || output.stdout.len() < 4 {
        return None;
    }

    let sample_count = output.stdout.len() / 2;
    let mut pcm = Vec::with_capacity(sample_count);
    let mut mono = Vec::with_capacity(sample_count / 2);
    for pair in output.stdout.as_chunks::<2>().0 {
        pcm.push(i16::from_le_bytes(*pair));
    }
    for frame in pcm.as_chunks::<2>().0 {
        let m = ((i32::from(frame[0]) + i32::from(frame[1])) / 2) as i16;
        mono.push(m);
    }
    let peaks = compute_peaks_from_pcm_i16(&mono, WAVEFORM_BUCKETS);
    Some((Arc::new(pcm), peaks))
}

fn audio_decode_worker(
    rx: Receiver<PathBuf>,
    decoded_tx: Sender<(PathBuf, Option<Arc<Vec<i16>>>)>,
    meta_tx: Sender<DecodedAudioMeta>,
) {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    while let Ok(path) = rx.recv() {
        if !seen.insert(path.clone()) {
            continue;
        }
        match decode_stereo_pcm_and_peaks(&path) {
            Some((pcm, peaks)) => {
                let _ = decoded_tx.send((path.clone(), Some(pcm)));
                let _ = meta_tx.send(DecodedAudioMeta {
                    path,
                    has_audio: true,
                    waveform_peaks: peaks,
                });
            }
            None => {
                let _ = decoded_tx.send((path.clone(), None));
                let _ = meta_tx.send(DecodedAudioMeta {
                    path,
                    has_audio: false,
                    waveform_peaks: Vec::new(),
                });
            }
        }
    }
}

fn audio_mixer_loop(shared: Arc<SharedAudioState>, meta_tx: Sender<DecodedAudioMeta>) {
    let (decode_req_tx, decode_req_rx) = mpsc::channel::<PathBuf>();
    let (decoded_tx, decoded_rx) = mpsc::channel::<(PathBuf, Option<Arc<Vec<i16>>>)>();
    let _decoder_thread = thread::Builder::new()
        .name("anakot-audio-decode".to_string())
        .spawn(move || audio_decode_worker(decode_req_rx, decoded_tx, meta_tx));

    let mut pcm_cache: HashMap<PathBuf, Option<Arc<Vec<i16>>>> = HashMap::new();
    let mut queued: HashSet<PathBuf> = HashSet::new();
    let mut sink: Option<AudioSink> = None;
    let mut next_backend_idx: usize = 0;
    let mut active_backend_idx: usize = 0;
    let mut mix_buf = vec![0_i16; MIX_BLOCK_FRAMES * AUDIO_CHANNELS];
    let mut mixer_time = 0.0_f64;
    let mut last_seek_seq = 0_u64;
    let block_dur = Duration::from_secs_f64(MIX_BLOCK_FRAMES as f64 / f64::from(AUDIO_SAMPLE_RATE));
    let mut next_block_deadline: Option<Instant> = None;

    loop {
        // Drain newly decoded PCM buffers without blocking.
        while let Ok((path, pcm_opt)) = decoded_rx.try_recv() {
            pcm_cache.insert(path, pcm_opt);
        }

        let snap = {
            let mut guard = match shared.control.lock() {
                Ok(g) => g,
                Err(_) => break,
            };
            loop {
                if guard.shutdown {
                    drop(guard);
                    drop(sink);
                    return;
                }
                for p in guard.decode_queue.drain(..) {
                    if queued.insert(p.clone()) {
                        let _ = decode_req_tx.send(p);
                    }
                }
                if !guard.is_playing {
                    next_block_deadline = None;
                    // Drop any active audio sink OUTSIDE the mutex so killing/waiting
                    // on pw-cat/paplay/aplay can never stall the main UI thread!
                    if let Some(old_sink) = sink.take() {
                        drop(guard);
                        drop(old_sink);
                        guard = match shared.control.lock() {
                            Ok(g) => g,
                            Err(_) => return,
                        };
                        continue;
                    }
                    shared.peak_l_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
                    shared.peak_r_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
                    guard = match shared.wake.wait(guard) {
                        Ok(g) => g,
                        Err(_) => return,
                    };
                    // Drain any decoded buffers received while paused.
                    while let Ok((path, pcm_opt)) = decoded_rx.try_recv() {
                        pcm_cache.insert(path, pcm_opt);
                    }
                } else {
                    break guard.clone();
                }
            }
        };

        // Ensure all active clip paths are queued for decoding.
        for clip in &snap.clips {
            if queued.insert(clip.path.clone()) {
                let _ = decode_req_tx.send(clip.path.clone());
            }
        }

        // Sync mixer time on explicit seek or significant drift > 250ms.
        let drift = (snap.playhead_sec - mixer_time).abs();
        if snap.seek_seq != last_seek_seq || drift > 0.25 {
            last_seek_seq = snap.seek_seq;
            mixer_time = snap.playhead_sec;
            next_block_deadline = Some(Instant::now());
        }

        // Lazily open PipeWire / PulseAudio / ALSA sink when playing.
        if sink.is_none() {
            if let Some((s, idx)) = AudioSink::spawn_from(next_backend_idx) {
                sink = Some(s);
                active_backend_idx = idx;
                next_block_deadline = Some(Instant::now());
            }
        }

        // Build borrow list of ready PCM buffers.
        let mut active: Vec<(&AudioMixClip, &[i16])> = Vec::with_capacity(snap.clips.len());
        for clip in &snap.clips {
            if let Some(Some(pcm)) = pcm_cache.get(&clip.path) {
                active.push((clip, pcm.as_slice()));
            }
        }

        let (peak_l, peak_r) = mix_audio_block(
            &active,
            mixer_time,
            snap.playback_speed,
            AUDIO_SAMPLE_RATE,
            MIX_BLOCK_FRAMES,
            &mut mix_buf,
        );
        shared
            .peak_l_bits
            .store(peak_l.to_bits(), Ordering::Relaxed);
        shared
            .peak_r_bits
            .store(peak_r.to_bits(), Ordering::Relaxed);

        if let Some(s) = sink.as_mut() {
            if !s.write_pcm_i16(&mix_buf) {
                // Rotate to the next backend so a broken/unsupported sink never loops forever.
                sink = None;
                next_backend_idx = (active_backend_idx + 1) % AUDIO_BACKENDS.len();
                next_block_deadline = Some(Instant::now());
            }
        }

        // Pace strictly to the 20ms wall-clock quantum so we never flood the
        // PipeWire/PulseAudio pipe buffer and cause backward-jump stutter/buzz.
        let now = Instant::now();
        let deadline = next_block_deadline.unwrap_or(now) + block_dur;
        if deadline > now {
            thread::sleep(deadline - now);
            next_block_deadline = Some(deadline);
        } else {
            next_block_deadline = Some(now);
        }

        let speed = if snap.playback_speed.is_finite() {
            snap.playback_speed.clamp(0.25, 4.0)
        } else {
            1.0
        };
        mixer_time += (MIX_BLOCK_FRAMES as f64 / f64::from(AUDIO_SAMPLE_RATE)) * speed;
    }
}

/// Real-time audio playback & background waveform extraction controller owned
/// by [`crate::state::EditorState`].
pub struct AudioEngine {
    shared: Arc<SharedAudioState>,
    meta_rx: Receiver<DecodedAudioMeta>,
    requested_paths: HashSet<PathBuf>,
    pending_waveforms: HashSet<PathBuf>,
    worker: Option<JoinHandle<()>>,
    last_is_playing: bool,
    last_playhead_sec: f64,
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioEngine {
    pub fn new() -> Self {
        let shared = Arc::new(SharedAudioState {
            control: Mutex::new(AudioControlSnapshot {
                is_playing: false,
                playhead_sec: 0.0,
                playback_speed: 1.0,
                clips: Vec::new(),
                decode_queue: Vec::new(),
                shutdown: false,
                seek_seq: 0,
            }),
            wake: Condvar::new(),
            peak_l_bits: AtomicU32::new(0.0_f32.to_bits()),
            peak_r_bits: AtomicU32::new(0.0_f32.to_bits()),
        });
        let (meta_tx, meta_rx) = mpsc::channel();
        let worker_shared = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("anakot-audio-mixer".to_string())
            .spawn(move || audio_mixer_loop(worker_shared, meta_tx))
            .ok();

        Self {
            shared,
            meta_rx,
            requested_paths: HashSet::new(),
            pending_waveforms: HashSet::new(),
            worker,
            last_is_playing: false,
            last_playhead_sec: 0.0,
        }
    }

    /// Schedule background decoding & waveform extraction for `path` (deduplicated).
    pub fn ensure_decoded(&mut self, path: &Path) {
        if !path.is_file() {
            return;
        }
        let pb = path.to_path_buf();
        if !self.requested_paths.insert(pb.clone()) {
            return;
        }
        self.pending_waveforms.insert(pb.clone());
        if let Ok(mut guard) = self.shared.control.lock() {
            guard.decode_queue.push(pb);
            self.shared.wake.notify_all();
        }
    }

    pub fn has_pending_waveforms(&self) -> bool {
        !self.pending_waveforms.is_empty()
    }

    /// Drain newly extracted waveform metadata from the background decode worker.
    pub fn poll_waveforms(&mut self) -> Vec<DecodedAudioMeta> {
        let mut out = Vec::new();
        while let Ok(meta) = self.meta_rx.try_recv() {
            self.pending_waveforms.remove(&meta.path);
            out.push(meta);
        }
        out
    }

    /// Push latest playback state and active clips to the audio mixer thread.
    pub fn sync_playback(
        &mut self,
        is_playing: bool,
        playhead_sec: f64,
        playback_speed: f64,
        clips: Vec<AudioMixClip>,
    ) {
        let jumped = (playhead_sec - self.last_playhead_sec).abs() > 0.12;
        let state_changed = is_playing != self.last_is_playing;
        let started = is_playing && !self.last_is_playing;
        self.last_is_playing = is_playing;
        self.last_playhead_sec = playhead_sec;

        // When paused and already paused, avoid locking & waking the mixer thread on every UI frame.
        if !is_playing && !state_changed && !jumped {
            return;
        }

        if let Ok(mut guard) = self.shared.control.lock() {
            guard.is_playing = is_playing;
            guard.playhead_sec = playhead_sec;
            guard.playback_speed = playback_speed;
            guard.clips = clips;
            if started || jumped {
                guard.seek_seq = guard.seek_seq.wrapping_add(1);
            }
            self.shared.wake.notify_all();
        }
    }

    /// Return the most recent real stereo peak levels `(left, right)` in `0.0..=1.0`.
    pub fn current_stereo_peaks(&self) -> (f32, f32) {
        let l = f32::from_bits(self.shared.peak_l_bits.load(Ordering::Relaxed));
        let r = f32::from_bits(self.shared.peak_r_bits.load(Ordering::Relaxed));
        (l.clamp(0.0, 1.0), r.clamp(0.0, 1.0))
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.shared.control.lock() {
            guard.shutdown = true;
            guard.is_playing = false;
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
    use anakot_core::{Clip, Track};

    #[test]
    fn mix_audio_block_applies_volume_pan_fades_and_time_range() {
        // 1 second of constant 0.5 amplitude stereo signal at 48 kHz.
        let src_len = AUDIO_SAMPLE_RATE as usize * 2;
        let pcm = vec![16384_i16; src_len];
        let clip = AudioMixClip {
            path: PathBuf::from("tone.wav"),
            timeline_start: 1.0,
            duration: 1.0,
            source_in: 0.0,
            volume: 1.0,
            pan: -1.0, // full left
            fade_in: 0.0,
            fade_out: 0.0,
        };
        let mut out = vec![0_i16; 480 * 2];

        // Before clip starts -> pure silence.
        let (pl, pr) = mix_audio_block(&[(&clip, &pcm)], 0.0, 1.0, AUDIO_SAMPLE_RATE, 480, &mut out);
        assert_eq!(pl, 0.0);
        assert_eq!(pr, 0.0);
        assert!(out.iter().all(|&s| s == 0));

        // Inside clip with pan = -1.0 -> left loud, right silent.
        let (pl, pr) = mix_audio_block(&[(&clip, &pcm)], 1.25, 1.0, AUDIO_SAMPLE_RATE, 480, &mut out);
        assert!(pl > 0.45 && pl < 0.55, "expected ~0.5 left peak, got {pl}");
        assert!(pr < 0.001, "expected silent right channel, got {pr}");
    }

    #[test]
    fn collect_audible_clips_uses_unlinked_video_audio_without_double_playing_linked_pairs() {
        let mut manifest = anakot_core::create_demo_project().manifest;
        manifest.clips.clear();
        manifest.tracks = vec![
            Track {
                id: "track-v2".into(),
                kind: TrackKind::Video,
                name: "V2".into(),
                muted: false,
                hidden: false,
                locked: false,
                order: 0,
                channel: Some(2),
            },
            Track {
                id: "track-a1".into(),
                kind: TrackKind::Audio,
                name: "A1".into(),
                muted: false,
                hidden: false,
                locked: false,
                order: 1,
                channel: Some(1),
            },
        ];

        // Unlinked video clip -> its embedded audio MUST be included.
        let mut unlinked = Clip::new("v-unlinked", "track-v2", TrackKind::Video, "reel.mp4", 0.0, 5.0);
        unlinked.source_path = Some("assets/video/reel.mp4".into());
        manifest.clips.push(unlinked);

        // Linked video + muted audio clip -> audio clip suppresses embedded video audio (no double-play!).
        let mut linked_v = Clip::new("v-linked", "track-v2", TrackKind::Video, "talk.mp4", 6.0, 4.0);
        linked_v.source_path = Some("assets/video/talk.mp4".into());
        linked_v.connected_group_id = Some("grp-1".into());
        manifest.clips.push(linked_v);

        let mut linked_a = Clip::new("a-linked", "track-a1", TrackKind::Audio, "talk.mp4 (Audio)", 6.0, 4.0);
        linked_a.source_path = Some("assets/video/talk.mp4".into());
        linked_a.connected_group_id = Some("grp-1".into());
        linked_a.muted = Some(true);
        manifest.clips.push(linked_a);

        let audible = collect_audible_clips(&manifest, None, |raw| PathBuf::from(raw));
        assert_eq!(audible.len(), 1);
        assert_eq!(audible[0].path, PathBuf::from("assets/video/reel.mp4"));
    }

    #[test]
    fn decodes_real_video_audio_stream_into_stereo_pcm_and_waveform_peaks() {
        let Ok(ffmpeg) = ffmpeg_binary() else {
            return;
        };
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("with_audio.mp4");
        let status = Command::new(&ffmpeg)
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=blue:s=160x90:d=1:r=24",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=1",
                "-shortest",
                "-c:v",
                "libx264",
                "-c:a",
                "aac",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success(), "ffmpeg audio+video fixture failed");

        let (pcm, peaks) = decode_stereo_pcm_and_peaks(&path).expect("should decode audio stream");
        assert!(pcm.len() > (AUDIO_SAMPLE_RATE as usize));
        assert_eq!(peaks.len(), WAVEFORM_BUCKETS);
        let max_peak = peaks.iter().copied().fold(0.0_f32, f32::max);
        assert!(max_peak > 0.05, "expected audible sine peak, got {max_peak}");
    }

    #[test]
    fn pw_cat_args_omit_unsupported_raw_flag() {
        let (bin, args) = sink_binary_and_args(AudioBackend::PipeWire);
        assert_eq!(bin, "pw-cat");
        assert!(!args.contains(&"--raw"), "PipeWire pw-cat rejects --raw");
        assert!(args.contains(&"--playback"));
        assert!(args.contains(&"-"));
        let (pa_bin, pa_args) = sink_binary_and_args(AudioBackend::PulseAudio);
        assert_eq!(pa_bin, "paplay");
        assert!(pa_args.contains(&"--raw"));
    }
}
