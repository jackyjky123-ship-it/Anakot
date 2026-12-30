//! Shrimply-parity property, modifier, and transition ecosystem for Anakot Native.
//!
//! Provides:
//! - 28 categorized GPU [`VisualModifier`] effects (Color & Tone, Blur & Focus,
//!   Transform & Geometry, Stylize & Effects, Keying & Masking).
//! - 13 [`AudioModifier`] effects (Gain, Pan, Parametric EQ, Compressor, Limiter,
//!   Noise Gate, Filter, Reverb, Echo, Pitch Shift, Stereo Width, Denoise,
//!   Loudness Normalize).
//! - 29 Shrimply-parity [`TransitionPreset`] presets + [`ClipTransitions`] with
//!   easing and intro/outro `linked` support while keeping legacy [`TransitionKind`]
//!   backward-compatible.
//! - Data-driven [`modifier_catalog`] and [`ModifierParamSpec`] reflection so UI
//!   panels can render sliders, toggles, color swatches, and choice selectors for
//!   every modifier automatically.
//! - Undo-friendly stack operations (`add`/`remove`/`toggle`/`move`/`update`/`reset`),
//!   `copy_modifiers`, `paste_modifiers`, `replace_clip_properties`,
//!   `toggle_property_keyframe`, and `evaluate_clip_property_at`.

use crate::project::{
    eval_easing, BlendMode, Clip, ClipTransform, ColorKeyframe, EasingType, Keyframe,
    ProjectManifest, StepKeyframe, Transition, TransitionKind, TransitionPlacement,
};
use crate::timeline_edit::TimelineEditError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

fn default_true() -> bool {
    true
}

fn default_one_f32() -> f32 {
    1.0
}

fn default_half_f32() -> f32 {
    0.5
}

fn default_rgb_zero() -> [f32; 3] {
    [0.0, 0.0, 0.0]
}

fn default_rgb_one() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

fn default_shadow_rgba() -> [f32; 4] {
    [0.0, 0.0, 0.0, 0.65]
}

fn default_duotone_shadow() -> [f32; 4] {
    [0.08, 0.12, 0.24, 1.0]
}

fn default_duotone_highlight() -> [f32; 4] {
    [0.98, 0.45, 0.32, 1.0]
}

fn default_outline_rgba() -> [f32; 4] {
    [1.0, 1.0, 1.0, 1.0]
}

fn default_chroma_green() -> [f32; 4] {
    [0.0, 0.85, 0.2, 1.0]
}

fn default_posterize_levels() -> f32 {
    6.0
}

fn default_blur_radius() -> f32 {
    6.0
}

fn default_radial_strength() -> f32 {
    0.15
}

fn default_sharpen_amount() -> f32 {
    0.5
}

fn default_shake_amp() -> f32 {
    12.0
}

fn default_shake_freq() -> f32 {
    4.0
}

fn default_shake_rot() -> f32 {
    1.5
}

fn default_fisheye_strength() -> f32 {
    0.35
}

fn default_wave_amp() -> f32 {
    0.015
}

fn default_wave_freq() -> f32 {
    18.0
}

fn default_wave_speed() -> f32 {
    3.0
}

fn default_bloom_threshold() -> f32 {
    0.7
}

fn default_bloom_intensity() -> f32 {
    0.6
}

fn default_bloom_radius() -> f32 {
    8.0
}

fn default_shadow_offset() -> f32 {
    8.0
}

fn default_outline_width() -> f32 {
    3.0
}

fn default_ca_offset() -> f32 {
    4.0
}

fn default_glitch_intensity() -> f32 {
    0.35
}

fn default_glitch_block() -> f32 {
    18.0
}

fn default_glitch_rgb() -> f32 {
    6.0
}

fn default_grain_intensity() -> f32 {
    0.18
}

fn default_pixel_block() -> f32 {
    10.0
}

fn default_halftone_dot() -> f32 {
    6.0
}

fn default_crt_density() -> f32 {
    240.0
}

fn default_crt_opacity() -> f32 {
    0.25
}

fn default_chroma_sim() -> f32 {
    0.28
}

fn default_chroma_smooth() -> f32 {
    0.08
}

fn default_chroma_spill() -> f32 {
    0.35
}

fn default_mask_feather() -> f32 {
    0.04
}

fn default_eq_mid_freq() -> f32 {
    1000.0
}

fn default_comp_thresh() -> f32 {
    -18.0
}

fn default_comp_ratio() -> f32 {
    4.0
}

fn default_comp_attack() -> f32 {
    10.0
}

fn default_comp_release() -> f32 {
    120.0
}

fn default_limiter_ceiling() -> f32 {
    -1.0
}

fn default_gate_thresh() -> f32 {
    -40.0
}

fn default_gate_range() -> f32 {
    -24.0
}

fn default_filter_cutoff() -> f32 {
    1200.0
}

fn default_filter_res() -> f32 {
    0.707
}

fn default_reverb_mix() -> f32 {
    0.25
}

fn default_echo_delay() -> f32 {
    250.0
}

fn default_echo_feedback() -> f32 {
    0.35
}

fn default_denoise_strength() -> f32 {
    0.4
}

fn default_target_lufs() -> f32 {
    -14.0
}

fn sanitize_f32(v: f32, default: f32, min: f32, max: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        default
    }
}

fn sanitize_rgb(rgb: &mut [f32; 3], default: f32, min: f32, max: f32) {
    for c in rgb.iter_mut() {
        *c = sanitize_f32(*c, default, min, max);
    }
}

fn sanitize_rgba(rgba: &mut [f32; 4], default: [f32; 4]) {
    for (i, c) in rgba.iter_mut().enumerate() {
        *c = sanitize_f32(*c, default[i], 0.0, 1.0);
    }
}

/// High-level grouping for the searchable `+ Add Modifier` UI popover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModifierCategory {
    ColorTone,
    BlurFocus,
    TransformGeometry,
    StylizeEffects,
    KeyingMasking,
    AudioEffects,
}

impl ModifierCategory {
    pub const fn label(self) -> &'static str {
        match self {
            Self::ColorTone => "Color & Tone",
            Self::BlurFocus => "Blur & Focus",
            Self::TransformGeometry => "Transform & Geometry",
            Self::StylizeEffects => "Stylize & Effects",
            Self::KeyingMasking => "Keying & Masking",
            Self::AudioEffects => "Audio Effects",
        }
    }

    pub const fn is_audio(self) -> bool {
        matches!(self, Self::AudioEffects)
    }

    pub const fn visual_categories() -> &'static [Self] {
        &[
            Self::ColorTone,
            Self::BlurFocus,
            Self::TransformGeometry,
            Self::StylizeEffects,
            Self::KeyingMasking,
        ]
    }
}

/// Geometry primitive for [`VisualModifierEffect::ShapeMask`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeMaskKind {
    #[default]
    Rect,
    Ellipse,
}

/// Filter topology for [`AudioModifierEffect::Filter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioFilterKind {
    #[default]
    LowPass,
    HighPass,
    BandPass,
}

/// Stackable GPU visual modifier attached to a [`Clip`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisualModifier {
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub effect: VisualModifierEffect,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub keyframes: BTreeMap<String, Vec<Keyframe>>,
}

impl VisualModifier {
    pub fn new(id: impl Into<String>, effect: VisualModifierEffect) -> Self {
        Self {
            id: id.into(),
            enabled: true,
            effect,
            keyframes: BTreeMap::new(),
        }
    }

    pub fn sanitize(&mut self) {
        self.effect.sanitize();
    }
}

/// All 28 Shrimply-parity visual modifier effects executed live in `modifiers.slang`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum VisualModifierEffect {
    // --- Color & Tone ---
    #[serde(rename_all = "camelCase")]
    ColorCorrection {
        #[serde(default)]
        exposure: f32,
        #[serde(default)]
        brightness: f32,
        #[serde(default = "default_one_f32")]
        contrast: f32,
        #[serde(default = "default_one_f32")]
        saturation: f32,
        #[serde(default)]
        temperature: f32,
        #[serde(default)]
        tint: f32,
        #[serde(default)]
        hue: f32,
    },
    #[serde(rename_all = "camelCase")]
    ColorGrading {
        #[serde(default = "default_rgb_zero")]
        lift: [f32; 3],
        #[serde(default = "default_rgb_one")]
        gamma: [f32; 3],
        #[serde(default = "default_rgb_one")]
        gain: [f32; 3],
    },
    #[serde(rename_all = "camelCase")]
    Vignette {
        #[serde(default = "default_half_f32")]
        intensity: f32,
        #[serde(default = "default_half_f32")]
        softness: f32,
        #[serde(default = "default_one_f32")]
        roundness: f32,
    },
    #[serde(rename_all = "camelCase")]
    Invert {
        #[serde(default = "default_one_f32")]
        amount: f32,
    },
    #[serde(rename_all = "camelCase")]
    Duotone {
        #[serde(default = "default_duotone_shadow")]
        shadow_color: [f32; 4],
        #[serde(default = "default_duotone_highlight")]
        highlight_color: [f32; 4],
        #[serde(default = "default_one_f32")]
        mix: f32,
    },
    #[serde(rename_all = "camelCase")]
    Posterize {
        #[serde(default = "default_posterize_levels")]
        levels: f32,
    },
    #[serde(rename_all = "camelCase")]
    Threshold {
        #[serde(default = "default_half_f32")]
        cutoff: f32,
    },

    // --- Blur & Focus ---
    #[serde(rename_all = "camelCase")]
    GaussianBlur {
        #[serde(default = "default_blur_radius")]
        radius: f32,
    },
    #[serde(rename_all = "camelCase")]
    DirectionalBlur {
        #[serde(default = "default_blur_radius")]
        radius: f32,
        #[serde(default)]
        angle_deg: f32,
    },
    #[serde(rename_all = "camelCase")]
    RadialBlur {
        #[serde(default = "default_radial_strength")]
        strength: f32,
        #[serde(default = "default_half_f32")]
        center_x: f32,
        #[serde(default = "default_half_f32")]
        center_y: f32,
    },
    #[serde(rename_all = "camelCase")]
    Sharpen {
        #[serde(default = "default_sharpen_amount")]
        amount: f32,
    },

    // --- Transform & Geometry ---
    #[serde(rename_all = "camelCase")]
    Crop {
        #[serde(default)]
        top: f32,
        #[serde(default)]
        bottom: f32,
        #[serde(default)]
        left: f32,
        #[serde(default)]
        right: f32,
        #[serde(default)]
        feather: f32,
    },
    #[serde(rename_all = "camelCase")]
    CameraShake {
        #[serde(default = "default_shake_amp")]
        amplitude: f32,
        #[serde(default = "default_shake_freq")]
        frequency: f32,
        #[serde(default = "default_shake_rot")]
        rotation_deg: f32,
    },
    #[serde(rename_all = "camelCase")]
    Mirror {
        #[serde(default = "default_true")]
        horizontal: bool,
        #[serde(default)]
        vertical: bool,
    },
    #[serde(rename_all = "camelCase")]
    Fisheye {
        #[serde(default = "default_fisheye_strength")]
        strength: f32,
    },
    #[serde(rename_all = "camelCase")]
    WaveRipple {
        #[serde(default = "default_wave_amp")]
        amplitude: f32,
        #[serde(default = "default_wave_freq")]
        frequency: f32,
        #[serde(default = "default_wave_speed")]
        speed: f32,
    },

    // --- Stylize & Effects ---
    #[serde(rename_all = "camelCase")]
    GlowBloom {
        #[serde(default = "default_bloom_threshold")]
        threshold: f32,
        #[serde(default = "default_bloom_intensity")]
        intensity: f32,
        #[serde(default = "default_bloom_radius")]
        radius: f32,
    },
    #[serde(rename_all = "camelCase")]
    DropShadow {
        #[serde(default = "default_shadow_offset")]
        offset_x: f32,
        #[serde(default = "default_shadow_offset")]
        offset_y: f32,
        #[serde(default = "default_blur_radius")]
        blur: f32,
        #[serde(default = "default_shadow_rgba")]
        color: [f32; 4],
    },
    #[serde(rename_all = "camelCase")]
    AlphaOutline {
        #[serde(default = "default_outline_width")]
        width: f32,
        #[serde(default = "default_outline_rgba")]
        color: [f32; 4],
    },
    #[serde(rename_all = "camelCase")]
    ChromaticAberration {
        #[serde(default = "default_ca_offset")]
        offset_px: f32,
        #[serde(default)]
        angle_deg: f32,
    },
    #[serde(rename_all = "camelCase")]
    Glitch {
        #[serde(default = "default_glitch_intensity")]
        intensity: f32,
        #[serde(default = "default_glitch_block")]
        block_size: f32,
        #[serde(default = "default_glitch_rgb")]
        rgb_split: f32,
    },
    #[serde(rename_all = "camelCase")]
    FilmGrain {
        #[serde(default = "default_grain_intensity")]
        intensity: f32,
        #[serde(default = "default_one_f32")]
        size: f32,
    },
    #[serde(rename_all = "camelCase")]
    Pixelate {
        #[serde(default = "default_pixel_block")]
        block_size: f32,
    },
    #[serde(rename_all = "camelCase")]
    Halftone {
        #[serde(default = "default_halftone_dot")]
        dot_size: f32,
        #[serde(default = "default_one_f32")]
        contrast: f32,
    },
    #[serde(rename_all = "camelCase")]
    ScanlinesCrt {
        #[serde(default = "default_crt_density")]
        density: f32,
        #[serde(default = "default_crt_opacity")]
        opacity: f32,
        #[serde(default)]
        curvature: f32,
    },

    // --- Keying & Masking ---
    #[serde(rename_all = "camelCase")]
    ChromaKey {
        #[serde(default = "default_chroma_green")]
        key_color: [f32; 4],
        #[serde(default = "default_chroma_sim")]
        similarity: f32,
        #[serde(default = "default_chroma_smooth")]
        smoothness: f32,
        #[serde(default = "default_chroma_spill")]
        spill_suppression: f32,
    },
    #[serde(rename_all = "camelCase")]
    LumaKey {
        #[serde(default)]
        min_luma: f32,
        #[serde(default = "default_one_f32")]
        max_luma: f32,
        #[serde(default = "default_mask_feather")]
        feather: f32,
    },
    #[serde(rename_all = "camelCase")]
    ShapeMask {
        #[serde(default)]
        shape: ShapeMaskKind,
        #[serde(default = "default_half_f32")]
        x: f32,
        #[serde(default = "default_half_f32")]
        y: f32,
        #[serde(default = "default_half_f32")]
        w: f32,
        #[serde(default = "default_half_f32")]
        h: f32,
        #[serde(default = "default_mask_feather")]
        feather: f32,
        #[serde(default)]
        invert: bool,
    },
}

/// Stackable audio modifier attached to an audio [`Clip`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioModifier {
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub effect: AudioModifierEffect,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub keyframes: BTreeMap<String, Vec<Keyframe>>,
}

impl AudioModifier {
    pub fn new(id: impl Into<String>, effect: AudioModifierEffect) -> Self {
        Self {
            id: id.into(),
            enabled: true,
            effect,
            keyframes: BTreeMap::new(),
        }
    }

    pub fn sanitize(&mut self) {
        self.effect.sanitize();
    }
}

/// All 13 Shrimply-parity audio modifier effects.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AudioModifierEffect {
    #[serde(rename_all = "camelCase")]
    Gain {
        #[serde(default)]
        db: f32,
    },
    #[serde(rename_all = "camelCase")]
    Pan {
        #[serde(default)]
        pan: f32,
    },
    #[serde(rename_all = "camelCase")]
    ParametricEq {
        #[serde(default)]
        low_db: f32,
        #[serde(default)]
        mid_db: f32,
        #[serde(default)]
        high_db: f32,
        #[serde(default = "default_eq_mid_freq")]
        mid_freq_hz: f32,
    },
    #[serde(rename_all = "camelCase")]
    Compressor {
        #[serde(default = "default_comp_thresh")]
        threshold_db: f32,
        #[serde(default = "default_comp_ratio")]
        ratio: f32,
        #[serde(default = "default_comp_attack")]
        attack_ms: f32,
        #[serde(default = "default_comp_release")]
        release_ms: f32,
    },
    #[serde(rename_all = "camelCase")]
    Limiter {
        #[serde(default = "default_limiter_ceiling")]
        ceiling_db: f32,
    },
    #[serde(rename_all = "camelCase")]
    NoiseGate {
        #[serde(default = "default_gate_thresh")]
        threshold_db: f32,
        #[serde(default = "default_gate_range")]
        range_db: f32,
    },
    #[serde(rename_all = "camelCase")]
    Filter {
        #[serde(default)]
        kind: AudioFilterKind,
        #[serde(default = "default_filter_cutoff")]
        cutoff_hz: f32,
        #[serde(default = "default_filter_res")]
        resonance: f32,
    },
    #[serde(rename_all = "camelCase")]
    Reverb {
        #[serde(default = "default_half_f32")]
        room_size: f32,
        #[serde(default = "default_half_f32")]
        damping: f32,
        #[serde(default = "default_reverb_mix")]
        mix: f32,
    },
    #[serde(rename_all = "camelCase")]
    Echo {
        #[serde(default = "default_echo_delay")]
        delay_ms: f32,
        #[serde(default = "default_echo_feedback")]
        feedback: f32,
        #[serde(default = "default_reverb_mix")]
        mix: f32,
    },
    #[serde(rename_all = "camelCase")]
    PitchShift {
        #[serde(default)]
        semitones: f32,
    },
    #[serde(rename_all = "camelCase")]
    StereoWidth {
        #[serde(default = "default_one_f32")]
        width: f32,
    },
    #[serde(rename_all = "camelCase")]
    Denoise {
        #[serde(default = "default_denoise_strength")]
        strength: f32,
    },
    #[serde(rename_all = "camelCase")]
    LoudnessNormalize {
        #[serde(default = "default_target_lufs")]
        target_lufs: f32,
    },
}

