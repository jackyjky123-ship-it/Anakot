//! Anakot Studio Theme Tokens — Catppuccin Mocha purple rebrand inspired by
//! the multicolor Anakot play-mark logo (deep navy base with mauve/lavender,
//! pink, peach, and sky accents).

/// Convert a `#RRGGBB` or `#RRGGBBAA` hex literal at compile time into normalized RGBA floats.
pub const fn hex(rgb: u32) -> [f32; 4] {
    let r = ((rgb >> 16) & 0xFF) as f32 / 255.0;
    let g = ((rgb >> 8) & 0xFF) as f32 / 255.0;
    let b = (rgb & 0xFF) as f32 / 255.0;
    [r, g, b, 1.0]
}

/// Convert `#RRGGBB` + alpha (`0.0..=1.0`) into normalized RGBA floats.
pub const fn hex_alpha(rgb: u32, alpha: f32) -> [f32; 4] {
    let r = ((rgb >> 16) & 0xFF) as f32 / 255.0;
    let g = ((rgb >> 8) & 0xFF) as f32 / 255.0;
    let b = (rgb & 0xFF) as f32 / 255.0;
    [r, g, b, alpha]
}

/// Linearly interpolate between two RGBA colors.
pub fn lerp_color(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        a[3] + (b[3] - a[3]) * t,
    ]
}

/// Return `color` with a modified alpha channel.
pub const fn with_alpha(color: [f32; 4], alpha: f32) -> [f32; 4] {
    [color[0], color[1], color[2], alpha]
}

// ---------------------------------------------------------------------------
// Surfaces (Catppuccin Mocha: crust / mantle / base / surface0-2)
// ---------------------------------------------------------------------------

/// Deepest canvas backdrop behind the preview stage and timeline lanes (`#11111b`, Mocha Crust).
pub const BG_CANVAS: [f32; 4] = hex(0x11111b);
/// Main window frame / header / tool-rail background (`#181825`, Mocha Mantle).
pub const BG_WINDOW: [f32; 4] = hex(0x181825);
/// Primary panel surface (Inspector, AI Co-Editor, Timeline header) (`#1e1e2e`, Mocha Base).
pub const BG_PANEL: [f32; 4] = hex(0x1e1e2e);
/// Subtle recessed surface for cards / chat transcript (`#181825`, Mocha Mantle).
pub const BG_CARD: [f32; 4] = hex(0x181825);
/// Elevated card / segmented bar track (`#313244`, Mocha Surface 0).
pub const BG_ELEVATED: [f32; 4] = hex(0x313244);
/// Pill inputs and idle control fills (`#313244`, Mocha Surface 0).
pub const BG_INPUT: [f32; 4] = hex(0x313244);
/// Hovered button / input fill (`#45475a`, Mocha Surface 1).
pub const BG_INPUT_HOVER: [f32; 4] = hex(0x45475a);
/// Active / selected tab or toolbar button fill (`#585b70`, Mocha Surface 2).
pub const BG_ACTIVE_CONTROL: [f32; 4] = hex(0x585b70);
/// Crisp structural panel borders (`#45475a`, Mocha Surface 1).
pub const BORDER: [f32; 4] = hex(0x45475a);
/// Hairline dividers and lane separators (`#313244`, Mocha Surface 0).
pub const BORDER_SUBTLE: [f32; 4] = hex(0x313244);
/// Mauve focus outline for inputs and active controls.
pub const BORDER_FOCUS: [f32; 4] = hex_alpha(0xcba6f7, 0.85);
/// Subtle hover fill for menu rows and collapsible section headers.
pub const BG_ROW_HOVER: [f32; 4] = hex_alpha(0x45475a, 0.65);
/// Popover / floating dropdown shadow.
pub const SHADOW_POPOVER: [f32; 4] = hex_alpha(0x000000, 0.58);
/// Splitter divider colors across idle, hover, and active-drag states.
pub const SPLITTER_IDLE: [f32; 4] = BORDER_SUBTLE;
pub const SPLITTER_HOVER: [f32; 4] = ACCENT_MAUVE;
pub const SPLITTER_DRAG: [f32; 4] = ACCENT_LAVENDER;

// ---------------------------------------------------------------------------
// Anakot Catppuccin Purple Brand Accents (sampled from the logo)
// ---------------------------------------------------------------------------

