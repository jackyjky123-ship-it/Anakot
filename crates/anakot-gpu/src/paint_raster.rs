//! Pure-Rust CPU vector rasterizer for `StripType::Paint`:
//! - `perfect-freehand` stroke outline polygon generator (streamline smoothing,
//!   pressure/velocity thinning, simplification, subdivision, start/end caps,
//!   and `PaintTaperMode` None/Full/Distance).
//! - `tiny-skia` antialiased rasterization of even-odd fills (solid color or
//!   repeating rotated PNG image textures) and strokes with `PaintTransform`
//!   plus optional preview onion-skin tinting (prev = red/peach, next = blue/cyan).
//! - Content-hashed [`PaintRasterCache`] returning straight RGBA8 bytes ready
//!   for upload into [`crate::StageCompositor`].

use anakot_core::paint::{
    PaintDrawing, PaintPaletteEntry, PaintPoint, PaintStrokeOptions, PaintTaperMode,
    PaintTransform, ResolvedPaintFrame,
};
use std::collections::{HashMap, VecDeque};
use std::f32::consts::{PI, TAU};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tiny_skia::{
    Color, FillRule, FilterQuality, Paint, PathBuilder, Pattern, Pixmap, PremultipliedColorU8,
    Shader, SpreadMode, Transform,
};

/// Translucent warm red/peach tint used for previous onion-skin frame.
pub const ONION_PREV_TINT: [f32; 4] = [0.953, 0.545, 0.659, 0.34];
/// Translucent cool blue/cyan tint used for next onion-skin frame.
pub const ONION_NEXT_TINT: [f32; 4] = [0.455, 0.780, 0.925, 0.34];

const MAX_CACHED_FRAMES: usize = 32;

/// Preview onion-skin visibility toggles passed into [`PaintRasterCache`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct PaintOnionSkinFlags {
    pub show_prev: bool,
    pub show_next: bool,
}

impl PaintOnionSkinFlags {
    pub const NONE: Self = Self {
        show_prev: false,
        show_next: false,
    };

