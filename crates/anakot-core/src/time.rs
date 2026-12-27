//! Exact rational timebase for frame-accurate NLE timeline arithmetic.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, Neg, Sub};

/// Default high-resolution tick base when converting arbitrary floating-point
/// seconds into rational time (divisible by 24, 25, 30, 48, 50, 60, 120, and 1000).
pub const DEFAULT_TIMEBASE: i64 = 60_000;

/// Exact rational timestamp (`num / den` seconds) kept in reduced canonical
/// form with `den > 0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RationalTime {
    pub num: i64,
    pub den: i64,
}

fn gcd_i128(mut a: i128, mut b: i128) -> i128 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a.max(1)
}

/// Convert a decimal frame rate (including common NTSC rates 23.976, 29.97, 59.94)
/// into an exact `(fps_num, fps_den)` rational pair.
pub fn fps_to_rational(fps: f64) -> (i64, i64) {
    if !fps.is_finite() || fps <= 0.0 {
        return (30, 1);
    }
    if (fps - 23.976).abs() < 0.005 {
        return (24_000, 1001);
    }
    if (fps - 29.97).abs() < 0.005 {
        return (30_000, 1001);
    }
    if (fps - 59.94).abs() < 0.005 {
        return (60_000, 1001);
    }
    if (fps - 119.88).abs() < 0.01 {
        return (120_000, 1001);
    }
    let rounded = fps.round();
    if (fps - rounded).abs() < 1e-6 && (1.0..=10_000.0).contains(&rounded) {
        return (rounded as i64, 1);
    }
    let scaled = (fps * 1000.0).round().max(1.0) as i64;
    let g = gcd_i128(scaled as i128, 1000) as i64;
    (scaled / g, 1000 / g)
}

impl RationalTime {
    /// Create a canonical reduced rational time. Falls back to `den = 1` when
    /// `den == 0` so arithmetic can never divide by zero.
    pub fn new(num: i64, den: i64) -> Self {
        if den == 0 {
            return Self { num: 0, den: 1 };
        }
        let mut n = num as i128;
        let mut d = den as i128;
        if d < 0 {
            n = -n;
            d = -d;
        }
        if n == 0 {
            return Self { num: 0, den: 1 };
        }
        let g = gcd_i128(n, d);
        n /= g;
        d /= g;
        Self {
            num: n.clamp(i64::MIN as i128, i64::MAX as i128) as i64,
            den: d.clamp(1, i64::MAX as i128) as i64,
        }
    }

    /// Zero seconds (`0/1`).
    pub const fn zero() -> Self {
        Self { num: 0, den: 1 }
    }

    /// Build from an exact frame count and decimal/NTSC frame rate.
    pub fn from_frames(frames: i64, fps: f64) -> Self {
        let (fps_num, fps_den) = fps_to_rational(fps);
        Self::from_rational_fps(frames, fps_num, fps_den)
    }

    /// Build from a frame count and an explicit rational FPS (`fps_num / fps_den`).
    pub fn from_rational_fps(frames: i64, fps_num: i64, fps_den: i64) -> Self {
        if fps_num <= 0 || fps_den <= 0 {
            return Self::zero();
        }
        let n = (frames as i128).saturating_mul(fps_den as i128);
        let d = fps_num as i128;
        let g = gcd_i128(n, d);
        Self {
            num: (n / g).clamp(i64::MIN as i128, i64::MAX as i128) as i64,
            den: (d / g).clamp(1, i64::MAX as i128) as i64,
        }
    }

    /// Quantize floating-point seconds onto `DEFAULT_TIMEBASE`.
    pub fn from_seconds(seconds: f64) -> Self {
        Self::from_seconds_with_base(seconds, DEFAULT_TIMEBASE)
    }

    /// Quantize floating-point seconds onto an explicit integer tick base.
    pub fn from_seconds_with_base(seconds: f64, timebase: i64) -> Self {
        if !seconds.is_finite() || timebase <= 0 {
            return Self::zero();
        }
        let ticks = (seconds * timebase as f64).round();
        let clamped = ticks.clamp(i64::MIN as f64, i64::MAX as f64) as i64;
        Self::new(clamped, timebase)
    }

    /// Convert to floating-point seconds.
    pub fn to_seconds(&self) -> f64 {
        if self.den == 0 {
            0.0
        } else {
            self.num as f64 / self.den as f64
        }
    }

