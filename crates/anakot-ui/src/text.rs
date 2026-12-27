//! Crisp `cosmic-text` text shaping, wrapping, measurement, and shelf-packed
//! RGBA8 white+alpha glyph atlas (`[255, 255, 255, coverage]`) for
//! [`anakot_gpu::UiBatchRenderer::push_glyph`].

use anakot_gpu::{GpuContext, UiBatchRenderer, UiRect};
use cosmic_text::{
    Attrs, Buffer, CacheKey, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Weight,
    Wrap,
};
use std::collections::HashMap;

const INITIAL_ATLAS_SIZE: u32 = 1024;
const MAX_ATLAS_SIZE: u32 = 2048;
const GLYPH_PAD: u32 = 2;
const MAX_LAYOUT_CACHE_ENTRIES: usize = 1500;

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
            color: crate::theme::TEXT_PRIMARY,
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
    bold: bool,
    monospace: bool,
    wrap: bool,
}

#[derive(Debug, Clone)]
struct CachedGlyph {
    cache_key: CacheKey,
    x: f32,
    y: f32,
    line_y: f32,
    line_w: f32,
}

#[derive(Debug, Clone)]
struct CachedLayout {
    glyphs: Vec<CachedGlyph>,
    width: f32,
    height: f32,
}

/// CPU glyph rasterizer & dynamic RGBA8 atlas paired with `cosmic-text`.
pub struct TextRenderer {
    font_system: FontSystem,
    swash_cache: SwashCache,
    atlas_width: u32,
    atlas_height: u32,
    atlas_rgba: Vec<u8>,
    cursor_x: u32,
    cursor_y: u32,
    shelf_h: u32,
    glyphs: HashMap<CacheKey, AtlasEntry>,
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
        let atlas_width = INITIAL_ATLAS_SIZE;
        let atlas_height = INITIAL_ATLAS_SIZE;
        let mut atlas_rgba = vec![0u8; (atlas_width * atlas_height * 4) as usize];
        // Reserve texel (0, 0) as solid white opaque for safety.
        atlas_rgba[0..4].copy_from_slice(&[255, 255, 255, 255]);
        Self {
            font_system: FontSystem::new(),
            swash_cache: SwashCache::new(),
            atlas_width,
            atlas_height,
            atlas_rgba,
            cursor_x: 4,
            cursor_y: 1,
            shelf_h: 4,
            glyphs: HashMap::with_capacity(512),
            layout_cache: HashMap::with_capacity(256),
            atlas_version: 1,
        }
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

    /// Measure single-line `(width, height)` in logical pixels.
    pub fn measure_line(&mut self, text: &str, style: TextStyle) -> (f32, f32) {
        if text.is_empty() {
            return (0.0, style.line_height);
        }
        let layout = self.shape_cached(text, None, style, false);
        (layout.width, layout.height.max(style.line_height))
    }

    /// Measure wrapped text height for a given `max_width`.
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
            // Guard against zero-area clip intersections turning off clipping in shader.
            if rect.w <= 1.0 || rect.h <= 1.0 {
                return 0.0;
            }
            let fitted = self.fit_ellipsis(text, rect.w, style);
        let layout = self.shape_cached(&fitted, None, style, false);
        let y_offset = ((rect.h - style.line_height) * 0.5).max(0.0);
        ui.push_clip(rect);
        self.emit_layout(ui, UiRect::new(rect.x, rect.y + y_offset, rect.w, rect.h), &layout, style);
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

    /// Draw unwrapped text inside `rect` at exact top-left (used by stage overlays).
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
            let gx = (rect.x + align_dx + g.x + entry.left as f32).round();
            let gy = (rect.y + g.line_y + g.y - entry.top as f32).round();
            // Expand quad by 1px transparent border so ui_sdf.slang's box AA
            // never dims the outer stroke pixels of small crisp glyphs.
            let quad = UiRect::new(
                gx - 1.0,
                gy - 1.0,
                (entry.width + 2) as f32,
                (entry.height + 2) as f32,
            );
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
        let key = LayoutCacheKey {
            text: text.to_string(),
            font_size_tenth: (style.font_size.clamp(6.0, 200.0) * 10.0).round() as u32,
            line_height_tenth: (style.line_height.clamp(8.0, 260.0) * 10.0).round() as u32,
            max_width_px: max_width.map(|w| w.round().max(1.0) as u32).unwrap_or(0),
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

        let attrs = Attrs::new()
            .family(if style.monospace {
                Family::Monospace
            } else {
                Family::SansSerif
            })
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
                let phys = glyph.physical((0.0, 0.0), 1.0);
                glyphs.push(CachedGlyph {
                    cache_key: phys.cache_key,
                    x: phys.x as f32,
                    y: phys.y as f32,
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

        let u0 = (ax.saturating_sub(1)) as f32 / self.atlas_width as f32;
        let v0 = (ay.saturating_sub(1)) as f32 / self.atlas_height as f32;
        let u1 = (ax + gw + 1) as f32 / self.atlas_width as f32;
        let v1 = (ay + gh + 1) as f32 / self.atlas_height as f32;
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
            if self.atlas_width < MAX_ATLAS_SIZE {
                self.grow_atlas();
                return self.allocate_slot(w, h);
            }
            // Atlas full at max size: reset cleanly and re-pack on demand.
            self.reset_atlas();
            if self.cursor_x + need_w > self.atlas_width
                || self.cursor_y + need_h > self.atlas_height
            {
                return None;
            }
        }

        let x = self.cursor_x + GLYPH_PAD;
        let y = self.cursor_y + GLYPH_PAD;
        self.cursor_x += need_w;
        self.shelf_h = self.shelf_h.max(need_h);
        Some((x, y))
    }

    fn grow_atlas(&mut self) {
        let new_w = (self.atlas_width * 2).min(MAX_ATLAS_SIZE);
        let new_h = (self.atlas_height * 2).min(MAX_ATLAS_SIZE);
        let mut next = vec![0u8; (new_w * new_h * 4) as usize];
        for row in 0..self.atlas_height as usize {
            let src_start = row * self.atlas_width as usize * 4;
            let src_end = src_start + self.atlas_width as usize * 4;
            let dst_start = row * new_w as usize * 4;
            let dst_end = dst_start + self.atlas_width as usize * 4;
            next[dst_start..dst_end].copy_from_slice(&self.atlas_rgba[src_start..src_end]);
        }
        let sx = self.atlas_width as f32 / new_w as f32;
        let sy = self.atlas_height as f32 / new_h as f32;
        for entry in self.glyphs.values_mut() {
            entry.uv_rect[0] *= sx;
            entry.uv_rect[2] *= sx;
            entry.uv_rect[1] *= sy;
            entry.uv_rect[3] *= sy;
        }
        self.atlas_width = new_w;
        self.atlas_height = new_h;
        self.atlas_rgba = next;
        self.atlas_version += 1;
    }

    fn reset_atlas(&mut self) {
        self.atlas_rgba.fill(0);
        self.atlas_rgba[0..4].copy_from_slice(&[255, 255, 255, 255]);
        self.cursor_x = 4;
        self.cursor_y = 1;
        self.shelf_h = 4;
        self.glyphs.clear();
        self.atlas_version += 1;
    }
}
