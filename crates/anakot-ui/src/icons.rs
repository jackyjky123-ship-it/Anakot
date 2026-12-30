//! Official Lucide (`lucide.dev`, ISC license) vector icons for Anakot Studio.
//!
//! Each [`Icon`] embeds its official 24×24 Lucide SVG from `assets/icons/lucide/`
//! at compile time, parses all SVG primitives (`<path>`, `<rect>`, `<circle>`,
//! `<ellipse>`, `<line>`, `<polyline>`, `<polygon>`) into exact `tiny-skia`
//! vector paths, and rasterizes anti-aliased alpha coverage masks at the target
//! physical pixel resolution for 1:1 HiDPI rendering via [`crate::TextRenderer`].

use crate::text::TextRenderer;
use anakot_gpu::{UiBatchRenderer, UiRect};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

/// Complete icon vocabulary for the Anakot native studio chrome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    PanelLeft,
    PanelBottom,
    PanelRight,
    Export,
    Menu,
    Play,
    Pause,
    Rewind,
    FastForward,
    Fullscreen,
    Magnet,
    Keyframes,
    Pointer,
    Cut,
    SelectObject,
    Overwrite,
    Block,
    NewTrack,
    Eye,
    EyeOff,
    Volume,
    VolumeMute,
    Plus,
    Video,
    Mic,
    Sparkles,
    Send,
    Stop,
    Check,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    Guides,
    FollowAi,
    Sliders,
    Info,
    Folder,
    Close,
    Bolt,
    Undo,
    Redo,
    ArrowUp,
    ArrowDown,
    Copy,
    Paste,
    Reset,
    Trash,
    Search,
    Link,
    Download,
    Activity,
    Lock,
    Unlock,
    Stopwatch,
    FolderPlus,
    Minus,
    Ruler,
    TextLayer,
    Shapes,
    Palette,
    Image,
    Cube,
    CodeBrackets,
    Caption,
    Playback,
    VisualLayer,
    Settings,
    Wallpaper,
    Layout,
    MoreHorizontal,
    Edit,
}

