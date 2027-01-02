//! Static preference registry: stable ids, UI metadata, defaults, bounds,
//! search keywords, capability gating, and value validation.
//!
//! Every persisted preference is described exactly once here. UI code builds
//! its rows from [`PreferenceMeta`] and must skip entries whose
//! [`PreferenceMeta::implemented`] flag is `false`, so no control is ever
//! rendered before its runtime hook exists.

use serde_json::Value;
use std::fmt;

// ---------------------------------------------------------------------------
// Values
// ---------------------------------------------------------------------------

/// A validated preference value. Colors, choices, font families, and paths
/// are stored as normalized [`PreferenceValue::Text`].
#[derive(Debug, Clone, PartialEq)]
pub enum PreferenceValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
}

impl PreferenceValue {
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Self::Int(i) => Some(*i),
            _ => None,
        }
    }

    /// Numeric view; integers widen to `f64`.
    pub fn as_float(&self) -> Option<f64> {
        match self {
            Self::Float(f) => Some(*f),
            Self::Int(i) => Some(*i as f64),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(s) => Some(s),
            _ => None,
        }
    }

    pub fn to_json(&self) -> Value {
        match self {
            Self::Bool(b) => Value::Bool(*b),
            Self::Int(i) => Value::from(*i),
            Self::Float(f) => serde_json::Number::from_f64(*f)
                .map(Value::Number)
                .unwrap_or(Value::Null),
            Self::Text(s) => Value::String(s.clone()),
        }
    }

    /// Lossless-enough conversion from JSON. Returns `None` for null,
    /// arrays, and objects, which no preference accepts.
    pub fn from_json(value: &Value) -> Option<Self> {
        match value {
            Value::Bool(b) => Some(Self::Bool(*b)),
            Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    Some(Self::Int(i))
                } else if n.as_u64().is_some() {
                    Some(Self::Int(i64::MAX))
                } else {
                    n.as_f64().map(Self::Float)
                }
            }
            Value::String(s) => Some(Self::Text(s.clone())),
            _ => None,
        }
    }
}

impl From<bool> for PreferenceValue {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}
impl From<i64> for PreferenceValue {
    fn from(v: i64) -> Self {
        Self::Int(v)
    }
}
impl From<i32> for PreferenceValue {
    fn from(v: i32) -> Self {
        Self::Int(v as i64)
    }
}
impl From<f64> for PreferenceValue {
    fn from(v: f64) -> Self {
        Self::Float(v)
    }
}
impl From<&str> for PreferenceValue {
    fn from(v: &str) -> Self {
        Self::Text(v.to_string())
    }
}
impl From<String> for PreferenceValue {
    fn from(v: String) -> Self {
        Self::Text(v)
    }
}

/// `const`-friendly default value stored in the static registry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PreferenceDefault {
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(&'static str),
}

impl PreferenceDefault {
    pub fn to_value(self) -> PreferenceValue {
        match self {
            Self::Bool(b) => PreferenceValue::Bool(b),
            Self::Int(i) => PreferenceValue::Int(i),
            Self::Float(f) => PreferenceValue::Float(f),
            Self::Str(s) => PreferenceValue::Text(s.to_string()),
        }
    }
}

// ---------------------------------------------------------------------------
// Choice enums
// ---------------------------------------------------------------------------

/// One selectable option of a [`ControlKind::Choice`] preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChoiceOption {
    /// Stable persisted key (snake_case).
    pub key: &'static str,
    /// Human-readable label.
    pub label: &'static str,
}

/// Typed view over a choice preference's options.
pub trait ChoicePreference: Sized + Copy + Default + 'static {
    const OPTIONS: &'static [ChoiceOption];
    const ALL: &'static [Self];

    fn index(self) -> usize;

    fn key(self) -> &'static str {
        Self::OPTIONS[self.index()].key
    }

    fn label(self) -> &'static str {
        Self::OPTIONS[self.index()].label
    }

    fn from_key(key: &str) -> Option<Self> {
        let canonical = canonical_choice_key(key);
        Self::OPTIONS
            .iter()
            .position(|o| o.key == canonical)
            .map(|i| Self::ALL[i])
    }
}

