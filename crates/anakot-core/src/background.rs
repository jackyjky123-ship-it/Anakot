//! Procedural GPU Background strip data model (`BackgroundStripData`,
//! `BackgroundGenerator`, all 10 Shrimply-parity generators) and clip-local
//! keyframe resolution (`resolve_background_for_clip`).

use crate::modifiers::{evaluate_clip_color_at, evaluate_clip_property_at, evaluate_clip_step_at};
use crate::motion_scene::ColorRgba;
use crate::project::{infer_strip_type, Clip, StripType};
use serde::{Deserialize, Serialize};

/// Default SolidColor fill (Catppuccin Mocha Base `#1e1e2e` so new clips are
/// immediately visible against the `#11111b` empty canvas).
pub const DEFAULT_BG_SOLID_COLOR: [f32; 4] = [0.118, 0.118, 0.180, 1.0];
pub const DEFAULT_BG_ACCENT_A: [f32; 4] = [0.208, 0.518, 0.894, 1.0]; // #3584e4
pub const DEFAULT_BG_ACCENT_B: [f32; 4] = [0.796, 0.651, 0.969, 1.0]; // #cba6f7
pub const DEFAULT_BG_DARK: [f32; 4] = [0.067, 0.067, 0.106, 1.0]; // #11111b
pub const DEFAULT_BG_LIGHT: [f32; 4] = [0.804, 0.839, 0.957, 1.0]; // #cdd6f4

fn sanitize_f32(v: f32, default: f32, min: f32, max: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        default
    }
}

fn sanitize_color(c: [f32; 4], default: [f32; 4]) -> [f32; 4] {
    [
        sanitize_f32(c[0], default[0], 0.0, 1.0),
        sanitize_f32(c[1], default[1], 0.0, 1.0),
        sanitize_f32(c[2], default[2], 0.0, 1.0),
        sanitize_f32(c[3], default[3], 0.0, 1.0),
    ]
}

fn default_true() -> bool {
    true
}

fn default_one_f32() -> f32 {
    1.0
}

fn default_half_vec2() -> [f32; 2] {
    [0.5, 0.5]
}

/// Discriminant enum for the 10 Shrimply-parity procedural Background generators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundGeneratorKind {
    #[default]
    SolidColor,
    ColorGradient,
    Grid,
    WhiteNoise,
    PerlinNoise,
    CenteredLines,
    Rainbow,
    Checkerboard,
    Voronoi,
    TestPattern,
}