/// Signature Anakot mauve (`#cba6f7`) — playhead, AI badge, active accent.
pub const ACCENT_MAUVE: [f32; 4] = hex(0xcba6f7);
/// Luminous lavender (`#b4befe`) — hover, pulsing dot, Follow-AI ring.
pub const ACCENT_LAVENDER: [f32; 4] = hex(0xb4befe);
/// Logo pink (`#f5c2e7`) — warm glow and secondary highlight accents.
pub const ACCENT_PINK: [f32; 4] = hex(0xf5c2e7);
/// Logo peach (`#fab387`) — secondary warm accent.
pub const ACCENT_PEACH: [f32; 4] = hex(0xfab387);
/// Logo sky (`#89dceb`) — secondary cool accent.
pub const ACCENT_SKY: [f32; 4] = hex(0x89dceb);
/// Soft translucent mauve fill for pills & active badges.
pub const ACCENT_SOFT: [f32; 4] = hex_alpha(0xcba6f7, 0.22);
/// Subtle pink/lavender tint for AI-landed scene card & live pulse.
pub const ACCENT_GLOW: [f32; 4] = hex_alpha(0xf5c2e7, 0.34);

// ---------------------------------------------------------------------------
// Dark-Studio Track & Semantic Palette (Catppuccin Mocha accents)
// ---------------------------------------------------------------------------

/// Catppuccin Blue video & motion clips (`#89b4fa`).
pub const TRACK_VIDEO: [f32; 4] = hex(0x89b4fa);
pub const TRACK_VIDEO_FILL: [f32; 4] = hex(0x3f5f9e);
pub const TRACK_VIDEO_FILL_HOVER: [f32; 4] = hex(0x4d73bd);
pub const TRACK_VIDEO_BORDER: [f32; 4] = hex(0xb4befe);

/// Catppuccin Peach overlay / B-cut / warning accent (`#fab387`).
pub const TRACK_OVERLAY: [f32; 4] = hex(0xfab387);
pub const TRACK_OVERLAY_FILL: [f32; 4] = hex(0xa66c4d);
pub const TRACK_OVERLAY_FILL_HOVER: [f32; 4] = hex(0xbd7c59);
pub const TRACK_OVERLAY_BORDER: [f32; 4] = hex(0xfbc4a0);

/// Catppuccin Green audio tracks & waveforms (`#a6e3a1` / `#c6f0c2`).
pub const TRACK_AUDIO: [f32; 4] = hex(0xa6e3a1);
pub const TRACK_AUDIO_HIGH: [f32; 4] = hex(0xc6f0c2);
pub const TRACK_AUDIO_FILL: [f32; 4] = hex(0x3e6e4b);
pub const TRACK_AUDIO_FILL_HOVER: [f32; 4] = hex(0x4c845b);
pub const TRACK_AUDIO_BORDER: [f32; 4] = hex(0xa6e3a1);

/// Catppuccin Sky captions & markers (`#89dceb`).
pub const TRACK_CAPTION: [f32; 4] = hex(0x89dceb);
pub const TRACK_CAPTION_FILL: [f32; 4] = hex(0x2f6773);

/// After Effects / Shrimply-style warm golden subtitle/caption track (`S0`).
pub const TRACK_CAPTION_GOLD: [f32; 4] = hex(0xf5c242);
pub const TRACK_CAPTION_GOLD_FILL: [f32; 4] = hex(0xbb891d);
pub const TRACK_CAPTION_GOLD_HOVER: [f32; 4] = hex(0xd19c26);
pub const TRACK_CAPTION_GOLD_BORDER: [f32; 4] = hex(0xf9d56e);

/// After Effects-style crisp cobalt blue layer clips (Video / Image / Text / Shape).
pub const TRACK_AE_BLUE_FILL: [f32; 4] = hex(0x1f5bb8);
pub const TRACK_AE_BLUE_HOVER: [f32; 4] = hex(0x286cd4);
pub const TRACK_AE_BLUE_BORDER: [f32; 4] = hex(0x63a1f7);

/// Distinct violet-blue adjustment / effect layer clips.
pub const TRACK_EFFECT_FILL: [f32; 4] = hex(0x4b429c);
pub const TRACK_EFFECT_HOVER: [f32; 4] = hex(0x5d53b8);
pub const TRACK_EFFECT_BORDER: [f32; 4] = hex(0xa89cf7);

/// Status semantics.
pub const STATUS_OK: [f32; 4] = hex(0xa6e3a1);
pub const STATUS_WARN: [f32; 4] = hex(0xf9e2af);
pub const STATUS_ERR: [f32; 4] = hex(0xf38ba8);