/// Expanded 29-preset Shrimply-parity transition catalog.
///
/// Kept alongside legacy [`TransitionKind`] (13 variants) so existing callers matching
/// `TransitionKind` exhaustively keep compiling while newer UI and GPU stages support
/// every Shrimply transition preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionPreset {
    #[default]
    None,
    Fade,
    Dissolve,
    SlideLeft,
    SlideRight,
    SlideUp,
    SlideDown,
    WhipPan,
    CrashZoom,
    Spin,
    BouncePush,
    Pop,
    Drop,
    Rise,
    Flip,
    Glitch,
    WipeLeft,
    WipeRight,
    WipeUp,
    WipeDown,
    Iris,
    ClockWipe,
    ZoomIn,
    ZoomOut,
    ZoomBlur,
    TvOnOff,
    Blur,
    Pixelate,
    Grid,
}

impl TransitionPreset {
    pub const fn all() -> &'static [Self] {
        &[
            Self::None,
            Self::Fade,
            Self::Dissolve,
            Self::SlideLeft,
            Self::SlideRight,
            Self::SlideUp,
            Self::SlideDown,
            Self::WhipPan,
            Self::CrashZoom,
            Self::Spin,
            Self::BouncePush,
            Self::Pop,
            Self::Drop,
            Self::Rise,
            Self::Flip,
            Self::Glitch,
            Self::WipeLeft,
            Self::WipeRight,
            Self::WipeUp,
            Self::WipeDown,
            Self::Iris,
            Self::ClockWipe,
            Self::ZoomIn,
            Self::ZoomOut,
            Self::ZoomBlur,
            Self::TvOnOff,
            Self::Blur,
            Self::Pixelate,
            Self::Grid,
        ]
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Fade => "Fade",
            Self::Dissolve => "Dissolve",
            Self::SlideLeft => "Slide Left",
            Self::SlideRight => "Slide Right",
            Self::SlideUp => "Slide Up",
            Self::SlideDown => "Slide Down",
            Self::WhipPan => "Whip Pan",
            Self::CrashZoom => "Crash Zoom",
            Self::Spin => "Spin",
            Self::BouncePush => "Bounce Push",
            Self::Pop => "Pop",
            Self::Drop => "Drop",
            Self::Rise => "Rise",
            Self::Flip => "Flip",
            Self::Glitch => "Glitch",
            Self::WipeLeft => "Wipe Left",
            Self::WipeRight => "Wipe Right",
            Self::WipeUp => "Wipe Up",
            Self::WipeDown => "Wipe Down",
            Self::Iris => "Iris",
            Self::ClockWipe => "Clock Wipe",
            Self::ZoomIn => "Zoom In",
            Self::ZoomOut => "Zoom Out",
            Self::ZoomBlur => "Zoom Blur",
            Self::TvOnOff => "TV On/Off",
            Self::Blur => "Blur",
            Self::Pixelate => "Pixelate",
            Self::Grid => "Grid",
        }
    }

    /// Map into the closest legacy 13-variant [`TransitionKind`].
    pub const fn to_legacy_kind(self) -> TransitionKind {
        match self {
            Self::None => TransitionKind::None,
            Self::Fade | Self::TvOnOff | Self::Blur | Self::Pixelate | Self::Grid => {
                TransitionKind::Fade
            }
            Self::Dissolve | Self::Glitch | Self::Iris | Self::ClockWipe | Self::Flip => {
                TransitionKind::Dissolve
            }
            Self::SlideLeft | Self::WhipPan | Self::BouncePush => TransitionKind::SlideLeft,
            Self::SlideRight => TransitionKind::SlideRight,
            Self::SlideUp | Self::Rise => TransitionKind::SlideUp,
            Self::SlideDown | Self::Drop => TransitionKind::SlideDown,
            Self::ZoomIn | Self::CrashZoom | Self::Pop | Self::Spin | Self::ZoomBlur => {
                TransitionKind::ZoomIn
            }
            Self::ZoomOut => TransitionKind::ZoomOut,
            Self::WipeLeft => TransitionKind::WipeLeft,
            Self::WipeRight => TransitionKind::WipeRight,
            Self::WipeUp => TransitionKind::WipeUp,
            Self::WipeDown => TransitionKind::WipeDown,
        }
    }

    /// Evaluate `(alpha, dx_px, dy_px)` for 2D overlay layers matching stage transitions.
    pub fn evaluate_overlay_transform(self, progress: f32, stage_w: f32, stage_h: f32) -> (f32, f32, f32) {
        let p = progress.clamp(0.0, 1.0);
        let inv = 1.0 - p;
        match self {
            Self::None => (1.0, 0.0, 0.0),
            Self::Fade
            | Self::Dissolve
            | Self::ZoomIn
            | Self::ZoomOut
            | Self::CrashZoom
            | Self::Pop
            | Self::Spin
            | Self::Flip
            | Self::ZoomBlur
            | Self::TvOnOff
            | Self::Blur
            | Self::Pixelate
            | Self::Grid => (p, 0.0, 0.0),
            Self::SlideLeft | Self::WhipPan | Self::BouncePush => (p.sqrt(), inv * stage_w, 0.0),
            Self::SlideRight => (p.sqrt(), -inv * stage_w, 0.0),
            Self::SlideUp | Self::Rise => (p.sqrt(), 0.0, inv * stage_h),
            Self::SlideDown | Self::Drop => (p.sqrt(), 0.0, -inv * stage_h),
            Self::WipeLeft
            | Self::WipeRight
            | Self::WipeUp
            | Self::WipeDown
            | Self::Iris
            | Self::ClockWipe
            | Self::Glitch => (p.sqrt(), 0.0, 0.0),
        }
    }
}

impl From<TransitionKind> for TransitionPreset {
    fn from(kind: TransitionKind) -> Self {
        match kind {
            TransitionKind::None => Self::None,
            TransitionKind::Fade => Self::Fade,
            TransitionKind::Dissolve => Self::Dissolve,
            TransitionKind::SlideLeft => Self::SlideLeft,
            TransitionKind::SlideRight => Self::SlideRight,
            TransitionKind::SlideUp => Self::SlideUp,
            TransitionKind::SlideDown => Self::SlideDown,
            TransitionKind::ZoomIn => Self::ZoomIn,
            TransitionKind::ZoomOut => Self::ZoomOut,
            TransitionKind::WipeLeft => Self::WipeLeft,
            TransitionKind::WipeRight => Self::WipeRight,
            TransitionKind::WipeUp => Self::WipeUp,
            TransitionKind::WipeDown => Self::WipeDown,
        }
    }
}

/// Structured Intro/Outro transitions bundle on [`Clip`] with `linked` toggle and easing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipTransitions {
    #[serde(default)]
    pub intro: TransitionPreset,
    #[serde(default)]
    pub intro_duration: f64,
    #[serde(default)]
    pub intro_easing: EasingType,
    #[serde(default)]
    pub outro: TransitionPreset,
    #[serde(default)]
    pub outro_duration: f64,
    #[serde(default)]
    pub outro_easing: EasingType,
    #[serde(default)]
    pub linked: bool,
}

impl Default for ClipTransitions {
    fn default() -> Self {
        Self {
            intro: TransitionPreset::None,
            intro_duration: 0.4,
            intro_easing: EasingType::EaseInOut,
            outro: TransitionPreset::None,
            outro_duration: 0.4,
            outro_easing: EasingType::EaseInOut,
            linked: false,
        }
    }
}

impl ClipTransitions {
    /// Extract effective transitions from a [`Clip`], preferring `clip.transitions`
    /// and falling back cleanly to legacy `intro_transition` / `outro_transition`.
    pub fn from_clip(clip: &Clip) -> Self {
        if let Some(t) = &clip.transitions {
            return t.clone();
        }
        let mut out = Self::default();
        if let Some(intro) = &clip.intro_transition {
            out.intro = intro.effective_preset();
            out.intro_duration = intro.duration;
            out.intro_easing = intro.easing;
            out.linked = intro.linked;
        }
        if let Some(outro) = &clip.outro_transition {
            out.outro = outro.effective_preset();
            out.outro_duration = outro.duration;
            out.outro_easing = outro.easing;
            out.linked = out.linked || outro.linked;
        }
        out
    }

    pub fn clamp_for_duration(&mut self, clip_duration: f64) {
        let max_d = (clip_duration * 0.5).max(0.0);
        self.intro_duration = if self.intro_duration.is_finite() {
            self.intro_duration.clamp(0.0, max_d)
        } else {
            0.0
        };
        self.outro_duration = if self.outro_duration.is_finite() {
            self.outro_duration.clamp(0.0, max_d)
        } else {
            0.0
        };
        if self.linked {
            self.outro = self.intro;
            self.outro_duration = self.intro_duration;
            self.outro_easing = self.intro_easing;
        }
    }
}

/// UI control kind for data-driven modifier parameter cards.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ModifierParamKind {
    Slider { min: f32, max: f32, step: f32 },
    Toggle,
    Color,
    Choice { options: &'static [&'static str] },
}

/// Typed value payload for setting/reading a modifier parameter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ModifierParamValue {
    Float(f32),
    Bool(bool),
    Color([f32; 4]),
    Choice(usize),
}

/// Data-driven description of a single interactive parameter on a modifier card.
#[derive(Debug, Clone, PartialEq)]
pub struct ModifierParamSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub value: f32,
    pub unit: &'static str,
    pub kind: ModifierParamKind,
    pub param_value: ModifierParamValue,
}

impl ModifierParamSpec {
    #[allow(clippy::too_many_arguments)]
    fn slider(
        key: &'static str,
        label: &'static str,
        min: f32,
        max: f32,
        step: f32,
        default: f32,
        value: f32,
        unit: &'static str,
    ) -> Self {
        Self {
            key,
            label,
            min,
            max,
            default,
            value,
            unit,
            kind: ModifierParamKind::Slider { min, max, step },
            param_value: ModifierParamValue::Float(value),
        }
    }

    fn toggle(key: &'static str, label: &'static str, default: bool, value: bool) -> Self {
        Self {
            key,
            label,
            min: 0.0,
            max: 1.0,
            default: if default { 1.0 } else { 0.0 },
            value: if value { 1.0 } else { 0.0 },
            unit: "",
            kind: ModifierParamKind::Toggle,
            param_value: ModifierParamValue::Bool(value),
        }
    }

    fn color(key: &'static str, label: &'static str, value: [f32; 4]) -> Self {
        Self {
            key,
            label,
            min: 0.0,
            max: 1.0,
            default: 1.0,
            value: value[3],
            unit: "",
            kind: ModifierParamKind::Color,
            param_value: ModifierParamValue::Color(value),
        }
    }

    fn choice(
        key: &'static str,
        label: &'static str,
        options: &'static [&'static str],
        default: usize,
        value: usize,
    ) -> Self {
        Self {
            key,
            label,
            min: 0.0,
            max: options.len().saturating_sub(1) as f32,
            default: default as f32,
            value: value as f32,
            unit: "",
            kind: ModifierParamKind::Choice { options },
            param_value: ModifierParamValue::Choice(value),
        }
    }
}

/// Entry in [`modifier_catalog`] powering the searchable `+ Add Modifier` UI menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModifierCatalogEntry {
    pub key: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub category: ModifierCategory,
    pub is_audio: bool,
}

const SHAPE_MASK_OPTIONS: &[&str] = &["Rect", "Ellipse"];
const AUDIO_FILTER_OPTIONS: &[&str] = &["Low-Pass", "High-Pass", "Band-Pass"];

const MODIFIER_CATALOG: &[ModifierCatalogEntry] = &[
    // Color & Tone (7)
    ModifierCatalogEntry {
        key: "color_correction",
        label: "Color Correction",
        description: "Exposure, brightness, contrast, saturation, white balance & hue",
        category: ModifierCategory::ColorTone,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "color_grading",
        label: "Color Grading (LGG)",
        description: "Three-way Lift / Gamma / Gain shadows, midtones & highlights",
        category: ModifierCategory::ColorTone,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "vignette",
        label: "Vignette",
        description: "Soft darkened frame edges with adjustable roundness",
        category: ModifierCategory::ColorTone,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "invert",
        label: "Invert Colors",
        description: "Blend between original image and inverted negative",
        category: ModifierCategory::ColorTone,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "duotone",
        label: "Duotone",
        description: "Map luminance across custom shadow and highlight tint colors",
        category: ModifierCategory::ColorTone,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "posterize",
        label: "Posterize",
        description: "Quantize tonal steps into bold graphic color bands",
        category: ModifierCategory::ColorTone,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "threshold",
        label: "Threshold",
        description: "High-contrast black-and-white luminance cutoff",
        category: ModifierCategory::ColorTone,
        is_audio: false,
    },
    // Blur & Focus (4)
    ModifierCatalogEntry {
        key: "gaussian_blur",
        label: "Gaussian Blur",
        description: "Smooth separable two-pass Gaussian optical blur",
        category: ModifierCategory::BlurFocus,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "directional_blur",
        label: "Directional Blur",
        description: "Linear motion smear along a chosen angle",
        category: ModifierCategory::BlurFocus,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "radial_blur",
        label: "Radial Zoom Blur",
        description: "Dynamic zoom blur radiating from a focal point",
        category: ModifierCategory::BlurFocus,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "sharpen",
        label: "Sharpen",
        description: "Unsharp-mask edge crispness enhancement",
        category: ModifierCategory::BlurFocus,
        is_audio: false,
    },
    // Transform & Geometry (5)
    ModifierCatalogEntry {
        key: "crop",
        label: "Crop & Feather",
        description: "Trim top, bottom, left, right edges with soft feathering",
        category: ModifierCategory::TransformGeometry,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "camera_shake",
        label: "Camera Shake",
        description: "Procedural handheld motion shake with amplitude & rotation",
        category: ModifierCategory::TransformGeometry,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "mirror",
        label: "Mirror Flip",
        description: "Flip horizontally and/or vertically",
        category: ModifierCategory::TransformGeometry,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "fisheye",
        label: "Fisheye Lens",
        description: "Wide-angle barrel or pincushion optical distortion",
        category: ModifierCategory::TransformGeometry,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "wave_ripple",
        label: "Wave Ripple",
        description: "Animated sinusoidal liquid wave displacement",
        category: ModifierCategory::TransformGeometry,
        is_audio: false,
    },
    // Stylize & Effects (9)
    ModifierCatalogEntry {
        key: "glow_bloom",
        label: "Glow / Bloom",
        description: "Highlight glow bloom above luminance threshold",
        category: ModifierCategory::StylizeEffects,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "drop_shadow",
        label: "Drop Shadow",
        description: "Soft offset shadow behind transparent graphics",
        category: ModifierCategory::StylizeEffects,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "alpha_outline",
        label: "Alpha Outline",
        description: "Crisp stroke border around non-transparent alpha silhouettes",
        category: ModifierCategory::StylizeEffects,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "chromatic_aberration",
        label: "Chromatic Aberration",
        description: "Prismatic RGB color fringe separation along an angle",
        category: ModifierCategory::StylizeEffects,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "glitch",
        label: "Digital Glitch",
        description: "Scan-band slice jitter and RGB channel splitting",
        category: ModifierCategory::StylizeEffects,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "film_grain",
        label: "Film Grain",
        description: "Animated organic analog cinema grain texture",
        category: ModifierCategory::StylizeEffects,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "pixelate",
        label: "Pixelate / Mosaic",
        description: "Retro mosaic pixel block quantization",
        category: ModifierCategory::StylizeEffects,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "halftone",
        label: "Halftone Dots",
        description: "Comic/print screen dot pattern modulated by luminance",
        category: ModifierCategory::StylizeEffects,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "scanlines_crt",
        label: "CRT Scanlines",
        description: "Retro monitor scanlines with optional screen curvature",
        category: ModifierCategory::StylizeEffects,
        is_audio: false,
    },
    // Keying & Masking (3)
    ModifierCatalogEntry {
        key: "chroma_key",
        label: "Chroma Key",
        description: "Green/blue screen keying with smoothness & spill suppression",
        category: ModifierCategory::KeyingMasking,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "luma_key",
        label: "Luma Key",
        description: "Key out dark or bright luminance ranges with soft feather",
        category: ModifierCategory::KeyingMasking,
        is_audio: false,
    },
    ModifierCatalogEntry {
        key: "shape_mask",
        label: "Shape Mask",
        description: "Rectangle or ellipse alpha mask with feather & invert",
        category: ModifierCategory::KeyingMasking,
        is_audio: false,
    },
    // Audio Effects (13)
    ModifierCatalogEntry {
        key: "gain",
        label: "Gain (dB)",
        description: "Boost or attenuate clip audio level in decibels",
        category: ModifierCategory::AudioEffects,
        is_audio: true,
    },
    ModifierCatalogEntry {
        key: "pan",
        label: "Stereo Pan",
        description: "Position audio across the left-to-right stereo field",
        category: ModifierCategory::AudioEffects,
        is_audio: true,
    },
    ModifierCatalogEntry {
        key: "parametric_eq",
        label: "3-Band Parametric EQ",
        description: "Sculpt low, mid, and high frequency bands",
        category: ModifierCategory::AudioEffects,
        is_audio: true,
    },
    ModifierCatalogEntry {
        key: "compressor",
        label: "Compressor",
        description: "Dynamic range compression for punchy, consistent voice",
        category: ModifierCategory::AudioEffects,
        is_audio: true,
    },
    ModifierCatalogEntry {
        key: "limiter",
        label: "Brickwall Limiter",
        description: "Prevent peaks from clipping above ceiling dB",
        category: ModifierCategory::AudioEffects,
        is_audio: true,
    },
    ModifierCatalogEntry {
        key: "noise_gate",
        label: "Noise Gate",
        description: "Attenuate background hiss below threshold",
        category: ModifierCategory::AudioEffects,
        is_audio: true,
    },
    ModifierCatalogEntry {
        key: "filter",
        label: "Tone Filter",
        description: "Low-pass, high-pass, or band-pass resonant filter",
        category: ModifierCategory::AudioEffects,
        is_audio: true,
    },
    ModifierCatalogEntry {
        key: "reverb",
        label: "Room Reverb",
        description: "Spatial room ambience with size and damping",
        category: ModifierCategory::AudioEffects,
        is_audio: true,
    },
    ModifierCatalogEntry {
        key: "echo",
        label: "Delay / Echo",
        description: "Rhythmic slapback or feedback delay",
        category: ModifierCategory::AudioEffects,
        is_audio: true,
    },
    ModifierCatalogEntry {
        key: "pitch_shift",
        label: "Pitch Shift",
        description: "Shift pitch in semitones without changing speed",
        category: ModifierCategory::AudioEffects,
        is_audio: true,
    },
    ModifierCatalogEntry {
        key: "stereo_width",
        label: "Stereo Width",
        description: "Narrow to mono or widen stereo separation",
        category: ModifierCategory::AudioEffects,
        is_audio: true,
    },
    ModifierCatalogEntry {
        key: "denoise",
        label: "AI / Spectral Denoise",
        description: "Reduce steady room noise and microphone hum",
        category: ModifierCategory::AudioEffects,
        is_audio: true,
    },
    ModifierCatalogEntry {
        key: "loudness_normalize",
        label: "Loudness Normalize",
        description: "Target integrated loudness (e.g. -14 LUFS for YouTube)",
        category: ModifierCategory::AudioEffects,
        is_audio: true,
    },
];