impl Icon {
    /// All icon variants (used for exhaustive parser/rasterizer verification).
    pub const ALL: &'static [Icon] = &[
        Icon::PanelLeft,
        Icon::PanelBottom,
        Icon::PanelRight,
        Icon::Export,
        Icon::Menu,
        Icon::Play,
        Icon::Pause,
        Icon::Rewind,
        Icon::FastForward,
        Icon::Fullscreen,
        Icon::Magnet,
        Icon::Keyframes,
        Icon::Pointer,
        Icon::Cut,
        Icon::SelectObject,
        Icon::Overwrite,
        Icon::Block,
        Icon::NewTrack,
        Icon::Eye,
        Icon::EyeOff,
        Icon::Volume,
        Icon::VolumeMute,
        Icon::Plus,
        Icon::Video,
        Icon::Mic,
        Icon::Sparkles,
        Icon::Send,
        Icon::Stop,
        Icon::Check,
        Icon::ChevronDown,
        Icon::ChevronLeft,
        Icon::ChevronRight,
        Icon::Guides,
        Icon::FollowAi,
        Icon::Sliders,
        Icon::Info,
        Icon::Folder,
        Icon::Close,
        Icon::Bolt,
        Icon::Undo,
        Icon::Redo,
        Icon::ArrowUp,
        Icon::ArrowDown,
        Icon::Copy,
        Icon::Paste,
        Icon::Reset,
        Icon::Trash,
        Icon::Search,
        Icon::Link,
        Icon::Download,
        Icon::Activity,
        Icon::Lock,
        Icon::Unlock,
        Icon::Stopwatch,
        Icon::FolderPlus,
        Icon::Minus,
        Icon::Ruler,
        Icon::TextLayer,
        Icon::Shapes,
        Icon::Palette,
        Icon::Image,
        Icon::Cube,
        Icon::CodeBrackets,
        Icon::Caption,
        Icon::Playback,
        Icon::VisualLayer,
        Icon::Settings,
        Icon::Wallpaper,
        Icon::Layout,
        Icon::MoreHorizontal,
        Icon::Edit,
    ];

    /// Canonical `lucide.dev` icon slug for this icon.
    pub const fn lucide_name(self) -> &'static str {
        match self {
            Icon::PanelLeft => "panel-left",
            Icon::PanelBottom => "panel-bottom",
            Icon::PanelRight => "panel-right",
            Icon::Export => "upload",
            Icon::Menu => "menu",
            Icon::Play => "play",
            Icon::Pause => "pause",
            Icon::Rewind => "rewind",
            Icon::FastForward => "fast-forward",
            Icon::Fullscreen => "maximize",
            Icon::Magnet => "magnet",
            Icon::Keyframes => "diamond",
            Icon::Pointer => "mouse-pointer-2",
            Icon::Cut => "scissors",
            Icon::SelectObject => "square-dashed-mouse-pointer",
            Icon::Overwrite => "bring-to-front",
            Icon::Block => "columns-2",
            Icon::NewTrack => "arrow-up-from-line",
            Icon::Eye => "eye",
            Icon::EyeOff => "eye-off",
            Icon::Volume => "volume-2",
            Icon::VolumeMute => "volume-x",
            Icon::Plus => "plus",
            Icon::Video => "video",
            Icon::Mic => "mic",
            Icon::Sparkles => "sparkles",
            Icon::Send => "send-horizontal",
            Icon::Stop => "square",
            Icon::Check => "check",
            Icon::ChevronDown => "chevron-down",
            Icon::ChevronLeft => "chevron-left",
            Icon::ChevronRight => "chevron-right",
            Icon::Guides => "frame",
            Icon::FollowAi => "crosshair",
            Icon::Sliders => "sliders-horizontal",
            Icon::Info => "info",
            Icon::Folder => "folder",
            Icon::Close => "x",
            Icon::Bolt => "zap",
            Icon::Undo => "undo-2",
            Icon::Redo => "redo-2",
            Icon::ArrowUp => "arrow-up",
            Icon::ArrowDown => "arrow-down",
            Icon::Copy => "copy",
            Icon::Paste => "clipboard-paste",
            Icon::Reset => "rotate-ccw",
            Icon::Trash => "trash",
            Icon::Search => "search",
            Icon::Link => "link",
            Icon::Download => "download",
            Icon::Activity => "activity",
            Icon::Lock => "lock",
            Icon::Unlock => "lock-open",
            Icon::Stopwatch => "timer",
            Icon::FolderPlus => "folder-plus",
            Icon::Minus => "minus",
            Icon::Ruler => "ruler",
            Icon::TextLayer => "type",
            Icon::Shapes => "shapes",
            Icon::Palette => "palette",
            Icon::Image => "image",
            Icon::Cube => "box",
            Icon::CodeBrackets => "code",
            Icon::Caption => "captions",
            Icon::Playback => "gauge",
            Icon::VisualLayer => "layers",
            Icon::Settings => "settings",
            Icon::Wallpaper => "wallpaper",
            Icon::Layout => "layout-panel-left",
            Icon::MoreHorizontal => "ellipsis",
            Icon::Edit => "pencil",
        }
    }

    /// Official 24×24 Lucide SVG markup embedded at compile time.
    pub const fn svg_source(self) -> &'static str {
        match self {
            Icon::PanelLeft => include_str!("../../../assets/icons/lucide/panel-left.svg"),
            Icon::PanelBottom => include_str!("../../../assets/icons/lucide/panel-bottom.svg"),
            Icon::PanelRight => include_str!("../../../assets/icons/lucide/panel-right.svg"),
            Icon::Export => include_str!("../../../assets/icons/lucide/upload.svg"),
            Icon::Menu => include_str!("../../../assets/icons/lucide/menu.svg"),
            Icon::Play => include_str!("../../../assets/icons/lucide/play.svg"),
            Icon::Pause => include_str!("../../../assets/icons/lucide/pause.svg"),
            Icon::Rewind => include_str!("../../../assets/icons/lucide/rewind.svg"),
            Icon::FastForward => include_str!("../../../assets/icons/lucide/fast-forward.svg"),
            Icon::Fullscreen => include_str!("../../../assets/icons/lucide/maximize.svg"),
            Icon::Magnet => include_str!("../../../assets/icons/lucide/magnet.svg"),
            Icon::Keyframes => include_str!("../../../assets/icons/lucide/diamond.svg"),
            Icon::Pointer => include_str!("../../../assets/icons/lucide/mouse-pointer-2.svg"),
            Icon::Cut => include_str!("../../../assets/icons/lucide/scissors.svg"),
            Icon::SelectObject => {
                include_str!("../../../assets/icons/lucide/square-dashed-mouse-pointer.svg")
            }
            Icon::Overwrite => include_str!("../../../assets/icons/lucide/bring-to-front.svg"),
            Icon::Block => include_str!("../../../assets/icons/lucide/columns-2.svg"),
            Icon::NewTrack => include_str!("../../../assets/icons/lucide/arrow-up-from-line.svg"),
            Icon::Eye => include_str!("../../../assets/icons/lucide/eye.svg"),
            Icon::EyeOff => include_str!("../../../assets/icons/lucide/eye-off.svg"),
            Icon::Volume => include_str!("../../../assets/icons/lucide/volume-2.svg"),
            Icon::VolumeMute => include_str!("../../../assets/icons/lucide/volume-x.svg"),
            Icon::Plus => include_str!("../../../assets/icons/lucide/plus.svg"),
            Icon::Video => include_str!("../../../assets/icons/lucide/video.svg"),
            Icon::Mic => include_str!("../../../assets/icons/lucide/mic.svg"),
            Icon::Sparkles => include_str!("../../../assets/icons/lucide/sparkles.svg"),
            Icon::Send => include_str!("../../../assets/icons/lucide/send-horizontal.svg"),
            Icon::Stop => include_str!("../../../assets/icons/lucide/square.svg"),
            Icon::Check => include_str!("../../../assets/icons/lucide/check.svg"),
            Icon::ChevronDown => include_str!("../../../assets/icons/lucide/chevron-down.svg"),
            Icon::ChevronLeft => include_str!("../../../assets/icons/lucide/chevron-left.svg"),
            Icon::ChevronRight => include_str!("../../../assets/icons/lucide/chevron-right.svg"),
            Icon::Guides => include_str!("../../../assets/icons/lucide/frame.svg"),
            Icon::FollowAi => include_str!("../../../assets/icons/lucide/crosshair.svg"),
            Icon::Sliders => include_str!("../../../assets/icons/lucide/sliders-horizontal.svg"),
            Icon::Info => include_str!("../../../assets/icons/lucide/info.svg"),
            Icon::Folder => include_str!("../../../assets/icons/lucide/folder.svg"),
            Icon::Close => include_str!("../../../assets/icons/lucide/x.svg"),
            Icon::Bolt => include_str!("../../../assets/icons/lucide/zap.svg"),
            Icon::Undo => include_str!("../../../assets/icons/lucide/undo-2.svg"),
            Icon::Redo => include_str!("../../../assets/icons/lucide/redo-2.svg"),
            Icon::ArrowUp => include_str!("../../../assets/icons/lucide/arrow-up.svg"),
            Icon::ArrowDown => include_str!("../../../assets/icons/lucide/arrow-down.svg"),
            Icon::Copy => include_str!("../../../assets/icons/lucide/copy.svg"),
            Icon::Paste => include_str!("../../../assets/icons/lucide/clipboard-paste.svg"),
            Icon::Reset => include_str!("../../../assets/icons/lucide/rotate-ccw.svg"),
            Icon::Trash => include_str!("../../../assets/icons/lucide/trash.svg"),
            Icon::Search => include_str!("../../../assets/icons/lucide/search.svg"),
            Icon::Link => include_str!("../../../assets/icons/lucide/link.svg"),
            Icon::Download => include_str!("../../../assets/icons/lucide/download.svg"),
            Icon::Activity => include_str!("../../../assets/icons/lucide/activity.svg"),
            Icon::Lock => include_str!("../../../assets/icons/lucide/lock.svg"),
            Icon::Unlock => include_str!("../../../assets/icons/lucide/lock-open.svg"),
            Icon::Stopwatch => include_str!("../../../assets/icons/lucide/timer.svg"),
            Icon::FolderPlus => include_str!("../../../assets/icons/lucide/folder-plus.svg"),
            Icon::Minus => include_str!("../../../assets/icons/lucide/minus.svg"),
            Icon::Ruler => include_str!("../../../assets/icons/lucide/ruler.svg"),
            Icon::TextLayer => include_str!("../../../assets/icons/lucide/type.svg"),
            Icon::Shapes => include_str!("../../../assets/icons/lucide/shapes.svg"),
            Icon::Palette => include_str!("../../../assets/icons/lucide/palette.svg"),
            Icon::Image => include_str!("../../../assets/icons/lucide/image.svg"),
            Icon::Cube => include_str!("../../../assets/icons/lucide/box.svg"),
            Icon::CodeBrackets => include_str!("../../../assets/icons/lucide/code.svg"),
            Icon::Caption => include_str!("../../../assets/icons/lucide/captions.svg"),
            Icon::Playback => include_str!("../../../assets/icons/lucide/gauge.svg"),
            Icon::VisualLayer => include_str!("../../../assets/icons/lucide/layers.svg"),
            Icon::Settings => include_str!("../../../assets/icons/lucide/settings.svg"),
            Icon::Wallpaper => include_str!("../../../assets/icons/lucide/wallpaper.svg"),
            Icon::Layout => include_str!("../../../assets/icons/lucide/layout-panel-left.svg"),
            Icon::MoreHorizontal => include_str!("../../../assets/icons/lucide/ellipsis.svg"),
            Icon::Edit => include_str!("../../../assets/icons/lucide/pencil.svg"),
        }
    }
}