impl BackgroundGeneratorKind {
    pub const ALL: [Self; 10] = [
        Self::SolidColor,
        Self::ColorGradient,
        Self::Grid,
        Self::WhiteNoise,
        Self::PerlinNoise,
        Self::CenteredLines,
        Self::Rainbow,
        Self::Checkerboard,
        Self::Voronoi,
        Self::TestPattern,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::SolidColor => "Solid Color",
            Self::ColorGradient => "Color Gradient",
            Self::Grid => "Grid",
            Self::WhiteNoise => "White Noise",
            Self::PerlinNoise => "Perlin Noise",
            Self::CenteredLines => "Centered Lines",
            Self::Rainbow => "Rainbow",
            Self::Checkerboard => "Checkerboard",
            Self::Voronoi => "Voronoi",
            Self::TestPattern => "Test Pattern",
        }
    }

    pub const fn gpu_id(self) -> u32 {
        match self {
            Self::SolidColor => 0,
            Self::ColorGradient => 1,
            Self::Grid => 2,
            Self::WhiteNoise => 3,
            Self::PerlinNoise => 4,
            Self::CenteredLines => 5,
            Self::Rainbow => 6,
            Self::Checkerboard => 7,
            Self::Voronoi => 8,
            Self::TestPattern => 9,
        }
    }

    pub const fn is_seeded(self) -> bool {
        matches!(
            self,
            Self::Grid
                | Self::WhiteNoise
                | Self::PerlinNoise
                | Self::CenteredLines
                | Self::Voronoi
        )
    }

    /// Construct a fresh generator of this kind with its constructor defaults.
    pub fn default_generator(self) -> BackgroundGenerator {
        match self {
            Self::SolidColor => BackgroundGenerator::SolidColor(SolidColorBg::default()),
            Self::ColorGradient => BackgroundGenerator::ColorGradient(ColorGradientBg::default()),
            Self::Grid => BackgroundGenerator::Grid(GridBg::default()),
            Self::WhiteNoise => BackgroundGenerator::WhiteNoise(WhiteNoiseBg::default()),
            Self::PerlinNoise => BackgroundGenerator::PerlinNoise(PerlinNoiseBg::default()),
            Self::CenteredLines => BackgroundGenerator::CenteredLines(CenteredLinesBg::default()),
            Self::Rainbow => BackgroundGenerator::Rainbow(RainbowBg::default()),
            Self::Checkerboard => BackgroundGenerator::Checkerboard(CheckerboardBg::default()),
            Self::Voronoi => BackgroundGenerator::Voronoi(VoronoiBg::default()),
            Self::TestPattern => BackgroundGenerator::TestPattern(TestPatternBg::default()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GradientMode {
    Solid,
    #[default]
    Linear,
    Radial,
    Conic,
}

impl GradientMode {
    pub const ALL: [Self; 4] = [Self::Solid, Self::Linear, Self::Radial, Self::Conic];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Solid => "Solid",
            Self::Linear => "Linear",
            Self::Radial => "Radial",
            Self::Conic => "Conic",
        }
    }

    pub const fn wire(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Linear => "linear",
            Self::Radial => "radial",
            Self::Conic => "conic",
        }
    }

    pub fn from_wire(s: &str) -> Option<Self> {
        match s {
            "solid" => Some(Self::Solid),
            "linear" => Some(Self::Linear),
            "radial" => Some(Self::Radial),
            "conic" => Some(Self::Conic),
            _ => None,
        }
    }

    pub const fn gpu_id(self) -> u32 {
        match self {
            Self::Solid => 0,
            Self::Linear => 1,
            Self::Radial => 2,
            Self::Conic => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GridLineStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

impl GridLineStyle {
    pub const ALL: [Self; 3] = [Self::Solid, Self::Dashed, Self::Dotted];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Solid => "Solid",
            Self::Dashed => "Dashed",
            Self::Dotted => "Dotted",
        }
    }

    pub const fn wire(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Dashed => "dashed",
            Self::Dotted => "dotted",
        }
    }

    pub fn from_wire(s: &str) -> Option<Self> {
        match s {
            "solid" => Some(Self::Solid),
            "dashed" => Some(Self::Dashed),
            "dotted" => Some(Self::Dotted),
            _ => None,
        }
    }

    pub const fn gpu_id(self) -> u32 {
        match self {
            Self::Solid => 0,
            Self::Dashed => 1,
            Self::Dotted => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoiseDistribution {
    #[default]
    Uniform,
    Gaussian,
}

impl NoiseDistribution {
    pub const ALL: [Self; 2] = [Self::Uniform, Self::Gaussian];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Uniform => "Uniform",
            Self::Gaussian => "Gaussian",
        }
    }

    pub const fn wire(self) -> &'static str {
        match self {
            Self::Uniform => "uniform",
            Self::Gaussian => "gaussian",
        }
    }

    pub fn from_wire(s: &str) -> Option<Self> {
        match s {
            "uniform" => Some(Self::Uniform),
            "gaussian" => Some(Self::Gaussian),
            _ => None,
        }
    }

    pub const fn gpu_id(self) -> u32 {
        match self {
            Self::Uniform => 0,
            Self::Gaussian => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoiseColorMode {
    #[default]
    Grayscale,
    Rgb,
    TwoColor,
}

impl NoiseColorMode {
    pub const ALL: [Self; 3] = [Self::Grayscale, Self::Rgb, Self::TwoColor];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Grayscale => "Grayscale",
            Self::Rgb => "RGB",
            Self::TwoColor => "Two Color",
        }
    }

    pub const fn wire(self) -> &'static str {
        match self {
            Self::Grayscale => "grayscale",
            Self::Rgb => "rgb",
            Self::TwoColor => "two_color",
        }
    }

    pub fn from_wire(s: &str) -> Option<Self> {
        match s {
            "grayscale" => Some(Self::Grayscale),
            "rgb" => Some(Self::Rgb),
            "two_color" => Some(Self::TwoColor),
            _ => None,
        }
    }

    pub const fn gpu_id(self) -> u32 {
        match self {
            Self::Grayscale => 0,
            Self::Rgb => 1,
            Self::TwoColor => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PerlinMode {
    #[default]
    Fbm,
    Ridged,
    Turbulence,
}

impl PerlinMode {
    pub const ALL: [Self; 3] = [Self::Fbm, Self::Ridged, Self::Turbulence];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Fbm => "FBM",
            Self::Ridged => "Ridged",
            Self::Turbulence => "Turbulence",
        }
    }

    pub const fn wire(self) -> &'static str {
        match self {
            Self::Fbm => "fbm",
            Self::Ridged => "ridged",
            Self::Turbulence => "turbulence",
        }
    }

    pub fn from_wire(s: &str) -> Option<Self> {
        match s {
            "fbm" => Some(Self::Fbm),
            "ridged" => Some(Self::Ridged),
            "turbulence" => Some(Self::Turbulence),
            _ => None,
        }
    }

    pub const fn gpu_id(self) -> u32 {
        match self {
            Self::Fbm => 0,
            Self::Ridged => 1,
            Self::Turbulence => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RainbowMode {
    #[default]
    Linear,
    Radial,
    Conic,
}

impl RainbowMode {
    pub const ALL: [Self; 3] = [Self::Linear, Self::Radial, Self::Conic];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Linear => "Linear",
            Self::Radial => "Radial",
            Self::Conic => "Conic",
        }
    }

    pub const fn wire(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Radial => "radial",
            Self::Conic => "conic",
        }
    }

    pub fn from_wire(s: &str) -> Option<Self> {
        match s {
            "linear" => Some(Self::Linear),
            "radial" => Some(Self::Radial),
            "conic" => Some(Self::Conic),
            _ => None,
        }
    }

    pub const fn gpu_id(self) -> u32 {
        match self {
            Self::Linear => 0,
            Self::Radial => 1,
            Self::Conic => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoronoiMode {
    #[default]
    Cells,
    Distance,
    Edges,
}

impl VoronoiMode {
    pub const ALL: [Self; 3] = [Self::Cells, Self::Distance, Self::Edges];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Cells => "Cells",
            Self::Distance => "Distance",
            Self::Edges => "Edges",
        }
    }

    pub const fn wire(self) -> &'static str {
        match self {
            Self::Cells => "cells",
            Self::Distance => "distance",
            Self::Edges => "edges",
        }
    }

    pub fn from_wire(s: &str) -> Option<Self> {
        match s {
            "cells" => Some(Self::Cells),
            "distance" => Some(Self::Distance),
            "edges" => Some(Self::Edges),
            _ => None,
        }
    }

    pub const fn gpu_id(self) -> u32 {
        match self {
            Self::Cells => 0,
            Self::Distance => 1,
            Self::Edges => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TestPatternKind {
    #[default]
    SmpteBars,
    ColorBars,
    GridChart,
}

impl TestPatternKind {
    pub const ALL: [Self; 3] = [Self::SmpteBars, Self::ColorBars, Self::GridChart];

    pub const fn label(self) -> &'static str {
        match self {
            Self::SmpteBars => "SMPTE Bars",
            Self::ColorBars => "Color Bars",
            Self::GridChart => "Grid Chart",
        }
    }

    pub const fn wire(self) -> &'static str {
        match self {
            Self::SmpteBars => "smpte_bars",
            Self::ColorBars => "color_bars",
            Self::GridChart => "grid_chart",
        }
    }

    pub fn from_wire(s: &str) -> Option<Self> {
        match s {
            "smpte_bars" => Some(Self::SmpteBars),
            "color_bars" => Some(Self::ColorBars),
            "grid_chart" => Some(Self::GridChart),
            _ => None,
        }
    }

    pub const fn gpu_id(self) -> u32 {
        match self {
            Self::SmpteBars => 0,
            Self::ColorBars => 1,
            Self::GridChart => 2,
        }
    }
}

// ---------------------------------------------------------------------------
// Per-Generator Parameter Structs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SolidColorBg {
    pub color: [f32; 4],
}