/// Return the complete catalog of all 41 visual & audio modifiers.
pub const fn modifier_catalog() -> &'static [ModifierCatalogEntry] {
    MODIFIER_CATALOG
}

/// Filter catalog entries for visual modifiers (`!is_audio`).
pub fn visual_modifier_catalog() -> impl Iterator<Item = &'static ModifierCatalogEntry> {
    MODIFIER_CATALOG.iter().filter(|e| !e.is_audio)
}

/// Filter catalog entries for audio modifiers (`is_audio`).
pub fn audio_modifier_catalog() -> impl Iterator<Item = &'static ModifierCatalogEntry> {
    MODIFIER_CATALOG.iter().filter(|e| e.is_audio)
}

impl VisualModifierEffect {
    /// Construct a default instance of a visual modifier by its catalog key.
    pub fn from_catalog_key(key: &str) -> Option<Self> {
        Some(match key {
            "color_correction" => Self::ColorCorrection {
                exposure: 0.0,
                brightness: 0.0,
                contrast: 1.0,
                saturation: 1.0,
                temperature: 0.0,
                tint: 0.0,
                hue: 0.0,
            },
            "color_grading" => Self::ColorGrading {
                lift: [0.0, 0.0, 0.0],
                gamma: [1.0, 1.0, 1.0],
                gain: [1.0, 1.0, 1.0],
            },
            "vignette" => Self::Vignette {
                intensity: 0.5,
                softness: 0.5,
                roundness: 1.0,
            },
            "invert" => Self::Invert { amount: 1.0 },
            "duotone" => Self::Duotone {
                shadow_color: default_duotone_shadow(),
                highlight_color: default_duotone_highlight(),
                mix: 1.0,
            },
            "posterize" => Self::Posterize { levels: 6.0 },
            "threshold" => Self::Threshold { cutoff: 0.5 },
            "gaussian_blur" => Self::GaussianBlur { radius: 6.0 },
            "directional_blur" => Self::DirectionalBlur {
                radius: 6.0,
                angle_deg: 0.0,
            },
            "radial_blur" => Self::RadialBlur {
                strength: 0.15,
                center_x: 0.5,
                center_y: 0.5,
            },
            "sharpen" => Self::Sharpen { amount: 0.5 },
            "crop" => Self::Crop {
                top: 0.0,
                bottom: 0.0,
                left: 0.0,
                right: 0.0,
                feather: 0.0,
            },
            "camera_shake" => Self::CameraShake {
                amplitude: 12.0,
                frequency: 4.0,
                rotation_deg: 1.5,
            },
            "mirror" => Self::Mirror {
                horizontal: true,
                vertical: false,
            },
            "fisheye" => Self::Fisheye { strength: 0.35 },
            "wave_ripple" => Self::WaveRipple {
                amplitude: 0.015,
                frequency: 18.0,
                speed: 3.0,
            },
            "glow_bloom" => Self::GlowBloom {
                threshold: 0.7,
                intensity: 0.6,
                radius: 8.0,
            },
            "drop_shadow" => Self::DropShadow {
                offset_x: 8.0,
                offset_y: 8.0,
                blur: 6.0,
                color: default_shadow_rgba(),
            },
            "alpha_outline" => Self::AlphaOutline {
                width: 3.0,
                color: default_outline_rgba(),
            },
            "chromatic_aberration" => Self::ChromaticAberration {
                offset_px: 4.0,
                angle_deg: 0.0,
            },
            "glitch" => Self::Glitch {
                intensity: 0.35,
                block_size: 18.0,
                rgb_split: 6.0,
            },
            "film_grain" => Self::FilmGrain {
                intensity: 0.18,
                size: 1.0,
            },
            "pixelate" => Self::Pixelate { block_size: 10.0 },
            "halftone" => Self::Halftone {
                dot_size: 6.0,
                contrast: 1.0,
            },
            "scanlines_crt" => Self::ScanlinesCrt {
                density: 240.0,
                opacity: 0.25,
                curvature: 0.0,
            },
            "chroma_key" => Self::ChromaKey {
                key_color: default_chroma_green(),
                similarity: 0.28,
                smoothness: 0.08,
                spill_suppression: 0.35,
            },
            "luma_key" => Self::LumaKey {
                min_luma: 0.0,
                max_luma: 1.0,
                feather: 0.04,
            },
            "shape_mask" => Self::ShapeMask {
                shape: ShapeMaskKind::Rect,
                x: 0.5,
                y: 0.5,
                w: 0.5,
                h: 0.5,
                feather: 0.04,
                invert: false,
            },
            _ => return None,
        })
    }