/// Draw `icon` centered inside `rect` using `color`, backed by official Lucide
/// 24×24 SVG paths rasterized at 1:1 physical pixels into `text`'s GPU atlas.
pub fn draw_icon(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    icon: Icon,
    rect: UiRect,
    color: [f32; 4],
) {
    text.draw_icon(ui, icon, rect, color);
}

/// Rasterize `icon` into a `phys_size × phys_size` single-channel alpha coverage
/// mask (`0..=255` per pixel) using `tiny-skia` with Lucide's standard 24×24
/// viewBox, `stroke-width: 2`, round line caps, and round line joins.
pub fn rasterize_icon_mask(icon: Icon, phys_size: u32) -> Option<Vec<u8>> {
    let size = phys_size.clamp(8, 256);
    let mut pixmap = Pixmap::new(size, size)?;
    let (stroke_paths, fill_paths) = parse_lucide_svg(icon.svg_source());
    if stroke_paths.is_empty() && fill_paths.is_empty() {
        return None;
    }

    let scale = size as f32 / 24.0;
    // Standard Lucide stroke width is 2.0 in 24×24 viewBox units. At small 1x
    // pixel sizes (e.g. 12px), clamp the minimum stroke to 1.15 physical px so
    // thin strokes never look washed out on non-HiDPI monitors.
    let stroke_width = 2.0_f32.max(1.15 / scale);
    let transform = Transform::from_scale(scale, scale);

    let mut paint = Paint::default();
    paint.set_color(Color::WHITE);
    paint.anti_alias = true;

    let stroke = Stroke {
        width: stroke_width,
        miter_limit: 4.0,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        dash: None,
    };

    for path in &fill_paths {
        pixmap.fill_path(path, &paint, FillRule::Winding, transform, None);
    }
    for path in &stroke_paths {
        pixmap.stroke_path(path, &paint, &stroke, transform, None);
    }

    // Premultiplied white onto transparent: alpha channel holds exact anti-aliased coverage.
    let data = pixmap.data();
    let mut mask = Vec::with_capacity((size * size) as usize);
    for px in data.as_chunks::<4>().0 {
        mask.push(px[3]);
    }
    Some(mask)
}