impl Default for SolidColorBg {
    fn default() -> Self {
        Self {
            color: DEFAULT_BG_SOLID_COLOR,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorGradientBg {
    #[serde(default)]
    pub mode: GradientMode,
    pub color_start: [f32; 4],
    pub color_end: [f32; 4],
    #[serde(default = "default_half_vec2")]
    pub center: [f32; 2],
    #[serde(default)]
    pub angle: f32,
    #[serde(default = "default_one_f32")]
    pub scale: f32,
    #[serde(default = "default_one_f32")]
    pub curve: f32,
    #[serde(default)]
    pub position: [f32; 2],
    #[serde(default)]
    pub cycle_position: f32,
}

impl Default for ColorGradientBg {
    fn default() -> Self {
        Self {
            mode: GradientMode::Linear,
            color_start: DEFAULT_BG_ACCENT_A,
            color_end: DEFAULT_BG_ACCENT_B,
            center: [0.5, 0.5],
            angle: 45.0,
            scale: 1.0,
            curve: 1.0,
            position: [0.0, 0.0],
            cycle_position: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GridBg {
    pub background_color: [f32; 4],
    pub horizontal_color: [f32; 4],
    pub vertical_color: [f32; 4],
    pub spacing: [f32; 2],
    #[serde(default = "default_true")]
    pub spacing_linked: bool,
    pub line_width: [f32; 2],
    #[serde(default = "default_true")]
    pub line_width_linked: bool,
    #[serde(default)]
    pub position: [f32; 2],
    #[serde(default)]
    pub rotation: f32,
    #[serde(default)]
    pub line_style: GridLineStyle,
    #[serde(default)]
    pub dash_length: f32,
    #[serde(default)]
    pub dash_gap: f32,
    #[serde(default)]
    pub dash_position: f32,
    #[serde(default)]
    pub wobble: f32,
    #[serde(default)]
    pub middle_padding: f32,
    #[serde(default)]
    pub padding_randomness: f32,
    #[serde(default)]
    pub seed: i32,
}

impl Default for GridBg {
    fn default() -> Self {
        Self {
            background_color: DEFAULT_BG_DARK,
            horizontal_color: [0.27, 0.28, 0.35, 1.0],
            vertical_color: [0.27, 0.28, 0.35, 1.0],
            spacing: [64.0, 64.0],
            spacing_linked: true,
            line_width: [2.0, 2.0],
            line_width_linked: true,
            position: [0.0, 0.0],
            rotation: 0.0,
            line_style: GridLineStyle::Solid,
            dash_length: 12.0,
            dash_gap: 8.0,
            dash_position: 0.0,
            wobble: 0.0,
            middle_padding: 0.0,
            padding_randomness: 0.0,
            seed: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WhiteNoiseBg {
    #[serde(default)]
    pub distribution: NoiseDistribution,
    #[serde(default)]
    pub color_mode: NoiseColorMode,
    pub color_a: [f32; 4],
    pub color_b: [f32; 4],
    pub pixel_size: [f32; 2],
    #[serde(default = "default_true")]
    pub pixel_size_linked: bool,
    #[serde(default)]
    pub brightness: f32,
    #[serde(default = "default_one_f32")]
    pub contrast: f32,
    #[serde(default = "default_true")]
    pub animated: bool,
    #[serde(default)]
    pub refresh_interval: f32,
    #[serde(default)]
    pub seed: i32,
}

impl Default for WhiteNoiseBg {
    fn default() -> Self {
        Self {
            distribution: NoiseDistribution::Uniform,
            color_mode: NoiseColorMode::Grayscale,
            color_a: DEFAULT_BG_DARK,
            color_b: DEFAULT_BG_LIGHT,
            pixel_size: [4.0, 4.0],
            pixel_size_linked: true,
            brightness: 0.0,
            contrast: 1.0,
            animated: true,
            refresh_interval: 0.04,
            seed: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PerlinNoiseBg {
    #[serde(default)]
    pub mode: PerlinMode,
    pub color_a: [f32; 4],
    pub color_b: [f32; 4],
    pub scale: [f32; 2],
    #[serde(default = "default_true")]
    pub scale_linked: bool,
    pub octaves: i32,
    pub lacunarity: f32,
    pub persistence: f32,
    #[serde(default = "default_one_f32")]
    pub contrast: f32,
    #[serde(default)]
    pub position: [f32; 2],
    #[serde(default)]
    pub evolution: f32,
    #[serde(default)]
    pub warp_amount: f32,
    pub warp_scale: f32,
    #[serde(default)]
    pub seed: i32,
}

impl Default for PerlinNoiseBg {
    fn default() -> Self {
        Self {
            mode: PerlinMode::Fbm,
            color_a: DEFAULT_BG_DARK,
            color_b: DEFAULT_BG_ACCENT_B,
            scale: [4.0, 4.0],
            scale_linked: true,
            octaves: 4,
            lacunarity: 2.0,
            persistence: 0.5,
            contrast: 1.0,
            position: [0.0, 0.0],
            evolution: 0.0,
            warp_amount: 0.0,
            warp_scale: 2.0,
            seed: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CenteredLinesBg {
    pub background_color: [f32; 4],
    pub line_color: [f32; 4],
    #[serde(default = "default_half_vec2")]
    pub center: [f32; 2],
    #[serde(default)]
    pub rotation: f32,
    pub line_count: i32,
    pub line_width: f32,
    #[serde(default)]
    pub width_randomness: f32,
    pub length: f32,
    #[serde(default)]
    pub length_randomness: f32,
    pub offset: f32,
    #[serde(default)]
    pub offset_randomness: f32,
    #[serde(default)]
    pub angular_randomness: f32,
    pub fade_length: f32,
    #[serde(default)]
    pub seed: i32,
}

impl Default for CenteredLinesBg {
    fn default() -> Self {
        Self {
            background_color: DEFAULT_BG_DARK,
            line_color: DEFAULT_BG_LIGHT,
            center: [0.5, 0.5],
            rotation: 0.0,
            line_count: 36,
            line_width: 0.15,
            width_randomness: 0.2,
            length: 0.55,
            length_randomness: 0.25,
            offset: 0.15,
            offset_randomness: 0.15,
            angular_randomness: 0.1,
            fade_length: 0.15,
            seed: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RainbowBg {
    #[serde(default)]
    pub mode: RainbowMode,
    #[serde(default = "default_half_vec2")]
    pub center: [f32; 2],
    #[serde(default)]
    pub angle: f32,
    #[serde(default = "default_one_f32")]
    pub scale: f32,
    pub saturation: f32,
    pub lightness: f32,
    #[serde(default)]
    pub cycle_position: f32,
    #[serde(default)]
    pub position: [f32; 2],
}

impl Default for RainbowBg {
    fn default() -> Self {
        Self {
            mode: RainbowMode::Linear,
            center: [0.5, 0.5],
            angle: 0.0,
            scale: 1.0,
            saturation: 0.85,
            lightness: 0.55,
            cycle_position: 0.0,
            position: [0.0, 0.0],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckerboardBg {
    pub color_a: [f32; 4],
    pub color_b: [f32; 4],
    pub cell_size: [f32; 2],
    #[serde(default = "default_true")]
    pub cell_size_linked: bool,
    #[serde(default)]
    pub position: [f32; 2],
    #[serde(default)]
    pub rotation: f32,
    #[serde(default)]
    pub softness: f32,
}

impl Default for CheckerboardBg {
    fn default() -> Self {
        Self {
            color_a: [0.18, 0.18, 0.24, 1.0],
            color_b: [0.27, 0.28, 0.35, 1.0],
            cell_size: [64.0, 64.0],
            cell_size_linked: true,
            position: [0.0, 0.0],
            rotation: 0.0,
            softness: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoronoiBg {
    #[serde(default)]
    pub mode: VoronoiMode,
    pub color_a: [f32; 4],
    pub color_b: [f32; 4],
    pub scale: [f32; 2],
    #[serde(default = "default_true")]
    pub scale_linked: bool,
    pub jitter: f32,
    pub edge_width: f32,
    #[serde(default)]
    pub position: [f32; 2],
    #[serde(default)]
    pub evolution: f32,
    #[serde(default)]
    pub seed: i32,
}

impl Default for VoronoiBg {
    fn default() -> Self {
        Self {
            mode: VoronoiMode::Cells,
            color_a: DEFAULT_BG_DARK,
            color_b: DEFAULT_BG_ACCENT_A,
            scale: [6.0, 6.0],
            scale_linked: true,
            jitter: 0.85,
            edge_width: 0.06,
            position: [0.0, 0.0],
            evolution: 0.0,
            seed: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestPatternBg {
    #[serde(default)]
    pub pattern: TestPatternKind,
    #[serde(default = "default_one_f32")]
    pub brightness: f32,
    #[serde(default = "default_one_f32")]
    pub saturation: f32,
    #[serde(default)]
    pub show_grid: bool,
}

impl Default for TestPatternBg {
    fn default() -> Self {
        Self {
            pattern: TestPatternKind::SmpteBars,
            brightness: 1.0,
            saturation: 1.0,
            show_grid: false,
        }
    }
}

/// Tagged enum of all 10 procedural Background generators.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BackgroundGenerator {
    SolidColor(SolidColorBg),
    ColorGradient(ColorGradientBg),
    Grid(GridBg),
    WhiteNoise(WhiteNoiseBg),
    PerlinNoise(PerlinNoiseBg),
    CenteredLines(CenteredLinesBg),
    Rainbow(RainbowBg),
    Checkerboard(CheckerboardBg),
    Voronoi(VoronoiBg),
    TestPattern(TestPatternBg),
}

impl Default for BackgroundGenerator {
    fn default() -> Self {
        Self::SolidColor(SolidColorBg::default())
    }
}

impl BackgroundGenerator {
    pub fn kind(&self) -> BackgroundGeneratorKind {
        match self {
            Self::SolidColor(_) => BackgroundGeneratorKind::SolidColor,
            Self::ColorGradient(_) => BackgroundGeneratorKind::ColorGradient,
            Self::Grid(_) => BackgroundGeneratorKind::Grid,
            Self::WhiteNoise(_) => BackgroundGeneratorKind::WhiteNoise,
            Self::PerlinNoise(_) => BackgroundGeneratorKind::PerlinNoise,
            Self::CenteredLines(_) => BackgroundGeneratorKind::CenteredLines,
            Self::Rainbow(_) => BackgroundGeneratorKind::Rainbow,
            Self::Checkerboard(_) => BackgroundGeneratorKind::Checkerboard,
            Self::Voronoi(_) => BackgroundGeneratorKind::Voronoi,
            Self::TestPattern(_) => BackgroundGeneratorKind::TestPattern,
        }
    }

    pub fn sanitize(&mut self) {
        match self {
            Self::SolidColor(g) => {
                g.color = sanitize_color(g.color, DEFAULT_BG_SOLID_COLOR);
            }
            Self::ColorGradient(g) => {
                g.color_start = sanitize_color(g.color_start, DEFAULT_BG_ACCENT_A);
                g.color_end = sanitize_color(g.color_end, DEFAULT_BG_ACCENT_B);
                g.center = [
                    sanitize_f32(g.center[0], 0.5, -2.0, 3.0),
                    sanitize_f32(g.center[1], 0.5, -2.0, 3.0),
                ];
                g.angle = sanitize_f32(g.angle, 45.0, -3600.0, 3600.0);
                g.scale = sanitize_f32(g.scale, 1.0, 0.05, 50.0);
                g.curve = sanitize_f32(g.curve, 1.0, 0.1, 10.0);
                g.position = [
                    sanitize_f32(g.position[0], 0.0, -10.0, 10.0),
                    sanitize_f32(g.position[1], 0.0, -10.0, 10.0),
                ];
                g.cycle_position = sanitize_f32(g.cycle_position, 0.0, -100.0, 100.0);
            }
            Self::Grid(g) => {
                g.background_color = sanitize_color(g.background_color, DEFAULT_BG_DARK);
                g.horizontal_color = sanitize_color(g.horizontal_color, [0.27, 0.28, 0.35, 1.0]);
                g.vertical_color = sanitize_color(g.vertical_color, [0.27, 0.28, 0.35, 1.0]);
                g.spacing = [
                    sanitize_f32(g.spacing[0], 64.0, 4.0, 2048.0),
                    sanitize_f32(g.spacing[1], 64.0, 4.0, 2048.0),
                ];
                g.line_width = [
                    sanitize_f32(g.line_width[0], 2.0, 0.0, 512.0),
                    sanitize_f32(g.line_width[1], 2.0, 0.0, 512.0),
                ];
                g.position = [
                    sanitize_f32(g.position[0], 0.0, -10000.0, 10000.0),
                    sanitize_f32(g.position[1], 0.0, -10000.0, 10000.0),
                ];
                g.rotation = sanitize_f32(g.rotation, 0.0, -3600.0, 3600.0);
                g.dash_length = sanitize_f32(g.dash_length, 12.0, 1.0, 512.0);
                g.dash_gap = sanitize_f32(g.dash_gap, 8.0, 0.0, 512.0);
                g.dash_position = sanitize_f32(g.dash_position, 0.0, -10000.0, 10000.0);
                g.wobble = sanitize_f32(g.wobble, 0.0, 0.0, 100.0);
                g.middle_padding = sanitize_f32(g.middle_padding, 0.0, 0.0, 1.0);
                g.padding_randomness = sanitize_f32(g.padding_randomness, 0.0, 0.0, 1.0);
            }
            Self::WhiteNoise(g) => {
                g.color_a = sanitize_color(g.color_a, DEFAULT_BG_DARK);
                g.color_b = sanitize_color(g.color_b, DEFAULT_BG_LIGHT);
                g.pixel_size = [
                    sanitize_f32(g.pixel_size[0], 4.0, 1.0, 256.0),
                    sanitize_f32(g.pixel_size[1], 4.0, 1.0, 256.0),
                ];
                g.brightness = sanitize_f32(g.brightness, 0.0, -1.0, 1.0);
                g.contrast = sanitize_f32(g.contrast, 1.0, 0.0, 4.0);
                g.refresh_interval = sanitize_f32(g.refresh_interval, 0.04, 0.001, 10.0);
            }
            Self::PerlinNoise(g) => {
                g.color_a = sanitize_color(g.color_a, DEFAULT_BG_DARK);
                g.color_b = sanitize_color(g.color_b, DEFAULT_BG_ACCENT_B);
                g.scale = [
                    sanitize_f32(g.scale[0], 4.0, 0.1, 128.0),
                    sanitize_f32(g.scale[1], 4.0, 0.1, 128.0),
                ];
                g.octaves = g.octaves.clamp(1, 8);
                g.lacunarity = sanitize_f32(g.lacunarity, 2.0, 1.0, 6.0);
                g.persistence = sanitize_f32(g.persistence, 0.5, 0.05, 1.0);
                g.contrast = sanitize_f32(g.contrast, 1.0, 0.1, 5.0);
                g.position = [
                    sanitize_f32(g.position[0], 0.0, -1000.0, 1000.0),
                    sanitize_f32(g.position[1], 0.0, -1000.0, 1000.0),
                ];
                g.evolution = sanitize_f32(g.evolution, 0.0, -1000.0, 1000.0);
                g.warp_amount = sanitize_f32(g.warp_amount, 0.0, 0.0, 5.0);
                g.warp_scale = sanitize_f32(g.warp_scale, 2.0, 0.1, 32.0);
            }
            Self::CenteredLines(g) => {
                g.background_color = sanitize_color(g.background_color, DEFAULT_BG_DARK);
                g.line_color = sanitize_color(g.line_color, DEFAULT_BG_LIGHT);
                g.center = [
                    sanitize_f32(g.center[0], 0.5, -1.0, 2.0),
                    sanitize_f32(g.center[1], 0.5, -1.0, 2.0),
                ];
                g.rotation = sanitize_f32(g.rotation, 0.0, -3600.0, 3600.0);
                g.line_count = g.line_count.clamp(2, 256);
                g.line_width = sanitize_f32(g.line_width, 0.15, 0.01, 1.0);
                g.width_randomness = sanitize_f32(g.width_randomness, 0.2, 0.0, 1.0);
                g.length = sanitize_f32(g.length, 0.55, 0.02, 2.0);
                g.length_randomness = sanitize_f32(g.length_randomness, 0.25, 0.0, 1.0);
                g.offset = sanitize_f32(g.offset, 0.15, 0.0, 1.5);
                g.offset_randomness = sanitize_f32(g.offset_randomness, 0.15, 0.0, 1.0);
                g.angular_randomness = sanitize_f32(g.angular_randomness, 0.1, 0.0, 1.0);
                g.fade_length = sanitize_f32(g.fade_length, 0.15, 0.0, 1.0);
            }
            Self::Rainbow(g) => {
                g.center = [
                    sanitize_f32(g.center[0], 0.5, -2.0, 3.0),
                    sanitize_f32(g.center[1], 0.5, -2.0, 3.0),
                ];
                g.angle = sanitize_f32(g.angle, 0.0, -3600.0, 3600.0);
                g.scale = sanitize_f32(g.scale, 1.0, 0.05, 50.0);
                g.saturation = sanitize_f32(g.saturation, 0.85, 0.0, 1.0);
                g.lightness = sanitize_f32(g.lightness, 0.55, 0.0, 1.0);
                g.cycle_position = sanitize_f32(g.cycle_position, 0.0, -100.0, 100.0);
                g.position = [
                    sanitize_f32(g.position[0], 0.0, -10.0, 10.0),
                    sanitize_f32(g.position[1], 0.0, -10.0, 10.0),
                ];
            }
            Self::Checkerboard(g) => {
                g.color_a = sanitize_color(g.color_a, [0.18, 0.18, 0.24, 1.0]);
                g.color_b = sanitize_color(g.color_b, [0.27, 0.28, 0.35, 1.0]);
                g.cell_size = [
                    sanitize_f32(g.cell_size[0], 64.0, 2.0, 2048.0),
                    sanitize_f32(g.cell_size[1], 64.0, 2.0, 2048.0),
                ];
                g.position = [
                    sanitize_f32(g.position[0], 0.0, -10000.0, 10000.0),
                    sanitize_f32(g.position[1], 0.0, -10000.0, 10000.0),
                ];
                g.rotation = sanitize_f32(g.rotation, 0.0, -3600.0, 3600.0);
                g.softness = sanitize_f32(g.softness, 0.0, 0.0, 0.5);
            }
            Self::Voronoi(g) => {
                g.color_a = sanitize_color(g.color_a, DEFAULT_BG_DARK);
                g.color_b = sanitize_color(g.color_b, DEFAULT_BG_ACCENT_A);
                g.scale = [
                    sanitize_f32(g.scale[0], 6.0, 0.5, 128.0),
                    sanitize_f32(g.scale[1], 6.0, 0.5, 128.0),
                ];
                g.jitter = sanitize_f32(g.jitter, 0.85, 0.0, 1.0);
                g.edge_width = sanitize_f32(g.edge_width, 0.06, 0.002, 0.5);
                g.position = [
                    sanitize_f32(g.position[0], 0.0, -1000.0, 1000.0),
                    sanitize_f32(g.position[1], 0.0, -1000.0, 1000.0),
                ];
                g.evolution = sanitize_f32(g.evolution, 0.0, -1000.0, 1000.0);
            }
            Self::TestPattern(g) => {
                g.brightness = sanitize_f32(g.brightness, 1.0, 0.0, 2.0);
                g.saturation = sanitize_f32(g.saturation, 1.0, 0.0, 2.0);
            }
        }
    }
}

/// Inline clip payload stored on `Clip::background` for `StripType::Background`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundStripData {
    #[serde(default)]
    pub generator: BackgroundGenerator,
}

impl BackgroundStripData {
    pub fn new(kind: BackgroundGeneratorKind) -> Self {
        Self {
            generator: kind.default_generator(),
        }
    }

    pub fn solid(color: [f32; 4]) -> Self {
        Self {
            generator: BackgroundGenerator::SolidColor(SolidColorBg { color }),
        }
    }

    pub fn sanitize(&mut self) {
        self.generator.sanitize();
    }
}

/// GPU-ready resolved background parameters at a specific clip-local time.
///
/// Packs cleanly into a fixed-size uniform block for `shaders/background.slang`:
/// - `kind`: generator kind GPU ID (`0..=9`)
/// - `mode`: primary variant mode GPU ID
/// - `sub_mode`: secondary mode / boolean flag
/// - `seed`: step-resolved integer seed for seeded generators
/// - `color_a`, `color_b`, `color_c`: resolved RGBA colors
/// - `p0`, `p1`, `p2`, `p3`: generator-specific float4 parameter vectors
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedBackground {
    pub kind: BackgroundGeneratorKind,
    pub mode: u32,
    pub sub_mode: u32,
    pub seed: i32,
    pub local_time: f32,
    pub color_a: [f32; 4],
    pub color_b: [f32; 4],
    pub color_c: [f32; 4],
    pub p0: [f32; 4],
    pub p1: [f32; 4],
    pub p2: [f32; 4],
    pub p3: [f32; 4],
}

fn eval_f(clip: &Clip, key: &str, t: f64, fallback: f32) -> f32 {
    evaluate_clip_property_at(clip, key, t)
        .map(|v| v as f32)
        .filter(|v| v.is_finite())
        .unwrap_or(fallback)
}

fn eval_color(clip: &Clip, key: &str, t: f64, fallback: [f32; 4]) -> [f32; 4] {
    evaluate_clip_color_at(clip, key, t).unwrap_or(fallback)
}

fn eval_seed(clip: &Clip, t: f64, fallback: i32) -> i32 {
    // Seeded generators resolve keyframed seeds to the latest step keyframe before evaluation.
    if let Some(step) = evaluate_clip_step_at(clip, "bg.seed", t) {
        if let Ok(parsed) = step.trim().parse::<i32>() {
            return parsed;
        }
    }
    if let Some(kfs) = clip.keyframes.as_ref().and_then(|m| m.get("bg.seed")) {
        if !kfs.is_empty() && t >= kfs[0].time - 1e-6 {
            // Latest keyframe at or before `t` (step semantics even if stored in numeric track).
            let mut chosen = kfs[0].value;
            for kf in kfs {
                if kf.time <= t + 1e-6 {
                    chosen = kf.value;
                } else {
                    break;
                }
            }
            if chosen.is_finite() {
                return chosen.round() as i32;
            }
        }
    }
    fallback
}

/// Resolve a `Background` (or legacy `StripType::Color`) clip at `local_time_sec`
/// into GPU-ready [`ResolvedBackground`] parameters.
pub fn resolve_background_for_clip(clip: &Clip, local_time_sec: f64) -> Option<ResolvedBackground> {
    let t = if local_time_sec.is_finite() {
        local_time_sec.max(0.0)
    } else {
        0.0
    };

    let bg_owned: BackgroundStripData;
    let bg = if let Some(b) = clip.background.as_ref() {
        b
    } else if clip.strip_type == Some(StripType::Color) || infer_strip_type(clip) == StripType::Color
    {
        let rgba = clip
            .color
            .as_deref()
            .and_then(ColorRgba::from_hex)
            .map(|c| c.to_array())
            .unwrap_or(DEFAULT_BG_SOLID_COLOR);
        bg_owned = BackgroundStripData::solid(rgba);
        &bg_owned
    } else {
        return None;
    };

    let resolved = match &bg.generator {
        BackgroundGenerator::SolidColor(g) => {
            let color = sanitize_color(eval_color(clip, "bg.color", t, g.color), DEFAULT_BG_SOLID_COLOR);
            ResolvedBackground {
                kind: BackgroundGeneratorKind::SolidColor,
                mode: 0,
                sub_mode: 0,
                seed: 0,
                local_time: t as f32,
                color_a: color,
                color_b: [0.0; 4],
                color_c: [0.0; 4],
                p0: [0.0; 4],
                p1: [0.0; 4],
                p2: [0.0; 4],
                p3: [0.0; 4],
            }
        }
        BackgroundGenerator::ColorGradient(g) => {
            let mode = evaluate_clip_step_at(clip, "bg.mode", t)
                .and_then(GradientMode::from_wire)
                .unwrap_or(g.mode);
            let color_a = sanitize_color(
                eval_color(clip, "bg.colorStart", t, g.color_start),
                DEFAULT_BG_ACCENT_A,
            );
            let color_b = sanitize_color(
                eval_color(clip, "bg.colorEnd", t, g.color_end),
                DEFAULT_BG_ACCENT_B,
            );
            let cx = sanitize_f32(eval_f(clip, "bg.center.x", t, g.center[0]), 0.5, -2.0, 3.0);
            let cy = sanitize_f32(eval_f(clip, "bg.center.y", t, g.center[1]), 0.5, -2.0, 3.0);
            let angle = sanitize_f32(eval_f(clip, "bg.angle", t, g.angle), 45.0, -3600.0, 3600.0);
            let scale = sanitize_f32(eval_f(clip, "bg.scale", t, g.scale), 1.0, 0.05, 50.0);
            let curve = sanitize_f32(eval_f(clip, "bg.curve", t, g.curve), 1.0, 0.1, 10.0);
            let px = sanitize_f32(eval_f(clip, "bg.position.x", t, g.position[0]), 0.0, -10.0, 10.0);
            let py = sanitize_f32(eval_f(clip, "bg.position.y", t, g.position[1]), 0.0, -10.0, 10.0);
            let cycle = sanitize_f32(
                eval_f(clip, "bg.cyclePosition", t, g.cycle_position),
                0.0,
                -100.0,
                100.0,
            );
            ResolvedBackground {
                kind: BackgroundGeneratorKind::ColorGradient,
                mode: mode.gpu_id(),
                sub_mode: 0,
                seed: 0,
                local_time: t as f32,
                color_a,
                color_b,
                color_c: [0.0; 4],
                p0: [cx, cy, angle.to_radians(), scale],
                p1: [curve, px, py, cycle],
                p2: [0.0; 4],
                p3: [0.0; 4],
            }
        }
        BackgroundGenerator::Grid(g) => {
            let style = evaluate_clip_step_at(clip, "bg.lineStyle", t)
                .and_then(GridLineStyle::from_wire)
                .unwrap_or(g.line_style);
            let bg_col = sanitize_color(
                eval_color(clip, "bg.backgroundColor", t, g.background_color),
                DEFAULT_BG_DARK,
            );
            let h_col = sanitize_color(
                eval_color(clip, "bg.horizontalColor", t, g.horizontal_color),
                [0.27, 0.28, 0.35, 1.0],
            );
            let v_col = sanitize_color(
                eval_color(clip, "bg.verticalColor", t, g.vertical_color),
                [0.27, 0.28, 0.35, 1.0],
            );
            let sx = sanitize_f32(eval_f(clip, "bg.spacing.x", t, g.spacing[0]), 64.0, 4.0, 2048.0);
            let sy = sanitize_f32(eval_f(clip, "bg.spacing.y", t, g.spacing[1]), 64.0, 4.0, 2048.0);
            let lwx = sanitize_f32(eval_f(clip, "bg.lineWidth.x", t, g.line_width[0]), 2.0, 0.0, 512.0);
            let lwy = sanitize_f32(eval_f(clip, "bg.lineWidth.y", t, g.line_width[1]), 2.0, 0.0, 512.0);
            let px = sanitize_f32(eval_f(clip, "bg.position.x", t, g.position[0]), 0.0, -10000.0, 10000.0);
            let py = sanitize_f32(eval_f(clip, "bg.position.y", t, g.position[1]), 0.0, -10000.0, 10000.0);
            let rot = sanitize_f32(eval_f(clip, "bg.rotation", t, g.rotation), 0.0, -3600.0, 3600.0);
            let dash_len = sanitize_f32(eval_f(clip, "bg.dashLength", t, g.dash_length), 12.0, 1.0, 512.0);
            let dash_gap = sanitize_f32(eval_f(clip, "bg.dashGap", t, g.dash_gap), 8.0, 0.0, 512.0);
            let dash_pos = sanitize_f32(
                eval_f(clip, "bg.dashPosition", t, g.dash_position),
                0.0,
                -10000.0,
                10000.0,
            );
            let wobble = sanitize_f32(eval_f(clip, "bg.wobble", t, g.wobble), 0.0, 0.0, 100.0);
            let mid_pad = sanitize_f32(
                eval_f(clip, "bg.middlePadding", t, g.middle_padding),
                0.0,
                0.0,
                1.0,
            );
            let pad_rand = sanitize_f32(
                eval_f(clip, "bg.paddingRandomness", t, g.padding_randomness),
                0.0,
                0.0,
                1.0,
            );
            let seed = eval_seed(clip, t, g.seed);
            ResolvedBackground {
                kind: BackgroundGeneratorKind::Grid,
                mode: style.gpu_id(),
                sub_mode: 0,
                seed,
                local_time: t as f32,
                color_a: bg_col,
                color_b: h_col,
                color_c: v_col,
                p0: [sx, sy, lwx, lwy],
                p1: [px, py, rot.to_radians(), wobble],
                p2: [dash_len, dash_gap, dash_pos, mid_pad],
                p3: [pad_rand, 0.0, 0.0, 0.0],
            }
        }
        BackgroundGenerator::WhiteNoise(g) => {
            let dist = evaluate_clip_step_at(clip, "bg.distribution", t)
                .and_then(NoiseDistribution::from_wire)
                .unwrap_or(g.distribution);
            let cmode = evaluate_clip_step_at(clip, "bg.colorMode", t)
                .and_then(NoiseColorMode::from_wire)
                .unwrap_or(g.color_mode);
            let ca = sanitize_color(eval_color(clip, "bg.colorA", t, g.color_a), DEFAULT_BG_DARK);
            let cb = sanitize_color(eval_color(clip, "bg.colorB", t, g.color_b), DEFAULT_BG_LIGHT);
            let psx = sanitize_f32(eval_f(clip, "bg.pixelSize.x", t, g.pixel_size[0]), 4.0, 1.0, 256.0);
            let psy = sanitize_f32(eval_f(clip, "bg.pixelSize.y", t, g.pixel_size[1]), 4.0, 1.0, 256.0);
            let bright = sanitize_f32(eval_f(clip, "bg.brightness", t, g.brightness), 0.0, -1.0, 1.0);
            let contrast = sanitize_f32(eval_f(clip, "bg.contrast", t, g.contrast), 1.0, 0.0, 4.0);
            let refresh = sanitize_f32(
                eval_f(clip, "bg.refreshInterval", t, g.refresh_interval),
                0.04,
                0.001,
                10.0,
            );
            let seed = eval_seed(clip, t, g.seed);
            ResolvedBackground {
                kind: BackgroundGeneratorKind::WhiteNoise,
                mode: dist.gpu_id(),
                sub_mode: cmode.gpu_id(),
                seed,
                local_time: t as f32,
                color_a: ca,
                color_b: cb,
                color_c: [0.0; 4],
                p0: [psx, psy, bright, contrast],
                p1: [if g.animated { 1.0 } else { 0.0 }, refresh, 0.0, 0.0],
                p2: [0.0; 4],
                p3: [0.0; 4],
            }
        }
        BackgroundGenerator::PerlinNoise(g) => {
            let mode = evaluate_clip_step_at(clip, "bg.mode", t)
                .and_then(PerlinMode::from_wire)
                .unwrap_or(g.mode);
            let ca = sanitize_color(eval_color(clip, "bg.colorA", t, g.color_a), DEFAULT_BG_DARK);
            let cb = sanitize_color(eval_color(clip, "bg.colorB", t, g.color_b), DEFAULT_BG_ACCENT_B);
            let sx = sanitize_f32(eval_f(clip, "bg.scale.x", t, g.scale[0]), 4.0, 0.1, 128.0);
            let sy = sanitize_f32(eval_f(clip, "bg.scale.y", t, g.scale[1]), 4.0, 0.1, 128.0);
            let octaves = sanitize_f32(eval_f(clip, "bg.octaves", t, g.octaves as f32), 4.0, 1.0, 8.0);
            let lac = sanitize_f32(eval_f(clip, "bg.lacunarity", t, g.lacunarity), 2.0, 1.0, 6.0);
            let pers = sanitize_f32(eval_f(clip, "bg.persistence", t, g.persistence), 0.5, 0.05, 1.0);
            let contrast = sanitize_f32(eval_f(clip, "bg.contrast", t, g.contrast), 1.0, 0.1, 5.0);
            let px = sanitize_f32(eval_f(clip, "bg.position.x", t, g.position[0]), 0.0, -1000.0, 1000.0);
            let py = sanitize_f32(eval_f(clip, "bg.position.y", t, g.position[1]), 0.0, -1000.0, 1000.0);
            let evo = sanitize_f32(eval_f(clip, "bg.evolution", t, g.evolution), 0.0, -1000.0, 1000.0);
            let warp_amt = sanitize_f32(eval_f(clip, "bg.warpAmount", t, g.warp_amount), 0.0, 0.0, 5.0);
            let warp_scale = sanitize_f32(eval_f(clip, "bg.warpScale", t, g.warp_scale), 2.0, 0.1, 32.0);
            let seed = eval_seed(clip, t, g.seed);
            ResolvedBackground {
                kind: BackgroundGeneratorKind::PerlinNoise,
                mode: mode.gpu_id(),
                sub_mode: 0,
                seed,
                local_time: t as f32,
                color_a: ca,
                color_b: cb,
                color_c: [0.0; 4],
                p0: [sx, sy, octaves, lac],
                p1: [pers, contrast, px, py],
                p2: [evo, warp_amt, warp_scale, 0.0],
                p3: [0.0; 4],
            }
        }
        BackgroundGenerator::CenteredLines(g) => {
            let bg_col = sanitize_color(
                eval_color(clip, "bg.backgroundColor", t, g.background_color),
                DEFAULT_BG_DARK,
            );
            let ln_col = sanitize_color(
                eval_color(clip, "bg.lineColor", t, g.line_color),
                DEFAULT_BG_LIGHT,
            );
            let cx = sanitize_f32(eval_f(clip, "bg.center.x", t, g.center[0]), 0.5, -1.0, 2.0);
            let cy = sanitize_f32(eval_f(clip, "bg.center.y", t, g.center[1]), 0.5, -1.0, 2.0);
            let rot = sanitize_f32(eval_f(clip, "bg.rotation", t, g.rotation), 0.0, -3600.0, 3600.0);
            let count = sanitize_f32(
                eval_f(clip, "bg.lineCount", t, g.line_count as f32),
                36.0,
                2.0,
                256.0,
            );
            let lw = sanitize_f32(eval_f(clip, "bg.lineWidth", t, g.line_width), 0.15, 0.01, 1.0);
            let wr = sanitize_f32(
                eval_f(clip, "bg.widthRandomness", t, g.width_randomness),
                0.2,
                0.0,
                1.0,
            );
            let len = sanitize_f32(eval_f(clip, "bg.length", t, g.length), 0.55, 0.02, 2.0);
            let lr = sanitize_f32(
                eval_f(clip, "bg.lengthRandomness", t, g.length_randomness),
                0.25,
                0.0,
                1.0,
            );
            let off = sanitize_f32(eval_f(clip, "bg.offset", t, g.offset), 0.15, 0.0, 1.5);
            let or = sanitize_f32(
                eval_f(clip, "bg.offsetRandomness", t, g.offset_randomness),
                0.15,
                0.0,
                1.0,
            );
            let ar = sanitize_f32(
                eval_f(clip, "bg.angularRandomness", t, g.angular_randomness),
                0.1,
                0.0,
                1.0,
            );
            let fade = sanitize_f32(eval_f(clip, "bg.fadeLength", t, g.fade_length), 0.15, 0.0, 1.0);
            let seed = eval_seed(clip, t, g.seed);
            ResolvedBackground {
                kind: BackgroundGeneratorKind::CenteredLines,
                mode: 0,
                sub_mode: 0,
                seed,
                local_time: t as f32,
                color_a: bg_col,
                color_b: ln_col,
                color_c: [0.0; 4],
                p0: [cx, cy, rot.to_radians(), count],
                p1: [lw, wr, len, lr],
                p2: [off, or, ar, fade],
                p3: [0.0; 4],
            }
        }
        BackgroundGenerator::Rainbow(g) => {
            let mode = evaluate_clip_step_at(clip, "bg.mode", t)
                .and_then(RainbowMode::from_wire)
                .unwrap_or(g.mode);
            let cx = sanitize_f32(eval_f(clip, "bg.center.x", t, g.center[0]), 0.5, -2.0, 3.0);
            let cy = sanitize_f32(eval_f(clip, "bg.center.y", t, g.center[1]), 0.5, -2.0, 3.0);
            let angle = sanitize_f32(eval_f(clip, "bg.angle", t, g.angle), 0.0, -3600.0, 3600.0);
            let scale = sanitize_f32(eval_f(clip, "bg.scale", t, g.scale), 1.0, 0.05, 50.0);
            let sat = sanitize_f32(eval_f(clip, "bg.saturation", t, g.saturation), 0.85, 0.0, 1.0);
            let light = sanitize_f32(eval_f(clip, "bg.lightness", t, g.lightness), 0.55, 0.0, 1.0);
            let cycle = sanitize_f32(
                eval_f(clip, "bg.cyclePosition", t, g.cycle_position),
                0.0,
                -100.0,
                100.0,
            );
            let px = sanitize_f32(eval_f(clip, "bg.position.x", t, g.position[0]), 0.0, -10.0, 10.0);
            let py = sanitize_f32(eval_f(clip, "bg.position.y", t, g.position[1]), 0.0, -10.0, 10.0);
            ResolvedBackground {
                kind: BackgroundGeneratorKind::Rainbow,
                mode: mode.gpu_id(),
                sub_mode: 0,
                seed: 0,
                local_time: t as f32,
                color_a: [0.0; 4],
                color_b: [0.0; 4],
                color_c: [0.0; 4],
                p0: [cx, cy, angle.to_radians(), scale],
                p1: [sat, light, cycle, px],
                p2: [py, 0.0, 0.0, 0.0],
                p3: [0.0; 4],
            }
        }
        BackgroundGenerator::Checkerboard(g) => {
            let ca = sanitize_color(eval_color(clip, "bg.colorA", t, g.color_a), [0.18, 0.18, 0.24, 1.0]);
            let cb = sanitize_color(eval_color(clip, "bg.colorB", t, g.color_b), [0.27, 0.28, 0.35, 1.0]);
            let csx = sanitize_f32(eval_f(clip, "bg.cellSize.x", t, g.cell_size[0]), 64.0, 2.0, 2048.0);
            let csy = sanitize_f32(eval_f(clip, "bg.cellSize.y", t, g.cell_size[1]), 64.0, 2.0, 2048.0);
            let px = sanitize_f32(eval_f(clip, "bg.position.x", t, g.position[0]), 0.0, -10000.0, 10000.0);
            let py = sanitize_f32(eval_f(clip, "bg.position.y", t, g.position[1]), 0.0, -10000.0, 10000.0);
            let rot = sanitize_f32(eval_f(clip, "bg.rotation", t, g.rotation), 0.0, -3600.0, 3600.0);
            let soft = sanitize_f32(eval_f(clip, "bg.softness", t, g.softness), 0.0, 0.0, 0.5);
            ResolvedBackground {
                kind: BackgroundGeneratorKind::Checkerboard,
                mode: 0,
                sub_mode: 0,
                seed: 0,
                local_time: t as f32,
                color_a: ca,
                color_b: cb,
                color_c: [0.0; 4],
                p0: [csx, csy, px, py],
                p1: [rot.to_radians(), soft, 0.0, 0.0],
                p2: [0.0; 4],
                p3: [0.0; 4],
            }
        }
        BackgroundGenerator::Voronoi(g) => {
            let mode = evaluate_clip_step_at(clip, "bg.mode", t)
                .and_then(VoronoiMode::from_wire)
                .unwrap_or(g.mode);
            let ca = sanitize_color(eval_color(clip, "bg.colorA", t, g.color_a), DEFAULT_BG_DARK);
            let cb = sanitize_color(eval_color(clip, "bg.colorB", t, g.color_b), DEFAULT_BG_ACCENT_A);
            let sx = sanitize_f32(eval_f(clip, "bg.scale.x", t, g.scale[0]), 6.0, 0.5, 128.0);
            let sy = sanitize_f32(eval_f(clip, "bg.scale.y", t, g.scale[1]), 6.0, 0.5, 128.0);
            let jitter = sanitize_f32(eval_f(clip, "bg.jitter", t, g.jitter), 0.85, 0.0, 1.0);
            let edge_w = sanitize_f32(eval_f(clip, "bg.edgeWidth", t, g.edge_width), 0.06, 0.002, 0.5);
            let px = sanitize_f32(eval_f(clip, "bg.position.x", t, g.position[0]), 0.0, -1000.0, 1000.0);
            let py = sanitize_f32(eval_f(clip, "bg.position.y", t, g.position[1]), 0.0, -1000.0, 1000.0);
            let evo = sanitize_f32(eval_f(clip, "bg.evolution", t, g.evolution), 0.0, -1000.0, 1000.0);
            let seed = eval_seed(clip, t, g.seed);
            ResolvedBackground {
                kind: BackgroundGeneratorKind::Voronoi,
                mode: mode.gpu_id(),
                sub_mode: 0,
                seed,
                local_time: t as f32,
                color_a: ca,
                color_b: cb,
                color_c: [0.0; 4],
                p0: [sx, sy, jitter, edge_w],
                p1: [px, py, evo, 0.0],
                p2: [0.0; 4],
                p3: [0.0; 4],
            }
        }
        BackgroundGenerator::TestPattern(g) => {
            let pat = evaluate_clip_step_at(clip, "bg.pattern", t)
                .and_then(TestPatternKind::from_wire)
                .unwrap_or(g.pattern);
            let bright = sanitize_f32(eval_f(clip, "bg.brightness", t, g.brightness), 1.0, 0.0, 2.0);
            let sat = sanitize_f32(eval_f(clip, "bg.saturation", t, g.saturation), 1.0, 0.0, 2.0);
            ResolvedBackground {
                kind: BackgroundGeneratorKind::TestPattern,
                mode: pat.gpu_id(),
                sub_mode: if g.show_grid { 1 } else { 0 },
                seed: 0,
                local_time: t as f32,
                color_a: [0.0; 4],
                color_b: [0.0; 4],
                color_c: [0.0; 4],
                p0: [bright, sat, if g.show_grid { 1.0 } else { 0.0 }, 0.0],
                p1: [0.0; 4],
                p2: [0.0; 4],
                p3: [0.0; 4],
            }
        }
    };

    Some(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modifiers::{toggle_color_keyframe, toggle_step_keyframe};
    use crate::project::{EasingType, Keyframe, TrackKind};
    use std::collections::BTreeMap;

    #[test]
    fn all_ten_background_generators_round_trip_serde() {
        for kind in BackgroundGeneratorKind::ALL {
            let data = BackgroundStripData::new(kind);
            let json = serde_json::to_string(&data).unwrap();
            let parsed: BackgroundStripData = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed.generator.kind(), kind);
            assert_eq!(parsed, data);
        }
    }

    #[test]
    fn legacy_color_clip_resolves_as_solid_color_background() {
        let mut clip = Clip::new("c-col", "v1", TrackKind::Video, "Backdrop", 0.0, 4.0);
        clip.strip_type = Some(StripType::Color);
        clip.color = Some("#ff0080".to_string());

        let resolved = resolve_background_for_clip(&clip, 1.0).unwrap();
        assert_eq!(resolved.kind, BackgroundGeneratorKind::SolidColor);
        assert!(resolved.color_a[0] > 0.99);
        assert!(resolved.color_a[1] < 0.01);
        assert!((resolved.color_a[2] - 0.502).abs() < 0.02);
    }

    #[test]
    fn resolve_evaluates_numeric_color_and_step_seed_keyframes() {
        let mut clip = Clip::new("c-bg", "v1", TrackKind::Video, "Perlin", 0.0, 4.0);
        clip.strip_type = Some(StripType::Background);
        clip.background = Some(BackgroundStripData::new(BackgroundGeneratorKind::PerlinNoise));

        let mut kfs = BTreeMap::new();
        kfs.insert(
            "bg.evolution".to_string(),
            vec![
                Keyframe {
                    id: "k1".into(),
                    time: 0.0,
                    value: 0.0,
                    easing: EasingType::Linear,
                },
                Keyframe {
                    id: "k2".into(),
                    time: 2.0,
                    value: 4.0,
                    easing: EasingType::Linear,
                },
            ],
        );
        clip.keyframes = Some(kfs);

        toggle_color_keyframe(
            &mut clip,
            "bg.colorA",
            0.0,
            [0.0, 0.0, 0.0, 1.0],
            EasingType::Linear,
        );
        toggle_color_keyframe(
            &mut clip,
            "bg.colorA",
            2.0,
            [1.0, 0.5, 0.0, 1.0],
            EasingType::Linear,
        );

        toggle_step_keyframe(&mut clip, "bg.seed", 0.0, "10");
        toggle_step_keyframe(&mut clip, "bg.seed", 1.5, "42");
        toggle_step_keyframe(&mut clip, "bg.mode", 1.0, "ridged");

        let at_05 = resolve_background_for_clip(&clip, 0.5).unwrap();
        assert!((at_05.p2[0] - 1.0).abs() < 1e-4);
        assert!((at_05.color_a[0] - 0.25).abs() < 1e-4);
        assert_eq!(at_05.seed, 10);
        assert_eq!(at_05.mode, PerlinMode::Fbm.gpu_id());

        let at_15 = resolve_background_for_clip(&clip, 1.5).unwrap();
        assert!((at_15.p2[0] - 3.0).abs() < 1e-4);
        assert!((at_15.color_a[0] - 0.75).abs() < 1e-4);
        assert_eq!(at_15.seed, 42);
        assert_eq!(at_15.mode, PerlinMode::Ridged.gpu_id());
    }
}
