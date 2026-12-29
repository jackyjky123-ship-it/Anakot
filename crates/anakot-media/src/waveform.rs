//! PCM waveform peak extraction and stereo dB audio level metering.

use crate::MediaError;
use std::path::Path;
use std::process::Command;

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

/// Locate the `ffmpeg` binary on `PATH` (with `~/.local/bin/ffmpeg` fallback
/// for desktop launchers that don't source shell profiles).
pub fn ffmpeg_binary() -> Result<std::path::PathBuf, MediaError> {
    if let Ok(path) = which::which("ffmpeg") {
        return Ok(path);
    }
    if let Some(home) = std::env::var_os("HOME") {
        let local = std::path::PathBuf::from(home).join(".local/bin/ffmpeg");
        if local.is_file() {
            return Ok(local);
        }
    }
    Err(MediaError::ToolMissing("ffmpeg"))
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
}