/// Parse an official Lucide `<svg>` document into `(stroke_paths, fill_paths)`
/// in the 24×24 viewBox coordinate space.
fn parse_lucide_svg(svg: &str) -> (Vec<Path>, Vec<Path>) {
    let mut stroke_paths = Vec::new();
    let mut fill_paths = Vec::new();

    let mut rest = svg;
    while let Some(lt) = rest.find('<') {
        rest = &rest[lt + 1..];
        let Some(gt) = rest.find('>') else {
            break;
        };
        let tag_body = rest[..gt].trim();
        rest = &rest[gt + 1..];

        if tag_body.is_empty()
            || tag_body.starts_with('/')
            || tag_body.starts_with('!')
            || tag_body.starts_with('?')
        {
            continue;
        }

        let tag_body = tag_body.trim_end_matches('/').trim();
        let mut split_idx = tag_body.len();
        for (i, ch) in tag_body.char_indices() {
            if ch.is_ascii_whitespace() {
                split_idx = i;
                break;
            }
        }
        let tag_name = &tag_body[..split_idx];
        let attr_str = &tag_body[split_idx..];

        let fill_current = attr_value(attr_str, "fill")
            .map(|v| v != "none")
            .unwrap_or(false);

        let parsed_path = match tag_name {
            "path" => attr_value(attr_str, "d").and_then(parse_svg_path),
            "rect" => build_rect_path(attr_str),
            "circle" => build_circle_path(attr_str),
            "ellipse" => build_ellipse_path(attr_str),
            "line" => build_line_path(attr_str),
            "polyline" => build_poly_path(attr_str, false),
            "polygon" => build_poly_path(attr_str, true),
            _ => None,
        };

        if let Some(path) = parsed_path {
            if fill_current {
                fill_paths.push(path.clone());
            }
            stroke_paths.push(path);
        }
    }

    (stroke_paths, fill_paths)
}

fn attr_value<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let bytes = attrs.as_bytes();
    let name_bytes = name.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let start = i;
        while i < bytes.len() && bytes[i] != b'=' && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let key = &bytes[start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1; // skip '='
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let quote = bytes[i];
        if quote != b'"' && quote != b'\'' {
            continue;
        }
        i += 1;
        let val_start = i;
        while i < bytes.len() && bytes[i] != quote {
            i += 1;
        }
        let val_end = i;
        if i < bytes.len() {
            i += 1;
        }
        if key == name_bytes {
            return Some(&attrs[val_start..val_end]);
        }
    }
    None
}

