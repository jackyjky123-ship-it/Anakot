use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

const MIN_DURATION: f64 = 0.001;
const MIN_SCALE: f64 = 0.001;

const IMAGE_EXTENSIONS: [&str; 11] = [
    ".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp", ".svg", ".tif", ".tiff", ".avif", ".ico",
];

fn default_one() -> f64 {
    1.0
}

fn default_version() -> String {
    "1.0.0".to_string()
}

/// Tolerant deserialization strategy for Blender-VSE extension enums:
/// reads the raw JSON value and falls back to `None` when the value is an
/// unknown variant or wrong JSON type, rather than failing to load a manifest.
fn deserialize_opt_tolerant<'de, T, D>(deserializer: D) -> Result<Option<T>, D::Error>
where
    T: DeserializeOwned,
    D: Deserializer<'de>,
{
    let raw = Option::<serde_json::Value>::deserialize(deserializer)?;
    let Some(value) = raw else {
        return Ok(None);
    };
    Ok(serde_json::from_value::<T>(value).ok())
}

/// Tolerant deserialization for `Clip.modifiers`: keeps only modifiers whose
/// `type` and fields deserialize cleanly; preserves an explicitly empty array
/// and returns `None` when every modifier was invalid and dropped.
fn deserialize_opt_modifiers<'de, D>(deserializer: D) -> Result<Option<Vec<StripModifier>>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<serde_json::Value>::deserialize(deserializer)?;
    let Some(value) = raw else {
        return Ok(None);
    };
    let Some(items) = value.as_array() else {
        return Ok(None);
    };
    if items.is_empty() {
        return Ok(Some(Vec::new()));
    }
    let kept: Vec<StripModifier> = items
        .iter()
        .filter_map(|item| serde_json::from_value::<StripModifier>(item.clone()).ok())
        .collect();
    if kept.is_empty() {
        Ok(None)
    } else {
        Ok(Some(kept))
    }
}

/// Tolerant deserialization for `StripEffect.transition`: drops unknown wipe
/// transition strings to `None` while keeping the rest of the effect intact.
fn deserialize_opt_wipe_transition<'de, D>(
    deserializer: D,
) -> Result<Option<WipeTransition>, D::Error>
where
    D: Deserializer<'de>,
{
    deserialize_opt_tolerant(deserializer)
}

/// Tolerant deserialization for `TextStripData.align`: falls back to `Left`
/// when an unknown alignment string is encountered.
fn deserialize_text_align<'de, D>(deserializer: D) -> Result<TextAlign, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(raw
        .and_then(|value| serde_json::from_value::<TextAlign>(value).ok())
        .unwrap_or(TextAlign::Left))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    MotionGfx,
    BCut,
    ACut,
    Voice,
    Channel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StripType {
    Movie,
    Image,
    Sound,
    Text,
    Color,
    Adjustment,
    Effect,
    Motion,
    Meta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectStripType {
    Crossfade,
    GammaCross,
    Wipe,
    Add,
    Subtract,
    Multiply,
    AlphaOver,
    AlphaUnder,
    ColorMix,
    Glow,
    GaussianBlur,
    Speed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    #[default]
    Normal,
    AlphaOver,
    Add,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    SoftLight,
    HardLight,
    Difference,
    Exclusion,
    ColorDodge,
    ColorBurn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StripModifierType {
    BrightnessContrast,
    Blur,
    ColorBalance,
    Curves,
    HueCorrect,
    WhiteBalance,
    ToneMap,
    SoundEq,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StripFilter {
    Nearest,
    #[default]
    Bilinear,
    Bicubic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StripColorTag {
    #[default]
    None,
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Indigo,
    Purple,
    Pink,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WipeTransition {
    Single,
    Double,
    Iris,
    Clock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextValign {
    Top,
    Middle,
    Bottom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StripEffect {
    #[serde(rename = "type")]
    pub effect_type: EffectStripType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<f64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_wipe_transition"
    )]
    pub transition: Option<WipeTransition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input1: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input2: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextOutline {
    pub width: f64,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextShadow {
    pub dx: f64,
    pub dy: f64,
    pub blur: f64,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextStripData {
    pub text: String,
    pub size: f64,
    pub color: String,
    #[serde(default, deserialize_with = "deserialize_text_align")]
    pub align: TextAlign,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_tolerant"
    )]
    pub valign: Option<TextValign>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrap_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<TextOutline>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<TextShadow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub box_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub box_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub box_margin: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StripModifier {
    pub id: String,
    #[serde(rename = "type")]
    pub modifier_type: StripModifierType,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_influence: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brightness: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contrast: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lift: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gamma: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hue_shift: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sat_shift: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub val_shift: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub white_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone_key: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eq_bands: Option<Vec<f64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StripCrop {
    #[serde(default)]
    pub left: f64,
    #[serde(default)]
    pub right: f64,
    #[serde(default)]
    pub top: f64,
    #[serde(default)]
    pub bottom: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Marker {
    pub id: String,
    pub name: String,
    pub time: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolMode {
    Select,
    Cursor,
    Move,
    Rotate,
    Scale,
    Transform,
    Split,
    Blade,
    BoxSelect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorViewTransform {
    #[default]
    Standard,
    Agx,
    Filmic,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewRange {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub start: f64,
    #[serde(default)]
    pub end: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorManagementSettings {
    #[serde(default)]
    pub view_transform: ColorViewTransform,
    #[serde(default)]
    pub exposure: f64,
    #[serde(default = "default_one")]
    pub gamma: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EasingType {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    Spring,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PropValue {
    Bool(bool),
    Number(f64),
    String(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PropFieldType {
    Text,
    Color,
    Number,
    Boolean,
    Select,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Keyframe {
    pub id: String,
    pub time: f64,
    pub value: f64,
    #[serde(default)]
    pub easing: EasingType,
}

/// Spatial transform and compositing opacity for a strip.
/// `opacity` is reused as Blender's `blend_alpha` — do not add a second opacity field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipTransform {
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default = "default_one")]
    pub scale: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_y: Option<f64>,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default = "default_one")]
    pub opacity: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_y: Option<f64>,
}

impl Default for ClipTransform {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            scale_x: None,
            scale_y: None,
            rotation: 0.0,
            opacity: 1.0,
            origin_x: None,
            origin_y: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropSchemaField {
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    pub field_type: PropFieldType,
    pub default_value: PropValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyframable: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateMeta {
    pub id: String,
    pub name: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    pub default_duration: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default)]
    pub prop_schema: Vec<PropSchemaField>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    /// Recommended aspect ratios for this template, e.g. `["16:9", "9:16"]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aspect_ratios: Option<Vec<String>>,
    /// Optional preview thumbnail path (relative to the project or data URL).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_thumbnail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: String,
    pub track_id: String,
    pub kind: TrackKind,
    pub name: String,
    pub timeline_start: f64,
    pub duration: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
    #[serde(default)]
    pub source_in: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_module: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub props: Option<BTreeMap<String, PropValue>>,
    #[serde(default)]
    pub transform: ClipTransform,
    #[serde(default = "default_one")]
    pub volume: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muted: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade_in: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade_out: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waveform_peaks: Option<Vec<f32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyframes: Option<BTreeMap<String, Vec<Keyframe>>>,
    /// Optional strip accent color; reused as fill color for `"color"` strips.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_tolerant"
    )]
    pub strip_type: Option<StripType>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_tolerant"
    )]
    pub blend_mode: Option<BlendMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_tolerant"
    )]
    pub color_tag: Option<StripColorTag>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_tolerant"
    )]
    pub effect: Option<StripEffect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<TextStripData>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_modifiers"
    )]
    pub modifiers: Option<Vec<StripModifier>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_tolerant"
    )]
    pub filter: Option<StripFilter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flip_x: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flip_y: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<StripCrop>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saturation: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multiply: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta_clips: Option<Vec<Clip>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connected_group_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverse_frames: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pan: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_waveform: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_offset: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold_start: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold_end: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multiply_alpha: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strobe: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub kind: TrackKind,
    pub name: String,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub order: i32,
    /// 1-based sequencer channel; higher composites on top. Derived from `order` when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectManifest {
    #[serde(default = "default_version")]
    pub version: String,
    pub id: String,
    pub name: String,
    pub root_dir: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub clips: Vec<Clip>,
    #[serde(default)]
    pub templates: Vec<TemplateMeta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub markers: Option<Vec<Marker>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_frame: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_frame: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_range: Option<PreviewRange>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_tolerant"
    )]
    pub color_management: Option<ColorManagementSettings>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

