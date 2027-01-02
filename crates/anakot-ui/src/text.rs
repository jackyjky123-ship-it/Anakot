//! Crisp `cosmic-text` HiDPI text shaping, wrapping, measurement, and
//! zero-glitch pre-allocated `2048×2048` RGBA8 white+alpha glyph atlas
//! (`[255, 255, 255, coverage]`) paired with `anakot-gpu`'s `FilterMode::Nearest`
//! 1:1 physical-pixel glyph shader.

use crate::icons::{rasterize_icon_mask, Icon};
use anakot_gpu::{GpuContext, UiBatchRenderer, UiRect};
use cosmic_text::{
    Attrs, Buffer, CacheKey, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Weight,
    Wrap,
};
use std::collections::HashMap;

const ATLAS_SIZE: u32 = 2048;
const GLYPH_PAD: u32 = 1;
const MAX_LAYOUT_CACHE_ENTRIES: usize = 2000;

/// Preferred Apple & clean sans-serif UI font family chain.
pub const UI_FONT_FALLBACK_CHAIN: &[&str] = &[
    "SF Pro Display",
    "SF Pro Text",
    "SF Pro",
    "Helvetica",
];

/// Preferred crisp tabular monospace font family chain.
pub const MONO_FONT_FALLBACK_CHAIN: &[&str] = &[
    "JetBrainsMono Nerd Font",
    "JetBrainsMono Nerd Font Mono",
    "JetBrains Mono",
];

/// Horizontal text alignment inside a target rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// Visual typography specification for a UI or stage text draw call.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    pub font_size: f32,
    pub line_height: f32,
    pub color: [f32; 4],
    pub bold: bool,
    pub monospace: bool,
    pub align: TextAlign,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            font_size: 13.0,
            line_height: 18.0,
            color: crate::theme::active_theme().text_primary,
            bold: false,
            monospace: false,
            align: TextAlign::Left,
        }
    }
}

impl TextStyle {
    pub fn ui(size: f32, color: [f32; 4]) -> Self {
        Self {
            font_size: size,
            line_height: (size * 1.35).round().max(size + 2.0),
            color,
            bold: false,
            monospace: false,
            align: TextAlign::Left,
        }
    }

    pub fn ui_bold(size: f32, color: [f32; 4]) -> Self {
        Self {
            bold: true,
            ..Self::ui(size, color)
        }
    }

    pub fn mono(size: f32, color: [f32; 4]) -> Self {
        Self {
            monospace: true,
            ..Self::ui(size, color)
        }
    }

    pub fn with_align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    pub fn with_line_height(mut self, line_height: f32) -> Self {
        self.line_height = line_height.max(self.font_size);
        self
    }
}