fn attr_f32(attrs: &str, name: &str, default: f32) -> f32 {
    attr_value(attrs, name)
        .and_then(|s| s.trim().parse::<f32>().ok())
        .unwrap_or(default)
}

fn build_line_path(attrs: &str) -> Option<Path> {
    let x1 = attr_f32(attrs, "x1", 0.0);
    let y1 = attr_f32(attrs, "y1", 0.0);
    let x2 = attr_f32(attrs, "x2", 0.0);
    let y2 = attr_f32(attrs, "y2", 0.0);
    let mut pb = PathBuilder::new();
    pb.move_to(x1, y1);
    pb.line_to(x2, y2);
    pb.finish()
}

fn build_circle_path(attrs: &str) -> Option<Path> {
    let cx = attr_f32(attrs, "cx", 0.0);
    let cy = attr_f32(attrs, "cy", 0.0);
    let r = attr_f32(attrs, "r", 0.0);
    if r <= 0.0 {
        return None;
    }
    PathBuilder::from_circle(cx, cy, r)
}

fn build_ellipse_path(attrs: &str) -> Option<Path> {
    let cx = attr_f32(attrs, "cx", 0.0);
    let cy = attr_f32(attrs, "cy", 0.0);
    let rx = attr_f32(attrs, "rx", 0.0);
    let ry = attr_f32(attrs, "ry", 0.0);
    if rx <= 0.0 || ry <= 0.0 {
        return None;
    }
    let rect = tiny_skia::Rect::from_xywh(cx - rx, cy - ry, rx * 2.0, ry * 2.0)?;
    PathBuilder::from_oval(rect)
}

fn build_rect_path(attrs: &str) -> Option<Path> {
    let x = attr_f32(attrs, "x", 0.0);
    let y = attr_f32(attrs, "y", 0.0);
    let w = attr_f32(attrs, "width", 0.0);
    let h = attr_f32(attrs, "height", 0.0);
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let rx_opt = attr_value(attrs, "rx").and_then(|s| s.trim().parse::<f32>().ok());
    let ry_opt = attr_value(attrs, "ry").and_then(|s| s.trim().parse::<f32>().ok());
    let (mut rx, mut ry) = match (rx_opt, ry_opt) {
        (Some(a), Some(b)) => (a, b),
        (Some(a), None) => (a, a),
        (None, Some(b)) => (b, b),
        (None, None) => (0.0, 0.0),
    };
    rx = rx.clamp(0.0, w * 0.5);
    ry = ry.clamp(0.0, h * 0.5);

    let mut pb = PathBuilder::new();
    if rx <= 0.001 && ry <= 0.001 {
        pb.move_to(x, y);
        pb.line_to(x + w, y);
        pb.line_to(x + w, y + h);
        pb.line_to(x, y + h);
        pb.close();
        return pb.finish();
    }

    // Standard cubic Bezier rounded-rect (kappa ≈ 0.55228475).
    const K: f32 = 0.552_284_8;
    let kx = rx * K;
    let ky = ry * K;
    let x1 = x + w;
    let y1 = y + h;

    pb.move_to(x + rx, y);
    pb.line_to(x1 - rx, y);
    pb.cubic_to(x1 - rx + kx, y, x1, y + ry - ky, x1, y + ry);
    pb.line_to(x1, y1 - ry);
    pb.cubic_to(x1, y1 - ry + ky, x1 - rx + kx, y1, x1 - rx, y1);
    pb.line_to(x + rx, y1);
    pb.cubic_to(x + rx - kx, y1, x, y1 - ry + ky, x, y1 - ry);
    pb.line_to(x, y + ry);
    pb.cubic_to(x, y + ry - ky, x + rx - kx, y, x + rx, y);
    pb.close();
    pb.finish()
}

fn build_poly_path(attrs: &str, closed: bool) -> Option<Path> {
    let pts = attr_value(attrs, "points")?;
    let mut cur = PathCursor::new(pts);
    let mut pb = PathBuilder::new();
    let mut first = true;
    while let (Some(x), Some(y)) = (cur.next_number(), cur.next_number()) {
        if first {
            pb.move_to(x, y);
            first = false;
        } else {
            pb.line_to(x, y);
        }
    }
    if first {
        return None;
    }
    if closed {
        pb.close();
    }
    pb.finish()
}

struct PathCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> PathCursor<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_sep(&mut self) {
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_whitespace() || b == b',' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek_command(&mut self) -> Option<u8> {
        self.skip_sep();
        if self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_alphabetic() {
            Some(self.bytes[self.pos])
        } else {
            None
        }
    }