macro_rules! choice_enum {
    (
        $(#[$meta:meta])*
        $name:ident, $options:ident, default = $default:ident {
            $($variant:ident => ($key:literal, $label:literal)),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name {
            $(
                #[doc = $label]
                $variant,
            )+
        }

        impl Default for $name {
            fn default() -> Self {
                Self::$default
            }
        }

        const $options: &[ChoiceOption] = &[
            $(ChoiceOption { key: $key, label: $label },)+
        ];

        impl ChoicePreference for $name {
            const OPTIONS: &'static [ChoiceOption] = $options;
            const ALL: &'static [Self] = &[$(Self::$variant,)+];

            fn index(self) -> usize {
                self as usize
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.label())
            }
        }
    };
}

choice_enum!(
    /// Window chrome preset.
    WindowStyle, WINDOW_STYLE_OPTIONS, default = Studio {
        Studio => ("studio", "Studio"),
        Compact => ("compact", "Compact"),
        Elevated => ("elevated", "Elevated"),
    }
);

choice_enum!(
    /// Light/dark palette selection.
    ColorScheme, COLOR_SCHEME_OPTIONS, default = Dark {
        Dark => ("dark", "Dark"),
        Light => ("light", "Light"),
        System => ("system", "Match System"),
    }
);

choice_enum!(
    /// Syntax highlighting palette for the AI Co-Editor live code preview.
    CodeTheme, CODE_THEME_OPTIONS, default = CatppuccinMocha {
        CatppuccinMocha => ("catppuccin_mocha", "Catppuccin Mocha"),
        CatppuccinLatte => ("catppuccin_latte", "Catppuccin Latte"),
        OneDark => ("one_dark", "One Dark"),
        Nord => ("nord", "Nord"),
        SolarizedDark => ("solarized_dark", "Solarized Dark"),
    }
);

choice_enum!(
    /// How the timeline scrolls to keep the playhead visible.
    PlayheadFollowMode, PLAYHEAD_FOLLOW_OPTIONS, default = Edge {
        Edge => ("edge", "Scroll at Edge"),
        Page => ("page", "Page by Page"),
        Center => ("center", "Keep Centered"),
        Off => ("off", "Off"),
    }
);

choice_enum!(
    /// GPU adapter power preference (applies on next launch).
    GpuPowerPreference, GPU_POWER_OPTIONS, default = HighPerformance {
        HighPerformance => ("high_performance", "High Performance"),
        Default => ("default", "System Default"),
        LowPower => ("low_power", "Power Saving"),
    }
);

fn canonical_choice_key(input: &str) -> String {
    input
        .trim()
        .chars()
        .map(|c| match c {
            '-' | ' ' => '_',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Categories, groups, controls
// ---------------------------------------------------------------------------

/// Top-level Settings rail entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PreferenceCategory {
    Appearance,
    General,
    Performance,
    Cache,
    Integrations,
    Trust,
}

impl PreferenceCategory {
    pub const ALL: [Self; 6] = [
        Self::Appearance,
        Self::General,
        Self::Performance,
        Self::Cache,
        Self::Integrations,
        Self::Trust,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Appearance => "appearance",
            Self::General => "general",
            Self::Performance => "performance",
            Self::Cache => "cache",
            Self::Integrations => "integrations",
            Self::Trust => "trust",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::General => "General",
            Self::Performance => "Performance",
            Self::Cache => "Cache",
            Self::Integrations => "Integrations",
            Self::Trust => "Trust",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        let k = canonical_choice_key(key);
        Self::ALL.into_iter().find(|c| c.key() == k)
    }
}

/// Section within a category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PreferenceGroup {
    Interface,
    Captions,
    Text,
    Timeline,
    Preview,
    Studio,
    Updates,
    Gpu,
    Tools,
    AiBridge,
    Trust,
}

impl PreferenceGroup {
    pub const ALL: [Self; 11] = [
        Self::Interface,
        Self::Captions,
        Self::Text,
        Self::Timeline,
        Self::Preview,
        Self::Studio,
        Self::Updates,
        Self::Gpu,
        Self::Tools,
        Self::AiBridge,
        Self::Trust,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Interface => "Interface",
            Self::Captions => "Captions",
            Self::Text => "Text",
            Self::Timeline => "Timeline",
            Self::Preview => "Preview",
            Self::Studio => "Studio",
            Self::Updates => "Updates",
            Self::Gpu => "GPU",
            Self::Tools => "Tools",
            Self::AiBridge => "External AI Bridge",
            Self::Trust => "Project Trust",
        }
    }

    pub fn category(self) -> PreferenceCategory {
        match self {
            Self::Interface | Self::Captions | Self::Text | Self::Timeline | Self::Preview => {
                PreferenceCategory::Appearance
            }
            Self::Studio | Self::Updates => PreferenceCategory::General,
            Self::Gpu => PreferenceCategory::Performance,
            Self::Tools | Self::AiBridge => PreferenceCategory::Integrations,
            Self::Trust => PreferenceCategory::Trust,
        }
    }
}

/// Maximum accepted length (in chars) of a font family name.
pub const MAX_FONT_FAMILY_LEN: usize = 128;
/// Maximum accepted length (in chars) of a filesystem path preference.
pub const MAX_PATH_LEN: usize = 4096;

/// How a preference is edited and validated.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ControlKind {
    Toggle,
    Integer {
        min: i64,
        max: i64,
        step: i64,
    },
    Decimal {
        min: f64,
        max: f64,
        step: f64,
    },
    /// Hex color. With `alpha`, values normalize to `#rrggbbaa`; otherwise `#rrggbb`.
    Color {
        alpha: bool,
    },
    Choice {
        options: &'static [ChoiceOption],
    },
    Text {
        max_len: usize,
    },
    FontFamily,
    /// Filesystem path; blank means "auto-detect".
    Path,
}