    pub const fn to_bits(self) -> u8 {
        (self.show_prev as u8) | ((self.show_next as u8) << 1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct PaintCacheKey {
    revision: u64,
    params_hash: u64,
    width: u32,
    height: u32,
    onion_bits: u8,
}

#[derive(Debug, Clone)]
struct StrokeSample {
    pt: [f32; 2],
    pressure: f32,
    vector: [f32; 2],
    running_length: f32,
}

// ============================================================================
// Perfect-Freehand Stroke Outline Generator
// ============================================================================

/// Generate a closed outline polygon for a freehand stroke using the
/// `perfect-freehand` algorithm (simplification, subdivision, streamline
/// smoothing, pressure/velocity thinning, corner smoothing, start/end caps,
/// and `PaintTaperMode` None/Full/Distance).
pub fn generate_stroke_outline(
    raw_points: &[PaintPoint],
    options: &PaintStrokeOptions,
    width_scale: f32,
) -> Vec<[f32; 2]> {
    if raw_points.is_empty() {
        return Vec::new();
    }

    let size = (options.width * width_scale.clamp(0.05, 16.0)).clamp(0.5, 1024.0);
    let thinning = options.thinning.clamp(-1.0, 1.0);
    let smoothing = options.smoothing.clamp(0.0, 1.0);
    let streamline = options.streamline.clamp(0.0, 1.0);

    // 1. Optional Ramer-Douglas-Peucker simplification.
    let mut pts: Vec<PaintPoint> = if options.simplification_tolerance > 0.01
        && raw_points.len() > 2
    {
        simplify_paint_points(raw_points, options.simplification_tolerance)
    } else {
        raw_points.to_vec()
    };

    // 2. Optional max-spacing subdivision.
    if options.max_subdivision_spacing >= 1.0 && pts.len() >= 2 {
        pts = subdivide_paint_points(&pts, options.max_subdivision_spacing);
    }

    if pts.is_empty() {
        return Vec::new();
    }

    // Single-point dot fallback.
    if pts.len() == 1 {
        let p = pts[0];
        let pressure = p.pressure.unwrap_or(0.5).clamp(0.0, 1.0);
        let r = compute_stroke_radius(size, thinning, pressure);
        return build_circle_polygon([p.x, p.y], r, 16);
    }

    // 3. Streamline smoothing + running length & pressure estimation.
    let t = 0.15 + (1.0 - streamline) * 0.85;
    let mut samples: Vec<StrokeSample> = Vec::with_capacity(pts.len() + 2);

    let first = pts[0];
    let mut prev_pos = [first.x, first.y];
    let mut prev_pressure = first.pressure.unwrap_or(0.5).clamp(0.0, 1.0);
    let mut running_length = 0.0f32;

    samples.push(StrokeSample {
        pt: prev_pos,
        pressure: prev_pressure,
        vector: [1.0, 0.0],
        running_length: 0.0,
    });

    for (idx, pt) in pts.iter().enumerate().skip(1) {
        let is_last = idx + 1 == pts.len();
        let next_pos = if is_last {
            [pt.x, pt.y]
        } else {
            [
                prev_pos[0] + (pt.x - prev_pos[0]) * t,
                prev_pos[1] + (pt.y - prev_pos[1]) * t,
            ]
        };

        let dx = next_pos[0] - prev_pos[0];
        let dy = next_pos[1] - prev_pos[1];
        let dist = dx.hypot(dy);
        if dist <= 1e-4 && !is_last {
            continue;
        }

        let vector = if dist > 1e-5 {
            [dx / dist, dy / dist]
        } else {
            samples.last().map(|s| s.vector).unwrap_or([1.0, 0.0])
        };

        let pressure = match pt.pressure {
            Some(p) => p.clamp(0.0, 1.0),
            None => {
                // Simulate pressure inversely proportional to pointer speed.
                let sp = (dist / size.max(1.0)).min(1.0);
                let rp = (1.0 - sp).min(1.0);
                (prev_pressure + (rp - prev_pressure) * (sp * 0.275)).clamp(0.0, 1.0)
            }
        };

        running_length += dist;
        samples.push(StrokeSample {
            pt: next_pos,
            pressure,
            vector,
            running_length,
        });
        prev_pos = next_pos;
        prev_pressure = pressure;
    }

    if samples.len() >= 2 {
        samples[0].vector = samples[1].vector;
    }

    let total_length = samples.last().map(|s| s.running_length).unwrap_or(0.0);
    if total_length <= 0.25 || samples.len() < 2 {
        let center = samples[0].pt;
        let r = compute_stroke_radius(size, thinning, samples[0].pressure);
        return build_circle_polygon(center, r, 16);
    }

    // 4. Compute taper spans.
    let (taper_start, taper_end) = match options.taper_mode {
        PaintTaperMode::None => (0.0f32, 0.0f32),
        PaintTaperMode::Full => (total_length * 0.5, total_length * 0.5),
        PaintTaperMode::Distance => {
            let d = options.taper_distance.max(0.0).min(total_length * 0.5);
            (d, d)
        }
    };

    // 5. Walk samples and generate left/right offset ribs.
    let min_dist_sq = (size * smoothing).powi(2);
    let mut left_pts: Vec<[f32; 2]> = Vec::with_capacity(samples.len());
    let mut right_pts: Vec<[f32; 2]> = Vec::with_capacity(samples.len());
    let mut prev_left = samples[0].pt;
    let mut prev_right = samples[0].pt;
    let mut prev_vec = samples[0].vector;
    let mut first_radius = compute_stroke_radius(size, thinning, samples[0].pressure);
    let mut last_radius = first_radius;

    let n = samples.len();
    for (i, s) in samples.iter().enumerate() {
        let is_first = i == 0;
        let is_last = i + 1 == n;

        let mut radius = compute_stroke_radius(size, thinning, s.pressure);

        // Apply start/end tapering smoothly.
        if taper_start > 1e-4 && s.running_length < taper_start {
            let u = (s.running_length / taper_start).clamp(0.0, 1.0);
            let ease = u * (2.0 - u);
            radius *= ease.max(0.04);
        }
        let dist_from_end = (total_length - s.running_length).max(0.0);
        if taper_end > 1e-4 && dist_from_end < taper_end {
            let u = (dist_from_end / taper_end).clamp(0.0, 1.0);
            let ease = u * (2.0 - u);
            radius *= ease.max(0.04);
        }
        radius = radius.max(0.15);

        if is_first {
            first_radius = radius;
        }
        if is_last {
            last_radius = radius;
        }

        // Smooth tangent slightly with next segment for cleaner corner joins.
        let vec = if !is_first && !is_last {
            let nv = samples[i + 1].vector;
            let bx = s.vector[0] + nv[0];
            let by = s.vector[1] + nv[1];
            let blen = bx.hypot(by);
            if blen > 1e-4 {
                [bx / blen, by / blen]
            } else {
                s.vector
            }
        } else {
            s.vector
        };

        let dot = prev_vec[0] * vec[0] + prev_vec[1] * vec[1];
        let perp = [-vec[1], vec[0]];
        let lx = s.pt[0] + perp[0] * radius;
        let ly = s.pt[1] + perp[1] * radius;
        let rx = s.pt[0] - perp[0] * radius;
        let ry = s.pt[1] - perp[1] * radius;

        // On sharp reversals, emit a rounded corner fan so outlines stay smooth.
        if !is_first && dot < -0.15 {
            let start_ang = (prev_right[1] - s.pt[1]).atan2(prev_right[0] - s.pt[0]);
            for step in 1..=6 {
                let ang = start_ang + PI * (step as f32 / 6.0);
                let cx = s.pt[0] + ang.cos() * radius;
                let cy = s.pt[1] + ang.sin() * radius;
                left_pts.push([cx, cy]);
                right_pts.push([
                    s.pt[0] - ang.cos() * radius,
                    s.pt[1] - ang.sin() * radius,
                ]);
            }
        }

        let d_left_sq = (lx - prev_left[0]).powi(2) + (ly - prev_left[1]).powi(2);
        let d_right_sq = (rx - prev_right[0]).powi(2) + (ry - prev_right[1]).powi(2);
        if is_first || is_last || d_left_sq >= min_dist_sq || d_right_sq >= min_dist_sq {
            left_pts.push([lx, ly]);
            right_pts.push([rx, ry]);
            prev_left = [lx, ly];
            prev_right = [rx, ry];
        }
        prev_vec = vec;
    }

    if left_pts.is_empty() || right_pts.is_empty() {
        return Vec::new();
    }

    // 6. Stitch closed polygon: left -> end cap -> reversed right -> start cap.
    let mut outline: Vec<[f32; 2]> =
        Vec::with_capacity(left_pts.len() + right_pts.len() + 24);
    outline.extend_from_slice(&left_pts);

    let last_pt = samples[n - 1].pt;
    if options.end_cap && taper_end <= 1e-4 && last_radius > 0.4 {
        let lp = *left_pts.last().unwrap();
        let rp = *right_pts.last().unwrap();
        append_semicircle_cap(&mut outline, last_pt, lp, rp, samples[n - 1].vector, 8);
    } else if taper_end > 1e-4 {
        outline.push(last_pt);
    }

    for &p in right_pts.iter().rev() {
        outline.push(p);
    }

    let first_pt = samples[0].pt;
    if options.start_cap && taper_start <= 1e-4 && first_radius > 0.4 {
        let rp = right_pts[0];
        let lp = left_pts[0];
        let back_dir = [-samples[0].vector[0], -samples[0].vector[1]];
        append_semicircle_cap(&mut outline, first_pt, rp, lp, back_dir, 8);
    } else if taper_start > 1e-4 {
        outline.push(first_pt);
    }

    outline
}

fn compute_stroke_radius(size: f32, thinning: f32, pressure: f32) -> f32 {
    let r = size * (0.5 - thinning * (0.5 - pressure));
    r.max(0.25)
}

fn build_circle_polygon(center: [f32; 2], radius: f32, steps: usize) -> Vec<[f32; 2]> {
    let r = radius.max(0.5);
    let n = steps.max(8);
    (0..n)
        .map(|i| {
            let a = TAU * (i as f32 / n as f32);
            [center[0] + a.cos() * r, center[1] + a.sin() * r]
        })
        .collect()
}

fn append_semicircle_cap(
    out: &mut Vec<[f32; 2]>,
    center: [f32; 2],
    from: [f32; 2],
    to: [f32; 2],
    outward_dir: [f32; 2],
    steps: usize,
) {
    let r = (from[0] - center[0]).hypot(from[1] - center[1]);
    if r <= 0.25 {
        return;
    }
    let a0 = (from[1] - center[1]).atan2(from[0] - center[0]);
    let a1 = (to[1] - center[1]).atan2(to[0] - center[0]);

    // Choose the half-circle sweep direction whose midpoint aligns with `outward_dir`.
    let mut delta = a1 - a0;
    while delta > PI {
        delta -= TAU;
    }
    while delta < -PI {
        delta += TAU;
    }
    let mid_a = a0 + delta * 0.5;
    let dot = mid_a.cos() * outward_dir[0] + mid_a.sin() * outward_dir[1];
    if dot < 0.0 {
        delta = if delta >= 0.0 { delta - TAU } else { delta + TAU };
    }

    for i in 1..steps {
        let a = a0 + delta * (i as f32 / steps as f32);
        out.push([center[0] + a.cos() * r, center[1] + a.sin() * r]);
    }
}

fn simplify_paint_points(pts: &[PaintPoint], epsilon: f32) -> Vec<PaintPoint> {
    if pts.len() <= 2 || epsilon <= 0.0 {
        return pts.to_vec();
    }
    let a = pts[0];
    let b = pts[pts.len() - 1];
    let abx = b.x - a.x;
    let aby = b.y - a.y;
    let len_sq = abx * abx + aby * aby;

    let mut max_d2 = 0.0f32;
    let mut max_idx = 0usize;
    for (i, p) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let d2 = if len_sq <= 1e-12 {
            (p.x - a.x).powi(2) + (p.y - a.y).powi(2)
        } else {
            let t = (((p.x - a.x) * abx + (p.y - a.y) * aby) / len_sq).clamp(0.0, 1.0);
            let qx = a.x + abx * t;
            let qy = a.y + aby * t;
            (p.x - qx).powi(2) + (p.y - qy).powi(2)
        };
        if d2 > max_d2 {
            max_d2 = d2;
            max_idx = i;
        }
    }

    if max_d2 > epsilon * epsilon {
        let mut left = simplify_paint_points(&pts[..=max_idx], epsilon);
        let right = simplify_paint_points(&pts[max_idx..], epsilon);
        left.pop();
        left.extend_from_slice(&right);
        left
    } else {
        vec![a, b]
    }
}

fn subdivide_paint_points(pts: &[PaintPoint], max_spacing: f32) -> Vec<PaintPoint> {
    if pts.len() < 2 || max_spacing < 1.0 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity(pts.len());
    out.push(pts[0]);
    for pair in pts.windows(2) {
        let a = pair[0];
        let b = pair[1];
        let dist = (b.x - a.x).hypot(b.y - a.y);
        let segs = (dist / max_spacing).ceil() as usize;
        if segs > 1 {
            let clamped_segs = segs.min(64);
            for k in 1..clamped_segs {
                let u = k as f32 / clamped_segs as f32;
                let pressure = match (a.pressure, b.pressure) {
                    (Some(pa), Some(pb)) => Some((pa + (pb - pa) * u).clamp(0.0, 1.0)),
                    (Some(pa), None) => Some(pa),
                    (None, Some(pb)) => Some(pb),
                    (None, None) => None,
                };
                out.push(PaintPoint {
                    x: a.x + (b.x - a.x) * u,
                    y: a.y + (b.y - a.y) * u,
                    pressure,
                });
            }
        }
        out.push(b);
    }
    out
}

// ============================================================================
// Tiny-Skia Rasterization & Texture Pattern Cache
// ============================================================================

/// Content-hashed CPU raster cache for `StripType::Paint` frames plus decoded
/// repeating texture pixmaps.
#[derive(Default)]
pub struct PaintRasterCache {
    frames: HashMap<PaintCacheKey, Arc<Vec<u8>>>,
    order: VecDeque<PaintCacheKey>,
    textures: HashMap<PathBuf, Option<Arc<Pixmap>>>,
}

impl PaintRasterCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.frames.clear();
        self.order.clear();
        self.textures.clear();
    }