    fn has_more_numbers(&mut self) -> bool {
        self.skip_sep();
        if self.pos >= self.bytes.len() {
            return false;
        }
        let b = self.bytes[self.pos];
        b.is_ascii_digit() || b == b'-' || b == b'+' || b == b'.'
    }

    fn next_flag(&mut self) -> Option<bool> {
        self.skip_sep();
        if self.pos >= self.bytes.len() {
            return None;
        }
        match self.bytes[self.pos] {
            b'0' => {
                self.pos += 1;
                Some(false)
            }
            b'1' => {
                self.pos += 1;
                Some(true)
            }
            _ => None,
        }
    }

    fn next_number(&mut self) -> Option<f32> {
        self.skip_sep();
        if self.pos >= self.bytes.len() {
            return None;
        }
        let start = self.pos;
        if self.bytes[self.pos] == b'+' || self.bytes[self.pos] == b'-' {
            self.pos += 1;
        }
        let mut saw_digit = false;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            saw_digit = true;
            self.pos += 1;
        }
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'.' {
            self.pos += 1;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                saw_digit = true;
                self.pos += 1;
            }
        }
        if !saw_digit {
            self.pos = start;
            return None;
        }
        if self.pos < self.bytes.len()
            && (self.bytes[self.pos] == b'e' || self.bytes[self.pos] == b'E')
        {
            let exp_start = self.pos;
            self.pos += 1;
            if self.pos < self.bytes.len()
                && (self.bytes[self.pos] == b'+' || self.bytes[self.pos] == b'-')
            {
                self.pos += 1;
            }
            let mut saw_exp = false;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                saw_exp = true;
                self.pos += 1;
            }
            if !saw_exp {
                self.pos = exp_start;
            }
        }
        std::str::from_utf8(&self.bytes[start..self.pos])
            .ok()
            .and_then(|s| s.parse::<f32>().ok())
    }
}