fn has_image_extension(source_path: Option<&str>) -> bool {
    let Some(path) = source_path else {
        return false;
    };
    let clean = path.split(['?', '#']).next().unwrap_or(path).to_lowercase();
    IMAGE_EXTENSIONS.iter().any(|ext| clean.ends_with(ext))
}

/// Infer the default `strip_type` for a legacy clip lacking one:
/// `motion_gfx` -> `Motion`, `voice` -> `Sound`, image `source_path` -> `Image`,
/// otherwise `Movie`.
pub fn infer_strip_type(clip: &Clip) -> StripType {
    match clip.kind {
        TrackKind::MotionGfx => StripType::Motion,
        TrackKind::Voice => StripType::Sound,
        _ if has_image_extension(clip.source_path.as_deref()) => StripType::Image,
        _ => StripType::Movie,
    }
}

fn legacy_derived_channels(tracks: &[Track]) -> HashMap<String, i32> {
    let mut indexed: Vec<(usize, &Track)> = tracks.iter().enumerate().collect();
    indexed.sort_by(|(idx_a, a), (idx_b, b)| a.order.cmp(&b.order).then_with(|| idx_a.cmp(idx_b)));

    let total = indexed.len() as i32;
    let mut result = HashMap::with_capacity(indexed.len());
    for (pos, (_, track)) in indexed.into_iter().enumerate() {
        result.insert(track.id.clone(), total - pos as i32);
    }
    result
}

/// Return the 1-based sequencer channel for `track`.
/// Explicit positive integer `channel` always wins; otherwise derives from
/// `order` ascending so the top track gets the highest channel.
pub fn channel_of_track(track: &Track, tracks: &[Track]) -> i32 {
    if let Some(ch) = track.channel {
        if ch >= 1 {
            return ch;
        }
    }

    let mut indexed: Vec<(usize, &Track)> = tracks.iter().enumerate().collect();
    indexed.sort_by(|(idx_a, a), (idx_b, b)| a.order.cmp(&b.order).then_with(|| idx_a.cmp(idx_b)));

    indexed
        .iter()
        .position(|(_, item)| item.id == track.id)
        .map(|pos| (indexed.len() - pos) as i32)
        .unwrap_or(1)
}

