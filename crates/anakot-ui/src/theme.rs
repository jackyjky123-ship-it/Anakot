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

/// Clear color for the base `wgpu` render pass (`BG_CANVAS`).
pub fn clear_color() -> wgpu::Color {
    wgpu::Color {
        r: BG_CANVAS[0] as f64,
        g: BG_CANVAS[1] as f64,
        b: BG_CANVAS[2] as f64,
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
}