// ---------------------------------------------------------------------------
// Typography
// ---------------------------------------------------------------------------

pub const TEXT_PRIMARY: [f32; 4] = hex(0xcdd6f4);
pub const TEXT_SECONDARY: [f32; 4] = hex(0xa6adc8);
pub const TEXT_MUTED: [f32; 4] = hex(0x7f849c);
/// Dark Mocha base text on bright mauve/lavender buttons for strong contrast.
pub const TEXT_ON_ACCENT: [f32; 4] = hex(0x1e1e2e);

// ---------------------------------------------------------------------------
// Geometry & Ergonomic Spacing (1080p breathing room)
// ---------------------------------------------------------------------------

pub const HEADER_HEIGHT: f32 = 40.0;
pub const PREVIEW_RAIL_WIDTH: f32 = 48.0;
pub const TRANSPORT_HEIGHT: f32 = 44.0;
pub const PREVIEW_TOOL_RAIL_WIDTH: f32 = 42.0;
pub const TIMELINE_TOOL_RAIL_WIDTH: f32 = 42.0;
pub const TIMELINE_ACTION_BAR_HEIGHT: f32 = 0.0;
pub const TIMELINE_HSCROLL_HEIGHT: f32 = 12.0;
pub const TRACK_HEADER_WIDTH: f32 = 166.0;
pub const RULER_HEIGHT: f32 = 24.0;
pub const STEREO_METER_WIDTH: f32 = 42.0;
pub const TRACK_ROW_HEIGHT: f32 = 40.0;
pub const TRACK_KEYFRAME_SUBROW_HEIGHT: f32 = 22.0;
pub const TRACK_ROW_GAP: f32 = 3.0;
/// Interactive hit-band thickness for split-pane resizers (logical px).
pub const SPLITTER_THICKNESS: f32 = 8.0;
/// Visible hairline divider thickness inside the splitter hit band.
pub const SPLITTER_LINE_THICKNESS: f32 = 1.0;
/// Highlighted divider thickness while hovering or dragging a splitter.
pub const SPLITTER_ACTIVE_THICKNESS: f32 = 2.0;

pub const RADIUS_CONTROL: f32 = 8.0;
pub const RADIUS_CLIP: f32 = 6.0;
pub const RADIUS_CARD: f32 = 10.0;
pub const RADIUS_PILL: f32 = 14.0;

// ---------------------------------------------------------------------------
// Runtime Theme Palette & Presets
// ---------------------------------------------------------------------------

use anakot_settings::{ColorScheme, WindowStyle};
use std::sync::{OnceLock, RwLock};

/// Curated accent swatch shown in Appearance › Interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeColorPreset {
    pub name: &'static str,
    pub hex: &'static str,
    pub rgb: [u8; 3],
}

/// 8 Catppuccin-harmonized brand accent presets (Mauve is default).
pub const THEME_COLOR_PRESETS: [ThemeColorPreset; 8] = [
    ThemeColorPreset { name: "Mauve", hex: "#cba6f7", rgb: [0xcb, 0xa6, 0xf7] },
    ThemeColorPreset { name: "Lavender", hex: "#b4befe", rgb: [0xb4, 0xbe, 0xfe] },
    ThemeColorPreset { name: "Pink", hex: "#f5c2e7", rgb: [0xf5, 0xc2, 0xe7] },
    ThemeColorPreset { name: "Peach", hex: "#fab387", rgb: [0xfa, 0xb3, 0x87] },
    ThemeColorPreset { name: "Sky", hex: "#89dceb", rgb: [0x89, 0xdc, 0xeb] },
    ThemeColorPreset { name: "Blue", hex: "#89b4fa", rgb: [0x89, 0xb4, 0xfa] },
    ThemeColorPreset { name: "Green", hex: "#a6e3a1", rgb: [0xa6, 0xe3, 0xa1] },
    ThemeColorPreset { name: "Rose", hex: "#f38ba8", rgb: [0xf3, 0x8b, 0xa8] },
];

/// Input specification controlling runtime theme generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeSpec {
    pub window_style: WindowStyle,
    pub color_scheme: ColorScheme,
    pub accent_rgb: [u8; 3],
    /// Text-selection highlight RGBA (default `#cba6f759`).
    pub text_selection_rgba: [u8; 4],
    /// Live OS theme hint (e.g. `winit::Window::theme()` / `ThemeChanged`).
    pub system_is_light: Option<bool>,
}