    /// Clear cached decoded PNG textures (e.g. when a texture file on disk changes).
    pub fn clear_textures(&mut self) {
        self.textures.clear();
    }

    /// Number of cached rasterized frames currently held.
    pub fn cached_frame_count(&self) -> usize {
        self.frames.len()
    }

    /// Return cached straight RGBA8 bytes for `(frame, width, height, onion)` or
    /// rasterize and cache on miss.
    pub fn render_or_cached(
        &mut self,
        frame: &ResolvedPaintFrame,
        width: u32,
        height: u32,
        onion: PaintOnionSkinFlags,
        project_root: Option<&Path>,
    ) -> Arc<Vec<u8>> {
        let w = width.max(1);
        let h = height.max(1);
        let key = PaintCacheKey {
            revision: frame.revision,
            params_hash: frame.params_hash(),
            width: w,
            height: h,
            onion_bits: onion.to_bits(),
        };

        if let Some(hit) = self.frames.get(&key) {
            return Arc::clone(hit);
        }

        let rgba = Arc::new(self.rasterize_internal(frame, w, h, onion, project_root));
        if self.frames.len() >= MAX_CACHED_FRAMES {
            if let Some(old_key) = self.order.pop_front() {
                self.frames.remove(&old_key);
            }
        }
        self.frames.insert(key, Arc::clone(&rgba));
        self.order.push_back(key);
        rgba
    }