fn normalize_clip(clip: &mut Clip) {
    clip.duration = if clip.duration.is_finite() && clip.duration > 0.0 {
        clip.duration
    } else {
        MIN_DURATION
    };

    clip.transform.scale = if clip.transform.scale.is_finite() {
        clip.transform.scale.max(MIN_SCALE)
    } else {
        1.0
    };

    if let Some(sx) = clip.transform.scale_x {
        clip.transform.scale_x = Some(if sx.is_finite() {
            sx.max(MIN_SCALE)
        } else {
            1.0
        });
    }

    if let Some(sy) = clip.transform.scale_y {
        clip.transform.scale_y = Some(if sy.is_finite() {
            sy.max(MIN_SCALE)
        } else {
            1.0
        });
    }

    clip.transform.opacity = if clip.transform.opacity.is_finite() {
        clip.transform.opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };

    if clip.strip_type.is_none() {
        clip.strip_type = Some(infer_strip_type(clip));
    }

    if let Some(effect) = &mut clip.effect {
        if let Some(blur) = effect.blur {
            effect.blur = Some(if blur.is_finite() {
                blur.clamp(0.0, 100.0)
            } else {
                0.0
            });
        }
    }

    if let Some(modifiers) = &mut clip.modifiers {
        for modifier in modifiers.iter_mut() {
            if let Some(brightness) = modifier.brightness {
                modifier.brightness = Some(if brightness.is_finite() {
                    brightness.clamp(-1.0, 1.0)
                } else {
                    0.0
                });
            }
            if let Some(contrast) = modifier.contrast {
                modifier.contrast = Some(if contrast.is_finite() {
                    contrast.clamp(-100.0, 100.0)
                } else {
                    0.0
                });
            }
            if let Some(blur) = modifier.blur {
                modifier.blur = Some(if blur.is_finite() {
                    blur.clamp(0.0, 100.0)
                } else {
                    0.0
                });
            }
            if let Some(influence) = modifier.mask_influence {
                modifier.mask_influence = Some(if influence.is_finite() {
                    influence.clamp(0.0, 1.0)
                } else {
                    1.0
                });
            }
        }
    }

    if let Some(saturation) = clip.saturation {
        clip.saturation = Some(if saturation.is_finite() {
            saturation.max(0.0)
        } else {
            1.0
        });
    }

    if let Some(multiply) = clip.multiply {
        clip.multiply = Some(if multiply.is_finite() {
            multiply.max(0.0)
        } else {
            1.0
        });
    }

    if let Some(pan) = clip.pan {
        clip.pan = Some(if pan.is_finite() {
            pan.clamp(-2.0, 2.0)
        } else {
            0.0
        });
    }

    if let Some(strobe) = clip.strobe {
        clip.strobe = Some(if strobe.is_finite() {
            strobe.max(1.0)
        } else {
            1.0
        });
    }

    if let Some(hold_start) = clip.hold_start {
        clip.hold_start = Some(if hold_start.is_finite() {
            hold_start.max(0.0)
        } else {
            0.0
        });
    }

    if let Some(hold_end) = clip.hold_end {
        clip.hold_end = Some(if hold_end.is_finite() {
            hold_end.max(0.0)
        } else {
            0.0
        });
    }

    if let Some(meta_clips) = &mut clip.meta_clips {
        for nested in meta_clips.iter_mut() {
            normalize_clip(nested);
        }
    }
}

/// Normalize a manifest in place:
/// - fills missing `track.channel` from legacy `order` and ensures unique positive channels
/// - infers missing `clip.strip_type`
/// - clamps numeric ranges (`opacity`, `scale`, `duration`, `brightness`, `contrast`, `blur`, `saturation`, `multiply`)
/// - clamps marker times `>= 0` and stably sorts markers by `time`
///
/// Idempotent: running twice produces an identical manifest.
pub fn normalize_manifest(manifest: &mut ProjectManifest) {
    // Channels
    let derived = legacy_derived_channels(&manifest.tracks);
    let mut used = HashSet::new();
    let mut assigned: Vec<Option<i32>> = vec![None; manifest.tracks.len()];

    for (i, track) in manifest.tracks.iter().enumerate() {
        if let Some(raw) = track.channel {
            if raw >= 1 {
                let mut candidate = raw;
                while !used.insert(candidate) {
                    candidate += 1;
                }
                assigned[i] = Some(candidate);
            }
        }
    }

    for (i, track) in manifest.tracks.iter().enumerate() {
        if assigned[i].is_some() {
            continue;
        }
        let mut candidate = derived
            .get(&track.id)
            .copied()
            .unwrap_or((manifest.tracks.len() - i) as i32);
        if candidate < 1 {
            candidate = 1;
        }
        while !used.insert(candidate) {
            candidate += 1;
        }
        assigned[i] = Some(candidate);
    }

    for (track, channel) in manifest.tracks.iter_mut().zip(assigned) {
        track.channel = channel;
    }

    // Clips
    for clip in &mut manifest.clips {
        normalize_clip(clip);
    }

    // Preview range
    if let Some(range) = &mut manifest.preview_range {
        range.start = if range.start.is_finite() {
            range.start.max(0.0)
        } else {
            0.0
        };
        range.end = if range.end.is_finite() {
            range.end.max(range.start)
        } else {
            range.start
        };
    }

    // Color management
    if let Some(cm) = &mut manifest.color_management {
        cm.exposure = if cm.exposure.is_finite() {
            cm.exposure.clamp(-10.0, 10.0)
        } else {
            0.0
        };
        cm.gamma = if cm.gamma.is_finite() {
            cm.gamma.clamp(0.1, 5.0)
        } else {
            1.0
        };
    }

    // Markers
    if let Some(markers) = &mut manifest.markers {
        for marker in markers.iter_mut() {
            marker.time = if marker.time.is_finite() {
                marker.time.max(0.0)
            } else {
                0.0
            };
        }
        markers.sort_by(|a, b| a.time.total_cmp(&b.time));
    }
}