    /// Nearest integer frame index at `fps`.
    pub fn to_frames(&self, fps: f64) -> i64 {
        let (fps_num, fps_den) = fps_to_rational(fps);
        let scaled = (self.num as i128) * (fps_num as i128);
        let denom = (self.den.max(1) as i128) * (fps_den as i128);
        if scaled >= 0 {
            ((scaled + denom / 2) / denom) as i64
        } else {
            ((scaled - denom / 2) / denom) as i64
        }
    }

    /// Snap this timestamp to the nearest exact frame boundary at `fps`.
    pub fn snap_to_fps(&self, fps: f64) -> Self {
        let frames = self.to_frames(fps);
        Self::from_frames(frames, fps)
    }

    /// Clamp non-negative (`max(self, 0)`).
    pub fn max_zero(self) -> Self {
        if self.num < 0 {
            Self::zero()
        } else {
            self
        }
    }

    /// Format as tabular `HH:MM:SS.FF` timecode for the transport bar.
    pub fn format_timecode(&self, fps: f64) -> String {
        let safe_fps = if fps.is_finite() && fps >= 1.0 {
            fps.round() as i64
        } else {
            30
        };
        let total_frames = self.max_zero().to_frames(fps).max(0);
        let frames = total_frames % safe_fps;
        let total_secs = total_frames / safe_fps;
        let secs = total_secs % 60;
        let mins = (total_secs / 60) % 60;
        let hours = total_secs / 3600;
        format!("{hours:02}:{mins:02}:{secs:02}.{frames:02}")
    }
}

impl Default for RationalTime {
    fn default() -> Self {
        Self::zero()
    }
}

impl Ord for RationalTime {
    fn cmp(&self, other: &Self) -> Ordering {
        let lhs = (self.num as i128) * (other.den.max(1) as i128);
        let rhs = (other.num as i128) * (self.den.max(1) as i128);
        lhs.cmp(&rhs)
    }
}

impl PartialOrd for RationalTime {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Add for RationalTime {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        let a_den = self.den.max(1) as i128;
        let b_den = rhs.den.max(1) as i128;
        let g = gcd_i128(a_den, b_den);
        let lcm = (a_den / g).saturating_mul(b_den);
        let num = (self.num as i128)
            .saturating_mul(b_den / g)
            .saturating_add((rhs.num as i128).saturating_mul(a_den / g));
        let red = gcd_i128(num, lcm);
        Self {
            num: (num / red).clamp(i64::MIN as i128, i64::MAX as i128) as i64,
            den: (lcm / red).clamp(1, i64::MAX as i128) as i64,
        }
    }
}

impl Sub for RationalTime {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        self + (-rhs)
    }
}

impl Neg for RationalTime {
    type Output = Self;

    fn neg(self) -> Self::Output {
        Self {
            num: self.num.saturating_neg(),
            den: self.den.max(1),
        }
    }
}

impl fmt::Display for RationalTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}s", self.num, self.den)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalizes_and_reduces_fractions() {
        assert_eq!(RationalTime::new(60, 30), RationalTime { num: 2, den: 1 });
        assert_eq!(RationalTime::new(-15, -30), RationalTime { num: 1, den: 2 });
        assert_eq!(RationalTime::new(15, -30), RationalTime { num: -1, den: 2 });
        assert_eq!(RationalTime::new(0, 99), RationalTime::zero());
        assert_eq!(RationalTime::new(5, 0), RationalTime::zero());
    }

    #[test]
    fn exact_frame_arithmetic_avoids_float_drift() {
        let mut t = RationalTime::zero();
        let one_frame = RationalTime::from_frames(1, 30.0);
        for _ in 0..300 {
            t = t + one_frame;
        }
        assert_eq!(t, RationalTime::new(10, 1));
        assert_eq!(t.to_frames(30.0), 300);
        assert!((t.to_seconds() - 10.0).abs() < 1e-12);
    }

    #[test]
    fn ntsc_fractional_fps_is_exact() {
        let t = RationalTime::from_frames(30_000, 29.97);
        assert_eq!(t, RationalTime::new(1001, 1));
        assert_eq!(t.to_frames(29.97), 30_000);
    }

    #[test]
    fn snap_and_ordering_and_timecode_work() {
        let raw = RationalTime::from_seconds(1.516);
        let snapped = raw.snap_to_fps(30.0);
        assert_eq!(snapped, RationalTime::from_frames(45, 30.0));
        assert!(RationalTime::from_frames(44, 30.0) < snapped);
        assert_eq!(snapped - RationalTime::from_frames(15, 30.0), RationalTime::new(1, 1));
        assert_eq!(
            RationalTime::from_frames(3661 * 30 + 14, 30.0).format_timecode(30.0),
            "01:01:01.14"
        );
    }
}
