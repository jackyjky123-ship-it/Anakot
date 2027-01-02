//! PCM waveform peak extraction and stereo dB audio level metering.

use crate::MediaError;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{OnceLock, RwLock};

static FFMPEG_BINARY_OVERRIDE: OnceLock<RwLock<Option<PathBuf>>> = OnceLock::new();

fn override_lock() -> &'static RwLock<Option<PathBuf>> {
    FFMPEG_BINARY_OVERRIDE.get_or_init(|| RwLock::new(None))
}

/// Set or clear a process-wide override for the `ffmpeg` binary path.
/// Blank/whitespace paths normalize to `None` (auto-detect).
pub fn set_ffmpeg_binary_override(path: Option<PathBuf>) {
    let normalized = path.and_then(|p| {
        let s = p.to_string_lossy();
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(PathBuf::from(trimmed))
        }
    });
    if let Ok(mut guard) = override_lock().write() {
        *guard = normalized;
    }
}

/// Return the currently configured `ffmpeg` binary override, if any.
pub fn ffmpeg_binary_override() -> Option<PathBuf> {
    override_lock().read().ok().and_then(|g| g.clone())
}

fn auto_detect_ffmpeg_binary() -> Result<PathBuf, MediaError> {
    if let Ok(path) = which::which("ffmpeg") {
        return Ok(path);
    }
    if let Some(home) = std::env::var_os("HOME") {
        let local = PathBuf::from(home).join(".local/bin/ffmpeg");
        if local.is_file() {
            return Ok(local);
        }
    }
    Err(MediaError::ToolMissing("ffmpeg"))
}

fn parse_ffmpeg_version_line(stdout: &str) -> Option<String> {
    let line = stdout.lines().map(str::trim).find(|l| !l.is_empty())?;
    if let Some(rest) = line.strip_prefix("ffmpeg version ") {
        let token = rest.split_whitespace().next().unwrap_or(rest).trim();
        if !token.is_empty() {
            let capped: String = token.chars().take(36).collect();
            return Some(format!("ffmpeg {capped}"));
        }
    }
    let capped: String = line.chars().take(48).collect();
    Some(capped)
}