/// Owned convenience wrapper around [`normalize_manifest`].
pub fn normalized_manifest(mut manifest: ProjectManifest) -> ProjectManifest {
    normalize_manifest(&mut manifest);
    manifest
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionFileEntry {
    pub relative_path: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaMetadata {
    pub asset_path: String,
    pub relative_path: String,
    pub file_name: String,
    pub kind: TrackKind,
    pub duration: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_codec: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_codec: Option<String>,
    pub has_audio: bool,
    pub has_video: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waveform_peaks: Option<Vec<f32>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceVideoInfo {
    pub id: String,
    pub source_path: String,
    pub file_name: String,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub frame_paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    pub project_root: String,
    pub manifest: ProjectManifest,
    pub output_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay_dir: Option<String>,
    pub include_motion_overlays: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crf: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportStatus {
    Preparing,
    Encoding,
    Completed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportProgress {
    pub percent: f64,
    pub current_time_sec: f64,
    pub total_duration_sec: f64,
    pub status: ExportStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_path: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_kind_and_easing_serialize_to_locked_wire_values() {
        assert_eq!(
            serde_json::to_string(&TrackKind::MotionGfx).unwrap(),
            "\"motion_gfx\""
        );
        assert_eq!(
            serde_json::to_string(&TrackKind::BCut).unwrap(),
            "\"b_cut\""
        );
        assert_eq!(
            serde_json::to_string(&TrackKind::ACut).unwrap(),
            "\"a_cut\""
        );
        assert_eq!(
            serde_json::to_string(&TrackKind::Voice).unwrap(),
            "\"voice\""
        );

        assert_eq!(
            serde_json::to_string(&EasingType::Linear).unwrap(),
            "\"linear\""
        );
        assert_eq!(
            serde_json::to_string(&EasingType::EaseIn).unwrap(),
            "\"easeIn\""
        );
        assert_eq!(
            serde_json::to_string(&EasingType::EaseOut).unwrap(),
            "\"easeOut\""
        );
        assert_eq!(
            serde_json::to_string(&EasingType::EaseInOut).unwrap(),
            "\"easeInOut\""
        );
        assert_eq!(
            serde_json::to_string(&EasingType::Spring).unwrap(),
            "\"spring\""
        );
    }

    #[test]
    fn prop_value_untagged_round_trip() {
        let s: PropValue = serde_json::from_str("\"CutCode\"").unwrap();
        let n: PropValue = serde_json::from_str("42.5").unwrap();
        let b: PropValue = serde_json::from_str("true").unwrap();

        assert_eq!(s, PropValue::String("CutCode".to_string()));
        assert_eq!(n, PropValue::Number(42.5));
        assert_eq!(b, PropValue::Bool(true));

        assert_eq!(serde_json::to_string(&s).unwrap(), "\"CutCode\"");
        assert_eq!(serde_json::to_string(&n).unwrap(), "42.5");
        assert_eq!(serde_json::to_string(&b).unwrap(), "true");
    }

    #[test]
    fn project_manifest_camelcase_round_trip() {
        let mut props = BTreeMap::new();
        props.insert("title".to_string(), PropValue::String("Hello".to_string()));
        props.insert("accentWidth".to_string(), PropValue::Number(8.0));
        props.insert("showBadge".to_string(), PropValue::Bool(true));

        let mut keyframes = BTreeMap::new();
        keyframes.insert(
            "opacity".to_string(),
            vec![
                Keyframe {
                    id: "kf-1".to_string(),
                    time: 0.0,
                    value: 0.0,
                    easing: EasingType::EaseOut,
                },
                Keyframe {
                    id: "kf-2".to_string(),
                    time: 0.4,
                    value: 1.0,
                    easing: EasingType::EaseInOut,
                },
            ],
        );

        let manifest = ProjectManifest {
            version: "1.0.0".to_string(),
            id: "proj-1".to_string(),
            name: "Demo Video".to_string(),
            root_dir: "/tmp/demo".to_string(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            tracks: vec![
                Track {
                    id: "t-motion".to_string(),
                    kind: TrackKind::MotionGfx,
                    name: "Motion GFX".to_string(),
                    muted: false,
                    hidden: false,
                    locked: false,
                    order: 0,
                    channel: None,
                },
                Track {
                    id: "t-voice".to_string(),
                    kind: TrackKind::Voice,
                    name: "Voice".to_string(),
                    muted: false,
                    hidden: false,
                    locked: false,
                    order: 3,
                    channel: None,
                },
            ],
            clips: vec![Clip {
                id: "clip-1".to_string(),
                track_id: "t-motion".to_string(),
                kind: TrackKind::MotionGfx,
                name: "Lower Third".to_string(),
                timeline_start: 1.25,
                duration: 4.0,
                source_path: None,
                source_in: 0.0,
                source_duration: None,
                motion_module: Some("motion/kinetic-lower-third.ts".to_string()),
                props: Some(props),
                transform: ClipTransform::default(),
                volume: 1.0,
                muted: Some(false),
                fade_in: None,
                fade_out: None,
                waveform_peaks: None,
                keyframes: Some(keyframes),
                color: Some("#38BDF8".to_string()),
                notes: None,
                strip_type: None,
                blend_mode: None,
                locked: None,
                color_tag: None,
                effect: None,
                text: None,
                modifiers: None,
                filter: None,
                flip_x: None,
                flip_y: None,
                crop: None,
                saturation: None,
                multiply: None,
                meta_clips: None,
                connected_group_id: None,
                reverse_frames: None,
                pan: None,
                show_waveform: None,
                sound_offset: None,
                hold_start: None,
                hold_end: None,
                color_width: None,
                color_height: None,
                multiply_alpha: None,
                strobe: None,
            }],
            templates: vec![TemplateMeta {
                id: "kinetic-lower-third".to_string(),
                name: "Kinetic Lower Third".to_string(),
                description: "Animated bar and title".to_string(),
                category: Some("Lower Thirds".to_string()),
                default_duration: 4.0,
                module_path: Some("motion/kinetic-lower-third.ts".to_string()),
                source: None,
                prop_schema: vec![PropSchemaField {
                    key: "title".to_string(),
                    label: "Title".to_string(),
                    field_type: PropFieldType::Text,
                    default_value: PropValue::String("Speaker Name".to_string()),
                    min: None,
                    max: None,
                    step: None,
                    options: None,
                    keyframable: Some(false),
                }],
                tags: Some(vec!["lower-third".to_string()]),
                aspect_ratios: Some(vec!["16:9".to_string(), "9:16".to_string()]),
                preview_thumbnail: Some("templates/kinetic-lower-third.png".to_string()),
            }],
            markers: None,
            start_frame: None,
            end_frame: None,
            preview_range: None,
            color_management: None,
            created_at: "2026-12-14T00:00:00Z".to_string(),
            updated_at: "2026-12-14T00:00:00Z".to_string(),
        };

        let json_val = serde_json::to_value(&manifest).unwrap();
        assert_eq!(json_val["rootDir"], "/tmp/demo");
        assert_eq!(json_val["clips"][0]["timelineStart"], 1.25);
        assert_eq!(json_val["clips"][0]["kind"], "motion_gfx");
        assert_eq!(
            json_val["clips"][0]["keyframes"]["opacity"][0]["easing"],
            "easeOut"
        );
        assert_eq!(json_val["templates"][0]["propSchema"][0]["type"], "text");
        assert_eq!(
            json_val["templates"][0]["propSchema"][0]["defaultValue"],
            "Speaker Name"
        );
        assert_eq!(json_val["templates"][0]["aspectRatios"][0], "16:9");
        assert_eq!(
            json_val["templates"][0]["previewThumbnail"],
            "templates/kinetic-lower-third.png"
        );

        let serialized = serde_json::to_string(&manifest).unwrap();
        let deserialized: ProjectManifest = serde_json::from_str(&serialized).unwrap();
        assert_eq!(manifest, deserialized);
    }

    #[test]
    fn media_reference_and_export_contracts_round_trip() {
        let media = MediaMetadata {
            asset_path: "/tmp/proj/assets/voice/narration.wav".to_string(),
            relative_path: "assets/voice/narration.wav".to_string(),
            file_name: "narration.wav".to_string(),
            kind: TrackKind::Voice,
            duration: 12.5,
            width: None,
            height: None,
            fps: None,
            video_codec: None,
            audio_codec: Some("pcm_s16le".to_string()),
            has_audio: true,
            has_video: false,
            waveform_peaks: Some(vec![0.1, 0.85, 0.4]),
        };
        let media_val = serde_json::to_value(&media).unwrap();
        assert_eq!(media_val["relativePath"], "assets/voice/narration.wav");
        assert_eq!(media_val["hasAudio"], true);
        assert_eq!(
            serde_json::from_value::<MediaMetadata>(media_val).unwrap(),
            media
        );

        let ref_vid = ReferenceVideoInfo {
            id: "ref-1".to_string(),
            source_path: "/tmp/ref.mp4".to_string(),
            file_name: "ref.mp4".to_string(),
            duration: 6.0,
            width: 1920,
            height: 1080,
            fps: 60.0,
            frame_paths: vec![".ai-editor/reference_frames/ref_1_01.jpg".to_string()],
        };
        let ref_val = serde_json::to_value(&ref_vid).unwrap();
        assert_eq!(
            ref_val["framePaths"][0],
            ".ai-editor/reference_frames/ref_1_01.jpg"
        );
        assert_eq!(
            serde_json::from_value::<ReferenceVideoInfo>(ref_val).unwrap(),
            ref_vid
        );

        let progress = ExportProgress {
            percent: 45.5,
            current_time_sec: 4.55,
            total_duration_sec: 10.0,
            status: ExportStatus::Encoding,
            message: Some("Encoding frame 137".to_string()),
            output_path: None,
        };
        let prog_val = serde_json::to_value(&progress).unwrap();
        assert_eq!(prog_val["status"], "encoding");
        assert_eq!(prog_val["currentTimeSec"], 4.55);
        assert_eq!(
            serde_json::from_value::<ExportProgress>(prog_val).unwrap(),
            progress
        );
    }

    #[test]
    fn sequencer_enums_serialize_to_expected_wire_values() {
        assert_eq!(serde_json::to_string(&TrackKind::Channel).unwrap(), "\"channel\"");
        assert_eq!(serde_json::to_string(&StripType::Movie).unwrap(), "\"movie\"");
        assert_eq!(serde_json::to_string(&StripType::Adjustment).unwrap(), "\"adjustment\"");
        assert_eq!(
            serde_json::to_string(&EffectStripType::GammaCross).unwrap(),
            "\"gamma_cross\""
        );
        assert_eq!(
            serde_json::to_string(&EffectStripType::GaussianBlur).unwrap(),
            "\"gaussian_blur\""
        );
        assert_eq!(serde_json::to_string(&BlendMode::default()).unwrap(), "\"normal\"");
        assert_eq!(
            serde_json::to_string(&BlendMode::ColorDodge).unwrap(),
            "\"color_dodge\""
        );
        assert_eq!(
            serde_json::to_string(&StripModifierType::BrightnessContrast).unwrap(),
            "\"brightness_contrast\""
        );
        assert_eq!(serde_json::to_string(&StripFilter::Bicubic).unwrap(), "\"bicubic\"");
        assert_eq!(serde_json::to_string(&StripColorTag::Purple).unwrap(), "\"purple\"");
    }

    #[test]
    fn extended_clip_and_markers_round_trip_camelcase() {
        let json = r##"{
            "version": "1.0.0",
            "id": "proj-vse",
            "name": "VSE",
            "rootDir": "/tmp/vse",
            "width": 1920,
            "height": 1080,
            "fps": 30,
            "tracks": [
                {
                    "id": "t-ch",
                    "kind": "channel",
                    "name": "Channel 1",
                    "muted": false,
                    "hidden": false,
                    "locked": false,
                    "order": 0,
                    "channel": 5
                }
            ],
            "clips": [
                {
                    "id": "c-1",
                    "trackId": "t-ch",
                    "kind": "channel",
                    "name": "Title FX",
                    "timelineStart": 1.0,
                    "duration": 3.0,
                    "sourceIn": 0.0,
                    "transform": { "x": 0, "y": 0, "scale": 1, "rotation": 0, "opacity": 0.8 },
                    "volume": 1.0,
                    "stripType": "text",
                    "blendMode": "soft_light",
                    "locked": true,
                    "colorTag": "blue",
                    "effect": {
                        "type": "wipe",
                        "angle": 45.0,
                        "transition": "clock",
                        "blur": 12.0,
                        "input1": "a",
                        "input2": "b"
                    },
                    "text": {
                        "text": "Hello",
                        "size": 72,
                        "color": "#FFFFFF",
                        "align": "center",
                        "valign": "middle",
                        "wrapWidth": 800,
                        "outline": { "width": 2, "color": "#000000" },
                        "shadow": { "dx": 2, "dy": 2, "blur": 4, "color": "rgba(0,0,0,0.5)" }
                    },
                    "modifiers": [
                        { "id": "m-1", "type": "brightness_contrast", "enabled": true, "brightness": 0.2, "contrast": 15 },
                        { "id": "m-2", "type": "blur", "enabled": false, "blur": 6 }
                    ],
                    "filter": "bicubic",
                    "flipX": true,
                    "flipY": false,
                    "crop": { "left": 10, "right": 10, "top": 0, "bottom": 0 },
                    "saturation": 1.2,
                    "multiply": 0.9
                }
            ],
            "templates": [],
            "markers": [
                { "id": "mk-1", "name": "Beat 1", "time": 2.5, "color": "#FFAA00" }
            ],
            "createdAt": "2026-12-19T00:00:00Z",
            "updatedAt": "2026-12-19T00:00:00Z"
        }"##;

        let manifest: ProjectManifest = serde_json::from_str(json).unwrap();
        let clip = &manifest.clips[0];
        assert_eq!(clip.strip_type, Some(StripType::Text));
        assert_eq!(clip.blend_mode, Some(BlendMode::SoftLight));
        assert_eq!(clip.color_tag, Some(StripColorTag::Blue));
        assert_eq!(clip.flip_x, Some(true));
        assert_eq!(clip.effect.as_ref().unwrap().effect_type, EffectStripType::Wipe);
        assert_eq!(clip.effect.as_ref().unwrap().transition, Some(WipeTransition::Clock));
        assert_eq!(clip.text.as_ref().unwrap().wrap_width, Some(800.0));
        assert_eq!(clip.modifiers.as_ref().unwrap().len(), 2);
        assert_eq!(clip.crop.as_ref().unwrap().left, 10.0);
        assert_eq!(manifest.markers.as_ref().unwrap().len(), 1);

        let value = serde_json::to_value(&manifest).unwrap();
        assert_eq!(value["clips"][0]["stripType"], "text");
        assert_eq!(value["clips"][0]["blendMode"], "soft_light");
        assert_eq!(value["clips"][0]["colorTag"], "blue");
        assert_eq!(value["clips"][0]["flipX"], true);
        assert_eq!(value["clips"][0]["text"]["wrapWidth"], 800.0);
        assert_eq!(value["clips"][0]["effect"]["type"], "wipe");
        assert_eq!(value["clips"][0]["modifiers"][0]["type"], "brightness_contrast");

        let round_tripped: ProjectManifest = serde_json::from_value(value).unwrap();
        assert_eq!(manifest, round_tripped);
    }

    #[test]
    fn legacy_manifest_deserializes_and_derives_channels_and_strip_types() {
        let legacy_json = r#"{
            "version": "1.0.0",
            "id": "legacy-1",
            "name": "Legacy",
            "rootDir": "/tmp/legacy",
            "width": 1920,
            "height": 1080,
            "fps": 30,
            "tracks": [
                { "id": "t-motion", "kind": "motion_gfx", "name": "Motion GFX", "order": 0 },
                { "id": "t-bcut", "kind": "b_cut", "name": "B-Cut", "order": 1 },
                { "id": "t-acut", "kind": "a_cut", "name": "A-Cut", "order": 2 },
                { "id": "t-voice", "kind": "voice", "name": "Voice", "order": 3 }
            ],
            "clips": [
                { "id": "c-m", "trackId": "t-motion", "kind": "motion_gfx", "name": "M", "timelineStart": 0, "duration": 2 },
                { "id": "c-i", "trackId": "t-bcut", "kind": "b_cut", "name": "I", "timelineStart": 0, "duration": 2, "sourcePath": "assets/b-cut/photo.PNG" },
                { "id": "c-v", "trackId": "t-acut", "kind": "a_cut", "name": "V", "timelineStart": 0, "duration": 2, "sourcePath": "assets/a-cut/clip.mp4" },
                { "id": "c-a", "trackId": "t-voice", "kind": "voice", "name": "A", "timelineStart": 0, "duration": 2 }
            ],
            "templates": []
        }"#;

        let mut manifest: ProjectManifest = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(channel_of_track(&manifest.tracks[0], &manifest.tracks), 4);
        assert_eq!(channel_of_track(&manifest.tracks[1], &manifest.tracks), 3);
        assert_eq!(channel_of_track(&manifest.tracks[2], &manifest.tracks), 2);
        assert_eq!(channel_of_track(&manifest.tracks[3], &manifest.tracks), 1);

        normalize_manifest(&mut manifest);

        assert_eq!(manifest.tracks[0].channel, Some(4));
        assert_eq!(manifest.tracks[1].channel, Some(3));
        assert_eq!(manifest.tracks[2].channel, Some(2));
        assert_eq!(manifest.tracks[3].channel, Some(1));

        assert_eq!(manifest.clips[0].strip_type, Some(StripType::Motion));
        assert_eq!(manifest.clips[1].strip_type, Some(StripType::Image));
        assert_eq!(manifest.clips[2].strip_type, Some(StripType::Movie));
        assert_eq!(manifest.clips[3].strip_type, Some(StripType::Sound));

        assert!(manifest.clips[0].blend_mode.is_none());
        assert!(manifest.clips[0].modifiers.is_none());
        assert!(manifest.markers.is_none());

        // Idempotent
        let once = manifest.clone();
        normalize_manifest(&mut manifest);
        assert_eq!(manifest, once);
    }

    #[test]
    fn tolerant_parsing_drops_unknown_enums_and_normalize_clamps_values() {
        let json = r##"{
            "version": "1.0.0",
            "id": "tol-1",
            "name": "Tolerant",
            "rootDir": "/tmp/tol",
            "width": 1920,
            "height": 1080,
            "fps": 30,
            "tracks": [
                { "id": "t-1", "kind": "a_cut", "name": "A", "order": 0, "channel": 2 },
                { "id": "t-2", "kind": "b_cut", "name": "B", "order": 1, "channel": 2 },
                { "id": "t-3", "kind": "channel", "name": "C", "order": 2, "channel": 0 }
            ],
            "clips": [
                {
                    "id": "c-1",
                    "trackId": "t-1",
                    "kind": "a_cut",
                    "name": "Bad enums",
                    "timelineStart": 0,
                    "duration": -5,
                    "transform": { "x": 0, "y": 0, "scale": 0, "rotation": 0, "opacity": 2.5 },
                    "stripType": "multicam",
                    "blendMode": "linear_burn",
                    "filter": "lanczos",
                    "colorTag": "magenta",
                    "effect": { "type": "unknown_fx", "blur": 200 },
                    "text": { "text": "Hi", "size": 32, "color": "#FFF", "align": "justify", "valign": "baseline" },
                    "modifiers": [
                        { "id": "m-bad", "type": "equalizer", "enabled": true },
                        { "id": "m-ok", "type": "brightness_contrast", "enabled": true, "brightness": 5, "contrast": -200 },
                        { "id": "m-blur", "type": "blur", "enabled": true, "blur": 999 }
                    ],
                    "saturation": -3,
                    "multiply": -1
                }
            ],
            "markers": [
                { "id": "mk-late", "name": "Late", "time": 5.0 },
                { "id": "mk-neg", "name": "Neg", "time": -2.0 },
                { "id": "mk-early", "name": "Early", "time": 1.0 }
            ]
        }"##;

        let mut manifest: ProjectManifest = serde_json::from_str(json).unwrap();
        let clip = &manifest.clips[0];
        assert!(clip.strip_type.is_none());
        assert!(clip.blend_mode.is_none());
        assert!(clip.filter.is_none());
        assert!(clip.color_tag.is_none());
        assert!(clip.effect.is_none());
        assert_eq!(clip.text.as_ref().unwrap().align, TextAlign::Left);
        assert!(clip.text.as_ref().unwrap().valign.is_none());
        assert_eq!(clip.modifiers.as_ref().unwrap().len(), 2);

        normalize_manifest(&mut manifest);

        // Unique positive channels
        let channels: Vec<i32> = manifest.tracks.iter().map(|t| t.channel.unwrap()).collect();
        assert_eq!(channels, vec![2, 3, 1]);

        let clip = &manifest.clips[0];
        assert_eq!(clip.strip_type, Some(StripType::Movie));
        assert!(clip.duration > 0.0);
        assert!(clip.transform.scale > 0.0);
        assert_eq!(clip.transform.opacity, 1.0);
        assert_eq!(clip.saturation, Some(0.0));
        assert_eq!(clip.multiply, Some(0.0));
        assert_eq!(clip.modifiers.as_ref().unwrap()[0].brightness, Some(1.0));
        assert_eq!(clip.modifiers.as_ref().unwrap()[0].contrast, Some(-100.0));
        assert_eq!(clip.modifiers.as_ref().unwrap()[1].blur, Some(100.0));

        let marker_times: Vec<f64> = manifest
            .markers
            .as_ref()
            .unwrap()
            .iter()
            .map(|m| m.time)
            .collect();
        assert_eq!(marker_times, vec![0.0, 1.0, 5.0]);
    }

    #[test]
    fn wave_a_blender_vse_fields_round_trip_and_normalize() {
        let json = r##"{
            "version": "1.0.0",
            "id": "proj-vse-full",
            "name": "Full VSE",
            "rootDir": "/tmp/vse-full",
            "width": 1920,
            "height": 1080,
            "fps": 24,
            "startFrame": 1,
            "endFrame": 250,
            "previewRange": { "enabled": true, "start": 1.0, "end": 5.0 },
            "colorManagement": { "viewTransform": "agx", "exposure": 0.5, "gamma": 1.1 },
            "tracks": [
                { "id": "t-1", "kind": "channel", "name": "Channel 1", "order": 0, "channel": 1 }
            ],
            "clips": [
                {
                    "id": "meta-1",
                    "trackId": "t-1",
                    "kind": "channel",
                    "name": "Meta Group",
                    "timelineStart": 0.0,
                    "duration": 4.0,
                    "sourceIn": 0.0,
                    "transform": {
                        "x": 10, "y": -5, "scale": 1.0,
                        "scaleX": 1.5, "scaleY": 0.75,
                        "rotation": 0, "opacity": 1.0,
                        "originX": 0.5, "originY": 0.5
                    },
                    "volume": 1.0,
                    "stripType": "meta",
                    "colorTag": "teal",
                    "connectedGroupId": "grp-1",
                    "reverseFrames": true,
                    "pan": -0.5,
                    "showWaveform": true,
                    "soundOffset": 0.02,
                    "holdStart": 0.5,
                    "holdEnd": 0.25,
                    "colorWidth": 640,
                    "colorHeight": 360,
                    "multiplyAlpha": true,
                    "strobe": 2.0,
                    "text": {
                        "text": "Styled",
                        "size": 48,
                        "color": "#FFFFFF",
                        "align": "center",
                        "fontFamily": "Inter",
                        "bold": true,
                        "italic": false,
                        "boxEnabled": true,
                        "boxColor": "#00000080",
                        "boxMargin": 12.0
                    },
                    "modifiers": [
                        {
                            "id": "cb-1",
                            "type": "color_balance",
                            "enabled": true,
                            "name": "Grade",
                            "maskInfluence": 0.8,
                            "lift": [1.0, 1.0, 1.0],
                            "gamma": [1.0, 1.0, 1.0],
                            "gain": [1.1, 1.0, 0.9]
                        },
                        {
                            "id": "eq-1",
                            "type": "sound_eq",
                            "enabled": true,
                            "eqBands": [0.0, 2.0, -1.5]
                        }
                    ],
                    "metaClips": [
                        {
                            "id": "inner-1",
                            "trackId": "t-1",
                            "kind": "channel",
                            "name": "Inner",
                            "timelineStart": 0.0,
                            "duration": 2.0,
                            "colorTag": "pink"
                        }
                    ]
                }
            ],
            "templates": []
        }"##;

        let mut manifest: ProjectManifest = serde_json::from_str(json).unwrap();
        normalize_manifest(&mut manifest);

        assert_eq!(manifest.start_frame, Some(1));
        assert_eq!(manifest.end_frame, Some(250));
        assert_eq!(manifest.preview_range.as_ref().unwrap().end, 5.0);
        assert_eq!(
            manifest.color_management.as_ref().unwrap().view_transform,
            ColorViewTransform::Agx
        );

        let clip = &manifest.clips[0];
        assert_eq!(clip.strip_type, Some(StripType::Meta));
        assert_eq!(clip.color_tag, Some(StripColorTag::Teal));
        assert_eq!(clip.transform.scale_x, Some(1.5));
        assert_eq!(clip.reverse_frames, Some(true));
        assert_eq!(clip.connected_group_id.as_deref(), Some("grp-1"));
        assert_eq!(clip.text.as_ref().unwrap().box_enabled, Some(true));
        assert_eq!(clip.modifiers.as_ref().unwrap().len(), 2);
        assert_eq!(
            clip.modifiers.as_ref().unwrap()[0].modifier_type,
            StripModifierType::ColorBalance
        );
        assert_eq!(
            clip.meta_clips.as_ref().unwrap()[0].color_tag,
            Some(StripColorTag::Pink)
        );

        let serialized = serde_json::to_string(&manifest).unwrap();
        let round_tripped: ProjectManifest = serde_json::from_str(&serialized).unwrap();
        assert_eq!(manifest, round_tripped);
    }

    #[test]
    fn template_meta_new_optional_fields_are_backward_compatible() {
        let legacy: TemplateMeta = serde_json::from_str(
            r#"{
                "id": "legacy-card",
                "name": "Legacy Card",
                "description": "Template without new metadata",
                "category": "Titles",
                "defaultDuration": 3,
                "propSchema": [],
                "tags": ["legacy"]
            }"#,
        )
        .unwrap();
        assert!(legacy.aspect_ratios.is_none());
        assert!(legacy.preview_thumbnail.is_none());

        let legacy_value = serde_json::to_value(&legacy).unwrap();
        assert!(legacy_value.get("aspectRatios").is_none());
        assert!(legacy_value.get("previewThumbnail").is_none());

        let rich = TemplateMeta {
            id: "vertical-lower-third".to_string(),
            name: "Vertical Lower Third".to_string(),
            description: "Lower third tuned for vertical video".to_string(),
            category: Some("Lower Thirds".to_string()),
            default_duration: 3.5,
            module_path: Some("motion/vertical-lower-third.ts".to_string()),
            source: None,
            prop_schema: Vec::new(),
            tags: Some(vec!["lower-third".to_string(), "vertical".to_string()]),
            aspect_ratios: Some(vec!["9:16".to_string(), "4:5".to_string()]),
            preview_thumbnail: Some("templates/vertical-lower-third.jpg".to_string()),
        };
        let value = serde_json::to_value(&rich).unwrap();
        assert_eq!(value["aspectRatios"][1], "4:5");
        assert_eq!(
            value["previewThumbnail"],
            "templates/vertical-lower-third.jpg"
        );
        let round_tripped: TemplateMeta = serde_json::from_value(value).unwrap();
        assert_eq!(round_tripped, rich);
    }
}