    fn load_texture(&mut self, asset_path: &str, project_root: Option<&Path>) -> Option<Arc<Pixmap>> {
        let trimmed = asset_path.trim();
        if trimmed.is_empty() {
            return None;
        }
        let path = resolve_asset_path(trimmed, project_root);
        if let Some(cached) = self.textures.get(&path) {
            return cached.clone();
        }
        let loaded = decode_png_to_pixmap(&path).map(Arc::new);
        self.textures.insert(path, loaded.clone());
        loaded
    }

    fn rasterize_internal(
        &mut self,
        frame: &ResolvedPaintFrame,
        width: u32,
        height: u32,
        onion: PaintOnionSkinFlags,
        project_root: Option<&Path>,
    ) -> Vec<u8> {
        let Some(mut pixmap) = Pixmap::new(width, height) else {
            return vec![0u8; (width * height * 4) as usize];
        };

        let ts = paint_transform_to_skia(&frame.stroke_transform, width, height);

        // 1. Optional onion-skin previous frame (warm red/peach tint).
        if onion.show_prev {
            if let Some(prev) = &frame.prev_onion_drawing {
                draw_drawing_tinted(
                    &mut pixmap,
                    prev,
                    &frame.stroke_options,
                    ts,
                    ONION_PREV_TINT,
                );
            }
        }

        // 2. Optional onion-skin next frame (cool blue/cyan tint).
        if onion.show_next {
            if let Some(next) = &frame.next_onion_drawing {
                draw_drawing_tinted(
                    &mut pixmap,
                    next,
                    &frame.stroke_options,
                    ts,
                    ONION_NEXT_TINT,
                );
            }
        }

        // 3. Pre-load any textures referenced by active palette entries.
        let mut entry_textures: Vec<Option<Arc<Pixmap>>> = Vec::with_capacity(frame.palette.len());
        for entry in &frame.palette {
            let tex = entry
                .texture
                .as_ref()
                .and_then(|t| self.load_texture(&t.asset_path, project_root));
            entry_textures.push(tex);
        }

        // 4. Active drawing: fills beneath strokes.
        draw_drawing_styled(
            &mut pixmap,
            &frame.drawing,
            &frame.palette,
            &entry_textures,
            &frame.stroke_options,
            ts,
        );

        pixmap_to_straight_rgba8(&pixmap)
    }
}