/// Full SVG 1.1 path `d` attribute parser (`M/m`, `L/l`, `H/h`, `V/v`, `C/c`,
/// `S/s`, `Q/q`, `T/t`, `A/a`, `Z/z`).
fn parse_svg_path(d: &str) -> Option<Path> {
    let mut cur = PathCursor::new(d);
    let mut pb = PathBuilder::new();
    let mut x = 0.0_f32;
    let mut y = 0.0_f32;
    let mut start_x = 0.0_f32;
    let mut start_y = 0.0_f32;
    let mut last_ctrl_x = 0.0_f32;
    let mut last_ctrl_y = 0.0_f32;
    let mut last_cmd = 0u8;

    while let Some(cmd) = cur.peek_command() {
        cur.pos += 1;
        match cmd {
            b'M' | b'm' => {
                let rel = cmd == b'm';
                let mut first = true;
                while cur.has_more_numbers() {
                    let (Some(nx), Some(ny)) = (cur.next_number(), cur.next_number()) else {
                        break;
                    };
                    let tx = if rel { x + nx } else { nx };
                    let ty = if rel { y + ny } else { ny };
                    if first {
                        pb.move_to(tx, ty);
                        start_x = tx;
                        start_y = ty;
                        first = false;
                    } else {
                        pb.line_to(tx, ty);
                    }
                    x = tx;
                    y = ty;
                }
                last_ctrl_x = x;
                last_ctrl_y = y;
                last_cmd = cmd;
            }
            b'L' | b'l' => {
                let rel = cmd == b'l';
                while cur.has_more_numbers() {
                    let (Some(nx), Some(ny)) = (cur.next_number(), cur.next_number()) else {
                        break;
                    };
                    x = if rel { x + nx } else { nx };
                    y = if rel { y + ny } else { ny };
                    pb.line_to(x, y);
                }
                last_ctrl_x = x;
                last_ctrl_y = y;
                last_cmd = cmd;
            }
            b'H' | b'h' => {
                let rel = cmd == b'h';
                while cur.has_more_numbers() {
                    let Some(nx) = cur.next_number() else {
                        break;
                    };
                    x = if rel { x + nx } else { nx };
                    pb.line_to(x, y);
                }
                last_ctrl_x = x;
                last_ctrl_y = y;
                last_cmd = cmd;
            }
            b'V' | b'v' => {
                let rel = cmd == b'v';
                while cur.has_more_numbers() {
                    let Some(ny) = cur.next_number() else {
                        break;
                    };
                    y = if rel { y + ny } else { ny };
                    pb.line_to(x, y);
                }
                last_ctrl_x = x;
                last_ctrl_y = y;
                last_cmd = cmd;
            }
            b'C' | b'c' => {
                let rel = cmd == b'c';
                while cur.has_more_numbers() {
                    let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x3), Some(y3)) = (
                        cur.next_number(),
                        cur.next_number(),
                        cur.next_number(),
                        cur.next_number(),
                        cur.next_number(),
                        cur.next_number(),
                    ) else {
                        break;
                    };
                    let (cx1, cy1, cx2, cy2, tx, ty) = if rel {
                        (x + x1, y + y1, x + x2, y + y2, x + x3, y + y3)
                    } else {
                        (x1, y1, x2, y2, x3, y3)
                    };
                    pb.cubic_to(cx1, cy1, cx2, cy2, tx, ty);
                    last_ctrl_x = cx2;
                    last_ctrl_y = cy2;
                    x = tx;
                    y = ty;
                }
                last_cmd = cmd;
            }
            b'S' | b's' => {
                let rel = cmd == b's';
                while cur.has_more_numbers() {
                    let (Some(x2), Some(y2), Some(x3), Some(y3)) = (
                        cur.next_number(),
                        cur.next_number(),
                        cur.next_number(),
                        cur.next_number(),
                    ) else {
                        break;
                    };
                    let (cx1, cy1) = if matches!(last_cmd, b'C' | b'c' | b'S' | b's') {
                        (2.0 * x - last_ctrl_x, 2.0 * y - last_ctrl_y)
                    } else {
                        (x, y)
                    };
                    let (cx2, cy2, tx, ty) = if rel {
                        (x + x2, y + y2, x + x3, y + y3)
                    } else {
                        (x2, y2, x3, y3)
                    };
                    pb.cubic_to(cx1, cy1, cx2, cy2, tx, ty);
                    last_ctrl_x = cx2;
                    last_ctrl_y = cy2;
                    x = tx;
                    y = ty;
                    last_cmd = cmd;
                }
                last_cmd = cmd;
            }
            b'Q' | b'q' => {
                let rel = cmd == b'q';
                while cur.has_more_numbers() {
                    let (Some(x1), Some(y1), Some(x2), Some(y2)) = (
                        cur.next_number(),
                        cur.next_number(),
                        cur.next_number(),
                        cur.next_number(),
                    ) else {
                        break;
                    };
                    let (qx, qy, tx, ty) = if rel {
                        (x + x1, y + y1, x + x2, y + y2)
                    } else {
                        (x1, y1, x2, y2)
                    };
                    pb.quad_to(qx, qy, tx, ty);
                    last_ctrl_x = qx;
                    last_ctrl_y = qy;
                    x = tx;
                    y = ty;
                }
                last_cmd = cmd;
            }
            b'T' | b't' => {
                let rel = cmd == b't';
                while cur.has_more_numbers() {
                    let (Some(x2), Some(y2)) = (cur.next_number(), cur.next_number()) else {
                        break;
                    };
                    let (qx, qy) = if matches!(last_cmd, b'Q' | b'q' | b'T' | b't') {
                        (2.0 * x - last_ctrl_x, 2.0 * y - last_ctrl_y)
                    } else {
                        (x, y)
                    };
                    let (tx, ty) = if rel { (x + x2, y + y2) } else { (x2, y2) };
                    pb.quad_to(qx, qy, tx, ty);
                    last_ctrl_x = qx;
                    last_ctrl_y = qy;
                    x = tx;
                    y = ty;
                    last_cmd = cmd;
                }
                last_cmd = cmd;
            }
            b'A' | b'a' => {
                let rel = cmd == b'a';
                while cur.has_more_numbers() {
                    let (
                        Some(rx),
                        Some(ry),
                        Some(x_rot),
                        Some(large_arc),
                        Some(sweep),
                        Some(nx),
                        Some(ny),
                    ) = (
                        cur.next_number(),
                        cur.next_number(),
                        cur.next_number(),
                        cur.next_flag(),
                        cur.next_flag(),
                        cur.next_number(),
                        cur.next_number(),
                    )
                    else {
                        break;
                    };
                    let (tx, ty) = if rel { (x + nx, y + ny) } else { (nx, ny) };
                    append_svg_arc(&mut pb, x, y, rx, ry, x_rot, large_arc, sweep, tx, ty);
                    x = tx;
                    y = ty;
                }
                last_ctrl_x = x;
                last_ctrl_y = y;
                last_cmd = cmd;
            }
            b'Z' | b'z' => {
                pb.close();
                x = start_x;
                y = start_y;
                last_ctrl_x = x;
                last_ctrl_y = y;
                last_cmd = cmd;
            }
            _ => break,
        }
    }

    pb.finish()
}