impl ControlKind {
    /// Short description of the accepted input, for error messages.
    pub fn expected(&self) -> &'static str {
        match self {
            Self::Toggle => "a boolean",
            Self::Integer { .. } => "a whole number",
            Self::Decimal { .. } => "a number",
            Self::Color { alpha: true } => "a #RRGGBB or #RRGGBBAA hex color",
            Self::Color { alpha: false } => "a #RRGGBB hex color",
            Self::Choice { .. } => "one of the listed options",
            Self::Text { .. } => "text",
            Self::FontFamily => "a font family name",
            Self::Path => "a file path",
        }
    }
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ValidationError {
    #[error("`{key}` expects {expected}")]
    WrongType {
        key: &'static str,
        expected: &'static str,
    },
    #[error("`{key}` must be a finite number")]
    NotFinite { key: &'static str },
    #[error("`{key}`: `{input}` is not a number")]
    ParseNumber { key: &'static str, input: String },
    #[error("`{key}`: `{input}` is not {expected}")]
    InvalidColor {
        key: &'static str,
        input: String,
        expected: &'static str,
    },
    #[error("`{key}`: `{input}` is not one of: {options}")]
    UnknownChoice {
        key: &'static str,
        input: String,
        options: String,
    },
    #[error("`{key}` cannot be empty")]
    Empty { key: &'static str },
    #[error("`{key}` is longer than {max} characters")]
    TooLong { key: &'static str, max: usize },
}

/// Result of validating a candidate value.
#[derive(Debug, Clone, PartialEq)]
pub struct Normalized {
    /// Canonical value to store.
    pub value: PreferenceValue,
    /// `true` when the input was clamped/truncated to fit the bounds.
    pub clamped: bool,
}

impl Normalized {
    fn exact(value: PreferenceValue) -> Self {
        Self {
            value,
            clamped: false,
        }
    }
}

/// Parse `#rgb`, `#rgba`, `#rrggbb`, or `#rrggbbaa` (leading `#` optional)
/// into RGBA bytes. Missing alpha is opaque.
pub fn parse_hex_color(input: &str) -> Option<[u8; 4]> {
    let hex = input.trim();
    let hex = hex.strip_prefix('#').unwrap_or(hex);
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let nibble = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let b = hex.as_bytes();
    let short = |i: usize| nibble(b[i]).map(|n| n * 17);
    let pair = |i: usize| Some(nibble(b[i])? * 16 + nibble(b[i + 1])?);
    match b.len() {
        3 => Some([short(0)?, short(1)?, short(2)?, 255]),
        4 => Some([short(0)?, short(1)?, short(2)?, short(3)?]),
        6 => Some([pair(0)?, pair(2)?, pair(4)?, 255]),
        8 => Some([pair(0)?, pair(2)?, pair(4)?, pair(6)?]),
        _ => None,
    }
}

fn strip_control_chars(input: &str) -> String {
    input.chars().filter(|c| !c.is_control()).collect()
}

/// Tokenized, case-insensitive search: every whitespace-separated word of
/// `query` must appear as a substring of at least one of `fields`.
/// An empty/blank query matches everything.
pub fn matches_words(query: &str, fields: &[&str]) -> bool {
    let haystack: Vec<String> = fields.iter().map(|f| f.to_lowercase()).collect();
    query
        .split_whitespace()
        .map(str::to_lowercase)
        .all(|word| haystack.iter().any(|field| field.contains(&word)))
}

// ---------------------------------------------------------------------------
// Metadata
// ---------------------------------------------------------------------------

/// Static description of one preference.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreferenceMeta {
    pub id: PreferenceId,
    /// Stable persisted key.
    pub key: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub group: PreferenceGroup,
    pub control: ControlKind,
    pub default: PreferenceDefault,
    /// Extra search terms beyond label/description/group/category.
    pub keywords: &'static [&'static str],
    /// `true` once a real runtime hook consumes this preference. UI must not
    /// render rows for unimplemented preferences.
    pub implemented: bool,
    /// Change only takes effect after restarting Anakot.
    pub requires_restart: bool,
}

impl PreferenceMeta {
    pub fn category(&self) -> PreferenceCategory {
        self.group.category()
    }

    pub fn default_value(&self) -> PreferenceValue {
        self.default.to_value()
    }

    /// Search across category, group, label, description, key, and keywords.
    pub fn matches_query(&self, query: &str) -> bool {
        let mut fields = vec![
            self.category().label(),
            self.group.label(),
            self.label,
            self.description,
            self.key,
        ];
        fields.extend_from_slice(self.keywords);
        if let ControlKind::Choice { options } = self.control {
            fields.extend(options.iter().map(|o| o.label));
        }
        matches_words(query, &fields)
    }

    /// Validate and normalize a typed candidate value (clamping numbers,
    /// canonicalizing colors/choices, sanitizing text).
    pub fn validate(&self, value: &PreferenceValue) -> Result<Normalized, ValidationError> {
        let key = self.key;
        let wrong_type = || ValidationError::WrongType {
            key,
            expected: self.control.expected(),
        };
        match self.control {
            ControlKind::Toggle => value
                .as_bool()
                .map(|b| Normalized::exact(PreferenceValue::Bool(b)))
                .ok_or_else(wrong_type),
            ControlKind::Integer { min, max, .. } => {
                let raw = match value {
                    PreferenceValue::Int(i) => *i,
                    PreferenceValue::Float(f) if f.is_finite() => f.round() as i64,
                    PreferenceValue::Float(_) => return Err(ValidationError::NotFinite { key }),
                    _ => return Err(wrong_type()),
                };
                let clamped = raw.clamp(min, max);
                Ok(Normalized {
                    value: PreferenceValue::Int(clamped),
                    clamped: clamped != raw,
                })
            }
            ControlKind::Decimal { min, max, .. } => {
                let raw = match value {
                    PreferenceValue::Float(f) => *f,
                    PreferenceValue::Int(i) => *i as f64,
                    _ => return Err(wrong_type()),
                };
                if !raw.is_finite() {
                    return Err(ValidationError::NotFinite { key });
                }
                let clamped = raw.clamp(min, max);
                Ok(Normalized {
                    value: PreferenceValue::Float(clamped),
                    clamped: clamped != raw,
                })
            }
            ControlKind::Color { alpha } => {
                let text = value.as_text().ok_or_else(wrong_type)?;
                let invalid = || ValidationError::InvalidColor {
                    key,
                    input: text.to_string(),
                    expected: self.control.expected(),
                };
                let digits = text.trim().trim_start_matches('#').len();
                let has_alpha_digits = digits == 4 || digits == 8;
                if has_alpha_digits && !alpha {
                    return Err(invalid());
                }
                let [r, g, b, a] = parse_hex_color(text).ok_or_else(invalid)?;
                let normalized = if alpha {
                    format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
                } else {
                    format!("#{r:02x}{g:02x}{b:02x}")
                };
                Ok(Normalized::exact(PreferenceValue::Text(normalized)))
            }
            ControlKind::Choice { options } => {
                let text = value.as_text().ok_or_else(wrong_type)?;
                let canonical = canonical_choice_key(text);
                options
                    .iter()
                    .find(|o| o.key == canonical)
                    .map(|o| Normalized::exact(PreferenceValue::Text(o.key.to_string())))
                    .ok_or_else(|| ValidationError::UnknownChoice {
                        key,
                        input: text.to_string(),
                        options: options.iter().map(|o| o.key).collect::<Vec<_>>().join(", "),
                    })
            }
            ControlKind::Text { max_len } => {
                let text = value.as_text().ok_or_else(wrong_type)?;
                let cleaned = strip_control_chars(text).trim().to_string();
                let count = cleaned.chars().count();
                if count > max_len {
                    let truncated: String = cleaned.chars().take(max_len).collect();
                    Ok(Normalized {
                        value: PreferenceValue::Text(truncated.trim_end().to_string()),
                        clamped: true,
                    })
                } else {
                    Ok(Normalized::exact(PreferenceValue::Text(cleaned)))
                }
            }
            ControlKind::FontFamily => {
                let text = value.as_text().ok_or_else(wrong_type)?;
                let cleaned = strip_control_chars(text)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                if cleaned.is_empty() {
                    return Err(ValidationError::Empty { key });
                }
                if cleaned.chars().count() > MAX_FONT_FAMILY_LEN {
                    return Err(ValidationError::TooLong {
                        key,
                        max: MAX_FONT_FAMILY_LEN,
                    });
                }
                Ok(Normalized::exact(PreferenceValue::Text(cleaned)))
            }
            ControlKind::Path => {
                let text = value.as_text().ok_or_else(wrong_type)?;
                let cleaned = strip_control_chars(text).trim().to_string();
                if cleaned.chars().count() > MAX_PATH_LEN {
                    return Err(ValidationError::TooLong {
                        key,
                        max: MAX_PATH_LEN,
                    });
                }
                Ok(Normalized::exact(PreferenceValue::Text(cleaned)))
            }
        }
    }

    /// Validate a raw JSON value (e.g. read from `settings.json`).
    pub fn validate_json(&self, value: &Value) -> Result<Normalized, ValidationError> {
        let typed = PreferenceValue::from_json(value).ok_or(ValidationError::WrongType {
            key: self.key,
            expected: self.control.expected(),
        })?;
        self.validate(&typed)
    }

    /// Parse free-form text typed into a settings control. Numeric inputs may
    /// carry a trailing unit (`px`, `%`, `s`).
    pub fn parse_input(&self, input: &str) -> Result<Normalized, ValidationError> {
        let trimmed = input.trim();
        match self.control {
            ControlKind::Toggle => match trimmed.to_ascii_lowercase().as_str() {
                "true" | "on" | "yes" | "1" => self.validate(&PreferenceValue::Bool(true)),
                "false" | "off" | "no" | "0" => self.validate(&PreferenceValue::Bool(false)),
                _ => Err(ValidationError::WrongType {
                    key: self.key,
                    expected: self.control.expected(),
                }),
            },
            ControlKind::Integer { .. } | ControlKind::Decimal { .. } => {
                let number = strip_unit(trimmed);
                let parse_err = || ValidationError::ParseNumber {
                    key: self.key,
                    input: input.to_string(),
                };
                let value = if let Ok(i) = number.parse::<i64>() {
                    PreferenceValue::Int(i)
                } else {
                    PreferenceValue::Float(number.parse::<f64>().map_err(|_| parse_err())?)
                };
                self.validate(&value)
            }
            _ => self.validate(&PreferenceValue::Text(input.to_string())),
        }
    }
}

fn strip_unit(input: &str) -> &str {
    let lower = input.to_ascii_lowercase();
    for unit in ["px", "%", "sec", "s"] {
        if lower.ends_with(unit) {
            return input[..input.len() - unit.len()].trim_end();
        }
    }
    input
}

// ---------------------------------------------------------------------------
// Registry
// ---------------------------------------------------------------------------

/// Stable identifier for every known preference. Discriminants index
/// [`REGISTRY`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PreferenceId {
    // Interface
    WindowStyle,
    ColorScheme,
    ThemeColor,
    // Captions & Text
    CaptionFontSize,
    CaptionBackgroundColor,
    TextFontFamily,
    CodeTheme,
    // Timeline
    DefaultVisualDurationSec,
    TimelineSnapRadiusPx,
    TimelineSelectionFollowsPlayhead,
    TimelineScrubStopsPlayback,
    TimelinePlayheadFollow,
    TimelineScrollSpeedPct,
    DefaultAudioCrossfadeSec,
    // Preview
    PreviewControlsVisible,
    TextSelectionColor,
    PreviewPaddingPx,
    PreviewShadowSizePx,
    // General / Studio (migrated from legacy `AppSettings`)
    ShowGuides,
    ShowRuler,
    MagnetSnap,
    FollowAi,
    AutoCheckUpdates,
    // Performance
    GpuPowerPreference,
    // Integrations
    FfmpegBinaryPath,
    McpEnabled,
    // Trust
    RequireProjectTrust,
}

impl PreferenceId {
    pub const COUNT: usize = REGISTRY.len();

    /// All ids in registry (display) order.
    pub fn all() -> impl Iterator<Item = PreferenceId> {
        REGISTRY.iter().map(|m| m.id)
    }

    pub fn meta(self) -> &'static PreferenceMeta {
        &REGISTRY[self as usize]
    }

    pub fn key(self) -> &'static str {
        self.meta().key
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_key(key: &str) -> Option<Self> {
        REGISTRY.iter().find(|m| m.key == key).map(|m| m.id)
    }
}