impl Default for ThemeSpec {
    fn default() -> Self {
        Self {
            window_style: WindowStyle::Studio,
            color_scheme: ColorScheme::Dark,
            accent_rgb: [0xcb, 0xa6, 0xf7],
            text_selection_rgba: [0xcb, 0xa6, 0xf7, 0x59],
            system_is_light: None,
        }
    }
}

/// Complete runtime color & chrome-metric palette read by widgets and panels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemePalette {
    pub is_light: bool,
    pub window_style: WindowStyle,
    // Surfaces
    pub bg_canvas: [f32; 4],
    pub bg_window: [f32; 4],
    pub bg_panel: [f32; 4],
    pub bg_card: [f32; 4],
    pub bg_popover: [f32; 4],
    pub bg_elevated: [f32; 4],
    pub bg_input: [f32; 4],
    pub bg_input_hover: [f32; 4],
    pub bg_active_control: [f32; 4],
    pub bg_row_hover: [f32; 4],
    pub bg_timeline_lane_even: [f32; 4],
    pub bg_timeline_lane_odd: [f32; 4],
    pub bg_timeline_track_hdr: [f32; 4],
    pub bg_timeline_track_hdr_hover: [f32; 4],
    pub bg_timeline_subrow: [f32; 4],
    // Borders / shadows / splitters
    pub border: [f32; 4],
    pub border_subtle: [f32; 4],
    pub border_focus: [f32; 4],
    pub scrim: [f32; 4],
    pub shadow_popover: [f32; 4],
    pub shadow_modal: [f32; 4],
    pub splitter_idle: [f32; 4],
    pub splitter_hover: [f32; 4],
    pub splitter_drag: [f32; 4],
    // Accents
    pub accent: [f32; 4],
    pub accent_hover: [f32; 4],
    pub accent_soft: [f32; 4],
    pub accent_glow: [f32; 4],
    pub accent_outline_fill: [f32; 4],
    pub accent_outline_fill_hover: [f32; 4],
    pub accent_outline_border: [f32; 4],
    pub text_selection_color: [f32; 4],
    // Status
    pub status_ok: [f32; 4],
    pub status_warn: [f32; 4],
    pub status_err: [f32; 4],
    // Text
    pub text_primary: [f32; 4],
    pub text_secondary: [f32; 4],
    pub text_muted: [f32; 4],
    pub text_on_accent: [f32; 4],
    // Chrome metrics
    pub radius_control: f32,
    pub radius_clip: f32,
    pub radius_card: f32,
    pub radius_pill: f32,
    pub border_width: f32,
    pub shadow_popover_blur: f32,
    pub shadow_modal_blur: f32,
    pub shadow_card_blur: f32,
}

fn srgb_channel_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG 2.1 relative luminance for an sRGB RGBA color.
pub fn relative_luminance(rgba: [f32; 4]) -> f32 {
    0.2126 * srgb_channel_to_linear(rgba[0])
        + 0.7152 * srgb_channel_to_linear(rgba[1])
        + 0.0722 * srgb_channel_to_linear(rgba[2])
}

/// WCAG 2.1 contrast ratio (`1.0..=21.0`) between two opaque sRGB colors.
pub fn contrast_ratio(a: [f32; 4], b: [f32; 4]) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Choose whichever of Mocha dark ink (`#1e1e2e`) or pure white (`#ffffff`)
/// gives stronger WCAG contrast against `bg`.
pub fn contrast_text_on(bg: [f32; 4]) -> [f32; 4] {
    let dark = hex(0x1e1e2e);
    let light = hex(0xffffff);
    if contrast_ratio(dark, bg) >= contrast_ratio(light, bg) {
        dark
    } else {
        light
    }
}