    pub const fn catalog_key(&self) -> &'static str {
        match self {
            Self::ColorCorrection { .. } => "color_correction",
            Self::ColorGrading { .. } => "color_grading",
            Self::Vignette { .. } => "vignette",
            Self::Invert { .. } => "invert",
            Self::Duotone { .. } => "duotone",
            Self::Posterize { .. } => "posterize",
            Self::Threshold { .. } => "threshold",
            Self::GaussianBlur { .. } => "gaussian_blur",
            Self::DirectionalBlur { .. } => "directional_blur",
            Self::RadialBlur { .. } => "radial_blur",
            Self::Sharpen { .. } => "sharpen",
            Self::Crop { .. } => "crop",
            Self::CameraShake { .. } => "camera_shake",
            Self::Mirror { .. } => "mirror",
            Self::Fisheye { .. } => "fisheye",
            Self::WaveRipple { .. } => "wave_ripple",
            Self::GlowBloom { .. } => "glow_bloom",
            Self::DropShadow { .. } => "drop_shadow",
            Self::AlphaOutline { .. } => "alpha_outline",
            Self::ChromaticAberration { .. } => "chromatic_aberration",
            Self::Glitch { .. } => "glitch",
            Self::FilmGrain { .. } => "film_grain",
            Self::Pixelate { .. } => "pixelate",
            Self::Halftone { .. } => "halftone",
            Self::ScanlinesCrt { .. } => "scanlines_crt",
            Self::ChromaKey { .. } => "chroma_key",
            Self::LumaKey { .. } => "luma_key",
            Self::ShapeMask { .. } => "shape_mask",
        }
    }

    pub const fn label(&self) -> &'static str {
        match self {
            Self::ColorCorrection { .. } => "Color Correction",
            Self::ColorGrading { .. } => "Color Grading (LGG)",
            Self::Vignette { .. } => "Vignette",
            Self::Invert { .. } => "Invert Colors",
            Self::Duotone { .. } => "Duotone",
            Self::Posterize { .. } => "Posterize",
            Self::Threshold { .. } => "Threshold",
            Self::GaussianBlur { .. } => "Gaussian Blur",
            Self::DirectionalBlur { .. } => "Directional Blur",
            Self::RadialBlur { .. } => "Radial Zoom Blur",
            Self::Sharpen { .. } => "Sharpen",
            Self::Crop { .. } => "Crop & Feather",
            Self::CameraShake { .. } => "Camera Shake",
            Self::Mirror { .. } => "Mirror Flip",
            Self::Fisheye { .. } => "Fisheye Lens",
            Self::WaveRipple { .. } => "Wave Ripple",
            Self::GlowBloom { .. } => "Glow / Bloom",
            Self::DropShadow { .. } => "Drop Shadow",
            Self::AlphaOutline { .. } => "Alpha Outline",
            Self::ChromaticAberration { .. } => "Chromatic Aberration",
            Self::Glitch { .. } => "Digital Glitch",
            Self::FilmGrain { .. } => "Film Grain",
            Self::Pixelate { .. } => "Pixelate / Mosaic",
            Self::Halftone { .. } => "Halftone Dots",
            Self::ScanlinesCrt { .. } => "CRT Scanlines",
            Self::ChromaKey { .. } => "Chroma Key",
            Self::LumaKey { .. } => "Luma Key",
            Self::ShapeMask { .. } => "Shape Mask",
        }
    }

    pub const fn category(&self) -> ModifierCategory {
        match self {
            Self::ColorCorrection { .. }
            | Self::ColorGrading { .. }
            | Self::Vignette { .. }
            | Self::Invert { .. }
            | Self::Duotone { .. }
            | Self::Posterize { .. }
            | Self::Threshold { .. } => ModifierCategory::ColorTone,
            Self::GaussianBlur { .. }
            | Self::DirectionalBlur { .. }
            | Self::RadialBlur { .. }
            | Self::Sharpen { .. } => ModifierCategory::BlurFocus,
            Self::Crop { .. }
            | Self::CameraShake { .. }
            | Self::Mirror { .. }
            | Self::Fisheye { .. }
            | Self::WaveRipple { .. } => ModifierCategory::TransformGeometry,
            Self::GlowBloom { .. }
            | Self::DropShadow { .. }
            | Self::AlphaOutline { .. }
            | Self::ChromaticAberration { .. }
            | Self::Glitch { .. }
            | Self::FilmGrain { .. }
            | Self::Pixelate { .. }
            | Self::Halftone { .. }
            | Self::ScanlinesCrt { .. } => ModifierCategory::StylizeEffects,
            Self::ChromaKey { .. } | Self::LumaKey { .. } | Self::ShapeMask { .. } => {
                ModifierCategory::KeyingMasking
            }
        }
    }

    /// Reset this modifier's parameters back to its clean defaults.
    pub fn reset_to_defaults(&mut self) {
        if let Some(fresh) = Self::from_catalog_key(self.catalog_key()) {
            *self = fresh;
        }
    }

    /// Clamp non-finite / out-of-range floats so GPU uniforms are always well-formed.
    pub fn sanitize(&mut self) {
        match self {
            Self::ColorCorrection {
                exposure,
                brightness,
                contrast,
                saturation,
                temperature,
                tint,
                hue,
            } => {
                *exposure = sanitize_f32(*exposure, 0.0, -4.0, 4.0);
                *brightness = sanitize_f32(*brightness, 0.0, -1.0, 1.0);
                *contrast = sanitize_f32(*contrast, 1.0, 0.0, 3.0);
                *saturation = sanitize_f32(*saturation, 1.0, 0.0, 3.0);
                *temperature = sanitize_f32(*temperature, 0.0, -1.0, 1.0);
                *tint = sanitize_f32(*tint, 0.0, -1.0, 1.0);
                *hue = sanitize_f32(*hue, 0.0, -180.0, 180.0);
            }
            Self::ColorGrading { lift, gamma, gain } => {
                sanitize_rgb(lift, 0.0, -1.0, 1.0);
                sanitize_rgb(gamma, 1.0, 0.1, 4.0);
                sanitize_rgb(gain, 1.0, 0.0, 4.0);
            }
            Self::Vignette {
                intensity,
                softness,
                roundness,
            } => {
                *intensity = sanitize_f32(*intensity, 0.5, 0.0, 2.0);
                *softness = sanitize_f32(*softness, 0.5, 0.01, 1.0);
                *roundness = sanitize_f32(*roundness, 1.0, 0.2, 2.0);
            }
            Self::Invert { amount } => *amount = sanitize_f32(*amount, 1.0, 0.0, 1.0),
            Self::Duotone {
                shadow_color,
                highlight_color,
                mix,
            } => {
                sanitize_rgba(shadow_color, default_duotone_shadow());
                sanitize_rgba(highlight_color, default_duotone_highlight());
                *mix = sanitize_f32(*mix, 1.0, 0.0, 1.0);
            }
            Self::Posterize { levels } => *levels = sanitize_f32(*levels, 6.0, 2.0, 32.0),
            Self::Threshold { cutoff } => *cutoff = sanitize_f32(*cutoff, 0.5, 0.0, 1.0),
            Self::GaussianBlur { radius } => *radius = sanitize_f32(*radius, 6.0, 0.0, 64.0),
            Self::DirectionalBlur { radius, angle_deg } => {
                *radius = sanitize_f32(*radius, 6.0, 0.0, 64.0);
                *angle_deg = sanitize_f32(*angle_deg, 0.0, -360.0, 360.0);
            }
            Self::RadialBlur {
                strength,
                center_x,
                center_y,
            } => {
                *strength = sanitize_f32(*strength, 0.15, 0.0, 1.0);
                *center_x = sanitize_f32(*center_x, 0.5, 0.0, 1.0);
                *center_y = sanitize_f32(*center_y, 0.5, 0.0, 1.0);
            }
            Self::Sharpen { amount } => *amount = sanitize_f32(*amount, 0.5, 0.0, 3.0),
            Self::Crop {
                top,
                bottom,
                left,
                right,
                feather,
            } => {
                *top = sanitize_f32(*top, 0.0, 0.0, 0.49);
                *bottom = sanitize_f32(*bottom, 0.0, 0.0, 0.49);
                *left = sanitize_f32(*left, 0.0, 0.0, 0.49);
                *right = sanitize_f32(*right, 0.0, 0.0, 0.49);
                *feather = sanitize_f32(*feather, 0.0, 0.0, 0.25);
            }
            Self::CameraShake {
                amplitude,
                frequency,
                rotation_deg,
            } => {
                *amplitude = sanitize_f32(*amplitude, 12.0, 0.0, 120.0);
                *frequency = sanitize_f32(*frequency, 4.0, 0.1, 30.0);
                *rotation_deg = sanitize_f32(*rotation_deg, 1.5, 0.0, 30.0);
            }
            Self::Mirror { .. } => {}
            Self::Fisheye { strength } => *strength = sanitize_f32(*strength, 0.35, -1.0, 1.0),
            Self::WaveRipple {
                amplitude,
                frequency,
                speed,
            } => {
                *amplitude = sanitize_f32(*amplitude, 0.015, 0.0, 0.2);
                *frequency = sanitize_f32(*frequency, 18.0, 1.0, 80.0);
                *speed = sanitize_f32(*speed, 3.0, 0.0, 20.0);
            }
            Self::GlowBloom {
                threshold,
                intensity,
                radius,
            } => {
                *threshold = sanitize_f32(*threshold, 0.7, 0.0, 1.0);
                *intensity = sanitize_f32(*intensity, 0.6, 0.0, 3.0);
                *radius = sanitize_f32(*radius, 8.0, 1.0, 48.0);
            }
            Self::DropShadow {
                offset_x,
                offset_y,
                blur,
                color,
            } => {
                *offset_x = sanitize_f32(*offset_x, 8.0, -100.0, 100.0);
                *offset_y = sanitize_f32(*offset_y, 8.0, -100.0, 100.0);
                *blur = sanitize_f32(*blur, 6.0, 0.0, 48.0);
                sanitize_rgba(color, default_shadow_rgba());
            }
            Self::AlphaOutline { width, color } => {
                *width = sanitize_f32(*width, 3.0, 0.0, 32.0);
                sanitize_rgba(color, default_outline_rgba());
            }
            Self::ChromaticAberration {
                offset_px,
                angle_deg,
            } => {
                *offset_px = sanitize_f32(*offset_px, 4.0, 0.0, 40.0);
                *angle_deg = sanitize_f32(*angle_deg, 0.0, -360.0, 360.0);
            }
            Self::Glitch {
                intensity,
                block_size,
                rgb_split,
            } => {
                *intensity = sanitize_f32(*intensity, 0.35, 0.0, 1.0);
                *block_size = sanitize_f32(*block_size, 18.0, 2.0, 128.0);
                *rgb_split = sanitize_f32(*rgb_split, 6.0, 0.0, 48.0);
            }
            Self::FilmGrain { intensity, size } => {
                *intensity = sanitize_f32(*intensity, 0.18, 0.0, 1.0);
                *size = sanitize_f32(*size, 1.0, 0.5, 8.0);
            }
            Self::Pixelate { block_size } => {
                *block_size = sanitize_f32(*block_size, 10.0, 1.0, 128.0);
            }
            Self::Halftone { dot_size, contrast } => {
                *dot_size = sanitize_f32(*dot_size, 6.0, 2.0, 32.0);
                *contrast = sanitize_f32(*contrast, 1.0, 0.2, 3.0);
            }
            Self::ScanlinesCrt {
                density,
                opacity,
                curvature,
            } => {
                *density = sanitize_f32(*density, 240.0, 20.0, 1080.0);
                *opacity = sanitize_f32(*opacity, 0.25, 0.0, 1.0);
                *curvature = sanitize_f32(*curvature, 0.0, 0.0, 0.6);
            }
            Self::ChromaKey {
                key_color,
                similarity,
                smoothness,
                spill_suppression,
            } => {
                sanitize_rgba(key_color, default_chroma_green());
                *similarity = sanitize_f32(*similarity, 0.28, 0.0, 1.0);
                *smoothness = sanitize_f32(*smoothness, 0.08, 0.001, 0.5);
                *spill_suppression = sanitize_f32(*spill_suppression, 0.35, 0.0, 1.0);
            }
            Self::LumaKey {
                min_luma,
                max_luma,
                feather,
            } => {
                *min_luma = sanitize_f32(*min_luma, 0.0, 0.0, 1.0);
                *max_luma = sanitize_f32(*max_luma, 1.0, *min_luma, 1.0);
                *feather = sanitize_f32(*feather, 0.04, 0.0, 0.5);
            }
            Self::ShapeMask {
                x,
                y,
                w,
                h,
                feather,
                ..
            } => {
                *x = sanitize_f32(*x, 0.5, 0.0, 1.0);
                *y = sanitize_f32(*y, 0.5, 0.0, 1.0);
                *w = sanitize_f32(*w, 0.5, 0.01, 1.0);
                *h = sanitize_f32(*h, 0.5, 0.01, 1.0);
                *feather = sanitize_f32(*feather, 0.04, 0.0, 0.5);
            }
        }
    }

    /// Return data-driven parameter metadata for rendering interactive UI modifier cards.
    pub fn param_specs(&self) -> Vec<ModifierParamSpec> {
        match *self {
            Self::ColorCorrection {
                exposure,
                brightness,
                contrast,
                saturation,
                temperature,
                tint,
                hue,
            } => vec![
                ModifierParamSpec::slider("exposure", "Exposure", -4.0, 4.0, 0.05, 0.0, exposure, "EV"),
                ModifierParamSpec::slider("brightness", "Brightness", -1.0, 1.0, 0.02, 0.0, brightness, ""),
                ModifierParamSpec::slider("contrast", "Contrast", 0.0, 3.0, 0.02, 1.0, contrast, ""),
                ModifierParamSpec::slider("saturation", "Saturation", 0.0, 3.0, 0.02, 1.0, saturation, ""),
                ModifierParamSpec::slider("temperature", "Temperature", -1.0, 1.0, 0.02, 0.0, temperature, ""),
                ModifierParamSpec::slider("tint", "Tint", -1.0, 1.0, 0.02, 0.0, tint, ""),
                ModifierParamSpec::slider("hue", "Hue", -180.0, 180.0, 1.0, 0.0, hue, "deg"),
            ],
            Self::ColorGrading { lift, gamma, gain } => vec![
                ModifierParamSpec::slider("lift_r", "Lift R", -0.5, 0.5, 0.01, 0.0, lift[0], ""),
                ModifierParamSpec::slider("lift_g", "Lift G", -0.5, 0.5, 0.01, 0.0, lift[1], ""),
                ModifierParamSpec::slider("lift_b", "Lift B", -0.5, 0.5, 0.01, 0.0, lift[2], ""),
                ModifierParamSpec::slider("gamma_r", "Gamma R", 0.2, 3.0, 0.02, 1.0, gamma[0], ""),
                ModifierParamSpec::slider("gamma_g", "Gamma G", 0.2, 3.0, 0.02, 1.0, gamma[1], ""),
                ModifierParamSpec::slider("gamma_b", "Gamma B", 0.2, 3.0, 0.02, 1.0, gamma[2], ""),
                ModifierParamSpec::slider("gain_r", "Gain R", 0.0, 3.0, 0.02, 1.0, gain[0], ""),
                ModifierParamSpec::slider("gain_g", "Gain G", 0.0, 3.0, 0.02, 1.0, gain[1], ""),
                ModifierParamSpec::slider("gain_b", "Gain B", 0.0, 3.0, 0.02, 1.0, gain[2], ""),
            ],
            Self::Vignette {
                intensity,
                softness,
                roundness,
            } => vec![
                ModifierParamSpec::slider("intensity", "Intensity", 0.0, 2.0, 0.02, 0.5, intensity, ""),
                ModifierParamSpec::slider("softness", "Softness", 0.05, 1.0, 0.02, 0.5, softness, ""),
                ModifierParamSpec::slider("roundness", "Roundness", 0.2, 2.0, 0.02, 1.0, roundness, ""),
            ],
            Self::Invert { amount } => vec![
                ModifierParamSpec::slider("amount", "Amount", 0.0, 1.0, 0.01, 1.0, amount, ""),
            ],
            Self::Duotone {
                shadow_color,
                highlight_color,
                mix,
            } => vec![
                ModifierParamSpec::color("shadow_color", "Shadows", shadow_color),
                ModifierParamSpec::color("highlight_color", "Highlights", highlight_color),
                ModifierParamSpec::slider("mix", "Mix", 0.0, 1.0, 0.01, 1.0, mix, ""),
            ],
            Self::Posterize { levels } => vec![
                ModifierParamSpec::slider("levels", "Levels", 2.0, 32.0, 1.0, 6.0, levels, ""),
            ],
            Self::Threshold { cutoff } => vec![
                ModifierParamSpec::slider("cutoff", "Cutoff", 0.0, 1.0, 0.01, 0.5, cutoff, ""),
            ],
            Self::GaussianBlur { radius } => vec![
                ModifierParamSpec::slider("radius", "Radius", 0.0, 64.0, 0.5, 6.0, radius, "px"),
            ],
            Self::DirectionalBlur { radius, angle_deg } => vec![
                ModifierParamSpec::slider("radius", "Radius", 0.0, 64.0, 0.5, 6.0, radius, "px"),
                ModifierParamSpec::slider("angle_deg", "Angle", -180.0, 180.0, 1.0, 0.0, angle_deg, "deg"),
            ],
            Self::RadialBlur {
                strength,
                center_x,
                center_y,
            } => vec![
                ModifierParamSpec::slider("strength", "Strength", 0.0, 1.0, 0.01, 0.15, strength, ""),
                ModifierParamSpec::slider("center_x", "Center X", 0.0, 1.0, 0.01, 0.5, center_x, ""),
                ModifierParamSpec::slider("center_y", "Center Y", 0.0, 1.0, 0.01, 0.5, center_y, ""),
            ],
            Self::Sharpen { amount } => vec![
                ModifierParamSpec::slider("amount", "Amount", 0.0, 3.0, 0.05, 0.5, amount, ""),
            ],
            Self::Crop {
                top,
                bottom,
                left,
                right,
                feather,
            } => vec![
                ModifierParamSpec::slider("top", "Top", 0.0, 0.49, 0.01, 0.0, top, ""),
                ModifierParamSpec::slider("bottom", "Bottom", 0.0, 0.49, 0.01, 0.0, bottom, ""),
                ModifierParamSpec::slider("left", "Left", 0.0, 0.49, 0.01, 0.0, left, ""),
                ModifierParamSpec::slider("right", "Right", 0.0, 0.49, 0.01, 0.0, right, ""),
                ModifierParamSpec::slider("feather", "Feather", 0.0, 0.25, 0.005, 0.0, feather, ""),
            ],
            Self::CameraShake {
                amplitude,
                frequency,
                rotation_deg,
            } => vec![
                ModifierParamSpec::slider("amplitude", "Amplitude", 0.0, 100.0, 1.0, 12.0, amplitude, "px"),
                ModifierParamSpec::slider("frequency", "Frequency", 0.2, 24.0, 0.2, 4.0, frequency, "Hz"),
                ModifierParamSpec::slider("rotation_deg", "Rotation", 0.0, 20.0, 0.2, 1.5, rotation_deg, "deg"),
            ],
            Self::Mirror {
                horizontal,
                vertical,
            } => vec![
                ModifierParamSpec::toggle("horizontal", "Horizontal", true, horizontal),
                ModifierParamSpec::toggle("vertical", "Vertical", false, vertical),
            ],
            Self::Fisheye { strength } => vec![
                ModifierParamSpec::slider("strength", "Strength", -1.0, 1.0, 0.02, 0.35, strength, ""),
            ],
            Self::WaveRipple {
                amplitude,
                frequency,
                speed,
            } => vec![
                ModifierParamSpec::slider("amplitude", "Amplitude", 0.0, 0.15, 0.002, 0.015, amplitude, ""),
                ModifierParamSpec::slider("frequency", "Frequency", 1.0, 60.0, 0.5, 18.0, frequency, ""),
                ModifierParamSpec::slider("speed", "Speed", 0.0, 15.0, 0.2, 3.0, speed, ""),
            ],
            Self::GlowBloom {
                threshold,
                intensity,
                radius,
            } => vec![
                ModifierParamSpec::slider("threshold", "Threshold", 0.0, 1.0, 0.02, 0.7, threshold, ""),
                ModifierParamSpec::slider("intensity", "Intensity", 0.0, 3.0, 0.05, 0.6, intensity, ""),
                ModifierParamSpec::slider("radius", "Radius", 1.0, 48.0, 0.5, 8.0, radius, "px"),
            ],
            Self::DropShadow {
                offset_x,
                offset_y,
                blur,
                color,
            } => vec![
                ModifierParamSpec::slider("offset_x", "Offset X", -80.0, 80.0, 1.0, 8.0, offset_x, "px"),
                ModifierParamSpec::slider("offset_y", "Offset Y", -80.0, 80.0, 1.0, 8.0, offset_y, "px"),
                ModifierParamSpec::slider("blur", "Blur", 0.0, 40.0, 0.5, 6.0, blur, "px"),
                ModifierParamSpec::color("color", "Color", color),
            ],
            Self::AlphaOutline { width, color } => vec![
                ModifierParamSpec::slider("width", "Width", 0.0, 24.0, 0.5, 3.0, width, "px"),
                ModifierParamSpec::color("color", "Color", color),
            ],
            Self::ChromaticAberration {
                offset_px,
                angle_deg,
            } => vec![
                ModifierParamSpec::slider("offset_px", "Offset", 0.0, 32.0, 0.5, 4.0, offset_px, "px"),
                ModifierParamSpec::slider("angle_deg", "Angle", -180.0, 180.0, 1.0, 0.0, angle_deg, "deg"),
            ],
            Self::Glitch {
                intensity,
                block_size,
                rgb_split,
            } => vec![
                ModifierParamSpec::slider("intensity", "Intensity", 0.0, 1.0, 0.02, 0.35, intensity, ""),
                ModifierParamSpec::slider("block_size", "Block Size", 2.0, 96.0, 1.0, 18.0, block_size, "px"),
                ModifierParamSpec::slider("rgb_split", "RGB Split", 0.0, 32.0, 0.5, 6.0, rgb_split, "px"),
            ],
            Self::FilmGrain { intensity, size } => vec![
                ModifierParamSpec::slider("intensity", "Intensity", 0.0, 1.0, 0.01, 0.18, intensity, ""),
                ModifierParamSpec::slider("size", "Grain Size", 0.5, 6.0, 0.1, 1.0, size, "px"),
            ],
            Self::Pixelate { block_size } => vec![
                ModifierParamSpec::slider("block_size", "Block Size", 1.0, 96.0, 1.0, 10.0, block_size, "px"),
            ],
            Self::Halftone { dot_size, contrast } => vec![
                ModifierParamSpec::slider("dot_size", "Dot Size", 2.0, 24.0, 0.5, 6.0, dot_size, "px"),
                ModifierParamSpec::slider("contrast", "Contrast", 0.2, 3.0, 0.05, 1.0, contrast, ""),
            ],
            Self::ScanlinesCrt {
                density,
                opacity,
                curvature,
            } => vec![
                ModifierParamSpec::slider("density", "Density", 40.0, 720.0, 4.0, 240.0, density, ""),
                ModifierParamSpec::slider("opacity", "Opacity", 0.0, 1.0, 0.02, 0.25, opacity, ""),
                ModifierParamSpec::slider("curvature", "Curvature", 0.0, 0.5, 0.01, 0.0, curvature, ""),
            ],
            Self::ChromaKey {
                key_color,
                similarity,
                smoothness,
                spill_suppression,
            } => vec![
                ModifierParamSpec::color("key_color", "Key Color", key_color),
                ModifierParamSpec::slider("similarity", "Similarity", 0.0, 1.0, 0.01, 0.28, similarity, ""),
                ModifierParamSpec::slider("smoothness", "Smoothness", 0.005, 0.5, 0.005, 0.08, smoothness, ""),
                ModifierParamSpec::slider("spill_suppression", "Spill", 0.0, 1.0, 0.02, 0.35, spill_suppression, ""),
            ],
            Self::LumaKey {
                min_luma,
                max_luma,
                feather,
            } => vec![
                ModifierParamSpec::slider("min_luma", "Min Luma", 0.0, 1.0, 0.01, 0.0, min_luma, ""),
                ModifierParamSpec::slider("max_luma", "Max Luma", 0.0, 1.0, 0.01, 1.0, max_luma, ""),
                ModifierParamSpec::slider("feather", "Feather", 0.0, 0.5, 0.005, 0.04, feather, ""),
            ],
            Self::ShapeMask {
                shape,
                x,
                y,
                w,
                h,
                feather,
                invert,
            } => vec![
                ModifierParamSpec::choice(
                    "shape",
                    "Shape",
                    SHAPE_MASK_OPTIONS,
                    0,
                    match shape {
                        ShapeMaskKind::Rect => 0,
                        ShapeMaskKind::Ellipse => 1,
                    },
                ),
                ModifierParamSpec::slider("x", "Center X", 0.0, 1.0, 0.01, 0.5, x, ""),
                ModifierParamSpec::slider("y", "Center Y", 0.0, 1.0, 0.01, 0.5, y, ""),
                ModifierParamSpec::slider("w", "Width", 0.01, 1.0, 0.01, 0.5, w, ""),
                ModifierParamSpec::slider("h", "Height", 0.01, 1.0, 0.01, 0.5, h, ""),
                ModifierParamSpec::slider("feather", "Feather", 0.0, 0.5, 0.005, 0.04, feather, ""),
                ModifierParamSpec::toggle("invert", "Invert Mask", false, invert),
            ],
        }
    }

    /// Update a parameter by key, returning `true` if the key matched this effect.
    /// Rejects non-finite (`NaN`/`Infinity`) float or color values without mutating state.
    pub fn set_param(&mut self, key: &str, value: ModifierParamValue) -> bool {
        match value {
            ModifierParamValue::Float(v) if !v.is_finite() => return false,
            ModifierParamValue::Color(rgba) if rgba.iter().any(|c| !c.is_finite()) => return false,
            _ => {}
        }
        let f = match value {
            ModifierParamValue::Float(v) => Some(v),
            ModifierParamValue::Bool(b) => Some(if b { 1.0 } else { 0.0 }),
            ModifierParamValue::Choice(i) => Some(i as f32),
            ModifierParamValue::Color(_) => None,
        };
        let b = match value {
            ModifierParamValue::Bool(v) => Some(v),
            ModifierParamValue::Float(v) => Some(v >= 0.5),
            _ => None,
        };
        let c = match value {
            ModifierParamValue::Color(rgba) => Some(rgba),
            _ => None,
        };
        let ch = match value {
            ModifierParamValue::Choice(i) => Some(i),
            ModifierParamValue::Float(v) => Some(v.round().max(0.0) as usize),
            _ => None,
        };

        let matched = match self {
            Self::ColorCorrection {
                exposure,
                brightness,
                contrast,
                saturation,
                temperature,
                tint,
                hue,
            } => match (key, f) {
                ("exposure", Some(v)) => { *exposure = v; true }
                ("brightness", Some(v)) => { *brightness = v; true }
                ("contrast", Some(v)) => { *contrast = v; true }
                ("saturation", Some(v)) => { *saturation = v; true }
                ("temperature", Some(v)) => { *temperature = v; true }
                ("tint", Some(v)) => { *tint = v; true }
                ("hue", Some(v)) => { *hue = v; true }
                _ => false,
            },
            Self::ColorGrading { lift, gamma, gain } => match (key, f) {
                ("lift_r", Some(v)) => { lift[0] = v; true }
                ("lift_g", Some(v)) => { lift[1] = v; true }
                ("lift_b", Some(v)) => { lift[2] = v; true }
                ("gamma_r", Some(v)) => { gamma[0] = v; true }
                ("gamma_g", Some(v)) => { gamma[1] = v; true }
                ("gamma_b", Some(v)) => { gamma[2] = v; true }
                ("gain_r", Some(v)) => { gain[0] = v; true }
                ("gain_g", Some(v)) => { gain[1] = v; true }
                ("gain_b", Some(v)) => { gain[2] = v; true }
                _ => false,
            },
            Self::Vignette { intensity, softness, roundness } => match (key, f) {
                ("intensity", Some(v)) => { *intensity = v; true }
                ("softness", Some(v)) => { *softness = v; true }
                ("roundness", Some(v)) => { *roundness = v; true }
                _ => false,
            },
            Self::Invert { amount } => match (key, f) {
                ("amount", Some(v)) => { *amount = v; true }
                _ => false,
            },
            Self::Duotone { shadow_color, highlight_color, mix } => match key {
                "shadow_color" => c.is_some_and(|col| { *shadow_color = col; true }),
                "highlight_color" => c.is_some_and(|col| { *highlight_color = col; true }),
                "mix" => f.is_some_and(|v| { *mix = v; true }),
                _ => false,
            },
            Self::Posterize { levels } => match (key, f) {
                ("levels", Some(v)) => { *levels = v; true }
                _ => false,
            },
            Self::Threshold { cutoff } => match (key, f) {
                ("cutoff", Some(v)) => { *cutoff = v; true }
                _ => false,
            },
            Self::GaussianBlur { radius } => match (key, f) {
                ("radius", Some(v)) => { *radius = v; true }
                _ => false,
            },
            Self::DirectionalBlur { radius, angle_deg } => match (key, f) {
                ("radius", Some(v)) => { *radius = v; true }
                ("angle_deg", Some(v)) => { *angle_deg = v; true }
                _ => false,
            },
            Self::RadialBlur { strength, center_x, center_y } => match (key, f) {
                ("strength", Some(v)) => { *strength = v; true }
                ("center_x", Some(v)) => { *center_x = v; true }
                ("center_y", Some(v)) => { *center_y = v; true }
                _ => false,
            },
            Self::Sharpen { amount } => match (key, f) {
                ("amount", Some(v)) => { *amount = v; true }
                _ => false,
            },
            Self::Crop { top, bottom, left, right, feather } => match (key, f) {
                ("top", Some(v)) => { *top = v; true }
                ("bottom", Some(v)) => { *bottom = v; true }
                ("left", Some(v)) => { *left = v; true }
                ("right", Some(v)) => { *right = v; true }
                ("feather", Some(v)) => { *feather = v; true }
                _ => false,
            },
            Self::CameraShake { amplitude, frequency, rotation_deg } => match (key, f) {
                ("amplitude", Some(v)) => { *amplitude = v; true }
                ("frequency", Some(v)) => { *frequency = v; true }
                ("rotation_deg", Some(v)) => { *rotation_deg = v; true }
                _ => false,
            },
            Self::Mirror { horizontal, vertical } => match (key, b) {
                ("horizontal", Some(v)) => { *horizontal = v; true }
                ("vertical", Some(v)) => { *vertical = v; true }
                _ => false,
            },
            Self::Fisheye { strength } => match (key, f) {
                ("strength", Some(v)) => { *strength = v; true }
                _ => false,
            },
            Self::WaveRipple { amplitude, frequency, speed } => match (key, f) {
                ("amplitude", Some(v)) => { *amplitude = v; true }
                ("frequency", Some(v)) => { *frequency = v; true }
                ("speed", Some(v)) => { *speed = v; true }
                _ => false,
            },
            Self::GlowBloom { threshold, intensity, radius } => match (key, f) {
                ("threshold", Some(v)) => { *threshold = v; true }
                ("intensity", Some(v)) => { *intensity = v; true }
                ("radius", Some(v)) => { *radius = v; true }
                _ => false,
            },
            Self::DropShadow { offset_x, offset_y, blur, color } => match key {
                "offset_x" => f.is_some_and(|v| { *offset_x = v; true }),
                "offset_y" => f.is_some_and(|v| { *offset_y = v; true }),
                "blur" => f.is_some_and(|v| { *blur = v; true }),
                "color" => c.is_some_and(|col| { *color = col; true }),
                _ => false,
            },
            Self::AlphaOutline { width, color } => match key {
                "width" => f.is_some_and(|v| { *width = v; true }),
                "color" => c.is_some_and(|col| { *color = col; true }),
                _ => false,
            },
            Self::ChromaticAberration { offset_px, angle_deg } => match (key, f) {
                ("offset_px", Some(v)) => { *offset_px = v; true }
                ("angle_deg", Some(v)) => { *angle_deg = v; true }
                _ => false,
            },
            Self::Glitch { intensity, block_size, rgb_split } => match (key, f) {
                ("intensity", Some(v)) => { *intensity = v; true }
                ("block_size", Some(v)) => { *block_size = v; true }
                ("rgb_split", Some(v)) => { *rgb_split = v; true }
                _ => false,
            },
            Self::FilmGrain { intensity, size } => match (key, f) {
                ("intensity", Some(v)) => { *intensity = v; true }
                ("size", Some(v)) => { *size = v; true }
                _ => false,
            },
            Self::Pixelate { block_size } => match (key, f) {
                ("block_size", Some(v)) => { *block_size = v; true }
                _ => false,
            },
            Self::Halftone { dot_size, contrast } => match (key, f) {
                ("dot_size", Some(v)) => { *dot_size = v; true }
                ("contrast", Some(v)) => { *contrast = v; true }
                _ => false,
            },
            Self::ScanlinesCrt { density, opacity, curvature } => match (key, f) {
                ("density", Some(v)) => { *density = v; true }
                ("opacity", Some(v)) => { *opacity = v; true }
                ("curvature", Some(v)) => { *curvature = v; true }
                _ => false,
            },
            Self::ChromaKey { key_color, similarity, smoothness, spill_suppression } => match key {
                "key_color" => c.is_some_and(|col| { *key_color = col; true }),
                "similarity" => f.is_some_and(|v| { *similarity = v; true }),
                "smoothness" => f.is_some_and(|v| { *smoothness = v; true }),
                "spill_suppression" => f.is_some_and(|v| { *spill_suppression = v; true }),
                _ => false,
            },
            Self::LumaKey { min_luma, max_luma, feather } => match (key, f) {
                ("min_luma", Some(v)) => { *min_luma = v; true }
                ("max_luma", Some(v)) => { *max_luma = v; true }
                ("feather", Some(v)) => { *feather = v; true }
                _ => false,
            },
            Self::ShapeMask { shape, x, y, w, h, feather, invert } => match key {
                "shape" => ch.is_some_and(|idx| {
                    *shape = if idx == 1 {
                        ShapeMaskKind::Ellipse
                    } else {
                        ShapeMaskKind::Rect
                    };
                    true
                }),
                "x" => f.is_some_and(|v| { *x = v; true }),
                "y" => f.is_some_and(|v| { *y = v; true }),
                "w" => f.is_some_and(|v| { *w = v; true }),
                "h" => f.is_some_and(|v| { *h = v; true }),
                "feather" => f.is_some_and(|v| { *feather = v; true }),
                "invert" => b.is_some_and(|v| { *invert = v; true }),
                _ => false,
            },
        };
        if matched {
            self.sanitize();
        }
        matched
    }

    pub fn set_param_f32(&mut self, key: &str, value: f32) -> bool {
        self.set_param(key, ModifierParamValue::Float(value))
    }

    pub fn set_param_bool(&mut self, key: &str, value: bool) -> bool {
        self.set_param(key, ModifierParamValue::Bool(value))
    }

    pub fn set_param_color(&mut self, key: &str, rgba: [f32; 4]) -> bool {
        self.set_param(key, ModifierParamValue::Color(rgba))
    }

    pub fn set_param_choice(&mut self, key: &str, idx: usize) -> bool {
        self.set_param(key, ModifierParamValue::Choice(idx))
    }
}