/// Convert an SVG elliptical arc command into exact cubic Bézier segments per
/// W3C SVG 1.1 Appendix F.6.5 & F.6.6.
#[allow(clippy::too_many_arguments)]
fn append_svg_arc(
    pb: &mut PathBuilder,
    x1: f32,
    y1: f32,
    rx_in: f32,
    ry_in: f32,
    x_axis_rotation_deg: f32,
    large_arc: bool,
    sweep: bool,
    x2: f32,
    y2: f32,
) {
    if (x1 - x2).abs() < 1e-6 && (y1 - y2).abs() < 1e-6 {
        return;
    }
    let mut rx = rx_in.abs();
    let mut ry = ry_in.abs();
    if rx < 1e-6 || ry < 1e-6 {
        pb.line_to(x2, y2);
        return;
    }

    let phi = x_axis_rotation_deg.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();

    let dx2 = (x1 - x2) * 0.5;
    let dy2 = (y1 - y2) * 0.5;
    let x1p = cos_phi * dx2 + sin_phi * dy2;
    let y1p = -sin_phi * dx2 + cos_phi * dy2;

    // Ensure radii are large enough (F.6.6.2).
    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }

    let rx2 = rx * rx;
    let ry2 = ry * ry;
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;

    let num = (rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2).max(0.0);
    let den = (rx2 * y1p2 + ry2 * x1p2).max(1e-12);
    let coef = (num / den).sqrt() * if large_arc == sweep { -1.0 } else { 1.0 };

    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * (-ry * x1p / rx);

    let cx = cos_phi * cxp - sin_phi * cyp + (x1 + x2) * 0.5;
    let cy = sin_phi * cxp + cos_phi * cyp + (y1 + y2) * 0.5;

    let angle = |ux: f32, uy: f32, vx: f32, vy: f32| -> f32 {
        let dot = ux * vx + uy * vy;
        let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt().max(1e-12);
        let cos_a = (dot / len).clamp(-1.0, 1.0);
        let sign = if ux * vy - uy * vx < 0.0 { -1.0 } else { 1.0 };
        sign * cos_a.acos()
    };

    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = angle(1.0, 0.0, ux, uy);
    let mut dtheta = angle(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += TAU;
    }

    // Split into segments of at most 90 degrees and approximate each with a cubic Bezier.
    let segs = (dtheta.abs() / FRAC_PI_2).ceil().max(1.0) as usize;
    let delta = dtheta / segs as f32;
    let alpha = (4.0 / 3.0) * (delta * 0.25).tan();

    let mut t = theta1;
    for _ in 0..segs {
        let t_next = t + delta;
        let (sin_t, cos_t) = t.sin_cos();
        let (sin_n, cos_n) = t_next.sin_cos();

        let p1x = cos_t - alpha * sin_t;
        let p1y = sin_t + alpha * cos_t;
        let p2x = cos_n + alpha * sin_n;
        let p2y = sin_n - alpha * cos_n;

        let map = |px: f32, py: f32| -> (f32, f32) {
            let sx = rx * px;
            let sy = ry * py;
            (
                cos_phi * sx - sin_phi * sy + cx,
                sin_phi * sx + cos_phi * sy + cy,
            )
        };

        let (c1x, c1y) = map(p1x, p1y);
        let (c2x, c2y) = map(p2x, p2y);
        let (ex, ey) = map(cos_n, sin_n);
        pb.cubic_to(c1x, c1y, c2x, c2y, ex, ey);
        t = t_next;
    }
    let _ = PI;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_lucide_icons_parse_and_rasterize_cleanly() {
        assert_eq!(Icon::ALL.len(), 71);
        for &icon in Icon::ALL {
            for phys_size in [12u32, 16, 24, 32] {
                let mask = rasterize_icon_mask(icon, phys_size).unwrap_or_else(|| {
                    panic!(
                        "Lucide icon {:?} ({}) failed to rasterize at {}px",
                        icon,
                        icon.lucide_name(),
                        phys_size
                    )
                });
                assert_eq!(mask.len(), (phys_size * phys_size) as usize);
                let lit_pixels = mask.iter().filter(|&&a| a > 32).count();
                assert!(
                    lit_pixels >= 6,
                    "Lucide icon {:?} ({}) produced nearly empty mask ({lit_pixels} lit px) at {phys_size}px",
                    icon,
                    icon.lucide_name()
                );
            }
        }
    }

    #[test]
    fn compact_arc_flags_and_palette_filled_dots_parse() {
        // Test compact arc syntax with no spaces between flags and numbers.
        let p = parse_svg_path("M4 12a8 8 0 0116 0").expect("compact arc should parse");
        assert!(p.bounds().width() > 15.0);

        // Palette icon has 4 filled paint dots + 1 stroked body path.
        let (stroke_paths, fill_paths) = parse_lucide_svg(Icon::Palette.svg_source());
        assert_eq!(stroke_paths.len(), 5);
        assert_eq!(fill_paths.len(), 4);
    }
}