#[derive(Debug, Clone, Copy)]
struct AtlasEntry {
    uv_rect: [f32; 4],
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    is_color: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct LayoutCacheKey {
    text: String,
    font_size_tenth: u32,
    line_height_tenth: u32,
    max_width_px: u32,
    scale_hundredth: u32,
    bold: bool,
    monospace: bool,
    wrap: bool,
}

#[derive(Debug, Clone)]
struct CachedGlyph {
    cache_key: CacheKey,
    /// Physical-pixel X offset produced by `glyph.physical((0.0, 0.0), scale_factor)`.
    phys_x: f32,
    /// Physical-pixel Y offset produced by `glyph.physical((0.0, 0.0), scale_factor)`.
    phys_y: f32,
    /// Logical baseline Y from `layout_runs`.
    line_y: f32,
    /// Logical line width from `layout_runs`.
    line_w: f32,
}

#[derive(Debug, Clone)]
struct CachedLayout {
    glyphs: Vec<CachedGlyph>,
    width: f32,
    height: f32,
}

/// CPU glyph rasterizer & pre-allocated `2048×2048` RGBA8 atlas paired with
/// `cosmic-text`. Never grows or resets mid-frame; any atlas reset is deferred
/// cleanly to [`Self::begin_frame`] before new frame glyphs are queued.
pub struct TextRenderer {
    font_system: FontSystem,
    swash_cache: SwashCache,
    ui_family_name: Option<String>,
    mono_family_name: Option<String>,
    scale_factor: f32,
    atlas_width: u32,
    atlas_height: u32,
    atlas_rgba: Vec<u8>,
    cursor_x: u32,
    cursor_y: u32,
    shelf_h: u32,
    needs_reset_next_frame: bool,
    glyphs: HashMap<CacheKey, AtlasEntry>,
    /// Static full-color RGBA bitmaps (e.g. the brand logo) packed into the
    /// same GPU atlas as glyphs. Cleared whenever the atlas is reset.
    image_entries: HashMap<String, AtlasEntry>,
    /// Rasterized Lucide icon alpha masks cached by `(Icon, physical_px_size)`.
    /// Cleared whenever the atlas is reset (e.g. HiDPI scale change).
    icon_entries: HashMap<(Icon, u32), AtlasEntry>,
    layout_cache: HashMap<LayoutCacheKey, CachedLayout>,
    atlas_version: u64,
}

impl Default for TextRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl TextRenderer {
    pub fn new() -> Self {
        let atlas_width = ATLAS_SIZE;
        let atlas_height = ATLAS_SIZE;
        let mut atlas_rgba = vec![0u8; (atlas_width * atlas_height * 4) as usize];
        // Reserve texel (0, 0) as solid white opaque for safety.
        atlas_rgba[0..4].copy_from_slice(&[255, 255, 255, 255]);
        let font_system = FontSystem::new();
        let available: Vec<String> = font_system
            .db()
            .faces()
            .flat_map(|face| face.families.iter().map(|(name, _)| name.clone()))
            .collect();
        let avail_refs: Vec<&str> = available.iter().map(String::as_str).collect();
        let ui_family_name = Self::select_preferred_family(&avail_refs, UI_FONT_FALLBACK_CHAIN);
        let mono_family_name = Self::select_preferred_family(&avail_refs, MONO_FONT_FALLBACK_CHAIN);
        Self {
            font_system,
            swash_cache: SwashCache::new(),
            ui_family_name,
            mono_family_name,
            scale_factor: 1.0,
            atlas_width,
            atlas_height,
            atlas_rgba,
            cursor_x: 4,
            cursor_y: 1,
            shelf_h: 4,
            needs_reset_next_frame: false,
            glyphs: HashMap::with_capacity(1024),
            image_entries: HashMap::new(),
            icon_entries: HashMap::with_capacity(128),
            layout_cache: HashMap::with_capacity(512),
            atlas_version: 1,
        }
    }

    /// Resolve the highest-priority font family present in `available` using
    /// case-insensitive matching against `candidates`.
    pub fn select_preferred_family(available: &[&str], candidates: &[&str]) -> Option<String> {
        for &cand in candidates {
            if let Some(&matched) = available
                .iter()
                .find(|&&fam| fam.eq_ignore_ascii_case(cand))
            {
                return Some(matched.to_string());
            }
        }
        None
    }

    /// Active preferred UI font family (e.g. `Some("SF Pro Display")`), or `None`
    /// when falling back to generic `Family::SansSerif`.
    pub fn resolved_ui_family(&self) -> Option<&str> {
        self.ui_family_name.as_deref()
    }

    /// Active preferred monospace font family (e.g. `Some("JetBrainsMono Nerd Font")`),
    /// or `None` when falling back to generic `Family::Monospace`.
    pub fn resolved_mono_family(&self) -> Option<&str> {
        self.mono_family_name.as_deref()
    }

    /// Update the active HiDPI scale factor (`1.0..=4.0`). When scale changes,
    /// invalidates shaped layout caches and schedules a clean deferred atlas reset
    /// on the next [`Self::begin_frame`] (never mutating UVs mid-frame).
    pub fn set_scale_factor(&mut self, scale_factor: f32) {
        let clamped = if scale_factor.is_finite() {
            scale_factor.clamp(1.0, 4.0)
        } else {
            1.0
        };
        if (clamped - self.scale_factor).abs() > 0.005 {
            self.scale_factor = clamped;
            self.layout_cache.clear();
            self.needs_reset_next_frame = true;
        }
    }

    pub fn scale_factor(&self) -> f32 {
        self.scale_factor
    }