impl AudioModifierEffect {
    pub fn from_catalog_key(key: &str) -> Option<Self> {
        Some(match key {
            "gain" => Self::Gain { db: 0.0 },
            "pan" => Self::Pan { pan: 0.0 },
            "parametric_eq" => Self::ParametricEq {
                low_db: 0.0,
                mid_db: 0.0,
                high_db: 0.0,
                mid_freq_hz: 1000.0,
            },
            "compressor" => Self::Compressor {
                threshold_db: -18.0,
                ratio: 4.0,
                attack_ms: 10.0,
                release_ms: 120.0,
            },
            "limiter" => Self::Limiter { ceiling_db: -1.0 },
            "noise_gate" => Self::NoiseGate {
                threshold_db: -40.0,
                range_db: -24.0,
            },
            "filter" => Self::Filter {
                kind: AudioFilterKind::LowPass,
                cutoff_hz: 1200.0,
                resonance: 0.707,
            },
            "reverb" => Self::Reverb {
                room_size: 0.5,
                damping: 0.5,
                mix: 0.25,
            },
            "echo" => Self::Echo {
                delay_ms: 250.0,
                feedback: 0.35,
                mix: 0.25,
            },
            "pitch_shift" => Self::PitchShift { semitones: 0.0 },
            "stereo_width" => Self::StereoWidth { width: 1.0 },
            "denoise" => Self::Denoise { strength: 0.4 },
            "loudness_normalize" => Self::LoudnessNormalize { target_lufs: -14.0 },
            _ => return None,
        })
    }

    pub const fn catalog_key(&self) -> &'static str {
        match self {
            Self::Gain { .. } => "gain",
            Self::Pan { .. } => "pan",
            Self::ParametricEq { .. } => "parametric_eq",
            Self::Compressor { .. } => "compressor",
            Self::Limiter { .. } => "limiter",
            Self::NoiseGate { .. } => "noise_gate",
            Self::Filter { .. } => "filter",
            Self::Reverb { .. } => "reverb",
            Self::Echo { .. } => "echo",
            Self::PitchShift { .. } => "pitch_shift",
            Self::StereoWidth { .. } => "stereo_width",
            Self::Denoise { .. } => "denoise",
            Self::LoudnessNormalize { .. } => "loudness_normalize",
        }
    }

    pub const fn label(&self) -> &'static str {
        match self {
            Self::Gain { .. } => "Gain (dB)",
            Self::Pan { .. } => "Stereo Pan",
            Self::ParametricEq { .. } => "3-Band Parametric EQ",
            Self::Compressor { .. } => "Compressor",
            Self::Limiter { .. } => "Brickwall Limiter",
            Self::NoiseGate { .. } => "Noise Gate",
            Self::Filter { .. } => "Tone Filter",
            Self::Reverb { .. } => "Room Reverb",
            Self::Echo { .. } => "Delay / Echo",
            Self::PitchShift { .. } => "Pitch Shift",
            Self::StereoWidth { .. } => "Stereo Width",
            Self::Denoise { .. } => "Spectral Denoise",
            Self::LoudnessNormalize { .. } => "Loudness Normalize",
        }
    }

    pub const fn category(&self) -> ModifierCategory {
        ModifierCategory::AudioEffects
    }

    pub fn reset_to_defaults(&mut self) {
        if let Some(fresh) = Self::from_catalog_key(self.catalog_key()) {
            *self = fresh;
        }
    }

    pub fn sanitize(&mut self) {
        match self {
            Self::Gain { db } => *db = sanitize_f32(*db, 0.0, -48.0, 24.0),
            Self::Pan { pan } => *pan = sanitize_f32(*pan, 0.0, -1.0, 1.0),
            Self::ParametricEq {
                low_db,
                mid_db,
                high_db,
                mid_freq_hz,
            } => {
                *low_db = sanitize_f32(*low_db, 0.0, -18.0, 18.0);
                *mid_db = sanitize_f32(*mid_db, 0.0, -18.0, 18.0);
                *high_db = sanitize_f32(*high_db, 0.0, -18.0, 18.0);
                *mid_freq_hz = sanitize_f32(*mid_freq_hz, 1000.0, 200.0, 6000.0);
            }
            Self::Compressor {
                threshold_db,
                ratio,
                attack_ms,
                release_ms,
            } => {
                *threshold_db = sanitize_f32(*threshold_db, -18.0, -60.0, 0.0);
                *ratio = sanitize_f32(*ratio, 4.0, 1.0, 20.0);
                *attack_ms = sanitize_f32(*attack_ms, 10.0, 0.5, 200.0);
                *release_ms = sanitize_f32(*release_ms, 120.0, 10.0, 1000.0);
            }
            Self::Limiter { ceiling_db } => {
                *ceiling_db = sanitize_f32(*ceiling_db, -1.0, -24.0, 0.0);
            }
            Self::NoiseGate {
                threshold_db,
                range_db,
            } => {
                *threshold_db = sanitize_f32(*threshold_db, -40.0, -80.0, 0.0);
                *range_db = sanitize_f32(*range_db, -24.0, -80.0, 0.0);
            }
            Self::Filter {
                cutoff_hz,
                resonance,
                ..
            } => {
                *cutoff_hz = sanitize_f32(*cutoff_hz, 1200.0, 40.0, 18000.0);
                *resonance = sanitize_f32(*resonance, 0.707, 0.1, 12.0);
            }
            Self::Reverb {
                room_size,
                damping,
                mix,
            } => {
                *room_size = sanitize_f32(*room_size, 0.5, 0.0, 1.0);
                *damping = sanitize_f32(*damping, 0.5, 0.0, 1.0);
                *mix = sanitize_f32(*mix, 0.25, 0.0, 1.0);
            }
            Self::Echo {
                delay_ms,
                feedback,
                mix,
            } => {
                *delay_ms = sanitize_f32(*delay_ms, 250.0, 10.0, 2000.0);
                *feedback = sanitize_f32(*feedback, 0.35, 0.0, 0.95);
                *mix = sanitize_f32(*mix, 0.25, 0.0, 1.0);
            }
            Self::PitchShift { semitones } => {
                *semitones = sanitize_f32(*semitones, 0.0, -12.0, 12.0);
            }
            Self::StereoWidth { width } => *width = sanitize_f32(*width, 1.0, 0.0, 2.0),
            Self::Denoise { strength } => *strength = sanitize_f32(*strength, 0.4, 0.0, 1.0),
            Self::LoudnessNormalize { target_lufs } => {
                *target_lufs = sanitize_f32(*target_lufs, -14.0, -30.0, -6.0);
            }
        }
    }

    pub fn param_specs(&self) -> Vec<ModifierParamSpec> {
        match *self {
            Self::Gain { db } => vec![
                ModifierParamSpec::slider("db", "Gain", -48.0, 24.0, 0.5, 0.0, db, "dB"),
            ],
            Self::Pan { pan } => vec![
                ModifierParamSpec::slider("pan", "Pan", -1.0, 1.0, 0.02, 0.0, pan, ""),
            ],
            Self::ParametricEq {
                low_db,
                mid_db,
                high_db,
                mid_freq_hz,
            } => vec![
                ModifierParamSpec::slider("low_db", "Low", -18.0, 18.0, 0.5, 0.0, low_db, "dB"),
                ModifierParamSpec::slider("mid_db", "Mid", -18.0, 18.0, 0.5, 0.0, mid_db, "dB"),
                ModifierParamSpec::slider("high_db", "High", -18.0, 18.0, 0.5, 0.0, high_db, "dB"),
                ModifierParamSpec::slider("mid_freq_hz", "Mid Freq", 200.0, 6000.0, 25.0, 1000.0, mid_freq_hz, "Hz"),
            ],
            Self::Compressor {
                threshold_db,
                ratio,
                attack_ms,
                release_ms,
            } => vec![
                ModifierParamSpec::slider("threshold_db", "Threshold", -60.0, 0.0, 0.5, -18.0, threshold_db, "dB"),
                ModifierParamSpec::slider("ratio", "Ratio", 1.0, 20.0, 0.25, 4.0, ratio, ":1"),
                ModifierParamSpec::slider("attack_ms", "Attack", 0.5, 200.0, 1.0, 10.0, attack_ms, "ms"),
                ModifierParamSpec::slider("release_ms", "Release", 10.0, 1000.0, 5.0, 120.0, release_ms, "ms"),
            ],
            Self::Limiter { ceiling_db } => vec![
                ModifierParamSpec::slider("ceiling_db", "Ceiling", -24.0, 0.0, 0.2, -1.0, ceiling_db, "dB"),
            ],
            Self::NoiseGate {
                threshold_db,
                range_db,
            } => vec![
                ModifierParamSpec::slider("threshold_db", "Threshold", -80.0, 0.0, 1.0, -40.0, threshold_db, "dB"),
                ModifierParamSpec::slider("range_db", "Range", -80.0, 0.0, 1.0, -24.0, range_db, "dB"),
            ],
            Self::Filter {
                kind,
                cutoff_hz,
                resonance,
            } => vec![
                ModifierParamSpec::choice(
                    "kind",
                    "Mode",
                    AUDIO_FILTER_OPTIONS,
                    0,
                    match kind {
                        AudioFilterKind::LowPass => 0,
                        AudioFilterKind::HighPass => 1,
                        AudioFilterKind::BandPass => 2,
                    },
                ),
                ModifierParamSpec::slider("cutoff_hz", "Cutoff", 40.0, 18000.0, 20.0, 1200.0, cutoff_hz, "Hz"),
                ModifierParamSpec::slider("resonance", "Resonance", 0.1, 12.0, 0.1, 0.707, resonance, "Q"),
            ],
            Self::Reverb {
                room_size,
                damping,
                mix,
            } => vec![
                ModifierParamSpec::slider("room_size", "Room Size", 0.0, 1.0, 0.02, 0.5, room_size, ""),
                ModifierParamSpec::slider("damping", "Damping", 0.0, 1.0, 0.02, 0.5, damping, ""),
                ModifierParamSpec::slider("mix", "Mix", 0.0, 1.0, 0.02, 0.25, mix, ""),
            ],
            Self::Echo {
                delay_ms,
                feedback,
                mix,
            } => vec![
                ModifierParamSpec::slider("delay_ms", "Delay", 10.0, 2000.0, 10.0, 250.0, delay_ms, "ms"),
                ModifierParamSpec::slider("feedback", "Feedback", 0.0, 0.95, 0.02, 0.35, feedback, ""),
                ModifierParamSpec::slider("mix", "Mix", 0.0, 1.0, 0.02, 0.25, mix, ""),
            ],
            Self::PitchShift { semitones } => vec![
                ModifierParamSpec::slider("semitones", "Pitch", -12.0, 12.0, 0.25, 0.0, semitones, "st"),
            ],
            Self::StereoWidth { width } => vec![
                ModifierParamSpec::slider("width", "Width", 0.0, 2.0, 0.02, 1.0, width, ""),
            ],
            Self::Denoise { strength } => vec![
                ModifierParamSpec::slider("strength", "Strength", 0.0, 1.0, 0.02, 0.4, strength, ""),
            ],
            Self::LoudnessNormalize { target_lufs } => vec![
                ModifierParamSpec::slider("target_lufs", "Target", -30.0, -6.0, 0.5, -14.0, target_lufs, "LUFS"),
            ],
        }
    }

    pub fn set_param(&mut self, key: &str, value: ModifierParamValue) -> bool {
        match value {
            ModifierParamValue::Float(v) if !v.is_finite() => return false,
            ModifierParamValue::Color(rgba) if rgba.iter().any(|c| !c.is_finite()) => return false,
            _ => {}
        }
        let f = match value {
            ModifierParamValue::Float(v) => Some(v),
            ModifierParamValue::Choice(i) => Some(i as f32),
            ModifierParamValue::Bool(b) => Some(if b { 1.0 } else { 0.0 }),
            ModifierParamValue::Color(_) => None,
        };
        let ch = match value {
            ModifierParamValue::Choice(i) => Some(i),
            ModifierParamValue::Float(v) => Some(v.round().max(0.0) as usize),
            _ => None,
        };

        let matched = match self {
            Self::Gain { db } => match (key, f) {
                ("db", Some(v)) => { *db = v; true }
                _ => false,
            },
            Self::Pan { pan } => match (key, f) {
                ("pan", Some(v)) => { *pan = v; true }
                _ => false,
            },
            Self::ParametricEq { low_db, mid_db, high_db, mid_freq_hz } => match (key, f) {
                ("low_db", Some(v)) => { *low_db = v; true }
                ("mid_db", Some(v)) => { *mid_db = v; true }
                ("high_db", Some(v)) => { *high_db = v; true }
                ("mid_freq_hz", Some(v)) => { *mid_freq_hz = v; true }
                _ => false,
            },
            Self::Compressor { threshold_db, ratio, attack_ms, release_ms } => match (key, f) {
                ("threshold_db", Some(v)) => { *threshold_db = v; true }
                ("ratio", Some(v)) => { *ratio = v; true }
                ("attack_ms", Some(v)) => { *attack_ms = v; true }
                ("release_ms", Some(v)) => { *release_ms = v; true }
                _ => false,
            },
            Self::Limiter { ceiling_db } => match (key, f) {
                ("ceiling_db", Some(v)) => { *ceiling_db = v; true }
                _ => false,
            },
            Self::NoiseGate { threshold_db, range_db } => match (key, f) {
                ("threshold_db", Some(v)) => { *threshold_db = v; true }
                ("range_db", Some(v)) => { *range_db = v; true }
                _ => false,
            },
            Self::Filter { kind, cutoff_hz, resonance } => match key {
                "kind" => ch.is_some_and(|idx| {
                    *kind = match idx {
                        1 => AudioFilterKind::HighPass,
                        2 => AudioFilterKind::BandPass,
                        _ => AudioFilterKind::LowPass,
                    };
                    true
                }),
                "cutoff_hz" => f.is_some_and(|v| { *cutoff_hz = v; true }),
                "resonance" => f.is_some_and(|v| { *resonance = v; true }),
                _ => false,
            },
            Self::Reverb { room_size, damping, mix } => match (key, f) {
                ("room_size", Some(v)) => { *room_size = v; true }
                ("damping", Some(v)) => { *damping = v; true }
                ("mix", Some(v)) => { *mix = v; true }
                _ => false,
            },
            Self::Echo { delay_ms, feedback, mix } => match (key, f) {
                ("delay_ms", Some(v)) => { *delay_ms = v; true }
                ("feedback", Some(v)) => { *feedback = v; true }
                ("mix", Some(v)) => { *mix = v; true }
                _ => false,
            },
            Self::PitchShift { semitones } => match (key, f) {
                ("semitones", Some(v)) => { *semitones = v; true }
                _ => false,
            },
            Self::StereoWidth { width } => match (key, f) {
                ("width", Some(v)) => { *width = v; true }
                _ => false,
            },
            Self::Denoise { strength } => match (key, f) {
                ("strength", Some(v)) => { *strength = v; true }
                _ => false,
            },
            Self::LoudnessNormalize { target_lufs } => match (key, f) {
                ("target_lufs", Some(v)) => { *target_lufs = v; true }
                _ => false,
            },
        };
        if matched {
            self.sanitize();
        }
        matched
    }

    pub fn set_param_f32(&mut self, key: &str, value: f32) -> bool {
        self.set_param(key, ModifierParamValue::Float(value))
    }
}