impl fmt::Display for PreferenceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key())
    }
}

/// Keys of the legacy flat v1 `AppSettings` file.
pub const LEGACY_V1_KEYS: [PreferenceId; 6] = [
    PreferenceId::AutoCheckUpdates,
    PreferenceId::ShowGuides,
    PreferenceId::ShowRuler,
    PreferenceId::MagnetSnap,
    PreferenceId::FollowAi,
    PreferenceId::McpEnabled,
];

/// Default accent: Catppuccin Mocha Mauve.
pub const DEFAULT_THEME_COLOR: &str = "#cba6f7";

// Positional builder keeps the static table compact; every column is required.
#[allow(clippy::too_many_arguments)]
const fn meta(
    id: PreferenceId,
    key: &'static str,
    label: &'static str,
    description: &'static str,
    group: PreferenceGroup,
    control: ControlKind,
    default: PreferenceDefault,
    keywords: &'static [&'static str],
) -> PreferenceMeta {
    PreferenceMeta {
        id,
        key,
        label,
        description,
        group,
        control,
        default,
        keywords,
        implemented: false,
        requires_restart: false,
    }
}

const fn implemented(mut m: PreferenceMeta) -> PreferenceMeta {
    m.implemented = true;
    m
}

const fn restart(mut m: PreferenceMeta) -> PreferenceMeta {
    m.requires_restart = true;
    m
}