    /// Call once at the start of every frame BEFORE emitting any text quads.
    /// Performs any deferred atlas reset cleanly so queued glyph UVs inside a
    /// frame can never be corrupted.
    pub fn begin_frame(&mut self) {
        if self.needs_reset_next_frame {
            self.reset_atlas();
            self.needs_reset_next_frame = false;
        }
    }

    pub fn needs_reset_next_frame(&self) -> bool {
        self.needs_reset_next_frame
    }

    /// Upload the RGBA8 glyph atlas to `ui` if any new glyphs were rasterized
    /// since `synced_version`.
    pub fn sync_atlas(&self, ctx: &GpuContext, ui: &mut UiBatchRenderer, synced_version: &mut u64) {
        if *synced_version != self.atlas_version {
            ui.upload_atlas_rgba8(ctx, self.atlas_width, self.atlas_height, &self.atlas_rgba);
            *synced_version = self.atlas_version;
        }
    }

    pub fn atlas_version(&self) -> u64 {
        self.atlas_version
    }

    pub fn atlas_dimensions(&self) -> (u32, u32) {
        (self.atlas_width, self.atlas_height)
    }

    /// Pack a full-color RGBA8 bitmap into the shared UI atlas and return its
    /// normalized `[u0, v0, u1, v1]` UV rect for [`UiBatchRenderer::push_textured_quad`].
    ///
    /// Entries are cached by `key` until the atlas is reset (HiDPI scale change
    /// or atlas exhaustion), after which calling this method again re-registers
    /// the bitmap automatically. A 1px edge-replicated border is written around
    /// the image so linear filtering never bleeds neighboring glyphs into it.
    pub fn register_rgba_image(
        &mut self,
        key: &str,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Option<[f32; 4]> {
        if let Some(entry) = self.image_entries.get(key) {
            return Some(entry.uv_rect);
        }
        if width == 0 || height == 0 || rgba.len() != (width as usize * height as usize * 4) {
            return None;
        }
        let (ax, ay) = self.allocate_slot(width, height)?;
        let aw = self.atlas_width as usize;
        let ah = self.atlas_height as usize;
        let w = width as usize;
        let h = height as usize;
        for row in -1..=h as isize {
            let sy = row.clamp(0, h as isize - 1) as usize;
            let dy = (ay as isize + row).clamp(0, ah as isize - 1) as usize;
            for col in -1..=w as isize {
                let sx = col.clamp(0, w as isize - 1) as usize;
                let dx = (ax as isize + col).clamp(0, aw as isize - 1) as usize;
                let src = (sy * w + sx) * 4;
                let dst = (dy * aw + dx) * 4;
                self.atlas_rgba[dst..dst + 4].copy_from_slice(&rgba[src..src + 4]);
            }
        }
        let u0 = ax as f32 / self.atlas_width as f32;
        let v0 = ay as f32 / self.atlas_height as f32;
        let u1 = (ax + width) as f32 / self.atlas_width as f32;
        let v1 = (ay + height) as f32 / self.atlas_height as f32;
        let entry = AtlasEntry {
            uv_rect: [u0, v0, u1, v1],
            left: 0,
            top: 0,
            width,
            height,
            is_color: true,
        };
        self.image_entries.insert(key.to_string(), entry);
        self.atlas_version += 1;
        Some(entry.uv_rect)
    }

    /// Rasterize (and cache) an official Lucide [`Icon`] at 1:1 physical pixels
    /// inside the shared RGBA8 glyph atlas and emit a crisp tinted quad centered
    /// in `rect`.
    pub fn draw_icon(
        &mut self,
        ui: &mut UiBatchRenderer,
        icon: Icon,
        rect: UiRect,
        color: [f32; 4],
    ) {
        let logical_size = rect.w.min(rect.h);
        if logical_size <= 2.0 || color[3] <= 0.001 {
            return;
        }
        let scale = self.scale_factor;
        let phys_size = (logical_size * scale).round().clamp(8.0, 256.0) as u32;
        let Some(entry) = self.ensure_icon(icon, phys_size) else {
            return;
        };
        let draw_w = entry.width as f32 / scale;
        let draw_h = entry.height as f32 / scale;
        let gx = ((rect.x + (rect.w - draw_w) * 0.5) * scale).round() / scale;
        let gy = ((rect.y + (rect.h - draw_h) * 0.5) * scale).round() / scale;
        ui.push_glyph(UiRect::new(gx, gy, draw_w, draw_h), entry.uv_rect, color);
    }

    fn ensure_icon(&mut self, icon: Icon, phys_size: u32) -> Option<AtlasEntry> {
        if let Some(entry) = self.icon_entries.get(&(icon, phys_size)).copied() {
            return Some(entry);
        }
        let mask = rasterize_icon_mask(icon, phys_size)?;
        let (ax, ay) = self.allocate_slot(phys_size, phys_size)?;
        let aw = self.atlas_width as usize;
        let sz = phys_size as usize;
        for row in 0..sz {
            for col in 0..sz {
                let cov = mask[row * sz + col];
                let dst = ((ay as usize + row) * aw + (ax as usize + col)) * 4;
                self.atlas_rgba[dst] = 255;
                self.atlas_rgba[dst + 1] = 255;
                self.atlas_rgba[dst + 2] = 255;
                self.atlas_rgba[dst + 3] = cov;
            }
        }
        let u0 = ax as f32 / self.atlas_width as f32;
        let v0 = ay as f32 / self.atlas_height as f32;
        let u1 = (ax + phys_size) as f32 / self.atlas_width as f32;
        let v1 = (ay + phys_size) as f32 / self.atlas_height as f32;
        let entry = AtlasEntry {
            uv_rect: [u0, v0, u1, v1],
            left: 0,
            top: 0,
            width: phys_size,
            height: phys_size,
            is_color: false,
        };
        self.icon_entries.insert((icon, phys_size), entry);
        self.atlas_version += 1;
        Some(entry)
    }

    /// Measure single-line `(width, height)` in **logical** pixels (invariant across 1.0x / 2.0x HiDPI).
    pub fn measure_line(&mut self, text: &str, style: TextStyle) -> (f32, f32) {
        if text.is_empty() {
            return (0.0, style.line_height);
        }
        let layout = self.shape_cached(text, None, style, false);
        (layout.width, layout.height.max(style.line_height))
    }

    /// Measure wrapped text height in **logical** pixels for a given `max_width`.
    pub fn measure_wrapped_height(&mut self, text: &str, max_width: f32, style: TextStyle) -> f32 {
        if text.is_empty() {
            return style.line_height;
        }
        let layout = self.shape_cached(text, Some(max_width.max(16.0)), style, true);
        layout.height.max(style.line_height)
    }

    /// Draw single-line text vertically centered inside `rect`, clipping to `rect`
    /// and truncating with `…` if wider than `rect.w`.
    pub fn draw_label(
        &mut self,
        ui: &mut UiBatchRenderer,
        rect: UiRect,
        text: &str,
        style: TextStyle,
    ) -> f32 {
        if text.is_empty() || rect.w <= 2.0 || rect.h <= 2.0 {
            return 0.0;
        }
        let fitted = self.fit_ellipsis(text, rect.w, style);
        let layout = self.shape_cached(&fitted, None, style, false);
        let y_offset = ((rect.h - style.line_height) * 0.5).max(0.0);
        ui.push_clip(rect);
        self.emit_layout(
            ui,
            UiRect::new(rect.x, rect.y + y_offset, rect.w, rect.h),
            &layout,
            style,
        );
        ui.pop_clip();
        layout.width
    }

    /// Draw wrapped multiline text inside `rect` (top-aligned, clipped to `rect`).
    /// Returns the total rendered text height in logical pixels.
    pub fn draw_wrapped(
        &mut self,
        ui: &mut UiBatchRenderer,
        rect: UiRect,
        text: &str,
        style: TextStyle,
    ) -> f32 {
        if text.is_empty() || rect.w <= 4.0 || rect.h <= 2.0 {
            return 0.0;
        }
        let layout = self.shape_cached(text, Some(rect.w), style, true);
        ui.push_clip(rect);
        self.emit_layout(ui, rect, &layout, style);
        ui.pop_clip();
        layout.height
    }

    /// Draw stage text inside `rect` at exact top-left (used by preview stage overlays).
    pub fn draw_stage_text(
        &mut self,
        ui: &mut UiBatchRenderer,
        rect: UiRect,
        text: &str,
        style: TextStyle,
    ) {
        if text.is_empty() || rect.w <= 2.0 || rect.h <= 2.0 {
            return;
        }
        let layout = self.shape_cached(text, Some(rect.w), style, true);
        ui.push_clip(rect);
        self.emit_layout(ui, rect, &layout, style);
        ui.pop_clip();
    }

    fn fit_ellipsis(&mut self, text: &str, max_width: f32, style: TextStyle) -> String {
        let (w, _) = self.measure_line(text, style);
        if w <= max_width + 1.0 {
            return text.to_string();
        }
        let chars: Vec<char> = text.chars().collect();
        if chars.len() <= 2 {
            return "…".to_string();
        }
        let mut lo = 0usize;
        let mut hi = chars.len();
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            let mut candidate: String = chars[..mid].iter().collect();
            candidate.push('…');
            let (cw, _) = self.measure_line(&candidate, style);
            if cw <= max_width {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let mut out: String = chars[..lo].iter().collect();
        out.push('…');
        out
    }

    fn emit_layout(
        &mut self,
        ui: &mut UiBatchRenderer,
        rect: UiRect,
        layout: &CachedLayout,
        style: TextStyle,
    ) {
        let scale = self.scale_factor;
        for g in &layout.glyphs {
            let Some(entry) = self.ensure_glyph(g.cache_key) else {
                continue;
            };
            if entry.width == 0 || entry.height == 0 {
                continue;
            }
            let align_dx = match style.align {
                TextAlign::Left => 0.0,
                TextAlign::Center => ((rect.w - g.line_w) * 0.5).max(0.0),
                TextAlign::Right => (rect.w - g.line_w).max(0.0),
            };
            // Snap baseline origin & glyph placement to exact physical pixel grid so
            // `FilterMode::Nearest` samples 1:1 texels with zero blur at any HiDPI scale.
            let origin_x_phys = ((rect.x + align_dx) * scale).round();
            let origin_y_phys = ((rect.y + g.line_y) * scale).round();
            let gx = (origin_x_phys + g.phys_x + entry.left as f32).round() / scale;
            let gy = (origin_y_phys + g.phys_y - entry.top as f32).round() / scale;
            let gw = entry.width as f32 / scale;
            let gh = entry.height as f32 / scale;

            let quad = UiRect::new(gx, gy, gw, gh);
            if entry.is_color {
                ui.push_textured_quad(quad, entry.uv_rect, [1.0, 1.0, 1.0, style.color[3]], 0.0);
            } else {
                ui.push_glyph(quad, entry.uv_rect, style.color);
            }
        }
    }

    fn shape_cached(
        &mut self,
        text: &str,
        max_width: Option<f32>,
        style: TextStyle,
        wrap: bool,
    ) -> CachedLayout {
        let scale = self.scale_factor;
        let key = LayoutCacheKey {
            text: text.to_string(),
            font_size_tenth: (style.font_size.clamp(6.0, 200.0) * 10.0).round() as u32,
            line_height_tenth: (style.line_height.clamp(8.0, 260.0) * 10.0).round() as u32,
            max_width_px: max_width.map(|w| w.round().max(1.0) as u32).unwrap_or(0),
            scale_hundredth: (scale * 100.0).round() as u32,
            bold: style.bold,
            monospace: style.monospace,
            wrap,
        };
        if let Some(hit) = self.layout_cache.get(&key) {
            return hit.clone();
        }
        if self.layout_cache.len() >= MAX_LAYOUT_CACHE_ENTRIES {
            self.layout_cache.clear();
        }

        let metrics = Metrics::new(style.font_size.clamp(6.0, 200.0), style.line_height.max(8.0));
        let mut buffer = Buffer::new(&mut self.font_system, metrics);
        buffer.set_wrap(
            &mut self.font_system,
            if wrap { Wrap::WordOrGlyph } else { Wrap::None },
        );
        buffer.set_size(&mut self.font_system, max_width, None);

        let family = if style.monospace {
            self.mono_family_name
                .as_deref()
                .map(Family::Name)
                .unwrap_or(Family::Monospace)
        } else {
            self.ui_family_name
                .as_deref()
                .map(Family::Name)
                .unwrap_or(Family::SansSerif)
        };
        let attrs = Attrs::new()
            .family(family)
            .weight(if style.bold {
                Weight::SEMIBOLD
            } else {
                Weight::NORMAL
            });
        buffer.set_text(&mut self.font_system, text, attrs, Shaping::Advanced);
        buffer.shape_until_scroll(&mut self.font_system, false);

        let mut glyphs = Vec::new();
        let mut max_line_w = 0.0_f32;
        let mut lines_count = 0usize;

        for run in buffer.layout_runs() {
            lines_count += 1;
            max_line_w = max_line_w.max(run.line_w);
            for glyph in run.glyphs.iter() {
                let phys = glyph.physical((0.0, 0.0), scale);
                glyphs.push(CachedGlyph {
                    cache_key: phys.cache_key,
                    phys_x: phys.x as f32,
                    phys_y: phys.y as f32,
                    line_y: run.line_y,
                    line_w: run.line_w,
                });
            }
        }

        let height = (lines_count.max(1) as f32) * style.line_height;
        let layout = CachedLayout {
            glyphs,
            width: max_line_w,
            height,
        };
        self.layout_cache.insert(key, layout.clone());
        layout
    }

    fn ensure_glyph(&mut self, key: CacheKey) -> Option<AtlasEntry> {
        if let Some(entry) = self.glyphs.get(&key).copied() {
            return Some(entry);
        }
        let image = self
            .swash_cache
            .get_image(&mut self.font_system, key)
            .clone()?;
        let gw = image.placement.width;
        let gh = image.placement.height;
        if gw == 0 || gh == 0 {
            let empty = AtlasEntry {
                uv_rect: [0.0; 4],
                left: image.placement.left,
                top: image.placement.top,
                width: 0,
                height: 0,
                is_color: false,
            };
            self.glyphs.insert(key, empty);
            return Some(empty);
        }

        let (ax, ay) = self.allocate_slot(gw, gh)?;

        let is_color = matches!(image.content, SwashContent::Color);
        let aw = self.atlas_width as usize;
        match image.content {
            SwashContent::Mask => {
                for row in 0..gh as usize {
                    for col in 0..gw as usize {
                        let cov = image.data[row * gw as usize + col];
                        let dst = ((ay as usize + row) * aw + (ax as usize + col)) * 4;
                        self.atlas_rgba[dst] = 255;
                        self.atlas_rgba[dst + 1] = 255;
                        self.atlas_rgba[dst + 2] = 255;
                        self.atlas_rgba[dst + 3] = cov;
                    }
                }
            }
            SwashContent::SubpixelMask => {
                for row in 0..gh as usize {
                    for col in 0..gw as usize {
                        let src = (row * gw as usize + col) * 3;
                        let cov = ((image.data[src] as u16
                            + image.data[src + 1] as u16
                            + image.data[src + 2] as u16)
                            / 3) as u8;
                        let dst = ((ay as usize + row) * aw + (ax as usize + col)) * 4;
                        self.atlas_rgba[dst] = 255;
                        self.atlas_rgba[dst + 1] = 255;
                        self.atlas_rgba[dst + 2] = 255;
                        self.atlas_rgba[dst + 3] = cov;
                    }
                }
            }
            SwashContent::Color => {
                for row in 0..gh as usize {
                    for col in 0..gw as usize {
                        let src = (row * gw as usize + col) * 4;
                        let dst = ((ay as usize + row) * aw + (ax as usize + col)) * 4;
                        self.atlas_rgba[dst..dst + 4]
                            .copy_from_slice(&image.data[src..src + 4]);
                    }
                }
            }
        }

        // Exact [ax..ax+gw] UVs with ZERO extra padding — pairs 1:1 with
        // FilterMode::Nearest and ui_sdf.slang's 0px glyph quad bounds!
        let u0 = ax as f32 / self.atlas_width as f32;
        let v0 = ay as f32 / self.atlas_height as f32;
        let u1 = (ax + gw) as f32 / self.atlas_width as f32;
        let v1 = (ay + gh) as f32 / self.atlas_height as f32;
        let entry = AtlasEntry {
            uv_rect: [u0, v0, u1, v1],
            left: image.placement.left,
            top: image.placement.top,
            width: gw,
            height: gh,
            is_color,
        };
        self.glyphs.insert(key, entry);
        self.atlas_version += 1;
        Some(entry)
    }

    fn allocate_slot(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        let need_w = w + GLYPH_PAD * 2;
        let need_h = h + GLYPH_PAD * 2;

        if self.cursor_x + need_w > self.atlas_width {
            self.cursor_x = GLYPH_PAD;
            self.cursor_y += self.shelf_h + GLYPH_PAD;
            self.shelf_h = 0;
        }

        if self.cursor_y + need_h > self.atlas_height {
            // NEVER reset or resize mid-frame (would corrupt UVs already queued this frame).
            // Defer clean reset to `begin_frame()` on the next frame!
            self.needs_reset_next_frame = true;
            return None;
        }

        let x = self.cursor_x + GLYPH_PAD;
        let y = self.cursor_y + GLYPH_PAD;
        self.cursor_x += need_w;
        self.shelf_h = self.shelf_h.max(need_h);
        Some((x, y))
    }

    fn reset_atlas(&mut self) {
        self.atlas_rgba.fill(0);
        self.atlas_rgba[0..4].copy_from_slice(&[255, 255, 255, 255]);
        self.cursor_x = 4;
        self.cursor_y = 1;
        self.shelf_h = 4;
        self.glyphs.clear();
        self.image_entries.clear();
        self.icon_entries.clear();
        self.atlas_version += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidpi_scale_factor_preserves_logical_measurements_and_defers_atlas_reset() {
        let mut tr = TextRenderer::new();
        assert_eq!(tr.atlas_dimensions(), (2048, 2048));
        assert!(!tr.needs_reset_next_frame());

        let style = TextStyle::ui(13.0, [1.0, 1.0, 1.0, 1.0]);
        let (w1, h1) = tr.measure_line("Anakot Native Studio", style);
        let wrap1 = tr.measure_wrapped_height("One two three four five six seven", 90.0, style);

        // Switching to 2.0x HiDPI schedules deferred reset rather than mutating atlas mid-frame.
        let ver_before = tr.atlas_version();
        tr.set_scale_factor(2.0);
        assert!(tr.needs_reset_next_frame());
        assert_eq!(
            tr.atlas_version(),
            ver_before,
            "atlas must not reset mid-frame on scale change"
        );

        // Clean reset runs inside begin_frame() before any frame glyphs are queued.
        tr.begin_frame();
        assert!(!tr.needs_reset_next_frame());
        assert_eq!(tr.atlas_version(), ver_before + 1);

        // Logical dimensions stay identical at 2.0x HiDPI!
        let (w2, h2) = tr.measure_line("Anakot Native Studio", style);
        let wrap2 = tr.measure_wrapped_height("One two three four five six seven", 90.0, style);
        assert!((w1 - w2).abs() < 0.5, "w1={w1} w2={w2}");
        assert!((h1 - h2).abs() < 0.5, "h1={h1} h2={h2}");
        assert!((wrap1 - wrap2).abs() < 0.5, "wrap1={wrap1} wrap2={wrap2}");

        // Exhausting atlas space mid-frame defers reset to next begin_frame() without corrupting UVs.
        assert!(tr.allocate_slot(1800, 1800).is_some());
        let v_before_overflow = tr.atlas_version();
        assert!(tr.allocate_slot(1800, 1800).is_none());
        assert!(tr.needs_reset_next_frame());
        assert_eq!(tr.atlas_version(), v_before_overflow);

        tr.begin_frame();
        assert!(!tr.needs_reset_next_frame());
        assert_eq!(tr.atlas_version(), v_before_overflow + 1);
    }

    #[test]
    fn register_rgba_image_packs_atlas_and_recovers_after_reset() {
        let mut tr = TextRenderer::new();
        let rgba: Vec<u8> = [0xcb, 0xa6, 0xf7, 0xff].repeat(16 * 16);
        assert!(tr.register_rgba_image("logo", 16, 16, &rgba[..10]).is_none());
        let uv = tr
            .register_rgba_image("logo", 16, 16, &rgba)
            .expect("logo image should fit in the atlas");
        assert!(uv[0] >= 0.0 && uv[2] <= 1.0 && uv[1] >= 0.0 && uv[3] <= 1.0);
        let ver = tr.atlas_version();
        assert_eq!(tr.register_rgba_image("logo", 16, 16, &rgba), Some(uv));
        assert_eq!(tr.atlas_version(), ver, "cached bitmap must not re-upload");

        tr.set_scale_factor(2.0);
        tr.begin_frame();
        assert!(
            tr.register_rgba_image("logo", 16, 16, &rgba).is_some(),
            "bitmap must be re-packable after a deferred atlas reset"
        );
    }

    #[test]
    fn sf_pro_display_font_resolution_and_fallback_chain() {
        // Exact priority ordering: SF Pro Display > SF Pro Text > SF Pro > Helvetica > None
        assert_eq!(
            TextRenderer::select_preferred_family(
                &["Helvetica", "SF Pro Text", "SF Pro Display"],
                UI_FONT_FALLBACK_CHAIN,
            )
            .as_deref(),
            Some("SF Pro Display")
        );
        assert_eq!(
            TextRenderer::select_preferred_family(
                &["Helvetica", "SF Pro Text"],
                UI_FONT_FALLBACK_CHAIN,
            )
            .as_deref(),
            Some("SF Pro Text")
        );
        assert_eq!(
            TextRenderer::select_preferred_family(&["Helvetica"], UI_FONT_FALLBACK_CHAIN)
                .as_deref(),
            Some("Helvetica")
        );
        assert_eq!(
            TextRenderer::select_preferred_family(&["DejaVu Sans"], UI_FONT_FALLBACK_CHAIN),
            None
        );

        // Monospace priority ordering: JetBrainsMono Nerd Font > JetBrains Mono > None
        assert_eq!(
            TextRenderer::select_preferred_family(
                &["JetBrains Mono", "JetBrainsMono Nerd Font"],
                MONO_FONT_FALLBACK_CHAIN,
            )
            .as_deref(),
            Some("JetBrainsMono Nerd Font")
        );

        // Live FontSystem check: shaping both normal & bold UI text and mono timecodes works cleanly.
        let mut tr = TextRenderer::new();
        let (uw, uh) = tr.measure_line("Anakot Studio SF Pro", TextStyle::ui(13.0, [1.0; 4]));
        let (bw, _) = tr.measure_line("Anakot Studio Bold", TextStyle::ui_bold(13.0, [1.0; 4]));
        let (mw, _) = tr.measure_line("00:01:12.24", TextStyle::mono(12.0, [1.0; 4]));
        assert!(uw > 40.0 && uh >= 13.0);
        assert!(bw > 40.0);
        assert!(mw > 30.0);
    }

    #[test]
    fn lucide_icon_atlas_caches_and_recovers_after_hidpi_reset() {
        let mut tr = TextRenderer::new();
        let entry1 = tr
            .ensure_icon(Icon::Settings, 16)
            .expect("Lucide settings icon should pack into atlas");
        assert_eq!((entry1.width, entry1.height), (16, 16));
        assert!(!entry1.is_color);
        let ver = tr.atlas_version();

        // Repeated lookup at the same physical size is a zero-upload cache hit.
        let entry2 = tr.ensure_icon(Icon::Settings, 16).unwrap();
        assert_eq!(entry1.uv_rect, entry2.uv_rect);
        assert_eq!(tr.atlas_version(), ver);

        // HiDPI scale change resets the atlas on next begin_frame and re-packs cleanly.
        tr.set_scale_factor(2.0);
        tr.begin_frame();
        let entry_2x = tr
            .ensure_icon(Icon::Settings, 32)
            .expect("Lucide settings icon should re-pack at 2x after reset");
        assert_eq!((entry_2x.width, entry_2x.height), (32, 32));
    }
}