/// Clipboard payload produced by [`copy_modifiers`] and consumed by
/// [`paste_modifiers`] or [`replace_clip_properties`] (`Ctrl+Shift+V`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModifierClipboard {
    pub visual_modifiers: Vec<VisualModifier>,
    pub audio_modifiers: Vec<AudioModifier>,
    pub transform: ClipTransform,
    pub blend_mode: Option<BlendMode>,
    pub transitions: Option<ClipTransitions>,
    pub volume: f64,
    pub pan: Option<f64>,
    pub fade_in: Option<f64>,
    pub fade_out: Option<f64>,
    pub keyframes: Option<BTreeMap<String, Vec<Keyframe>>>,
}

// ---------------------------------------------------------------------------
// Stack & Property Operations
// ---------------------------------------------------------------------------

fn find_unlocked_clip_mut<'a>(
    manifest: &'a mut ProjectManifest,
    clip_id: &str,
) -> Result<&'a mut Clip, TimelineEditError> {
    let idx = manifest
        .clips
        .iter()
        .position(|c| c.id == clip_id)
        .ok_or_else(|| TimelineEditError::ClipNotFound(clip_id.to_string()))?;
    let clip_locked = manifest.clips[idx].locked == Some(true)
        || manifest
            .tracks
            .iter()
            .find(|t| t.id == manifest.clips[idx].track_id)
            .is_some_and(|t| t.locked);
    if clip_locked {
        return Err(TimelineEditError::Locked);
    }
    Ok(&mut manifest.clips[idx])
}

fn next_unique_mod_id(existing: &HashSet<String>, prefix: &str) -> String {
    let mut n = existing.len() + 1;
    loop {
        let candidate = format!("{prefix}-{n}");
        if !existing.contains(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// Append a new [`VisualModifier`] onto `clip_id`, returning its unique modifier ID.
pub fn add_visual_modifier(
    manifest: &mut ProjectManifest,
    clip_id: &str,
    mut effect: VisualModifierEffect,
) -> Result<String, TimelineEditError> {
    effect.sanitize();
    let clip = find_unlocked_clip_mut(manifest, clip_id)?;
    let existing: HashSet<String> = clip.visual_modifiers.iter().map(|m| m.id.clone()).collect();
    let id = next_unique_mod_id(&existing, &format!("vmod-{}", effect.catalog_key()));
    clip.visual_modifiers.push(VisualModifier::new(id.clone(), effect));
    Ok(id)
}

/// Remove a [`VisualModifier`] by ID from `clip_id`.
pub fn remove_visual_modifier(
    manifest: &mut ProjectManifest,
    clip_id: &str,
    mod_id: &str,
) -> Result<(), TimelineEditError> {
    let clip = find_unlocked_clip_mut(manifest, clip_id)?;
    let before = clip.visual_modifiers.len();
    clip.visual_modifiers.retain(|m| m.id != mod_id);
    if clip.visual_modifiers.len() == before {
        return Err(TimelineEditError::InvalidOperation(format!(
            "visual modifier `{mod_id}` not found on clip `{clip_id}`"
        )));
    }
    Ok(())
}

/// Toggle `enabled` on a [`VisualModifier`], returning its new enabled state.
pub fn toggle_visual_modifier(
    manifest: &mut ProjectManifest,
    clip_id: &str,
    mod_id: &str,
) -> Result<bool, TimelineEditError> {
    let clip = find_unlocked_clip_mut(manifest, clip_id)?;
    let m = clip
        .visual_modifiers
        .iter_mut()
        .find(|m| m.id == mod_id)
        .ok_or_else(|| {
            TimelineEditError::InvalidOperation(format!(
                "visual modifier `{mod_id}` not found on clip `{clip_id}`"
            ))
        })?;
    m.enabled = !m.enabled;
    Ok(m.enabled)
}

/// Reorder a [`VisualModifier`] in the clip's stack by `delta` (`-1` up, `+1` down),
/// returning its new 0-based index.
pub fn move_visual_modifier(
    manifest: &mut ProjectManifest,
    clip_id: &str,
    mod_id: &str,
    delta: i32,
) -> Result<usize, TimelineEditError> {
    let clip = find_unlocked_clip_mut(manifest, clip_id)?;
    let pos = clip
        .visual_modifiers
        .iter()
        .position(|m| m.id == mod_id)
        .ok_or_else(|| {
            TimelineEditError::InvalidOperation(format!(
                "visual modifier `{mod_id}` not found on clip `{clip_id}`"
            ))
        })?;
    let max_idx = clip.visual_modifiers.len().saturating_sub(1);
    let target = (pos as isize + delta as isize).clamp(0, max_idx as isize) as usize;
    if target != pos {
        let item = clip.visual_modifiers.remove(pos);
        clip.visual_modifiers.insert(target, item);
    }
    Ok(target)
}

/// Replace the effect parameters of an existing [`VisualModifier`].
pub fn update_visual_modifier(
    manifest: &mut ProjectManifest,
    clip_id: &str,
    mod_id: &str,
    mut effect: VisualModifierEffect,
) -> Result<(), TimelineEditError> {
    effect.sanitize();
    let clip = find_unlocked_clip_mut(manifest, clip_id)?;
    let m = clip
        .visual_modifiers
        .iter_mut()
        .find(|m| m.id == mod_id)
        .ok_or_else(|| {
            TimelineEditError::InvalidOperation(format!(
                "visual modifier `{mod_id}` not found on clip `{clip_id}`"
            ))
        })?;
    m.effect = effect;
    Ok(())
}

/// Update a single named parameter on a [`VisualModifier`].
pub fn update_visual_modifier_param(
    manifest: &mut ProjectManifest,
    clip_id: &str,
    mod_id: &str,
    param_key: &str,
    value: ModifierParamValue,
) -> Result<(), TimelineEditError> {
    let clip = find_unlocked_clip_mut(manifest, clip_id)?;
    let m = clip
        .visual_modifiers
        .iter_mut()
        .find(|m| m.id == mod_id)
        .ok_or_else(|| {
            TimelineEditError::InvalidOperation(format!(
                "visual modifier `{mod_id}` not found on clip `{clip_id}`"
            ))
        })?;
    if !m.effect.set_param(param_key, value) {
        return Err(TimelineEditError::InvalidOperation(format!(
            "unknown parameter `{param_key}` for modifier `{mod_id}`"
        )));
    }
    Ok(())
}

/// Reset a [`VisualModifier`] back to its catalog defaults (clearing its modifier keyframes).
pub fn reset_visual_modifier(
    manifest: &mut ProjectManifest,
    clip_id: &str,
    mod_id: &str,
) -> Result<(), TimelineEditError> {
    let clip = find_unlocked_clip_mut(manifest, clip_id)?;
    let m = clip
        .visual_modifiers
        .iter_mut()
        .find(|m| m.id == mod_id)
        .ok_or_else(|| {
            TimelineEditError::InvalidOperation(format!(
                "visual modifier `{mod_id}` not found on clip `{clip_id}`"
            ))
        })?;
    m.effect.reset_to_defaults();
    m.keyframes.clear();
    Ok(())
}

/// Append a new [`AudioModifier`] onto `clip_id`, returning its unique modifier ID.
pub fn add_audio_modifier(
    manifest: &mut ProjectManifest,
    clip_id: &str,
    mut effect: AudioModifierEffect,
) -> Result<String, TimelineEditError> {
    effect.sanitize();
    let clip = find_unlocked_clip_mut(manifest, clip_id)?;
    let existing: HashSet<String> = clip.audio_modifiers.iter().map(|m| m.id.clone()).collect();
    let id = next_unique_mod_id(&existing, &format!("amod-{}", effect.catalog_key()));
    clip.audio_modifiers.push(AudioModifier::new(id.clone(), effect));
    Ok(id)
}

/// Remove an [`AudioModifier`] by ID from `clip_id`.
pub fn remove_audio_modifier(
    manifest: &mut ProjectManifest,
    clip_id: &str,
    mod_id: &str,
) -> Result<(), TimelineEditError> {
    let clip = find_unlocked_clip_mut(manifest, clip_id)?;
    let before = clip.audio_modifiers.len();
    clip.audio_modifiers.retain(|m| m.id != mod_id);
    if clip.audio_modifiers.len() == before {
        return Err(TimelineEditError::InvalidOperation(format!(
            "audio modifier `{mod_id}` not found on clip `{clip_id}`"
        )));
    }
    Ok(())
}

/// Toggle `enabled` on an [`AudioModifier`], returning its new enabled state.
pub fn toggle_audio_modifier(
    manifest: &mut ProjectManifest,
    clip_id: &str,
    mod_id: &str,
) -> Result<bool, TimelineEditError> {
    let clip = find_unlocked_clip_mut(manifest, clip_id)?;
    let m = clip
        .audio_modifiers
        .iter_mut()
        .find(|m| m.id == mod_id)
        .ok_or_else(|| {
            TimelineEditError::InvalidOperation(format!(
                "audio modifier `{mod_id}` not found on clip `{clip_id}`"
            ))
        })?;
    m.enabled = !m.enabled;
    Ok(m.enabled)
}

/// Reorder an [`AudioModifier`] in the clip's stack by `delta` (`-1` up, `+1` down).
pub fn move_audio_modifier(
    manifest: &mut ProjectManifest,
    clip_id: &str,
    mod_id: &str,
    delta: i32,
) -> Result<usize, TimelineEditError> {
    let clip = find_unlocked_clip_mut(manifest, clip_id)?;
    let pos = clip
        .audio_modifiers
        .iter()
        .position(|m| m.id == mod_id)
        .ok_or_else(|| {
            TimelineEditError::InvalidOperation(format!(
                "audio modifier `{mod_id}` not found on clip `{clip_id}`"
            ))
        })?;
    let max_idx = clip.audio_modifiers.len().saturating_sub(1);
    let target = (pos as isize + delta as isize).clamp(0, max_idx as isize) as usize;
    if target != pos {
        let item = clip.audio_modifiers.remove(pos);
        clip.audio_modifiers.insert(target, item);
    }
    Ok(target)
}

/// Replace the effect parameters of an existing [`AudioModifier`].
pub fn update_audio_modifier(
    manifest: &mut ProjectManifest,
    clip_id: &str,
    mod_id: &str,
    mut effect: AudioModifierEffect,
) -> Result<(), TimelineEditError> {
    effect.sanitize();
    let clip = find_unlocked_clip_mut(manifest, clip_id)?;
    let m = clip
        .audio_modifiers
        .iter_mut()
        .find(|m| m.id == mod_id)
        .ok_or_else(|| {
            TimelineEditError::InvalidOperation(format!(
                "audio modifier `{mod_id}` not found on clip `{clip_id}`"
            ))
        })?;
    m.effect = effect;
    Ok(())
}

/// Update a single named parameter on an [`AudioModifier`].
pub fn update_audio_modifier_param(
    manifest: &mut ProjectManifest,
    clip_id: &str,
    mod_id: &str,
    param_key: &str,
    value: ModifierParamValue,
) -> Result<(), TimelineEditError> {
    let clip = find_unlocked_clip_mut(manifest, clip_id)?;
    let m = clip
        .audio_modifiers
        .iter_mut()
        .find(|m| m.id == mod_id)
        .ok_or_else(|| {
            TimelineEditError::InvalidOperation(format!(
                "audio modifier `{mod_id}` not found on clip `{clip_id}`"
            ))
        })?;
    if !m.effect.set_param(param_key, value) {
        return Err(TimelineEditError::InvalidOperation(format!(
            "unknown parameter `{param_key}` for audio modifier `{mod_id}`"
        )));
    }
    Ok(())
}

/// Reset an [`AudioModifier`] back to its catalog defaults.
pub fn reset_audio_modifier(
    manifest: &mut ProjectManifest,
    clip_id: &str,
    mod_id: &str,
) -> Result<(), TimelineEditError> {
    let clip = find_unlocked_clip_mut(manifest, clip_id)?;
    let m = clip
        .audio_modifiers
        .iter_mut()
        .find(|m| m.id == mod_id)
        .ok_or_else(|| {
            TimelineEditError::InvalidOperation(format!(
                "audio modifier `{mod_id}` not found on clip `{clip_id}`"
            ))
        })?;
    m.effect.reset_to_defaults();
    m.keyframes.clear();
    Ok(())
}

/// Copy a clip's modifiers, transform, blend mode, transitions, audio levels, and keyframes.
pub fn copy_modifiers(
    manifest: &ProjectManifest,
    clip_id: &str,
) -> Result<ModifierClipboard, TimelineEditError> {
    let clip = manifest
        .clips
        .iter()
        .find(|c| c.id == clip_id)
        .ok_or_else(|| TimelineEditError::ClipNotFound(clip_id.to_string()))?;
    Ok(ModifierClipboard {
        visual_modifiers: clip.visual_modifiers.clone(),
        audio_modifiers: clip.audio_modifiers.clone(),
        transform: clip.transform.clone(),
        blend_mode: clip.blend_mode,
        transitions: Some(ClipTransitions::from_clip(clip)),
        volume: clip.volume,
        pan: clip.pan,
        fade_in: clip.fade_in,
        fade_out: clip.fade_out,
        keyframes: clip.keyframes.clone(),
    })
}

/// Append copied visual and audio modifiers onto `clip_id` with fresh unique IDs,
/// returning the newly created modifier IDs.
pub fn paste_modifiers(
    manifest: &mut ProjectManifest,
    clip_id: &str,
    clipboard: &ModifierClipboard,
) -> Result<Vec<String>, TimelineEditError> {
    let clip = find_unlocked_clip_mut(manifest, clip_id)?;
    let mut created_ids = Vec::new();

    let mut used_v: HashSet<String> = clip.visual_modifiers.iter().map(|m| m.id.clone()).collect();
    for src in &clipboard.visual_modifiers {
        let mut cloned = src.clone();
        cloned.sanitize();
        let id = next_unique_mod_id(&used_v, &format!("vmod-{}", cloned.effect.catalog_key()));
        used_v.insert(id.clone());
        cloned.id = id.clone();
        clip.visual_modifiers.push(cloned);
        created_ids.push(id);
    }

    let mut used_a: HashSet<String> = clip.audio_modifiers.iter().map(|m| m.id.clone()).collect();
    for src in &clipboard.audio_modifiers {
        let mut cloned = src.clone();
        cloned.sanitize();
        let id = next_unique_mod_id(&used_a, &format!("amod-{}", cloned.effect.catalog_key()));
        used_a.insert(id.clone());
        cloned.id = id.clone();
        clip.audio_modifiers.push(cloned);
        created_ids.push(id);
    }

    Ok(created_ids)
}

/// Replace all clip properties (`Ctrl+Shift+V`): overwrites transform, blend mode,
/// transitions, audio settings, keyframes, and modifier stacks from `clipboard`.
pub fn replace_clip_properties(
    manifest: &mut ProjectManifest,
    clip_id: &str,
    clipboard: &ModifierClipboard,
) -> Result<(), TimelineEditError> {
    let clip = find_unlocked_clip_mut(manifest, clip_id)?;
    clip.transform = clipboard.transform.clone();
    clip.blend_mode = clipboard.blend_mode;
    clip.volume = clipboard.volume;
    clip.pan = clipboard.pan;
    clip.fade_in = clipboard.fade_in;
    clip.fade_out = clipboard.fade_out;
    clip.keyframes = clipboard.keyframes.clone();

    clip.visual_modifiers.clear();
    let mut used_v = HashSet::new();
    for src in &clipboard.visual_modifiers {
        let mut cloned = src.clone();
        cloned.sanitize();
        let id = next_unique_mod_id(&used_v, &format!("vmod-{}", cloned.effect.catalog_key()));
        used_v.insert(id.clone());
        cloned.id = id;
        clip.visual_modifiers.push(cloned);
    }

    clip.audio_modifiers.clear();
    let mut used_a = HashSet::new();
    for src in &clipboard.audio_modifiers {
        let mut cloned = src.clone();
        cloned.sanitize();
        let id = next_unique_mod_id(&used_a, &format!("amod-{}", cloned.effect.catalog_key()));
        used_a.insert(id.clone());
        cloned.id = id;
        clip.audio_modifiers.push(cloned);
    }

    if let Some(mut transitions) = clipboard.transitions.clone() {
        transitions.clamp_for_duration(clip.duration);
        sync_legacy_transitions(clip, &transitions);
        clip.transitions = Some(transitions);
    }
    Ok(())
}

/// Set a clip's [`ClipTransitions`] (honoring `linked` and clamping durations),
/// keeping legacy `intro_transition` and `outro_transition` fields synchronized.
pub fn set_clip_transitions(
    manifest: &mut ProjectManifest,
    clip_id: &str,
    mut transitions: ClipTransitions,
) -> Result<(), TimelineEditError> {
    if !transitions.intro_duration.is_finite() || !transitions.outro_duration.is_finite() {
        return Err(TimelineEditError::InvalidOperation(
            "transition durations must be finite".to_string(),
        ));
    }
    let clip = find_unlocked_clip_mut(manifest, clip_id)?;
    transitions.clamp_for_duration(clip.duration);
    sync_legacy_transitions(clip, &transitions);
    clip.transitions = Some(transitions);
    Ok(())
}

fn sync_legacy_transitions(clip: &mut Clip, transitions: &ClipTransitions) {
    clip.intro_transition = if transitions.intro == TransitionPreset::None
        || transitions.intro_duration <= 1e-6
    {
        None
    } else {
        Some(Transition {
            kind: transitions.intro.to_legacy_kind(),
            placement: TransitionPlacement::Intro,
            duration: transitions.intro_duration,
            easing: transitions.intro_easing,
            preset: Some(transitions.intro),
            linked: transitions.linked,
        })
    };

    clip.outro_transition = if transitions.outro == TransitionPreset::None
        || transitions.outro_duration <= 1e-6
    {
        None
    } else {
        Some(Transition {
            kind: transitions.outro.to_legacy_kind(),
            placement: TransitionPlacement::Outro,
            duration: transitions.outro_duration,
            easing: transitions.outro_easing,
            preset: Some(transitions.outro),
            linked: transitions.linked,
        })
    };
}

/// Toggle a keyframe on `property_path` at clip-local `time_sec`.
///
/// - If a keyframe already exists within `0.005s` of `time_sec`, removes it and
///   returns `Ok(false)`.
/// - Otherwise inserts a new keyframe (keeping keyframes sorted by time) and
///   returns `Ok(true)`.
/// - Supports both clip-level paths (`"transform.x"`, `"transform.y"`,
///   `"transform.scale"`, `"transform.scaleX"`, `"transform.scaleY"`,
///   `"transform.rotation"`, `"transform.opacity"`, `"volume"`, `"pan"`) and
///   modifier paths (`"modifier.<mod_id>.<param_key>"`).
pub fn toggle_property_keyframe(
    manifest: &mut ProjectManifest,
    clip_id: &str,
    property_path: &str,
    time_sec: f64,
    value: f64,
    easing: EasingType,
) -> Result<bool, TimelineEditError> {
    if !time_sec.is_finite() || !value.is_finite() {
        return Err(TimelineEditError::InvalidOperation(
            "keyframe time and value must be finite".to_string(),
        ));
    }
    let path = property_path.trim();
    if path.is_empty() {
        return Err(TimelineEditError::InvalidOperation(
            "property_path cannot be empty".to_string(),
        ));
    }
    let clip = find_unlocked_clip_mut(manifest, clip_id)?;
    let clamped_time = time_sec.clamp(0.0, clip.duration.max(0.0));

    // Modifier-scoped path: `modifier.<mod_id>.<param_key>`
    if let Some(rest) = path.strip_prefix("modifier.") {
        if let Some((mod_id, param_key)) = rest.split_once('.') {
            if let Some(vm) = clip.visual_modifiers.iter_mut().find(|m| m.id == mod_id) {
                let list = vm.keyframes.entry(param_key.to_string()).or_default();
                let added = toggle_keyframe_in_vec(list, param_key, clamped_time, value, easing);
                if list.is_empty() {
                    vm.keyframes.remove(param_key);
                }
                return Ok(added);
            }
            if let Some(am) = clip.audio_modifiers.iter_mut().find(|m| m.id == mod_id) {
                let list = am.keyframes.entry(param_key.to_string()).or_default();
                let added = toggle_keyframe_in_vec(list, param_key, clamped_time, value, easing);
                if list.is_empty() {
                    am.keyframes.remove(param_key);
                }
                return Ok(added);
            }
            return Err(TimelineEditError::InvalidOperation(format!(
                "modifier `{mod_id}` not found on clip `{clip_id}`"
            )));
        }
    }

    let map = clip.keyframes.get_or_insert_with(BTreeMap::new);
    let list = map.entry(path.to_string()).or_default();
    let added = toggle_keyframe_in_vec(list, path, clamped_time, value, easing);
    if list.is_empty() {
        map.remove(path);
    }
    if map.is_empty() {
        clip.keyframes = None;
    }
    Ok(added)
}

fn toggle_keyframe_in_vec(
    list: &mut Vec<Keyframe>,
    key_prefix: &str,
    time_sec: f64,
    value: f64,
    easing: EasingType,
) -> bool {
    const EPS_TIME: f64 = 0.005;
    if let Some(existing_idx) = list.iter().position(|k| (k.time - time_sec).abs() <= EPS_TIME) {
        list.remove(existing_idx);
        return false;
    }
    let existing_ids: HashSet<String> = list.iter().map(|k| k.id.clone()).collect();
    let id = next_unique_mod_id(&existing_ids, &format!("kf-{key_prefix}"));
    list.push(Keyframe {
        id,
        time: time_sec,
        value,
        easing,
    });
    list.sort_by(|a, b| a.time.total_cmp(&b.time));
    true
}

fn eval_keyframe_track(kfs: &[Keyframe], time_sec: f64) -> Option<f64> {
    if kfs.is_empty() {
        return None;
    }
    if kfs.len() == 1 || time_sec <= kfs[0].time {
        return Some(kfs[0].value);
    }
    let last = kfs.last().unwrap();
    if time_sec >= last.time {
        return Some(last.value);
    }
    for pair in kfs.windows(2) {
        let a = &pair[0];
        let b = &pair[1];
        if time_sec >= a.time && time_sec <= b.time {
            let span = (b.time - a.time).max(1e-9);
            let raw_t = ((time_sec - a.time) / span).clamp(0.0, 1.0);
            let eased = eval_easing(a.easing, raw_t);
            return Some(a.value + (b.value - a.value) * eased);
        }
    }
    Some(last.value)
}

/// Check whether `clip` currently has a keyframe on `property_path` within `0.005s` of `time_sec`.
pub fn has_keyframe_at(clip: &Clip, property_path: &str, time_sec: f64) -> bool {
    const EPS_TIME: f64 = 0.005;
    if let Some(rest) = property_path.strip_prefix("modifier.") {
        if let Some((mod_id, param_key)) = rest.split_once('.') {
            if let Some(vm) = clip.visual_modifiers.iter().find(|m| m.id == mod_id) {
                return vm
                    .keyframes
                    .get(param_key)
                    .is_some_and(|kfs| kfs.iter().any(|k| (k.time - time_sec).abs() <= EPS_TIME));
            }
            if let Some(am) = clip.audio_modifiers.iter().find(|m| m.id == mod_id) {
                return am
                    .keyframes
                    .get(param_key)
                    .is_some_and(|kfs| kfs.iter().any(|k| (k.time - time_sec).abs() <= EPS_TIME));
            }
            return false;
        }
    }
    clip.keyframes
        .as_ref()
        .and_then(|map| map.get(property_path))
        .is_some_and(|kfs| kfs.iter().any(|k| (k.time - time_sec).abs() <= EPS_TIME))
}

/// Toggle an RGBA color keyframe on `clip.color_keyframes` at `time_sec`.
pub fn toggle_color_keyframe(
    clip: &mut Clip,
    property_path: &str,
    time_sec: f64,
    value: [f32; 4],
    easing: EasingType,
) -> bool {
    const EPS_TIME: f64 = 0.02;
    let t = if time_sec.is_finite() {
        time_sec.max(0.0)
    } else {
        0.0
    };
    let map = clip.color_keyframes.get_or_insert_with(BTreeMap::new);
    let list = map.entry(property_path.to_string()).or_default();
    if let Some(pos) = list.iter().position(|k| (k.time - t).abs() <= EPS_TIME) {
        list.remove(pos);
        if list.is_empty() {
            map.remove(property_path);
        }
        if map.is_empty() {
            clip.color_keyframes = None;
        }
        false
    } else {
        list.push(ColorKeyframe {
            id: format!("ckf-{}", uuid::Uuid::new_v4().simple()),
            time: t,
            value,
            easing,
        });
        list.sort_by(|a, b| a.time.total_cmp(&b.time));
        true
    }
}

pub fn has_color_keyframe_at(clip: &Clip, property_path: &str, time_sec: f64) -> bool {
    const EPS_TIME: f64 = 0.02;
    if !time_sec.is_finite() {
        return false;
    }
    clip.color_keyframes
        .as_ref()
        .and_then(|map| map.get(property_path))
        .is_some_and(|kfs| kfs.iter().any(|k| (k.time - time_sec).abs() <= EPS_TIME))
}

/// Evaluate an eased RGBA color keyframe track at `time_sec`.
pub fn evaluate_clip_color_at(
    clip: &Clip,
    property_path: &str,
    time_sec: f64,
) -> Option<[f32; 4]> {
    if !time_sec.is_finite() {
        return None;
    }
    let kfs = clip.color_keyframes.as_ref()?.get(property_path)?;
    if kfs.is_empty() {
        return None;
    }
    let first = &kfs[0];
    if time_sec <= first.time {
        return Some(first.value);
    }
    let last = kfs.last()?;
    if time_sec >= last.time {
        return Some(last.value);
    }
    for pair in kfs.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if time_sec >= a.time && time_sec <= b.time {
            let span = (b.time - a.time).max(1e-6);
            let u = eval_easing(a.easing, ((time_sec - a.time) / span).clamp(0.0, 1.0)) as f32;
            return Some([
                (a.value[0] + (b.value[0] - a.value[0]) * u).clamp(0.0, 1.0),
                (a.value[1] + (b.value[1] - a.value[1]) * u).clamp(0.0, 1.0),
                (a.value[2] + (b.value[2] - a.value[2]) * u).clamp(0.0, 1.0),
                (a.value[3] + (b.value[3] - a.value[3]) * u).clamp(0.0, 1.0),
            ]);
        }
    }
    Some(last.value)
}

/// Toggle a step-interpolated keyframe (seed, enum, string, drawing ID) on `clip.step_keyframes`.
pub fn toggle_step_keyframe(
    clip: &mut Clip,
    property_path: &str,
    time_sec: f64,
    value: impl Into<String>,
) -> bool {
    const EPS_TIME: f64 = 0.02;
    let t = if time_sec.is_finite() {
        time_sec.max(0.0)
    } else {
        0.0
    };
    let map = clip.step_keyframes.get_or_insert_with(BTreeMap::new);
    let list = map.entry(property_path.to_string()).or_default();
    if let Some(pos) = list.iter().position(|k| (k.time - t).abs() <= EPS_TIME) {
        list.remove(pos);
        if list.is_empty() {
            map.remove(property_path);
        }
        if map.is_empty() {
            clip.step_keyframes = None;
        }
        false
    } else {
        list.push(StepKeyframe {
            id: format!("skf-{}", uuid::Uuid::new_v4().simple()),
            time: t,
            value: value.into(),
        });
        list.sort_by(|a, b| a.time.total_cmp(&b.time));
        true
    }
}

pub fn has_step_keyframe_at(clip: &Clip, property_path: &str, time_sec: f64) -> bool {
    const EPS_TIME: f64 = 0.02;
    if !time_sec.is_finite() {
        return false;
    }
    clip.step_keyframes
        .as_ref()
        .and_then(|map| map.get(property_path))
        .is_some_and(|kfs| kfs.iter().any(|k| (k.time - time_sec).abs() <= EPS_TIME))
}

/// Evaluate a step-interpolated keyframe track, resolving to the latest keyframe at `time <= time_sec`.
pub fn evaluate_clip_step_at<'a>(
    clip: &'a Clip,
    property_path: &str,
    time_sec: f64,
) -> Option<&'a str> {
    if !time_sec.is_finite() {
        return None;
    }
    let kfs = clip.step_keyframes.as_ref()?.get(property_path)?;
    if kfs.is_empty() || time_sec < kfs[0].time - 1e-6 {
        return None;
    }
    let mut chosen = kfs[0].value.as_str();
    for kf in kfs {
        if kf.time <= time_sec + 1e-6 {
            chosen = kf.value.as_str();
        } else {
            break;
        }
    }
    Some(chosen)
}