/// Run `<ffmpeg> -version` to validate an explicit override path (or auto-detected
/// `ffmpeg` when `override_path` is `None`/blank). Returns `(resolved_path, version_summary)`.
pub fn probe_ffmpeg_version(override_path: Option<&Path>) -> Result<(PathBuf, String), String> {
    let explicit = override_path.and_then(|p| {
        let s = p.to_string_lossy();
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(PathBuf::from(trimmed))
        }
    });
    let binary = match explicit {
        Some(custom) => {
            if !custom.is_file() {
                return Err(format!("Executable not found: {}", custom.display()));
            }
            custom
        }
        None => auto_detect_ffmpeg_binary().map_err(|_| "ffmpeg not found on PATH".to_string())?,
    };

    let output = Command::new(&binary)
        .arg("-version")
        .output()
        .map_err(|err| format!("Failed to run {}: {err}", binary.display()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = stderr.trim();
        if msg.is_empty() {
            return Err(format!("Exited with status {}", output.status));
        }
        return Err(format!("Exited with status {}: {msg}", output.status));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let version =
        parse_ffmpeg_version_line(&stdout).unwrap_or_else(|| "ffmpeg (unknown version)".to_string());
    Ok((binary, version))
}

/// Default number of waveform buckets used by the timeline UI.
pub const WAVEFORM_BUCKETS: usize = 200;
/// Mono sample rate used when decoding audio to raw PCM for waveform peaks.
pub const WAVEFORM_SAMPLE_RATE: u32 = 8_000;
/// Floor level in dBFS for the stereo timeline meter.
pub const METER_FLOOR_DB: f32 = -60.0;

/// Reduce mono PCM `i16` samples into `bucket_count` normalized peaks in `0.0..=1.0`.
pub fn compute_peaks_from_pcm_i16(samples: &[i16], bucket_count: usize) -> Vec<f32> {
    if bucket_count == 0 {
        return Vec::new();
    }
    if samples.is_empty() {
        return vec![0.0; bucket_count];
    }

    let mut peaks = vec![0.0_f32; bucket_count];
    let len = samples.len() as u128;
    let buckets = bucket_count as u128;

    for (idx, sample) in samples.iter().enumerate() {
        let bucket = (((idx as u128) * buckets) / len) as usize;
        let bucket = bucket.min(bucket_count - 1);
        let amplitude = f32::from(*sample) / f32::from(i16::MAX);
        let magnitude = amplitude.abs().min(1.0);
        if magnitude > peaks[bucket] {
            peaks[bucket] = magnitude;
        }
    }

    peaks
}

/// Convert linear peak amplitude (`0.0..=1.0`) to dBFS clamped to `[METER_FLOOR_DB, 0.0]`.
pub fn linear_to_db(amplitude: f32) -> f32 {
    if !amplitude.is_finite() || amplitude <= 1e-4 {
        return METER_FLOOR_DB;
    }
    (20.0 * amplitude.clamp(1e-4, 1.0).log10()).clamp(METER_FLOOR_DB, 0.0)
}

/// Convert dBFS in `[-60.0, 0.0]` to normalized bar height in `0.0..=1.0`.
pub fn db_to_meter_norm(db: f32) -> f32 {
    if !db.is_finite() {
        return 0.0;
    }
    ((db - METER_FLOOR_DB) / -METER_FLOOR_DB).clamp(0.0, 1.0)
}

/// Compute left/right peak levels in dBFS from interleaved stereo PCM `i16` frames.
pub fn stereo_peak_db_from_pcm_i16(interleaved_stereo: &[i16]) -> (f32, f32) {
    let mut peak_l = 0.0_f32;
    let mut peak_r = 0.0_f32;
    for pair in interleaved_stereo.as_chunks::<2>().0 {
        let l = (f32::from(pair[0]) / f32::from(i16::MAX)).abs().min(1.0);
        let r = (f32::from(pair[1]) / f32::from(i16::MAX)).abs().min(1.0);
        if l > peak_l {
            peak_l = l;
        }
        if r > peak_r {
            peak_r = r;
        }
    }
    (linear_to_db(peak_l), linear_to_db(peak_r))
}

/// Locate the `ffmpeg` binary using the configured override (when set) or
/// `PATH` (with `~/.local/bin/ffmpeg` fallback for desktop launchers that don't
/// source shell profiles).
pub fn ffmpeg_binary() -> Result<std::path::PathBuf, MediaError> {
    if let Some(custom) = ffmpeg_binary_override() {
        if custom.is_file() {
            return Ok(custom);
        }
        return Err(MediaError::ToolMissing("ffmpeg"));
    }
    auto_detect_ffmpeg_binary()
}

/// Decode the audio stream of `path` to mono `s16le` PCM with FFmpeg and reduce
/// it to `bucket_count` normalized waveform peaks.
pub fn extract_waveform_peaks(
    path: impl AsRef<Path>,
    bucket_count: usize,
) -> Result<Vec<f32>, MediaError> {
    let path = path.as_ref();
    let binary = ffmpeg_binary()?;

    let output = Command::new(binary)
        .args(["-v", "error", "-i"])
        .arg(path)
        .args([
            "-vn",
            "-ac",
            "1",
            "-ar",
            &WAVEFORM_SAMPLE_RATE.to_string(),
            "-f",
            "s16le",
            "-",
        ])
        .output()
        .map_err(MediaError::Io)?;

    if !output.status.success() {
        return Err(MediaError::Ffmpeg(format!(
            "waveform decode failed for {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }

    let samples: Vec<i16> = output
        .stdout
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| i16::from_le_bytes(*pair))
        .collect();

    Ok(compute_peaks_from_pcm_i16(&samples, bucket_count))
}

/// Convenience wrapper using the canonical 200-bucket resolution.
pub fn extract_waveform_peaks_default(path: impl AsRef<Path>) -> Result<Vec<f32>, MediaError> {
    extract_waveform_peaks(path, WAVEFORM_BUCKETS)
}

/// Adaptive high-resolution waveform extraction scaled to clip duration
/// (~48 buckets/sec, clamped to `[200, 4096]`) so long clips keep crisp detail
/// when zoomed in on the timeline.
pub fn extract_waveform_peaks_for_duration(
    path: impl AsRef<Path>,
    duration_sec: f64,
) -> Result<Vec<f32>, MediaError> {
    let buckets = if duration_sec.is_finite() && duration_sec > 0.0 {
        ((duration_sec * 48.0).round() as usize).clamp(WAVEFORM_BUCKETS, 4096)
    } else {
        WAVEFORM_BUCKETS
    };
    extract_waveform_peaks(path, buckets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn produces_requested_bucket_count_and_handles_full_scale() {
        let samples = vec![i16::MAX; 4_000];
        let peaks = compute_peaks_from_pcm_i16(&samples, 200);
        assert_eq!(peaks.len(), 200);
        assert!(peaks.iter().all(|p| (*p - 1.0).abs() < f32::EPSILON));

        let silence = vec![0_i16; 400];
        assert!(compute_peaks_from_pcm_i16(&silence, 50)
            .iter()
            .all(|p| *p == 0.0));
    }

    #[test]
    fn stereo_db_meter_conversion_is_accurate() {
        let (l, r) = stereo_peak_db_from_pcm_i16(&[i16::MAX, 0, 16_384, 16_384]);
        assert!((l - 0.0).abs() < 1e-3);
        assert!((r - (-6.02)).abs() < 0.1);
        assert_eq!(db_to_meter_norm(0.0), 1.0);
        assert_eq!(db_to_meter_norm(-60.0), 0.0);
        assert!((db_to_meter_norm(-30.0) - 0.5).abs() < 1e-4);
    }

    #[test]
    fn ffmpeg_override_resolution_sibling_ffprobe_and_missing_path() {
        use std::sync::Mutex;
        static TEST_LOCK: Mutex<()> = Mutex::new(());
        let _lock = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());

        struct ResetGuard;
        impl Drop for ResetGuard {
            fn drop(&mut self) {
                set_ffmpeg_binary_override(None);
            }
        }
        let _guard = ResetGuard;

        let tmp = tempfile::tempdir().unwrap();
        let fake_ffmpeg = tmp.path().join("ffmpeg");
        let fake_ffprobe = tmp.path().join("ffprobe");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::write(
                &fake_ffmpeg,
                "#!/bin/sh\necho 'ffmpeg version 7.1.2-anakot Copyright (c) FFmpeg'\n",
            )
            .unwrap();
            std::fs::write(&fake_ffprobe, "#!/bin/sh\necho 'ffprobe version 7.1.2'\n").unwrap();
            std::fs::set_permissions(&fake_ffmpeg, std::fs::Permissions::from_mode(0o755)).unwrap();
            std::fs::set_permissions(&fake_ffprobe, std::fs::Permissions::from_mode(0o755))
                .unwrap();
        }
        #[cfg(not(unix))]
        {
            std::fs::write(&fake_ffmpeg, "").unwrap();
            std::fs::write(&fake_ffprobe, "").unwrap();
        }

        // Blank override normalizes to None.
        set_ffmpeg_binary_override(Some(PathBuf::from("   ")));
        assert!(ffmpeg_binary_override().is_none());

        // Valid custom ffmpeg resolves both ffmpeg and sibling ffprobe.
        set_ffmpeg_binary_override(Some(fake_ffmpeg.clone()));
        assert_eq!(ffmpeg_binary().unwrap(), fake_ffmpeg);
        assert_eq!(crate::probe::ffprobe_binary().unwrap(), fake_ffprobe);

        #[cfg(unix)]
        {
            let (resolved, ver) = probe_ffmpeg_version(Some(&fake_ffmpeg)).unwrap();
            assert_eq!(resolved, fake_ffmpeg);
            assert_eq!(ver, "ffmpeg 7.1.2-anakot");
        }

        // Explicit missing override fails cleanly instead of falling back silently.
        let missing = tmp.path().join("does-not-exist-ffmpeg");
        set_ffmpeg_binary_override(Some(missing.clone()));
        assert!(matches!(
            ffmpeg_binary(),
            Err(MediaError::ToolMissing("ffmpeg"))
        ));
        let err = probe_ffmpeg_version(Some(&missing)).unwrap_err();
        assert!(err.contains("Executable not found"), "unexpected err: {err}");
    }
}