/// One-shot convenience rasterizer (without cross-frame caching).
pub fn rasterize_paint_frame(
    frame: &ResolvedPaintFrame,
    width: u32,
    height: u32,
    onion: PaintOnionSkinFlags,
    project_root: Option<&Path>,
) -> Vec<u8> {
    let mut cache = PaintRasterCache::new();
    let arc = cache.render_or_cached(frame, width, height, onion, project_root);
    Arc::try_unwrap(arc).unwrap_or_else(|a| (*a).clone())
}

fn paint_transform_to_skia(tr: &PaintTransform, width: u32, height: u32) -> Transform {
    let cx = width as f32 * 0.5;
    let cy = height as f32 * 0.5;
    Transform::from_translate(-cx, -cy)
        .post_scale(tr.scale_x, tr.scale_y)
        .post_rotate(tr.rotation_degrees)
        .post_translate(cx + tr.x, cy + tr.y)
}

fn draw_drawing_tinted(
    pixmap: &mut Pixmap,
    drawing: &PaintDrawing,
    stroke_options: &PaintStrokeOptions,
    ts: Transform,
    tint: [f32; 4],
) {
    let mut paint = Paint {
        anti_alias: true,
        ..Default::default()
    };
    paint.set_color(rgba_to_skia(tint));

    for fill in &drawing.fills {
        if let Some(path) = build_loops_path(&fill.loops) {
            pixmap.fill_path(&path, &paint, FillRule::EvenOdd, ts, None);
        }
    }
    for stroke in &drawing.strokes {
        let outline = generate_stroke_outline(&stroke.points, stroke_options, stroke.width_scale);
        if let Some(path) = build_polygon_path(&outline) {
            pixmap.fill_path(&path, &paint, FillRule::Winding, ts, None);
        }
    }
}

fn draw_drawing_styled(
    pixmap: &mut Pixmap,
    drawing: &PaintDrawing,
    palette: &[PaintPaletteEntry],
    textures: &[Option<Arc<Pixmap>>],
    stroke_options: &PaintStrokeOptions,
    ts: Transform,
) {
    let fallback_entry = PaintPaletteEntry::solid([0.0, 0.0, 0.0, 1.0]);

    // Fills rendered first (underneath strokes) using the even-odd rule.
    for fill in &drawing.fills {
        let Some(path) = build_loops_path(&fill.loops) else {
            continue;
        };
        let idx = fill.color_index.min(palette.len().saturating_sub(1));
        let entry = palette.get(idx).unwrap_or(&fallback_entry);
        let tex = textures.get(idx).and_then(|t| t.as_ref());
        let paint = make_palette_paint(entry, tex);
        pixmap.fill_path(&path, &paint, FillRule::EvenOdd, ts, None);
    }

    // Strokes rendered on top using winding rule so self-overlapping loops stay solid.
    for stroke in &drawing.strokes {
        let outline = generate_stroke_outline(&stroke.points, stroke_options, stroke.width_scale);
        let Some(path) = build_polygon_path(&outline) else {
            continue;
        };
        let idx = stroke.color_index.min(palette.len().saturating_sub(1));
        let entry = palette.get(idx).unwrap_or(&fallback_entry);
        let tex = textures.get(idx).and_then(|t| t.as_ref());
        let paint = make_palette_paint(entry, tex);
        pixmap.fill_path(&path, &paint, FillRule::Winding, ts, None);
    }
}