use ControlKind as C;
use PreferenceDefault as D;
use PreferenceGroup as G;
use PreferenceId as P;

/// Every known preference, ordered by [`PreferenceId`] discriminant.
pub static REGISTRY: [PreferenceMeta; 27] = [
    // ---- Appearance › Interface ----
    implemented(meta(
        P::WindowStyle,
        "window_style",
        "Window Style",
        "Chrome density and depth of panels, cards, and controls.",
        G::Interface,
        C::Choice {
            options: WINDOW_STYLE_OPTIONS,
        },
        D::Str("studio"),
        &["chrome", "density", "compact", "elevated", "layout", "look"],
    )),
    implemented(meta(
        P::ColorScheme,
        "color_scheme",
        "Color Scheme",
        "Dark, light, or follow the operating system appearance.",
        G::Interface,
        C::Choice {
            options: COLOR_SCHEME_OPTIONS,
        },
        D::Str("dark"),
        &["theme", "dark mode", "light mode", "appearance", "system"],
    )),
    implemented(meta(
        P::ThemeColor,
        "theme_color",
        "Theme Color",
        "Accent color for highlights, selection, and primary buttons.",
        G::Interface,
        C::Color { alpha: false },
        D::Str(DEFAULT_THEME_COLOR),
        &["accent", "highlight", "brand", "mauve", "colour"],
    )),
    // ---- Appearance › Captions ----
    implemented(meta(
        P::CaptionFontSize,
        "caption_font_size",
        "Default Caption Size",
        "Font size used for newly added captions and text clips.",
        G::Captions,
        C::Integer {
            min: 8,
            max: 240,
            step: 1,
        },
        D::Int(48),
        &["subtitle", "font size", "text size", "points"],
    )),
    implemented(meta(
        P::CaptionBackgroundColor,
        "caption_background_color",
        "Caption Background",
        "Fill color behind newly added captions.",
        G::Captions,
        C::Color { alpha: true },
        D::Str("#11111bcc"),
        &["subtitle", "box", "fill", "backdrop", "colour"],
    )),
    // ---- Appearance › Text ----
    implemented(meta(
        P::TextFontFamily,
        "text_font_family",
        "Default Font",
        "Font family used for newly added text and captions.",
        G::Text,
        C::FontFamily,
        D::Str("Sans-Serif"),
        &["typeface", "font family", "typography"],
    )),
    implemented(meta(
        P::CodeTheme,
        "code_theme",
        "Code Theme",
        "Syntax highlighting palette for the AI Co-Editor live code and manifest preview.",
        G::Text,
        C::Choice {
            options: CODE_THEME_OPTIONS,
        },
        D::Str("catppuccin_mocha"),
        &[
            "syntax",
            "highlight",
            "code",
            "manifest",
            "json",
            "theme",
            "mocha",
            "latte",
            "nord",
            "solarized",
            "one dark",
        ],
    )),
    // ---- Appearance › Timeline ----
    implemented(meta(
        P::DefaultVisualDurationSec,
        "default_visual_duration_sec",
        "Default Clip Duration",
        "Length in seconds of newly added text, shape, paint, and image clips.",
        G::Timeline,
        C::Decimal {
            min: 0.1,
            max: 60.0,
            step: 0.1,
        },
        D::Float(5.0),
        &["length", "seconds", "still", "image duration"],
    )),
    implemented(meta(
        P::TimelineSnapRadiusPx,
        "timeline_snap_radius_px",
        "Snap Distance",
        "How close, in pixels, a clip edge must be before it snaps.",
        G::Timeline,
        C::Integer {
            min: 1,
            max: 50,
            step: 1,
        },
        D::Int(10),
        &["magnet", "snapping", "threshold", "radius"],
    )),
    implemented(meta(
        P::TimelineSelectionFollowsPlayhead,
        "timeline_selection_follows_playhead",
        "Selection Follows Playhead",
        "Select the topmost clip under the playhead while playing or scrubbing.",
        G::Timeline,
        C::Toggle,
        D::Bool(false),
        &["auto select", "active clip", "cursor"],
    )),
    implemented(meta(
        P::TimelineScrubStopsPlayback,
        "timeline_scrub_stops_playback",
        "Scrubbing Stops Playback",
        "Pause playback when you drag the playhead.",
        G::Timeline,
        C::Toggle,
        D::Bool(true),
        &["pause", "seek", "drag playhead"],
    )),
    implemented(meta(
        P::TimelinePlayheadFollow,
        "timeline_playhead_follow",
        "Playhead Follow",
        "How the timeline scrolls to keep the playhead in view during playback.",
        G::Timeline,
        C::Choice {
            options: PLAYHEAD_FOLLOW_OPTIONS,
        },
        D::Str("edge"),
        &["auto scroll", "follow", "center", "page"],
    )),
    implemented(meta(
        P::TimelineScrollSpeedPct,
        "timeline_scroll_speed_pct",
        "Scroll Speed",
        "Horizontal mouse-wheel scroll speed on the timeline, in percent.",
        G::Timeline,
        C::Integer {
            min: 25,
            max: 400,
            step: 5,
        },
        D::Int(100),
        &["wheel", "pan", "sensitivity"],
    )),
    implemented(meta(
        P::DefaultAudioCrossfadeSec,
        "default_audio_crossfade_sec",
        "Default Audio Crossfade",
        "Duration in seconds of new audio fade and crossfade transitions.",
        G::Timeline,
        C::Decimal {
            min: 0.0,
            max: 10.0,
            step: 0.1,
        },
        D::Float(0.5),
        &["fade", "transition", "intro", "outro", "sound"],
    )),
    // ---- Appearance › Preview ----
    implemented(meta(
        P::PreviewControlsVisible,
        "preview_controls_visible",
        "Show Preview Controls",
        "Display transport and overlay controls on the preview stage.",
        G::Preview,
        C::Toggle,
        D::Bool(true),
        &["transport", "player", "overlay", "chrome"],
    )),
    implemented(meta(
        P::TextSelectionColor,
        "text_selection_color",
        "Text Selection Color",
        "Highlight color behind selected text while editing.",
        G::Preview,
        C::Color { alpha: true },
        D::Str("#cba6f759"),
        &["highlight", "selection", "caret", "colour"],
    )),
    implemented(meta(
        P::PreviewPaddingPx,
        "preview_padding_px",
        "Preview Padding",
        "Space in pixels between the preview stage and its panel edges.",
        G::Preview,
        C::Integer {
            min: 0,
            max: 200,
            step: 1,
        },
        D::Int(16),
        &["margin", "spacing", "gutter", "canvas"],
    )),
    implemented(meta(
        P::PreviewShadowSizePx,
        "preview_shadow_size_px",
        "Preview Shadow",
        "Size in pixels of the drop shadow around the preview stage.",
        G::Preview,
        C::Integer {
            min: 0,
            max: 200,
            step: 1,
        },
        D::Int(14),
        &["drop shadow", "depth", "glow", "canvas"],
    )),
    // ---- General › Studio (legacy AppSettings) ----
    implemented(meta(
        P::ShowGuides,
        "show_guides",
        "Safe-Area Guides",
        "Show title-safe and action-safe guides on the preview stage.",
        G::Studio,
        C::Toggle,
        D::Bool(false),
        &["safe zone", "title safe", "action safe", "overlay"],
    )),
    implemented(meta(
        P::ShowRuler,
        "show_ruler",
        "Ruler",
        "Show the measurement ruler overlay on the preview stage.",
        G::Studio,
        C::Toggle,
        D::Bool(false),
        &["measure", "distance", "pixels"],
    )),
    implemented(meta(
        P::MagnetSnap,
        "magnet_snap",
        "Magnetic Snapping",
        "Snap clips to edges, markers, and the playhead on the timeline.",
        G::Studio,
        C::Toggle,
        D::Bool(true),
        &["magnet", "snap", "align"],
    )),
    implemented(meta(
        P::FollowAi,
        "follow_ai",
        "Follow AI Co-Editor",
        "Move the playhead along with the AI co-editor while it builds scenes.",
        G::Studio,
        C::Toggle,
        D::Bool(true),
        &["agent", "assistant", "co-editor", "playhead"],
    )),
    // ---- General › Updates ----
    implemented(meta(
        P::AutoCheckUpdates,
        "auto_check_updates",
        "Check for Updates on Launch",
        "Quietly look for a newer Anakot release when the app starts.",
        G::Updates,
        C::Toggle,
        D::Bool(true),
        &["update", "release", "version", "upgrade"],
    )),
    // ---- Performance › GPU ----
    implemented(restart(meta(
        P::GpuPowerPreference,
        "gpu_power_preference",
        "GPU Preference",
        "Which graphics adapter Anakot requests. Applies on next launch.",
        G::Gpu,
        C::Choice {
            options: GPU_POWER_OPTIONS,
        },
        D::Str("high_performance"),
        &[
            "graphics",
            "adapter",
            "battery",
            "discrete",
            "integrated",
            "power",
        ],
    ))),
    // ---- Integrations › Tools ----
    implemented(meta(
        P::FfmpegBinaryPath,
        "ffmpeg_binary_path",
        "FFmpeg Path",
        "Custom ffmpeg executable. Leave blank to auto-detect.",
        G::Tools,
        C::Path,
        D::Str(""),
        &["ffprobe", "binary", "executable", "codec", "tool"],
    )),
    // ---- Integrations › External AI Bridge ----
    implemented(meta(
        P::McpEnabled,
        "mcp_enabled",
        "MCP Live Bridge",
        "Let external AI apps connect to Anakot over the local MCP bridge.",
        G::AiBridge,
        C::Toggle,
        D::Bool(true),
        &["mcp", "ai", "agent", "claude", "bridge", "loopback"],
    )),
    // ---- Trust › Project Trust ----
    implemented(meta(
        P::RequireProjectTrust,
        "require_project_trust",
        "Require Project Trust",
        "Require folders to be trusted before the AI Co-Editor or MCP bridge can edit them.",
        G::Trust,
        C::Toggle,
        D::Bool(false),
        &[
            "trust",
            "security",
            "permission",
            "folder",
            "allowlist",
            "ai",
            "mcp",
            "protect",
        ],
    )),
];

/// Implemented preferences in a category, in display order.
pub fn visible_in_category(
    category: PreferenceCategory,
) -> impl Iterator<Item = &'static PreferenceMeta> {
    REGISTRY
        .iter()
        .filter(move |m| m.implemented && m.category() == category)
}

/// Implemented preferences matching a search query, in display order.
pub fn search(query: &str) -> impl Iterator<Item = &'static PreferenceMeta> + '_ {
    REGISTRY
        .iter()
        .filter(move |m| m.implemented && m.matches_query(query))
}