/// Evaluate a clip or modifier property at clip-local `time_sec`, interpolating any
/// keyframes with their configured [`EasingType`] or falling back to the static value.
pub fn evaluate_clip_property_at(clip: &Clip, property_path: &str, time_sec: f64) -> Option<f64> {
    if !time_sec.is_finite() {
        return None;
    }
    if let Some(rest) = property_path.strip_prefix("modifier.") {
        if let Some((mod_id, param_key)) = rest.split_once('.') {
            if let Some(vm) = clip.visual_modifiers.iter().find(|m| m.id == mod_id) {
                if let Some(kfs) = vm.keyframes.get(param_key) {
                    if let Some(v) = eval_keyframe_track(kfs, time_sec) {
                        return Some(v);
                    }
                }
                return vm
                    .effect
                    .param_specs()
                    .into_iter()
                    .find(|s| s.key == param_key)
                    .map(|s| s.value as f64);
            }
            if let Some(am) = clip.audio_modifiers.iter().find(|m| m.id == mod_id) {
                if let Some(kfs) = am.keyframes.get(param_key) {
                    if let Some(v) = eval_keyframe_track(kfs, time_sec) {
                        return Some(v);
                    }
                }
                return am
                    .effect
                    .param_specs()
                    .into_iter()
                    .find(|s| s.key == param_key)
                    .map(|s| s.value as f64);
            }
            return None;
        }
    }

    if let Some(kfs) = clip.keyframes.as_ref().and_then(|m| m.get(property_path)) {
        if let Some(v) = eval_keyframe_track(kfs, time_sec) {
            return Some(v);
        }
    }

    match property_path {
        "transform.x" => Some(clip.transform.x),
        "transform.y" => Some(clip.transform.y),
        "transform.scale" => Some(clip.transform.scale),
        "transform.scaleX" | "transform.scale_x" => {
            Some(clip.transform.scale_x.unwrap_or(clip.transform.scale))
        }
        "transform.scaleY" | "transform.scale_y" => {
            Some(clip.transform.scale_y.unwrap_or(clip.transform.scale))
        }
        "transform.rotation" => Some(clip.transform.rotation),
        "transform.opacity" => Some(clip.transform.opacity),
        "transform.originX" | "transform.anchorX" | "transform.origin_x" => {
            Some(clip.transform.origin_x.unwrap_or(0.0))
        }
        "transform.originY" | "transform.anchorY" | "transform.origin_y" => {
            Some(clip.transform.origin_y.unwrap_or(0.0))
        }
        "transform.shearX" | "transform.shear_x" => Some(clip.transform.shear_x.unwrap_or(0.0)),
        "transform.shearY" | "transform.shear_y" => Some(clip.transform.shear_y.unwrap_or(0.0)),
        "volume" => Some(clip.volume),
        "pan" => Some(clip.pan.unwrap_or(0.0)),
        "fadeIn" | "fade_in" => Some(clip.fade_in.unwrap_or(0.0)),
        "fadeOut" | "fade_out" => Some(clip.fade_out.unwrap_or(0.0)),
        _ => None,
    }
}

/// Evaluate all enabled [`VisualModifier`]s on `clip` at `local_time_sec`, applying
/// any modifier parameter keyframes so GPU preview and export receive animated values.
pub fn evaluate_visual_modifiers_at(clip: &Clip, local_time_sec: f64) -> Vec<VisualModifier> {
    clip.visual_modifiers
        .iter()
        .filter(|m| m.enabled)
        .map(|m| {
            let mut evaluated = m.clone();
            if local_time_sec.is_finite() {
                for (param_key, kfs) in &m.keyframes {
                    if let Some(v) = eval_keyframe_track(kfs, local_time_sec) {
                        evaluated.effect.set_param_f32(param_key, v as f32);
                    }
                }
            }
            evaluated.sanitize();
            evaluated
        })
        .collect()
}