fn make_palette_paint<'a>(
    entry: &PaintPaletteEntry,
    texture: Option<&'a Arc<Pixmap>>,
) -> Paint<'a> {
    let mut paint = Paint {
        anti_alias: true,
        ..Default::default()
    };
    if let (Some(tex_opts), Some(tex_pix)) = (&entry.texture, texture) {
        let scale = tex_opts.repeat_scale.clamp(0.01, 64.0);
        let pat_ts = Transform::from_scale(scale, scale).post_rotate(tex_opts.rotation_degrees);
        paint.shader = Pattern::new(
            Pixmap::as_ref(tex_pix),
            SpreadMode::Repeat,
            FilterQuality::Bilinear,
            entry.color[3].clamp(0.0, 1.0),
            pat_ts,
        );
    } else {
        paint.shader = Shader::SolidColor(rgba_to_skia(entry.color));
    }
    paint
}

fn rgba_to_skia(c: [f32; 4]) -> Color {
    Color::from_rgba(
        c[0].clamp(0.0, 1.0),
        c[1].clamp(0.0, 1.0),
        c[2].clamp(0.0, 1.0),
        c[3].clamp(0.0, 1.0),
    )
    .unwrap_or(Color::BLACK)
}

fn build_polygon_path(pts: &[[f32; 2]]) -> Option<tiny_skia::Path> {
    if pts.len() < 3 {
        return None;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(pts[0][0], pts[0][1]);
    for &p in &pts[1..] {
        pb.line_to(p[0], p[1]);
    }
    pb.close();
    pb.finish()
}

fn build_loops_path(loops: &[Vec<[f32; 2]>]) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    let mut any = false;
    for lp in loops {
        if lp.len() < 3 {
            continue;
        }
        pb.move_to(lp[0][0], lp[0][1]);
        for &p in &lp[1..] {
            pb.line_to(p[0], p[1]);
        }
        pb.close();
        any = true;
    }
    if any {
        pb.finish()
    } else {
        None
    }
}

fn resolve_asset_path(asset_path: &str, project_root: Option<&Path>) -> PathBuf {
    let p = Path::new(asset_path);
    if p.is_absolute() {
        p.to_path_buf()
    } else if let Some(root) = project_root {
        root.join(p)
    } else {
        p.to_path_buf()
    }
}