/// Pure OS color-scheme heuristic with safe fallback to Dark (`false`).
pub fn detect_system_is_light_with(
    env_lookup: impl Fn(&str) -> Option<String>,
    gtk_ini: Option<&str>,
) -> bool {
    if let Some(override_val) = env_lookup("ANAKOT_SYSTEM_THEME") {
        let lower = override_val.trim().to_ascii_lowercase();
        if lower == "light" {
            return true;
        }
        if lower == "dark" {
            return false;
        }
    }
    if let Some(gtk_theme) = env_lookup("GTK_THEME") {
        let lower = gtk_theme.trim().to_ascii_lowercase();
        if lower.contains("-dark") || lower.contains(":dark") {
            return false;
        }
        if lower.contains("light") {
            return true;
        }
    }
    if let Some(ini) = gtk_ini {
        for line in ini.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('#') || trimmed.starts_with(';') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                if k.trim().eq_ignore_ascii_case("gtk-application-prefer-dark-theme") {
                    let val = v.trim().to_ascii_lowercase();
                    if matches!(val.as_str(), "1" | "true" | "yes") {
                        return false;
                    }
                    if matches!(val.as_str(), "0" | "false" | "no") {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Non-blocking OS color-scheme probe (no subprocesses).
pub fn detect_system_is_light() -> bool {
    let gtk_ini = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
        .and_then(|cfg| {
            std::fs::read_to_string(cfg.join("gtk-3.0/settings.ini"))
                .ok()
                .or_else(|| std::fs::read_to_string(cfg.join("gtk-4.0/settings.ini")).ok())
        });
    detect_system_is_light_with(|k| std::env::var(k).ok(), gtk_ini.as_deref())
}

impl ThemePalette {
    /// Resolve a [`ThemeSpec`] into concrete RGBA tokens and chrome metrics.
    pub fn from_spec(spec: ThemeSpec) -> Self {
        let is_light = match spec.color_scheme {
            ColorScheme::Dark => false,
            ColorScheme::Light => true,
            ColorScheme::System => spec.system_is_light.unwrap_or_else(detect_system_is_light),
        };

        let accent = [
            spec.accent_rgb[0] as f32 / 255.0,
            spec.accent_rgb[1] as f32 / 255.0,
            spec.accent_rgb[2] as f32 / 255.0,
            1.0,
        ];
        let text_on_accent = contrast_text_on(accent);
        let accent_hover = if !is_light && spec.accent_rgb == [0xcb, 0xa6, 0xf7] {
            ACCENT_LAVENDER
        } else if is_light {
            lerp_color(accent, hex(0x1e1e2e), 0.14)
        } else {
            lerp_color(accent, hex(0xffffff), 0.16)
        };
        let border_focus_rgb = if is_light && relative_luminance(accent) > 0.55 {
            lerp_color(accent, hex(0x1e1e2e), 0.25)
        } else {
            accent
        };
        let border_focus = with_alpha(border_focus_rgb, 0.85);
        let accent_soft = with_alpha(accent, if is_light { 0.20 } else { 0.22 });
        let accent_glow = if !is_light && spec.accent_rgb == [0xcb, 0xa6, 0xf7] {
            ACCENT_GLOW
        } else {
            with_alpha(accent_hover, 0.30)
        };

        let (
            mut bg_canvas,
            bg_window,
            mut bg_panel,
            mut bg_card,
            bg_popover,
            mut bg_elevated,
            bg_input,
            bg_input_hover,
            bg_active_control,
            bg_row_hover,
            bg_timeline_lane_even,
            bg_timeline_lane_odd,
            bg_timeline_track_hdr,
            bg_timeline_track_hdr_hover,
            bg_timeline_subrow,
            mut border,
            border_subtle,
            scrim,
            shadow_popover,
            shadow_modal,
            accent_outline_fill,
            accent_outline_fill_hover,
            accent_outline_border,
            status_ok,
            status_warn,
            status_err,
            text_primary,
            text_secondary,
            text_muted,
        ) = if is_light {
            (
                hex(0xdce0e8), // Latte Crust (uniform light canvas surround)
                hex(0xe6e9ef), // Latte Mantle
                hex(0xeff1f5), // Latte Base
                hex(0xe6e9ef), // Latte Mantle
                hex(0xf7f8fb), // Elevated crisp popover
                hex(0xccd0da), // Latte Surface0
                hex(0xdce0e8), // Latte Crust
                hex(0xccd0da), // Latte Surface0
                hex(0xbcc0cc), // Latte Surface1
                hex_alpha(0xbcc0cc, 0.55),
                hex(0xdce0e8),
                hex(0xe6e9ef),
                hex(0xe6e9ef),
                hex(0xdce0e8),
                hex(0xd4d8e2),
                hex(0xacb0be), // Latte Surface2
                hex(0xccd0da), // Latte Surface0
                hex_alpha(0x11111b, 0.36),
                hex_alpha(0x4c4f69, 0.22),
                hex_alpha(0x4c4f69, 0.28),
                hex(0xccd0da),
                hex(0xbcc0cc),
                hex(0x9ca0b0),
                hex(0x40a02b),
                hex(0xdf8e1d),
                hex(0xd20f39),
                hex(0x4c4f69), // Latte Text
                hex(0x5c5f77), // Latte Subtext1
                hex(0x6c6f85), // Latte Subtext0
            )
        } else {
            (
                BG_CANVAS,
                BG_WINDOW,
                BG_PANEL,
                BG_CARD,
                hex(0x232433),
                BG_ELEVATED,
                BG_INPUT,
                BG_INPUT_HOVER,
                BG_ACTIVE_CONTROL,
                BG_ROW_HOVER,
                hex_alpha(0x11111b, 0.92),
                hex_alpha(0x181825, 0.85),
                hex(0x181825),
                hex(0x262738),
                hex_alpha(0x12121d, 0.95),
                BORDER,
                BORDER_SUBTLE,
                hex_alpha(0x000000, 0.58),
                SHADOW_POPOVER,
                hex_alpha(0x000000, 0.72),
                BG_ACTIVE_CONTROL,
                hex(0x62657c),
                hex(0x6c7086),
                STATUS_OK,
                STATUS_WARN,
                STATUS_ERR,
                TEXT_PRIMARY,
                TEXT_SECONDARY,
                TEXT_MUTED,
            )
        };

        let (radius_control, radius_clip, radius_card, radius_pill, shadow_popover_blur, shadow_modal_blur, shadow_card_blur) =
            match spec.window_style {
                WindowStyle::Studio => (
                    RADIUS_CONTROL,
                    RADIUS_CLIP,
                    RADIUS_CARD,
                    RADIUS_PILL,
                    12.0,
                    20.0,
                    0.0,
                ),
                WindowStyle::Compact => {
                    border = if is_light {
                        hex(0x9ca0b0)
                    } else {
                        hex(0x585b70)
                    };
                    (5.0, 4.0, 6.0, 10.0, 6.0, 12.0, 0.0)
                }
                WindowStyle::Elevated => {
                    if is_light {
                        bg_canvas = hex(0xd0d5df);
                        bg_panel = hex(0xf7f8fc);
                        bg_card = hex(0xffffff);
                        border = hex(0x9ca0b0);
                    } else {
                        bg_canvas = hex(0x0c0c14);
                        bg_panel = hex(0x232336);
                        bg_card = hex(0x1c1c2b);
                        bg_elevated = hex(0x383a50);
                    }
                    (9.0, 7.0, 12.0, 15.0, 18.0, 26.0, 22.0)
                }
            };

        Self {
            is_light,
            window_style: spec.window_style,
            bg_canvas,
            bg_window,
            bg_panel,
            bg_card,
            bg_popover,
            bg_elevated,
            bg_input,
            bg_input_hover,
            bg_active_control,
            bg_row_hover,
            bg_timeline_lane_even,
            bg_timeline_lane_odd,
            bg_timeline_track_hdr,
            bg_timeline_track_hdr_hover,
            bg_timeline_subrow,
            border,
            border_subtle,
            border_focus,
            scrim,
            shadow_popover,
            shadow_modal,
            splitter_idle: border_subtle,
            splitter_hover: accent,
            splitter_drag: accent_hover,
            accent,
            accent_hover,
            accent_soft,
            accent_glow,
            accent_outline_fill,
            accent_outline_fill_hover,
            accent_outline_border,
            text_selection_color: [
                spec.text_selection_rgba[0] as f32 / 255.0,
                spec.text_selection_rgba[1] as f32 / 255.0,
                spec.text_selection_rgba[2] as f32 / 255.0,
                spec.text_selection_rgba[3] as f32 / 255.0,
            ],
            status_ok,
            status_warn,
            status_err,
            text_primary,
            text_secondary,
            text_muted,
            text_on_accent,
            radius_control,
            radius_clip,
            radius_card,
            radius_pill,
            border_width: 1.0,
            shadow_popover_blur,
            shadow_modal_blur,
            shadow_card_blur,
        }
    }
}

fn theme_store() -> &'static RwLock<(ThemeSpec, ThemePalette)> {
    static STORE: OnceLock<RwLock<(ThemeSpec, ThemePalette)>> = OnceLock::new();
    STORE.get_or_init(|| {
        let spec = ThemeSpec::default();
        let palette = ThemePalette::from_spec(spec);
        RwLock::new((spec, palette))
    })
}

/// Read the currently active runtime [`ThemePalette`].
pub fn active_theme() -> ThemePalette {
    theme_store()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .1
}

/// Read the [`ThemeSpec`] that produced the active palette.
pub fn active_theme_spec() -> ThemeSpec {
    theme_store()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .0
}

/// Install a new runtime theme globally and return the resolved palette.
pub fn set_active_theme(spec: ThemeSpec) -> ThemePalette {
    let palette = ThemePalette::from_spec(spec);
    if let Ok(mut guard) = theme_store().write() {
        *guard = (spec, palette);
    }
    palette
}

/// Restore the default Catppuccin Mocha / Studio / Mauve theme.
pub fn reset_active_theme() -> ThemePalette {
    set_active_theme(ThemeSpec::default())
}

/// Clear color for the base `wgpu` render pass (`active_theme().bg_canvas`).
pub fn clear_color() -> wgpu::Color {
    let c = active_theme().bg_canvas;
    wgpu::Color {
        r: c[0] as f64,
        g: c[1] as f64,
        b: c[2] as f64,
        a: 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb_u8(color: [f32; 4]) -> [u8; 3] {
        [
            (color[0] * 255.0).round() as u8,
            (color[1] * 255.0).round() as u8,
            (color[2] * 255.0).round() as u8,
        ]
    }

    #[test]
    fn catppuccin_mocha_brand_palette_matches_logo() {
        assert_eq!(rgb_u8(BG_CANVAS), [0x11, 0x11, 0x1b]);
        assert_eq!(rgb_u8(BG_PANEL), [0x1e, 0x1e, 0x2e]);
        assert_eq!(rgb_u8(ACCENT_MAUVE), [0xcb, 0xa6, 0xf7]);
        assert_eq!(rgb_u8(ACCENT_LAVENDER), [0xb4, 0xbe, 0xfe]);
        assert_eq!(rgb_u8(ACCENT_PINK), [0xf5, 0xc2, 0xe7]);
        assert_eq!(rgb_u8(ACCENT_PEACH), [0xfa, 0xb3, 0x87]);
        assert_eq!(rgb_u8(ACCENT_SKY), [0x89, 0xdc, 0xeb]);
        assert_eq!(rgb_u8(TEXT_PRIMARY), [0xcd, 0xd6, 0xf4]);
    }

    #[test]
    fn accent_is_purple_not_crimson() {
        // Mauve has blue exceeding red and red exceeding green (purple family),
        // whereas the old crimson had red dominating blue.
        let mauve = rgb_u8(ACCENT_MAUVE);
        let lavender = rgb_u8(ACCENT_LAVENDER);
        assert!(mauve[2] > mauve[0]);
        assert!(lavender[2] > lavender[0]);
        assert!(mauve[1] > 127);
    }

    #[test]
    fn default_palette_matches_baseline_mocha_studio_tokens() {
        let p = ThemePalette::from_spec(ThemeSpec::default());
        assert!(!p.is_light);
        assert_eq!(p.window_style, WindowStyle::Studio);
        assert_eq!(p.bg_canvas, BG_CANVAS);
        assert_eq!(p.bg_window, BG_WINDOW);
        assert_eq!(p.bg_panel, BG_PANEL);
        assert_eq!(p.bg_card, BG_CARD);
        assert_eq!(p.bg_elevated, BG_ELEVATED);
        assert_eq!(p.bg_input, BG_INPUT);
        assert_eq!(p.bg_input_hover, BG_INPUT_HOVER);
        assert_eq!(p.bg_active_control, BG_ACTIVE_CONTROL);
        assert_eq!(p.border, BORDER);
        assert_eq!(p.border_subtle, BORDER_SUBTLE);
        assert_eq!(p.accent, ACCENT_MAUVE);
        assert_eq!(p.accent_hover, ACCENT_LAVENDER);
        assert_eq!(p.accent_soft, ACCENT_SOFT);
        assert_eq!(p.text_primary, TEXT_PRIMARY);
        assert_eq!(p.text_secondary, TEXT_SECONDARY);
        assert_eq!(p.text_muted, TEXT_MUTED);
        assert_eq!(p.text_on_accent, TEXT_ON_ACCENT);
        assert_eq!(p.radius_control, RADIUS_CONTROL);
        assert_eq!(p.radius_clip, RADIUS_CLIP);
        assert_eq!(p.radius_card, RADIUS_CARD);
        assert_eq!(p.radius_pill, RADIUS_PILL);
        assert_eq!(p.shadow_card_blur, 0.0);
    }

    #[test]
    fn system_color_scheme_detection_and_dark_fallback() {
        assert!(!detect_system_is_light_with(|_| None, None));
        assert!(detect_system_is_light_with(
            |k| (k == "ANAKOT_SYSTEM_THEME").then(|| "light".to_string()),
            Some("gtk-application-prefer-dark-theme=1"),
        ));
        assert!(!detect_system_is_light_with(
            |k| (k == "GTK_THEME").then(|| "Adwaita:dark".to_string()),
            None,
        ));
        assert!(detect_system_is_light_with(
            |k| (k == "GTK_THEME").then(|| "Yaru-light".to_string()),
            None,
        ));
        assert!(!detect_system_is_light_with(
            |_| None,
            Some("[Settings]\ngtk-application-prefer-dark-theme = 1\n"),
        ));
        assert!(detect_system_is_light_with(
            |_| None,
            Some("[Settings]\ngtk-application-prefer-dark-theme = 0\n"),
        ));
    }

    #[test]
    fn wcag_text_on_accent_contrast_for_presets_and_extremes() {
        for preset in THEME_COLOR_PRESETS {
            let p = ThemePalette::from_spec(ThemeSpec {
                accent_rgb: preset.rgb,
                ..ThemeSpec::default()
            });
            assert!(
                contrast_ratio(p.text_on_accent, p.accent) >= 4.5,
                "preset {} contrast too low",
                preset.name
            );
        }
        for extreme in [
            [0x00, 0x00, 0x00],
            [0xff, 0xff, 0xff],
            [0x1a, 0x2b, 0x5c],
            [0xff, 0xff, 0x00],
            [0x25, 0x63, 0xeb],
        ] {
            let p = ThemePalette::from_spec(ThemeSpec {
                accent_rgb: extreme,
                ..ThemeSpec::default()
            });
            assert!(
                contrast_ratio(p.text_on_accent, p.accent) >= 4.5,
                "extreme {extreme:?} contrast too low"
            );
        }
    }

    #[test]
    fn window_style_presets_differ_in_radii_shadows_and_surfaces() {
        let studio = ThemePalette::from_spec(ThemeSpec {
            window_style: WindowStyle::Studio,
            ..ThemeSpec::default()
        });
        let compact = ThemePalette::from_spec(ThemeSpec {
            window_style: WindowStyle::Compact,
            ..ThemeSpec::default()
        });
        let elevated = ThemePalette::from_spec(ThemeSpec {
            window_style: WindowStyle::Elevated,
            ..ThemeSpec::default()
        });
        assert!(compact.radius_control < studio.radius_control);
        assert!(elevated.radius_control > studio.radius_control);
        assert!(compact.shadow_popover_blur < studio.shadow_popover_blur);
        assert!(elevated.shadow_popover_blur > studio.shadow_popover_blur);
        assert!(elevated.shadow_card_blur >= 20.0);
        assert_ne!(elevated.bg_canvas, studio.bg_canvas);
        assert_ne!(elevated.bg_panel, studio.bg_panel);
    }

    #[test]
    fn light_scheme_produces_uniform_latte_surfaces_with_readable_text() {
        let p = ThemePalette::from_spec(ThemeSpec {
            color_scheme: ColorScheme::Light,
            ..ThemeSpec::default()
        });
        assert!(p.is_light);
        assert_eq!(rgb_u8(p.bg_canvas), [0xdc, 0xe0, 0xe8]);
        assert_eq!(rgb_u8(p.bg_panel), [0xef, 0xf1, 0xf5]);
        assert!(contrast_ratio(p.text_primary, p.bg_panel) >= 7.0);
    }

    #[test]
    fn settings_hook_text_selection_color_propagates_to_active_theme() {
        let p = ThemePalette::from_spec(ThemeSpec {
            text_selection_rgba: [0x11, 0x88, 0xff, 0x80],
            ..ThemeSpec::default()
        });
        assert!((p.text_selection_color[0] - 0x11 as f32 / 255.0).abs() < 1e-4);
        assert!((p.text_selection_color[1] - 0x88 as f32 / 255.0).abs() < 1e-4);
        assert!((p.text_selection_color[2] - 1.0).abs() < 1e-4);
        assert!((p.text_selection_color[3] - 0x80 as f32 / 255.0).abs() < 1e-4);
    }
}