/// Evaluate clip-level shutter [`crate::ClipMotionBlur`] at `local_time_sec` and
/// synthesize GPU blur modifier pass(es) proportional to animated transform /
/// transition velocity over the `[phase, phase + angle]` shutter window.
///
/// Appending these passes to [`evaluate_visual_modifiers_at`] ensures 1:1 parity
/// between live GPU preview (`anakot-editor`) and headless FFmpeg export (`anakot-export`).
pub fn evaluate_motion_blur_modifiers(
    clip: &Clip,
    local_time_sec: f64,
    fps: f64,
) -> Vec<VisualModifier> {
    let Some(raw_mb) = clip.motion_blur.as_ref() else {
        return Vec::new();
    };
    let mb = raw_mb.sanitized();
    if !mb.enabled || mb.shutter_angle <= 0.1 || !local_time_sec.is_finite() {
        return Vec::new();
    }

    let safe_fps = if fps.is_finite() && fps >= 1.0 {
        fps
    } else {
        30.0
    };
    let shutter_dur = (mb.shutter_angle / 360.0) / safe_fps;
    let phase_offset = (mb.shutter_phase / 360.0) / safe_fps;
    let samples = mb.samples.clamp(2, 32) as usize;
    let dur = clip.duration.max(0.0);

    let eval_pose = |t: f64| -> (f64, f64, f64, f64) {
        let clamped_t = t.clamp(0.0, dur);
        let mut x = evaluate_clip_property_at(clip, "transform.x", clamped_t)
            .unwrap_or(clip.transform.x);
        let mut y = evaluate_clip_property_at(clip, "transform.y", clamped_t)
            .unwrap_or(clip.transform.y);
        let base_s = evaluate_clip_property_at(clip, "transform.scale", clamped_t)
            .unwrap_or(clip.transform.scale);
        let sx = evaluate_clip_property_at(clip, "transform.scaleX", clamped_t)
            .or_else(|| evaluate_clip_property_at(clip, "transform.scale_x", clamped_t))
            .or(clip.transform.scale_x)
            .unwrap_or(base_s);
        let sy = evaluate_clip_property_at(clip, "transform.scaleY", clamped_t)
            .or_else(|| evaluate_clip_property_at(clip, "transform.scale_y", clamped_t))
            .or(clip.transform.scale_y)
            .unwrap_or(base_s);
        let mut scale = 0.5 * (sx + sy);
        let rot = evaluate_clip_property_at(clip, "transform.rotation", clamped_t)
            .unwrap_or(clip.transform.rotation);

        // Include active intro/outro Slide & Zoom transitions in motion velocity.
        let tr = ClipTransitions::from_clip(clip);
        let apply_tr = |preset: TransitionPreset, progress: f64, x: &mut f64, y: &mut f64, scale: &mut f64| {
            let inv = 1.0 - progress.clamp(0.0, 1.0);
            match preset {
                TransitionPreset::SlideLeft | TransitionPreset::WhipPan | TransitionPreset::BouncePush => {
                    *x += inv * 480.0
                }
                TransitionPreset::SlideRight => *x -= inv * 480.0,
                TransitionPreset::SlideUp | TransitionPreset::Rise => *y += inv * 320.0,
                TransitionPreset::SlideDown | TransitionPreset::Drop => *y -= inv * 320.0,
                TransitionPreset::ZoomIn | TransitionPreset::CrashZoom => {
                    *scale *= 0.65 + 0.35 * progress
                }
                TransitionPreset::ZoomOut => *scale *= 1.35 - 0.35 * progress,
                _ => {}
            }
        };
        if tr.intro != TransitionPreset::None && tr.intro_duration > 1e-6 && clamped_t < tr.intro_duration {
            let p = eval_easing(tr.intro_easing, (clamped_t / tr.intro_duration).clamp(0.0, 1.0));
            apply_tr(tr.intro, p, &mut x, &mut y, &mut scale);
        } else if tr.outro != TransitionPreset::None
            && tr.outro_duration > 1e-6
            && (dur - clamped_t) < tr.outro_duration
        {
            let rem = (dur - clamped_t).clamp(0.0, tr.outro_duration);
            let p = eval_easing(tr.outro_easing, (rem / tr.outro_duration).clamp(0.0, 1.0));
            apply_tr(tr.outro, p, &mut x, &mut y, &mut scale);
        }

        (x, y, scale, rot)
    };

    // Sample the clip pose across the shutter exposure interval [t_start, t_end].
    let mut poses = Vec::with_capacity(samples);
    for i in 0..samples {
        let frac = i as f64 / (samples - 1).max(1) as f64;
        let sample_t = local_time_sec + phase_offset + shutter_dur * frac;
        poses.push(eval_pose(sample_t));
    }

    let first = poses[0];
    let last = poses[poses.len() - 1];

    // Accumulate path length and weighted tangent across all sub-frame samples so
    // curved or easing-driven trajectories preserve smooth blur direction and length.
    let mut total_dist = 0.0_f64;
    let mut sum_dx = 0.0_f64;
    let mut sum_dy = 0.0_f64;
    let mut total_dscale = 0.0_f64;
    let mut total_drot = 0.0_f64;
    for pair in poses.windows(2) {
        let dx = pair[1].0 - pair[0].0;
        let dy = pair[1].1 - pair[0].1;
        total_dist += dx.hypot(dy);
        sum_dx += dx;
        sum_dy += dy;
        total_dscale += (pair[1].2 - pair[0].2).abs();
        total_drot += (pair[1].3 - pair[0].3).abs();
    }

    let mut out = Vec::new();
    let sample_quality = (0.75 + (samples as f64 / 32.0) * 0.25).clamp(0.75, 1.0);

    // 1. Translational directional motion blur
    if total_dist > 0.35 {
        let angle_deg = sum_dy.atan2(sum_dx).to_degrees();
        let radius = ((total_dist * 0.55 * sample_quality) as f32).clamp(0.5, 96.0);
        out.push(VisualModifier {
            id: "__motion_blur_dir__".to_string(),
            enabled: true,
            effect: VisualModifierEffect::DirectionalBlur {
                radius,
                angle_deg: angle_deg as f32,
            },
            keyframes: BTreeMap::new(),
        });

        // For high-sample curved motion (first-half vs second-half heading differs noticeably),
        // add a second complementary directional pass along the secondary tangent.
        if samples >= 8 && poses.len() >= 4 {
            let mid = poses[poses.len() / 2];
            let dx1 = mid.0 - first.0;
            let dy1 = mid.1 - first.1;
            let dx2 = last.0 - mid.0;
            let dy2 = last.1 - mid.1;
            if dx1.hypot(dy1) > 1.0 && dx2.hypot(dy2) > 1.0 {
                let a1 = dy1.atan2(dx1).to_degrees();
                let a2 = dy2.atan2(dx2).to_degrees();
                let diff = ((a2 - a1 + 540.0) % 360.0 - 180.0).abs();
                if diff > 22.0 {
                    out.push(VisualModifier {
                        id: "__motion_blur_curve__".to_string(),
                        enabled: true,
                        effect: VisualModifierEffect::DirectionalBlur {
                            radius: (radius * 0.45).clamp(0.5, 48.0),
                            angle_deg: a2 as f32,
                        },
                        keyframes: BTreeMap::new(),
                    });
                }
            }
        }
    }

    // 2. Zoom / rotational radial motion blur
    let radial_strength = ((total_dscale * 1.8 + total_drot * 0.015) * sample_quality) as f32;
    if radial_strength > 0.015 {
        out.push(VisualModifier {
            id: "__motion_blur_radial__".to_string(),
            enabled: true,
            effect: VisualModifierEffect::RadialBlur {
                strength: radial_strength.clamp(0.02, 0.85),
                center_x: 0.5,
                center_y: 0.5,
            },
            keyframes: BTreeMap::new(),
        });
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::create_demo_project;

    #[test]
    fn catalog_covers_all_28_visual_and_13_audio_modifiers_with_param_specs() {
        let visual: Vec<_> = visual_modifier_catalog().collect();
        let audio: Vec<_> = audio_modifier_catalog().collect();
        assert_eq!(visual.len(), 28, "expected 28 visual modifiers");
        assert_eq!(audio.len(), 13, "expected 13 audio modifiers");
        assert_eq!(modifier_catalog().len(), 41);

        for entry in visual {
            let mut eff = VisualModifierEffect::from_catalog_key(entry.key)
                .unwrap_or_else(|| panic!("missing visual default for {}", entry.key));
            assert_eq!(eff.catalog_key(), entry.key);
            assert_eq!(eff.category(), entry.category);
            let specs = eff.param_specs();
            assert!(!specs.is_empty(), "visual modifier {} has no params", entry.key);
            // Roundtrip every parameter via set_param.
            for spec in &specs {
                assert!(
                    eff.set_param(spec.key, spec.param_value),
                    "set_param failed for {}.{}",
                    entry.key,
                    spec.key
                );
            }
            // Serde roundtrip.
            let json = serde_json::to_string(&eff).unwrap();
            let decoded: VisualModifierEffect = serde_json::from_str(&json).unwrap();
            assert_eq!(decoded, eff);
        }

        for entry in audio {
            let mut eff = AudioModifierEffect::from_catalog_key(entry.key)
                .unwrap_or_else(|| panic!("missing audio default for {}", entry.key));
            assert_eq!(eff.catalog_key(), entry.key);
            assert_eq!(eff.category(), ModifierCategory::AudioEffects);
            let specs = eff.param_specs();
            assert!(!specs.is_empty(), "audio modifier {} has no params", entry.key);
            for spec in &specs {
                assert!(
                    eff.set_param(spec.key, spec.param_value),
                    "set_param failed for {}.{}",
                    entry.key,
                    spec.key
                );
            }
            let json = serde_json::to_string(&eff).unwrap();
            let decoded: AudioModifierEffect = serde_json::from_str(&json).unwrap();
            assert_eq!(decoded, eff);
        }
    }

    #[test]
    fn stack_operations_copy_paste_replace_and_keyframes_work() {
        let mut bundle = create_demo_project();
        let manifest = &mut bundle.manifest;

        let id1 = add_visual_modifier(
            manifest,
            "clip-scene-1",
            VisualModifierEffect::from_catalog_key("color_correction").unwrap(),
        )
        .unwrap();
        let id2 = add_visual_modifier(
            manifest,
            "clip-scene-1",
            VisualModifierEffect::from_catalog_key("pixelate").unwrap(),
        )
        .unwrap();
        assert_eq!(manifest.clips[0].visual_modifiers.len(), 2);

        // Move second modifier up to index 0.
        let new_idx = move_visual_modifier(manifest, "clip-scene-1", &id2, -1).unwrap();
        assert_eq!(new_idx, 0);
        assert_eq!(manifest.clips[0].visual_modifiers[0].id, id2);

        // Update param & reset.
        update_visual_modifier_param(
            manifest,
            "clip-scene-1",
            &id2,
            "block_size",
            ModifierParamValue::Float(24.0),
        )
        .unwrap();
        assert!(matches!(
            manifest.clips[0].visual_modifiers[0].effect,
            VisualModifierEffect::Pixelate { block_size } if (block_size - 24.0).abs() < 1e-4
        ));
        reset_visual_modifier(manifest, "clip-scene-1", &id2).unwrap();
        assert!(matches!(
            manifest.clips[0].visual_modifiers[0].effect,
            VisualModifierEffect::Pixelate { block_size } if (block_size - 10.0).abs() < 1e-4
        ));

        // Toggle off & back on.
        assert!(!toggle_visual_modifier(manifest, "clip-scene-1", &id1).unwrap());
        assert!(toggle_visual_modifier(manifest, "clip-scene-1", &id1).unwrap());

        // Keyframe clip opacity and modifier parameter.
        assert!(toggle_property_keyframe(
            manifest,
            "clip-scene-1",
            "transform.opacity",
            0.0,
            0.2,
            EasingType::Linear,
        )
        .unwrap());
        assert!(toggle_property_keyframe(
            manifest,
            "clip-scene-1",
            "transform.opacity",
            2.0,
            1.0,
            EasingType::Linear,
        )
        .unwrap());
        let mid_opacity =
            evaluate_clip_property_at(&manifest.clips[0], "transform.opacity", 1.0).unwrap();
        assert!((mid_opacity - 0.6).abs() < 1e-4);

        let mod_path = format!("modifier.{id2}.block_size");
        assert!(toggle_property_keyframe(
            manifest,
            "clip-scene-1",
            &mod_path,
            0.0,
            4.0,
            EasingType::Linear,
        )
        .unwrap());
        assert!(toggle_property_keyframe(
            manifest,
            "clip-scene-1",
            &mod_path,
            2.0,
            20.0,
            EasingType::Linear,
        )
        .unwrap());
        let evaluated_mods = evaluate_visual_modifiers_at(&manifest.clips[0], 1.0);
        assert!(matches!(
            evaluated_mods[0].effect,
            VisualModifierEffect::Pixelate { block_size } if (block_size - 12.0).abs() < 1e-4
        ));

        // Toggling same timestamp removes the keyframe.
        assert!(!toggle_property_keyframe(
            manifest,
            "clip-scene-1",
            "transform.opacity",
            0.0,
            0.2,
            EasingType::Linear,
        )
        .unwrap());

        // Copy & paste / replace properties onto clip-scene-2.
        let clip_board = copy_modifiers(manifest, "clip-scene-1").unwrap();
        let pasted_ids = paste_modifiers(manifest, "clip-scene-2", &clip_board).unwrap();
        assert_eq!(pasted_ids.len(), 2);

        replace_clip_properties(manifest, "clip-scene-2", &clip_board).unwrap();
        let c2 = manifest
            .clips
            .iter()
            .find(|c| c.id == "clip-scene-2")
            .unwrap();
        assert_eq!(c2.visual_modifiers.len(), 2);

        // Remove modifier.
        remove_visual_modifier(manifest, "clip-scene-1", &id1).unwrap();
        assert_eq!(manifest.clips[0].visual_modifiers.len(), 1);
    }

    #[test]
    fn linked_clip_transitions_sync_intro_and_outro() {
        let mut bundle = create_demo_project();
        set_clip_transitions(
            &mut bundle.manifest,
            "clip-scene-1",
            ClipTransitions {
                intro: TransitionPreset::CrashZoom,
                intro_duration: 0.6,
                intro_easing: EasingType::EaseOut,
                outro: TransitionPreset::None,
                outro_duration: 0.1,
                outro_easing: EasingType::Linear,
                linked: true,
            },
        )
        .unwrap();

        let clip = &bundle.manifest.clips[0];
        let tr = clip.transitions.as_ref().unwrap();
        assert_eq!(tr.outro, TransitionPreset::CrashZoom);
        assert!((tr.outro_duration - 0.6).abs() < 1e-6);
        assert_eq!(
            clip.intro_transition.as_ref().unwrap().effective_preset(),
            TransitionPreset::CrashZoom
        );
        assert_eq!(
            clip.outro_transition.as_ref().unwrap().effective_preset(),
            TransitionPreset::CrashZoom
        );
    }

    #[test]
    fn phase6_review1_medium1_set_param_rejects_non_finite_without_mutating() {
        let mut bundle = create_demo_project();
        let manifest = &mut bundle.manifest;

        let v_id = add_visual_modifier(
            manifest,
            "clip-scene-1",
            VisualModifierEffect::Pixelate { block_size: 24.0 },
        )
        .unwrap();
        let m_id = add_visual_modifier(
            manifest,
            "clip-scene-1",
            VisualModifierEffect::ShapeMask {
                shape: ShapeMaskKind::Ellipse,
                x: 0.5,
                y: 0.5,
                w: 0.5,
                h: 0.5,
                feather: 0.04,
                invert: false,
            },
        )
        .unwrap();
        let c_id = add_visual_modifier(
            manifest,
            "clip-scene-1",
            VisualModifierEffect::AlphaOutline {
                width: 4.0,
                color: [0.2, 0.4, 0.8, 1.0],
            },
        )
        .unwrap();
        let a_id = add_audio_modifier(manifest, "clip-scene-1", AudioModifierEffect::Gain { db: 5.5 })
            .unwrap();

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(update_visual_modifier_param(
                manifest,
                "clip-scene-1",
                &v_id,
                "block_size",
                ModifierParamValue::Float(bad),
            )
            .is_err());
            assert!(update_visual_modifier_param(
                manifest,
                "clip-scene-1",
                &m_id,
                "shape",
                ModifierParamValue::Float(bad),
            )
            .is_err());
            assert!(update_visual_modifier_param(
                manifest,
                "clip-scene-1",
                &c_id,
                "color",
                ModifierParamValue::Color([bad, 0.5, 0.5, 1.0]),
            )
            .is_err());
            assert!(update_audio_modifier_param(
                manifest,
                "clip-scene-1",
                &a_id,
                "db",
                ModifierParamValue::Float(bad),
            )
            .is_err());
        }

        // All existing values must remain completely untouched.
        assert!(matches!(
            manifest.clips[0].visual_modifiers[0].effect,
            VisualModifierEffect::Pixelate { block_size } if (block_size - 24.0).abs() < 1e-6
        ));
        assert!(matches!(
            manifest.clips[0].visual_modifiers[1].effect,
            VisualModifierEffect::ShapeMask { shape: ShapeMaskKind::Ellipse, .. }
        ));
        assert!(matches!(
            manifest.clips[0].visual_modifiers[2].effect,
            VisualModifierEffect::AlphaOutline { color, .. } if (color[0] - 0.2).abs() < 1e-6
        ));
        assert!(matches!(
            manifest.clips[0].audio_modifiers[0].effect,
            AudioModifierEffect::Gain { db } if (db - 5.5).abs() < 1e-6
        ));
    }

    #[test]
    fn motion_blur_evaluates_velocity_and_respects_enabled_toggle() {
        let mut bundle = create_demo_project();
        let clip = &mut bundle.manifest.clips[0];
        let mut kfs = BTreeMap::new();
        kfs.insert(
            "transform.x".to_string(),
            vec![
                Keyframe {
                    id: "kf1".into(),
                    time: 0.0,
                    value: 0.0,
                    easing: EasingType::Linear,
                },
                Keyframe {
                    id: "kf2".into(),
                    time: 1.0,
                    value: 600.0,
                    easing: EasingType::Linear,
                },
            ],
        );
        clip.keyframes = Some(kfs);

        // Disabled by default -> no passes emitted
        assert!(evaluate_motion_blur_modifiers(clip, 0.5, 30.0).is_empty());

        // Enabled with 180 deg shutter angle -> emits DirectionalBlur along +X (0 deg)
        clip.motion_blur = Some(crate::ClipMotionBlur {
            enabled: true,
            shutter_angle: 180.0,
            shutter_phase: -90.0,
            samples: 8,
        });
        let passes = evaluate_motion_blur_modifiers(clip, 0.5, 30.0);
        assert!(!passes.is_empty(), "enabled motion blur on moving clip must emit blur pass");
        assert!(matches!(
            passes[0].effect,
            VisualModifierEffect::DirectionalBlur { radius, angle_deg }
                if radius > 2.0 && angle_deg.abs() < 1.0
        ));

        // Wider shutter angle (360 deg) increases blur radius proportionally
        clip.motion_blur.as_mut().unwrap().shutter_angle = 360.0;
        let wide_passes = evaluate_motion_blur_modifiers(clip, 0.5, 30.0);
        let r_180 = match passes[0].effect {
            VisualModifierEffect::DirectionalBlur { radius, .. } => radius,
            _ => 0.0,
        };
        let r_360 = match wide_passes[0].effect {
            VisualModifierEffect::DirectionalBlur { radius, .. } => radius,
            _ => 0.0,
        };
        assert!(r_360 > r_180 * 1.5, "360° shutter ({r_360}) should blur more than 180° ({r_180})");

        // JSON round-trip preserves ClipMotionBlur
        let expected_mb = clip.motion_blur.clone();
        let json = serde_json::to_string(&bundle.manifest).unwrap();
        let decoded: ProjectManifest = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.clips[0].motion_blur, expected_mb);
    }
}