fn decode_png_to_pixmap(path: &Path) -> Option<Pixmap> {
    let file = File::open(path).ok()?;
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let bytes = &buf[..info.buffer_size()];
    let w = info.width;
    let h = info.height;
    let mut pixmap = Pixmap::new(w, h)?;
    let dst = pixmap.pixels_mut();

    match info.color_type {
        png::ColorType::Rgba => {
            for (px, chunk) in dst.iter_mut().zip(bytes.as_chunks::<4>().0) {
                *px = PremultipliedColorU8::from_rgba(
                    premul(chunk[0], chunk[3]),
                    premul(chunk[1], chunk[3]),
                    premul(chunk[2], chunk[3]),
                    chunk[3],
                )
                .unwrap_or(PremultipliedColorU8::TRANSPARENT);
            }
        }
        png::ColorType::Rgb => {
            for (px, chunk) in dst.iter_mut().zip(bytes.as_chunks::<3>().0) {
                *px = PremultipliedColorU8::from_rgba(chunk[0], chunk[1], chunk[2], 255)
                    .unwrap_or(PremultipliedColorU8::TRANSPARENT);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for (px, chunk) in dst.iter_mut().zip(bytes.as_chunks::<2>().0) {
                let g = premul(chunk[0], chunk[1]);
                *px = PremultipliedColorU8::from_rgba(g, g, g, chunk[1])
                    .unwrap_or(PremultipliedColorU8::TRANSPARENT);
            }
        }
        png::ColorType::Grayscale => {
            for (px, &g) in dst.iter_mut().zip(bytes.iter()) {
                *px = PremultipliedColorU8::from_rgba(g, g, g, 255)
                    .unwrap_or(PremultipliedColorU8::TRANSPARENT);
            }
        }
        _ => return None,
    }
    Some(pixmap)
}

#[inline]
fn premul(c: u8, a: u8) -> u8 {
    ((c as u16 * a as u16 + 127) / 255) as u8
}

/// Convert `tiny_skia`'s premultiplied RGBA8 pixmap into straight RGBA8 bytes
/// expected by `StageCompositor` (`wgpu::BlendState::ALPHA_BLENDING`).
fn pixmap_to_straight_rgba8(pixmap: &Pixmap) -> Vec<u8> {
    let pixels = pixmap.pixels();
    let mut out = Vec::with_capacity(pixels.len() * 4);
    for px in pixels {
        let a = px.alpha();
        if a == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            out.extend_from_slice(&[px.red(), px.green(), px.blue(), 255]);
        } else {
            let a16 = a as u16;
            let unpremul = |c: u8| -> u8 { ((c as u16 * 255 + a16 / 2) / a16).min(255) as u8 };
            out.extend_from_slice(&[
                unpremul(px.red()),
                unpremul(px.green()),
                unpremul(px.blue()),
                a,
            ]);
        }
    }
    out
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use anakot_core::paint::{
        resolve_paint_data_at, PaintFill, PaintStroke, PaintStripData, PaintTextureOptions,
    };

    #[test]
    fn perfect_freehand_outline_handles_single_dot_caps_and_taper_modes() {
        let opts = PaintStrokeOptions::default();

        let dot = generate_stroke_outline(&[PaintPoint::new(50.0, 50.0, Some(0.5))], &opts, 1.0);
        assert!(dot.len() >= 8);

        let pts = vec![
            PaintPoint::new(10.0, 50.0, Some(0.2)),
            PaintPoint::new(60.0, 50.0, Some(0.8)),
            PaintPoint::new(120.0, 50.0, Some(0.4)),
            PaintPoint::new(180.0, 50.0, Some(0.9)),
        ];

        for mode in PaintTaperMode::ALL {
            let mut o = opts.clone();
            o.taper_mode = mode;
            o.taper_distance = 30.0;
            o.max_subdivision_spacing = 12.0;
            let poly = generate_stroke_outline(&pts, &o, 1.0);
            assert!(
                poly.len() >= 6,
                "expected valid outline polygon for taper mode {mode:?}"
            );
            assert!(poly.iter().all(|p| p[0].is_finite() && p[1].is_finite()));
        }

        // Flat caps produce fewer vertices than rounded caps.
        let mut flat = opts.clone();
        flat.start_cap = false;
        flat.end_cap = false;
        let poly_round = generate_stroke_outline(&pts, &opts, 1.0);
        let poly_flat = generate_stroke_outline(&pts, &flat, 1.0);
        assert!(poly_round.len() > poly_flat.len());
    }

    #[test]
    fn rasterize_even_odd_fill_punches_hole_and_applies_transform() {
        let mut data = PaintStripData::default();
        data.palette[0].color = [0.9, 0.2, 0.2, 1.0];
        data.drawing.fills.push(PaintFill::new(
            [16.0, 16.0],
            vec![
                // Outer square [8..56] x [8..56]
                vec![[8.0, 8.0], [56.0, 8.0], [56.0, 56.0], [8.0, 56.0]],
                // Inner hole [24..40] x [24..40]
                vec![[24.0, 24.0], [40.0, 24.0], [40.0, 40.0], [24.0, 40.0]],
            ],
            0,
        ));

        let resolved = resolve_paint_data_at(&data, None, 0.0);
        let rgba = rasterize_paint_frame(&resolved, 64, 64, PaintOnionSkinFlags::NONE, None);
        let px = |x: usize, y: usize| -> [u8; 4] {
            let i = (y * 64 + x) * 4;
            [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
        };

        // Ring pixel (14, 14) must be opaque red.
        let ring = px(14, 14);
        assert!(ring[0] > 200 && ring[3] > 240, "expected opaque red ring, got {ring:?}");
        // Hole center (32, 32) must remain transparent!
        assert_eq!(px(32, 32)[3], 0, "even-odd hole center must be transparent");
        // Outside (2, 2) must remain transparent.
        assert_eq!(px(2, 2)[3], 0);

        // Translate by +20px in X -> old (14, 14) moves to (34, 14).
        data.stroke_transform.x = 20.0;
        data.bump_revision();
        let shifted = resolve_paint_data_at(&data, None, 0.0);
        let rgba2 = rasterize_paint_frame(&shifted, 64, 64, PaintOnionSkinFlags::NONE, None);
        let px2 = |x: usize, y: usize| -> [u8; 4] {
            let i = (y * 64 + x) * 4;
            [rgba2[i], rgba2[i + 1], rgba2[i + 2], rgba2[i + 3]]
        };
        assert_eq!(px2(14, 14)[3], 0);
        assert!(px2(34, 14)[0] > 200 && px2(34, 14)[3] > 240);
    }

    #[test]
    fn rasterize_onion_skin_and_cache_hits_on_identical_key() {
        let mut data = PaintStripData::default();
        data.palette[0].color = [1.0, 1.0, 1.0, 1.0];

        let prev_cel = PaintDrawing {
            strokes: vec![PaintStroke::new(
                0,
                1.0,
                vec![PaintPoint::new(10.0, 16.0, None), PaintPoint::new(54.0, 16.0, None)],
            )],
            fills: Vec::new(),
        };
        let curr_cel = PaintDrawing {
            strokes: vec![PaintStroke::new(
                0,
                1.0,
                vec![PaintPoint::new(10.0, 32.0, None), PaintPoint::new(54.0, 32.0, None)],
            )],
            fills: Vec::new(),
        };
        let next_cel = PaintDrawing {
            strokes: vec![PaintStroke::new(
                0,
                1.0,
                vec![PaintPoint::new(10.0, 48.0, None), PaintPoint::new(54.0, 48.0, None)],
            )],
            fills: Vec::new(),
        };

        data.upsert_drawing_keyframe(0.0, prev_cel);
        data.upsert_drawing_keyframe(1.0, curr_cel);
        data.upsert_drawing_keyframe(2.0, next_cel);

        let frame = resolve_paint_data_at(&data, None, 1.0);
        let mut cache = PaintRasterCache::new();
        let flags = PaintOnionSkinFlags {
            show_prev: true,
            show_next: true,
        };
        let img1 = cache.render_or_cached(&frame, 64, 64, flags, None);
        let img2 = cache.render_or_cached(&frame, 64, 64, flags, None);
        assert!(Arc::ptr_eq(&img1, &img2), "identical key must hit cache");
        assert_eq!(cache.cached_frame_count(), 1);

        let at = |x: usize, y: usize| -> [u8; 4] {
            let i = (y * 64 + x) * 4;
            [img1[i], img1[i + 1], img1[i + 2], img1[i + 3]]
        };
        let p_prev = at(32, 16);
        let p_curr = at(32, 32);
        let p_next = at(32, 48);

        assert!(p_prev[0] > p_prev[2] && p_prev[3] > 30, "prev onion should be warm red/peach: {p_prev:?}");
        assert!(p_curr[0] > 240 && p_curr[1] > 240 && p_curr[2] > 240, "active stroke should be white: {p_curr:?}");
        assert!(p_next[2] > p_next[0] && p_next[3] > 30, "next onion should be cool blue/cyan: {p_next:?}");
    }

    #[test]
    fn rasterize_repeating_rotated_png_texture_fill() {
        // Write a tiny 4x4 2-color checkerboard PNG into a temporary path.
        let tmp_path = std::env::temp_dir().join(format!(
            "anakot_paint_tex_{}.png",
            std::process::id()
        ));
        {
            let file = File::create(&tmp_path).unwrap();
            let mut encoder = png::Encoder::new(file, 4, 4);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let mut raw = Vec::with_capacity(4 * 4 * 4);
            for y in 0..4 {
                for x in 0..4 {
                    if (x + y) % 2 == 0 {
                        raw.extend_from_slice(&[255, 40, 40, 255]);
                    } else {
                        raw.extend_from_slice(&[40, 255, 40, 255]);
                    }
                }
            }
            writer.write_image_data(&raw).unwrap();
        }

        let mut data = PaintStripData::default();
        data.palette[0].texture = Some(PaintTextureOptions {
            asset_path: tmp_path.to_string_lossy().to_string(),
            repeat_scale: 2.0,
            rotation_degrees: 15.0,
        });
        data.drawing.fills.push(PaintFill::new(
            [32.0, 32.0],
            vec![vec![[4.0, 4.0], [60.0, 4.0], [60.0, 60.0], [4.0, 60.0]]],
            0,
        ));

        let resolved = resolve_paint_data_at(&data, None, 0.0);
        let rgba = rasterize_paint_frame(&resolved, 64, 64, PaintOnionSkinFlags::NONE, None);
        let _ = std::fs::remove_file(&tmp_path);

        // Verify textured region contains both reddish and greenish pixels.
        let mut saw_red = false;
        let mut saw_green = false;
        for y in 8..56 {
            for x in 8..56 {
                let i = (y * 64 + x) * 4;
                if rgba[i + 3] > 200 {
                    if rgba[i] as i16 - rgba[i + 1] as i16 > 40 {
                        saw_red = true;
                    }
                    if rgba[i + 1] as i16 - rgba[i] as i16 > 40 {
                        saw_green = true;
                    }
                }
            }
        }
        assert!(saw_red && saw_green, "expected repeating red/green PNG pattern inside fill");
    }
}
