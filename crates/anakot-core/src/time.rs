//! Exact rational timebase for frame-accurate NLE timeline arithmetic.

use serde::{Deserialize, Deserializer, Serialize};
use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, Neg, Sub};

/// Default high-resolution tick base when converting arbitrary floating-point
/// seconds into rational time (divisible by 24, 25, 30, 48, 50, 60, 120, and 1000).
pub const DEFAULT_TIMEBASE: i64 = 60_000;

/// Exact rational timestamp (`num / den` seconds) kept in reduced canonical
/// form with `den > 0`. Deserialization validates `den != 0` and canonicalizes
/// sign and GCD so `Eq`, `Hash`, `Ord`, `to_seconds`, and `to_frames` always agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct RationalTime {
    pub num: i64,
    pub den: i64,
}

impl<'de> Deserialize<'de> for RationalTime {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct RawRationalTime {
            num: i64,
            den: i64,
        }
        let raw = RawRationalTime::deserialize(deserializer)?;
        if raw.den == 0 {
            return Err(serde::de::Error::custom(
                "RationalTime denominator cannot be zero",
            ));
        }
        Ok(RationalTime::new(raw.num, raw.den))
    }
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

/// Reduce and fit an `(i128, i128)` rational (`den > 0`) into `RationalTime`
/// without distorting its numeric value: if either reduced component exceeds
/// `i64::MAX`, both `num` and `den` are scaled down together by the SAME factor.
fn reduce_and_fit(mut num: i128, mut den: i128) -> RationalTime {
    if den == 0 || num == 0 {
        return RationalTime::zero();
    }
    if den < 0 {
        num = -num;
        den = -den;
    }
    let g = gcd_i128(num, den);
    num /= g;
    den /= g;

    let max_i64 = i64::MAX as i128;
    if num.abs() <= max_i64 && den <= max_i64 {
        return RationalTime {
            num: num as i64,
            den: den as i64,
        };
    }

    // Scale both components by the same divisor so the represented fraction
    // stays accurate instead of independently clamping the denominator.
    let largest = num.unsigned_abs().max(den as u128);
    let scale = (largest.div_ceil(max_i64 as u128) as i128).max(2);
    let scaled_num = if num >= 0 {
        (num + scale / 2) / scale
    } else {
        (num - scale / 2) / scale
    };
    let scaled_den = ((den + scale / 2) / scale).max(1);
    let g2 = gcd_i128(scaled_num, scaled_den);
    let final_num = (scaled_num / g2).clamp(i64::MIN as i128 + 1, max_i64);
    let final_den = (scaled_den / g2).clamp(1, max_i64);
    if final_num == 0 {
        RationalTime::zero()
    } else {
        RationalTime {
            num: final_num as i64,
            den: final_den as i64,
        }
    }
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
    /// Create a canonical reduced rational time. Falls back to zero when
    /// `den == 0` so arithmetic can never divide by zero.
    pub fn new(num: i64, den: i64) -> Self {
        reduce_and_fit(num as i128, den as i128)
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
        reduce_and_fit(n, d)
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
        let clamped = ticks.clamp((i64::MIN + 1) as f64, i64::MAX as f64) as i64;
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

    /// Nearest integer frame index at `fps`, saturating cleanly to `i64::MIN..=i64::MAX`.
    pub fn to_frames(&self, fps: f64) -> i64 {
        if self.den == 0 {
            return 0;
        }
        let (fps_num, fps_den) = fps_to_rational(fps);
        let (mut n, mut d) = (self.num as i128, self.den as i128);
        if d < 0 {
            n = -n;
            d = -d;
        }
        let scaled = n.saturating_mul(fps_num as i128);
        let denom = d.saturating_mul(fps_den as i128).max(1);
        let frames = if scaled >= 0 {
            scaled.saturating_add(denom / 2) / denom
        } else {
            scaled.saturating_sub(denom / 2) / denom
        };
        frames.clamp(i64::MIN as i128, i64::MAX as i128) as i64
    }

    /// Snap this timestamp to the nearest exact frame boundary at `fps`.
    pub fn snap_to_fps(&self, fps: f64) -> Self {
        let frames = self.to_frames(fps);
        Self::from_frames(frames, fps)
    }

    /// Clamp non-negative (`max(self, 0)`).
    pub fn max_zero(self) -> Self {
        if self.to_seconds() < 0.0 {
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
        let a = Self::new(self.num, self.den);
        let b = Self::new(other.num, other.den);
        let lhs = (a.num as i128) * (b.den as i128);
        let rhs = (b.num as i128) * (a.den as i128);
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
        let a = Self::new(self.num, self.den);
        let b = Self::new(rhs.num, rhs.den);
        let a_den = a.den as i128;
        let b_den = b.den as i128;
        let g = gcd_i128(a_den, b_den);

        if let Some(lcm) = (a_den / g).checked_mul(b_den) {
            if let (Some(lhs_part), Some(rhs_part)) = (
                (a.num as i128).checked_mul(b_den / g),
                (b.num as i128).checked_mul(a_den / g),
            ) {
                if let Some(num) = lhs_part.checked_add(rhs_part) {
                    return reduce_and_fit(num, lcm);
                }
            }
        }

        // Ultra-extreme i128 overflow fallback: preserve value via f64 sum on DEFAULT_TIMEBASE.
        Self::from_seconds(a.to_seconds() + b.to_seconds())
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
        Self::new(self.num.saturating_neg(), self.den)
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
        assert_eq!(
            snapped - RationalTime::from_frames(15, 30.0),
            RationalTime::new(1, 1)
        );
        assert_eq!(
            RationalTime::from_frames(3661 * 30 + 14, 30.0).format_timecode(30.0),
            "01:01:01.14"
        );
    }

    #[test]
    fn review1_medium2_deserialize_canonicalizes_and_rejects_zero_den() {
        // den == 0 must be rejected.
        assert!(serde_json::from_str::<RationalTime>(r#"{"num":5,"den":0}"#).is_err());

        // Negative den canonicalizes so to_seconds, to_frames, and Ord all agree.
        let neg: RationalTime = serde_json::from_str(r#"{"num":5,"den":-2}"#).unwrap();
        assert_eq!(neg, RationalTime::new(-5, 2));
        assert!((neg.to_seconds() - (-2.5)).abs() < 1e-12);
        assert_eq!(neg.to_frames(30.0), -75);
        assert_eq!(neg.cmp(&RationalTime::zero()), Ordering::Less);

        // Unreduced fraction canonicalizes so Eq and Ord agree.
        let unreduced: RationalTime = serde_json::from_str(r#"{"num":2,"den":4}"#).unwrap();
        let reduced = RationalTime::new(1, 2);
        assert_eq!(unreduced, reduced);
        assert_eq!(unreduced.cmp(&reduced), Ordering::Equal);
    }

    #[test]
    fn review1_medium2_to_frames_saturates_and_add_preserves_value_on_large_lcm() {
        // to_frames saturates cleanly to i64::MAX rather than wrapping negative.
        assert_eq!(RationalTime::new(i64::MAX, 1).to_frames(30.0), i64::MAX);
        assert_eq!(RationalTime::new(i64::MIN + 1, 1).to_frames(30.0), i64::MIN);

        // Large coprime denominators whose lcm > i64::MAX scale num and den together.
        let a = RationalTime::new(1, 4_000_000_007);
        let b = RationalTime::new(1, 4_000_000_009);
        let sum = a + b;
        let expected = a.to_seconds() + b.to_seconds();
        let rel_err = (sum.to_seconds() - expected).abs() / expected;
        assert!(
            rel_err < 1e-6,
            "sum={} ({:.12e}) expected {:.12e} rel_err={rel_err}",
            sum,
            sum.to_seconds(),
            expected
        );
    }
}
