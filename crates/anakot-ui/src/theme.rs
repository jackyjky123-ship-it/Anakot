//! Anakot Original Studio Theme Tokens (Option A: Matte Obsidian/Graphite +
//! Surgical Crimson accents + Dark-Studio track palette).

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
// Surfaces (Matte Obsidian / Graphite)
// ---------------------------------------------------------------------------

/// Deepest canvas backdrop behind the preview stage and timeline lanes (`#0f0f12`).
pub const BG_CANVAS: [f32; 4] = hex(0x0f0f12);
/// Main window frame / header / tool-rail background (`#15151a`).
pub const BG_WINDOW: [f32; 4] = hex(0x15151a);
/// Primary panel surface (Inspector, AI Co-Editor, Timeline header) (`#1b1b22`).
pub const BG_PANEL: [f32; 4] = hex(0x1b1b22);
/// Subtle recessed surface for cards / chat transcript (`#17171d`).
pub const BG_CARD: [f32; 4] = hex(0x17171d);
/// Elevated card / segmented bar track (`#21212a`).
pub const BG_ELEVATED: [f32; 4] = hex(0x21212a);
/// Pill inputs and idle control fills (`#25252f`).
pub const BG_INPUT: [f32; 4] = hex(0x25252f);
/// Hovered button / input fill (`#2d2d3a`).
pub const BG_INPUT_HOVER: [f32; 4] = hex(0x2d2d3a);
/// Active / selected tab or toolbar button fill (`#343444`).
pub const BG_ACTIVE_CONTROL: [f32; 4] = hex(0x343444);
/// Crisp structural panel borders (`#2f2f3c`).
pub const BORDER: [f32; 4] = hex(0x2f2f3c);
/// Hairline dividers and lane separators (`#242430`).
pub const BORDER_SUBTLE: [f32; 4] = hex(0x242430);
/// Subtle white highlight for glass rims and focused outlines.
pub const BORDER_FOCUS: [f32; 4] = hex_alpha(0xe0315a, 0.85);

// ---------------------------------------------------------------------------
// Anakot Surgical Crimson Brand Accents
// ---------------------------------------------------------------------------

/// Signature Anakot surgical crimson (`#e0315a`) — playhead, AI badge, active accent.
pub const ACCENT_CRIMSON: [f32; 4] = hex(0xe0315a);
/// Bright crimson highlight (`#ff5c82`) — hover, pulsing dot, Follow-AI ring.
pub const ACCENT_CRIMSON_BRIGHT: [f32; 4] = hex(0xff5c82);
/// Soft translucent crimson fill for pills & active badges.
pub const ACCENT_CRIMSON_SOFT: [f32; 4] = hex_alpha(0xe0315a, 0.20);
/// Subtle crimson tint for AI-landed scene card & live pulse.
pub const ACCENT_CRIMSON_GLOW: [f32; 4] = hex_alpha(0xff5c82, 0.34);

// ---------------------------------------------------------------------------
// Dark-Studio Track & Semantic Palette
// ---------------------------------------------------------------------------

/// Indigo/Sky video & motion clips (`#5c7cfa`).
pub const TRACK_VIDEO: [f32; 4] = hex(0x5c7cfa);
pub const TRACK_VIDEO_FILL: [f32; 4] = hex(0x3a52b8);
pub const TRACK_VIDEO_FILL_HOVER: [f32; 4] = hex(0x4763d4);
pub const TRACK_VIDEO_BORDER: [f32; 4] = hex(0x748ffc);

/// Amber B-cut / overlay / warning accent (`#f0a538`).
pub const TRACK_OVERLAY: [f32; 4] = hex(0xf0a538);
pub const TRACK_OVERLAY_FILL: [f32; 4] = hex(0x9a671e);
pub const TRACK_OVERLAY_BORDER: [f32; 4] = hex(0xf5b95b);

/// Emerald audio tracks & waveforms (`#2ecc87` / `#5be5a8`).
pub const TRACK_AUDIO: [f32; 4] = hex(0x2ecc87);
pub const TRACK_AUDIO_HIGH: [f32; 4] = hex(0x5be5a8);
pub const TRACK_AUDIO_FILL: [f32; 4] = hex(0x1b5e42);
pub const TRACK_AUDIO_FILL_HOVER: [f32; 4] = hex(0x227351);
pub const TRACK_AUDIO_BORDER: [f32; 4] = hex(0x3dd694);

/// Cyan captions & markers (`#22d3ee`).
pub const TRACK_CAPTION: [f32; 4] = hex(0x22d3ee);
pub const TRACK_CAPTION_FILL: [f32; 4] = hex(0x166475);

/// Status semantics.
pub const STATUS_OK: [f32; 4] = hex(0x2ecc87);
pub const STATUS_WARN: [f32; 4] = hex(0xf0a538);
pub const STATUS_ERR: [f32; 4] = hex(0xf2556b);

// ---------------------------------------------------------------------------
// Typography
// ---------------------------------------------------------------------------

pub const TEXT_PRIMARY: [f32; 4] = hex(0xf0f0f5);
pub const TEXT_SECONDARY: [f32; 4] = hex(0xa2a2b4);
pub const TEXT_MUTED: [f32; 4] = hex(0x6e6e82);
pub const TEXT_ON_ACCENT: [f32; 4] = hex(0xffffff);

// ---------------------------------------------------------------------------
// Geometry & Ergonomic Spacing (1080p breathing room)
// ---------------------------------------------------------------------------

pub const HEADER_HEIGHT: f32 = 40.0;
pub const PREVIEW_RAIL_WIDTH: f32 = 48.0;
pub const TRANSPORT_HEIGHT: f32 = 44.0;
pub const PREVIEW_TOOL_RAIL_WIDTH: f32 = 42.0;
pub const TIMELINE_TOOL_RAIL_WIDTH: f32 = 42.0;
pub const TIMELINE_ACTION_BAR_HEIGHT: f32 = 26.0;
pub const TIMELINE_HSCROLL_HEIGHT: f32 = 12.0;
pub const TRACK_HEADER_WIDTH: f32 = 158.0;
pub const RULER_HEIGHT: f32 = 24.0;
pub const STEREO_METER_WIDTH: f32 = 42.0;
pub const TRACK_ROW_HEIGHT: f32 = 42.0;
pub const TRACK_ROW_GAP: f32 = 4.0;
pub const SPLITTER_THICKNESS: f32 = 4.0;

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
