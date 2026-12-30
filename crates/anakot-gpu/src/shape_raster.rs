//! Pure-Rust CPU 2D vector path builder, `tiny-skia` anti-aliased rasterizer,
//! and content-hashed texture cache for all 11 Shrimply-parity [`ShapeKind`]
//! primitives (fill, outline, corner rounding strategies, partial/ring ellipses,
//! and blurred drop shadows with symmetric decoration outset).

use anakot_core::shape::{ResolvedShape, RoundingStrategy, ShapeKind};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Stroke,
    Transform,
};

/// Rasterized straight-alpha RGBA8 bitmap of a [`ResolvedShape`].
#[derive(Debug, Clone)]
pub struct RasterizedShape {
    /// Deterministic cache key from [`ResolvedShape::cache_hash`].
    pub cache_hash: u64,
    /// Total texture width in pixels (`width + 2 * outset_xy[0]`).
    pub width: u32,
    /// Total texture height in pixels (`height + 2 * outset_xy[1]`).
    pub height: u32,
    /// Symmetric decoration outset `[outset_x, outset_y]` in pixels around the
    /// nominal shape bounding box. The shape center is always at `(width/2, height/2)`.
    pub outset_xy: [f32; 2],
    /// Straight-alpha RGBA8 pixel buffer (`width * height * 4` bytes), ready
    /// for upload into [`crate::StageCompositor`].
    pub rgba: Vec<u8>,
}

struct CachedEntry {
    shape: RasterizedShape,
    last_used: u64,
}

/// Bounded LRU CPU cache of rasterized shapes keyed by [`ResolvedShape::cache_hash`].
pub struct ShapeRasterCache {
    entries: HashMap<u64, CachedEntry>,
    max_entries: usize,
    tick: u64,
}

impl Default for ShapeRasterCache {
    fn default() -> Self {
        Self::new()
    }
}

impl ShapeRasterCache {
    pub const DEFAULT_CAPACITY: usize = 128;

    pub fn new() -> Self {
        Self::with_capacity(Self::DEFAULT_CAPACITY)
    }

    pub fn with_capacity(max_entries: usize) -> Self {
        Self {
            entries: HashMap::new(),
            max_entries: max_entries.max(1),
            tick: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Return the cached [`RasterizedShape`] for `shape`, rasterizing and caching on miss.
    pub fn get_or_rasterize(&mut self, shape: &ResolvedShape) -> &RasterizedShape {
        self.tick = self.tick.wrapping_add(1);
        let key = shape.cache_hash;
        let hit = if let Some(entry) = self.entries.get_mut(&key) {
            if entry.shape.width == shape.raster_width && entry.shape.height == shape.raster_height {
                entry.last_used = self.tick;
                true
            } else {
                false
            }
        } else {
            false
        };
        if hit {
            return &self.entries[&key].shape;
        }

        if self.entries.len() >= self.max_entries {
            if let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(_, v)| v.last_used)
                .map(|(&k, _)| k)
            {
                self.entries.remove(&oldest_key);
            }
        }

        let rasterized = rasterize_shape(shape);
        self.entries.insert(
            key,
            CachedEntry {
                shape: rasterized,
                last_used: self.tick,
            },
        );
        &self.entries.get(&key).expect("just inserted").shape
    }

    /// Convenience accessor returning `(width, height, outset_xy, rgba_bytes)` ready
    /// to upload directly to [`crate::StageCompositor`].
    pub fn get_or_rasterize_tuple(
        &mut self,
        shape: &ResolvedShape,
    ) -> (u32, u32, [f32; 2], &[u8]) {
        let r = self.get_or_rasterize(shape);
        (r.width, r.height, r.outset_xy, r.rgba.as_slice())
    }
}

/// Rasterize a [`ResolvedShape`] into an anti-aliased straight-alpha RGBA8 buffer
/// including optional fill, outline, and blurred drop shadow with decoration outset.
pub fn rasterize_shape(shape: &ResolvedShape) -> RasterizedShape {
    let rw = shape.raster_width.max(1);
    let rh = shape.raster_height.max(1);
    let outset = shape.decoration_outset;
    let ox = ((rw as f32) - shape.width) * 0.5;
    let oy = ((rh as f32) - shape.height) * 0.5;

    let Some(mut pixmap) = Pixmap::new(rw, rh) else {
        return RasterizedShape {
            cache_hash: shape.cache_hash,
            width: rw,
            height: rh,
            outset_xy: outset,
            rgba: vec![0u8; (rw as usize) * (rh as usize) * 4],
        };
    };

    let Some(path) = build_shape_path(shape, ox, oy) else {
        return RasterizedShape {
            cache_hash: shape.cache_hash,
            width: rw,
            height: rh,
            outset_xy: outset,
            rgba: vec![0u8; (rw as usize) * (rh as usize) * 4],
        };
    };

    let line_join = if shape.kind.supports_corner_rounding()
        && shape.corner_radius <= 0.01
        && shape.rounding_strategy != RoundingStrategy::Chamfer
    {
        LineJoin::Miter
    } else if shape.rounding_strategy == RoundingStrategy::Chamfer && shape.corner_radius > 0.01 {
        LineJoin::Bevel
    } else {
        LineJoin::Round
    };

    // 1. Drop shadow (behind fill & stroke), rendered into an isolated pixmap,
    //    blurred in premultiplied RGBA space, and composited onto `pixmap`.
    if let Some(sh) = shape.shadow {
        if sh.is_visible() {
            if let Some(mut shadow_pm) = Pixmap::new(rw, rh) {
                let [dx, dy] = sh.offset_xy();
                let xf = Transform::from_translate(dx, dy);
                let mut spaint = Paint::default();
                spaint.set_color(rgba_to_skia(sh.color));
                spaint.anti_alias = true;

                let has_fill = shape.fill.map(|c| c[3] > 0.001).unwrap_or(false);
                if has_fill {
                    shadow_pm.fill_path(&path, &spaint, FillRule::EvenOdd, xf, None);
                }

                let spread_stroke_w = if shape.stroke_width > 0.0 {
                    shape.stroke_width + sh.width * 2.0
                } else if has_fill && sh.width > 0.0 {
                    sh.width * 2.0
                } else {
                    0.0
                };
                if spread_stroke_w > 0.0 {
                    let sstroke = Stroke {
                        width: spread_stroke_w,
                        miter_limit: 4.0,
                        line_cap: LineCap::Round,
                        line_join: LineJoin::Round,
                        dash: None,
                    };
                    shadow_pm.stroke_path(&path, &spaint, &sstroke, xf, None);
                }

                if sh.blur > 0.25 {
                    blur_premultiplied_rgba8(shadow_pm.data_mut(), rw as usize, rh as usize, sh.blur);
                }

                pixmap.draw_pixmap(
                    0,
                    0,
                    shadow_pm.as_ref(),
                    &PixmapPaint::default(),
                    Transform::identity(),
                    None,
                );
            }
        }
    }

    // 2. Fill
    if let Some(fill_col) = shape.fill {
        if fill_col[3] > 0.001 {
            let mut paint = Paint::default();
            paint.set_color(rgba_to_skia(fill_col));
            paint.anti_alias = true;
            pixmap.fill_path(
                &path,
                &paint,
                FillRule::EvenOdd,
                Transform::identity(),
                None,
            );
        }
    }

    // 3. Outline / Stroke
    if shape.stroke_width > 0.0 && shape.stroke_color[3] > 0.001 {
        let mut paint = Paint::default();
        paint.set_color(rgba_to_skia(shape.stroke_color));
        paint.anti_alias = true;
        let stroke = Stroke {
            width: shape.stroke_width,
            miter_limit: 4.0,
            line_cap: LineCap::Round,
            line_join,
            dash: None,
        };
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    RasterizedShape {
        cache_hash: shape.cache_hash,
        width: rw,
        height: rh,
        outset_xy: outset,
        rgba: unpremultiply_rgba8(&pixmap),
    }
}

/// Build the 2D `tiny_skia::Path` for any of the 11 [`ShapeKind`] primitives
/// inside the nominal rectangle `[origin_x, origin_x + w] x [origin_y, origin_y + h]`.
pub fn build_shape_path(shape: &ResolvedShape, origin_x: f32, origin_y: f32) -> Option<Path> {
    let w = shape.width.max(1.0);
    let h = shape.height.max(1.0);
    let cx = origin_x + w * 0.5;
    let cy = origin_y + h * 0.5;
    let rx = w * 0.5;
    let ry = h * 0.5;

    match shape.kind {
        ShapeKind::Ellipse => build_ellipse_path(
            cx,
            cy,
            rx,
            ry,
            shape.ellipse_inner_radius_percent,
            shape.ellipse_completion_degrees,
        ),
        ShapeKind::Heart => build_heart_path(origin_x, origin_y, w, h),
        _ => {
            let pts = match shape.kind {
                ShapeKind::Rect => vec![
                    [origin_x, origin_y],
                    [origin_x + w, origin_y],
                    [origin_x + w, origin_y + h],
                    [origin_x, origin_y + h],
                ],
                ShapeKind::Triangle => vec![
                    [cx, origin_y],
                    [origin_x + w, origin_y + h],
                    [origin_x, origin_y + h],
                ],
                ShapeKind::Diamond => vec![
                    [cx, origin_y],
                    [origin_x + w, cy],
                    [cx, origin_y + h],
                    [origin_x, cy],
                ],
                ShapeKind::Pentagon => regular_polygon_vertices(cx, cy, rx, ry, 5, -FRAC_PI_2),
                ShapeKind::Hexagon => regular_polygon_vertices(cx, cy, rx, ry, 6, -FRAC_PI_2),
                ShapeKind::Octagon => {
                    regular_polygon_vertices(cx, cy, rx, ry, 8, -FRAC_PI_2 + PI / 8.0)
                }
                ShapeKind::Star => star_vertices(
                    cx,
                    cy,
                    rx,
                    ry,
                    shape.star_points,
                    shape.star_inner_radius_percent,
                ),
                ShapeKind::Arrow => arrow_vertices(
                    origin_x,
                    origin_y,
                    w,
                    h,
                    shape.arrow_shaft_width_percent,
                    shape.arrow_head_length_percent,
                ),
                ShapeKind::Cross => cross_vertices(
                    origin_x,
                    origin_y,
                    w,
                    h,
                    shape.cross_arm_thickness_percent,
                ),
                ShapeKind::Ellipse | ShapeKind::Heart => unreachable!(),
            };
            build_rounded_polygon_path(&pts, shape.corner_radius, shape.rounding_strategy)
        }
    }
}

fn regular_polygon_vertices(
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    sides: usize,
    start_angle: f32,
) -> Vec<[f32; 2]> {
    (0..sides)
        .map(|i| {
            let a = start_angle + TAU * (i as f32) / (sides as f32);
            [cx + rx * a.cos(), cy + ry * a.sin()]
        })
        .collect()
}

fn star_vertices(
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    points: u32,
    inner_radius_percent: f32,
) -> Vec<[f32; 2]> {
    let n = points.clamp(3, 64) as usize;
    let inner = (inner_radius_percent / 100.0).clamp(0.05, 0.99);
    let total = n * 2;
    (0..total)
        .map(|i| {
            let a = -FRAC_PI_2 + PI * (i as f32) / (n as f32);
            let scale = if i % 2 == 0 { 1.0 } else { inner };
            [cx + rx * scale * a.cos(), cy + ry * scale * a.sin()]
        })
        .collect()
}

fn arrow_vertices(
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    shaft_width_percent: f32,
    head_length_percent: f32,
) -> Vec<[f32; 2]> {
    let cy = oy + h * 0.5;
    let head_len = (w * (head_length_percent / 100.0)).clamp(1.0, (w - 1.0).max(1.0));
    let shaft_h = (h * (shaft_width_percent / 100.0)).clamp(1.0, (h - 1.0).max(1.0));
    let neck_x = ox + w - head_len;
    let top_y = cy - shaft_h * 0.5;
    let bot_y = cy + shaft_h * 0.5;

    vec![
        [ox, top_y],
        [neck_x, top_y],
        [neck_x, oy],
        [ox + w, cy],
        [neck_x, oy + h],
        [neck_x, bot_y],
        [ox, bot_y],
    ]
}

fn cross_vertices(ox: f32, oy: f32, w: f32, h: f32, arm_thickness_percent: f32) -> Vec<[f32; 2]> {
    let cx = ox + w * 0.5;
    let cy = oy + h * 0.5;
    let arm_w = (w * (arm_thickness_percent / 100.0)).clamp(1.0, (w - 1.0).max(1.0));
    let arm_h = (h * (arm_thickness_percent / 100.0)).clamp(1.0, (h - 1.0).max(1.0));
    let x1 = cx - arm_w * 0.5;
    let x2 = cx + arm_w * 0.5;
    let y1 = cy - arm_h * 0.5;
    let y2 = cy + arm_h * 0.5;

    vec![
        [x1, oy],
        [x2, oy],
        [x2, y1],
        [ox + w, y1],
        [ox + w, y2],
        [x2, y2],
        [x2, oy + h],
        [x1, oy + h],
        [x1, y2],
        [ox, y2],
        [ox, y1],
        [x1, y1],
    ]
}

/// Build a closed polygon path with `Continuous`, `Circular`, or `Chamfer` corner rounding.
fn build_rounded_polygon_path(
    pts: &[[f32; 2]],
    corner_radius: f32,
    strategy: RoundingStrategy,
) -> Option<Path> {
    let n = pts.len();
    if n < 3 {
        return None;
    }

    let mut pb = PathBuilder::new();
    if corner_radius <= 0.01 {
        pb.move_to(pts[0][0], pts[0][1]);
        for p in &pts[1..] {
            pb.line_to(p[0], p[1]);
        }
        pb.close();
        return pb.finish();
    }

    for i in 0..n {
        let prev = pts[(i + n - 1) % n];
        let curr = pts[i];
        let next = pts[(i + 1) % n];

        let vin = [prev[0] - curr[0], prev[1] - curr[1]];
        let vout = [next[0] - curr[0], next[1] - curr[1]];
        let len_in = (vin[0] * vin[0] + vin[1] * vin[1]).sqrt();
        let len_out = (vout[0] * vout[0] + vout[1] * vout[1]).sqrt();

        if len_in < 1e-4 || len_out < 1e-4 {
            if i == 0 {
                pb.move_to(curr[0], curr[1]);
            } else {
                pb.line_to(curr[0], curr[1]);
            }
            continue;
        }

        let uin = [vin[0] / len_in, vin[1] / len_in];
        let uout = [vout[0] / len_out, vout[1] / len_out];
        let cos_theta = (uin[0] * uout[0] + uin[1] * uout[1]).clamp(-1.0, 1.0);
        let theta = cos_theta.acos();
        let half_theta = theta * 0.5;
        let tan_half = half_theta.tan();

        // Collinear or degenerate corner -> straight vertex.
        if !tan_half.is_finite() || tan_half.abs() < 1e-4 || (PI - theta).abs() < 1e-3 {
            if i == 0 {
                pb.move_to(curr[0], curr[1]);
            } else {
                pb.line_to(curr[0], curr[1]);
            }
            continue;
        }

        let max_d = 0.495 * len_in.min(len_out);
        let base_d = corner_radius / tan_half;
        let d = match strategy {
            RoundingStrategy::Continuous => (base_d * 1.28).min(max_d),
            RoundingStrategy::Circular | RoundingStrategy::Chamfer => base_d.min(max_d),
        };

        let a = [curr[0] + uin[0] * d, curr[1] + uin[1] * d];
        let b = [curr[0] + uout[0] * d, curr[1] + uout[1] * d];

        if i == 0 {
            pb.move_to(a[0], a[1]);
        } else {
            pb.line_to(a[0], a[1]);
        }

        match strategy {
            RoundingStrategy::Chamfer => {
                pb.line_to(b[0], b[1]);
            }
            RoundingStrategy::Circular => {
                let r_eff = d * tan_half;
                let sweep = PI - theta;
                let handle = (r_eff * (4.0 / 3.0) * (sweep * 0.25).tan()).min(d * 0.99);
                let c1 = [a[0] - uin[0] * handle, a[1] - uin[1] * handle];
                let c2 = [b[0] - uout[0] * handle, b[1] - uout[1] * handle];
                pb.cubic_to(c1[0], c1[1], c2[0], c2[1], b[0], b[1]);
            }
            RoundingStrategy::Continuous => {
                // Squircle-like continuous curvature smoothing: gentle entry along the
                // straight edges with deeper control-point pull toward the vertex.
                let handle = d * 0.72;
                let c1 = [a[0] - uin[0] * handle, a[1] - uin[1] * handle];
                let c2 = [b[0] - uout[0] * handle, b[1] - uout[1] * handle];
                pb.cubic_to(c1[0], c1[1], c2[0], c2[1], b[0], b[1]);
            }
        }
    }

    pb.close();
    pb.finish()
}

/// Build a symmetric cubic-Bézier heart filling `[ox, ox + w] x [oy, oy + h]`.
fn build_heart_path(ox: f32, oy: f32, w: f32, h: f32) -> Option<Path> {
    let cx = ox + w * 0.5;
    let mut pb = PathBuilder::new();
    let cleft_y = oy + h * 0.28;
    let side_y = oy + h * 0.34;

    pb.move_to(cx, cleft_y);
    // Right lobe -> bottom tip
    pb.cubic_to(
        cx + w * 0.12,
        oy - h * 0.04,
        ox + w,
        oy + h * 0.02,
        ox + w,
        side_y,
    );
    pb.cubic_to(
        ox + w,
        oy + h * 0.64,
        cx + w * 0.30,
        oy + h * 0.82,
        cx,
        oy + h,
    );
    // Bottom tip -> left lobe -> cleft
    pb.cubic_to(
        cx - w * 0.30,
        oy + h * 0.82,
        ox,
        oy + h * 0.64,
        ox,
        side_y,
    );
    pb.cubic_to(
        ox,
        oy + h * 0.02,
        cx - w * 0.12,
        oy - h * 0.04,
        cx,
        cleft_y,
    );
    pb.close();
    pb.finish()
}

/// Build an ellipse / pie wedge / donut ring / partial ring arc using exact
/// piecewise-cubic elliptical arcs (<= 90° per segment).
fn build_ellipse_path(
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    inner_radius_percent: f32,
    completion_degrees: f32,
) -> Option<Path> {
    let sweep_deg = completion_degrees.clamp(0.0, 360.0);
    if sweep_deg <= 0.01 {
        return None;
    }
    let inner_ratio = (inner_radius_percent / 100.0).clamp(0.0, 0.99);
    let has_hole = inner_ratio > 0.001;
    let irx = rx * inner_ratio;
    let iry = ry * inner_ratio;

    let mut pb = PathBuilder::new();
    let start = -FRAC_PI_2;

    if sweep_deg >= 359.99 {
        // Full 360° ellipse (or donut ring with inner counter-clockwise contour).
        append_elliptical_arc(&mut pb, cx, cy, rx, ry, start, TAU, true);
        pb.close();
        if has_hole {
            append_elliptical_arc(&mut pb, cx, cy, irx, iry, start, -TAU, true);
            pb.close();
        }
    } else {
        let sweep = sweep_deg.to_radians();
        if has_hole {
            // Partial ring sector with clean radial end caps.
            append_elliptical_arc(&mut pb, cx, cy, rx, ry, start, sweep, true);
            let end_a = start + sweep;
            pb.line_to(cx + irx * end_a.cos(), cy + iry * end_a.sin());
            append_elliptical_arc(&mut pb, cx, cy, irx, iry, end_a, -sweep, false);
            pb.close();
        } else {
            // Pie wedge starting from center.
            pb.move_to(cx, cy);
            pb.line_to(cx + rx * start.cos(), cy + ry * start.sin());
            append_elliptical_arc(&mut pb, cx, cy, rx, ry, start, sweep, false);
            pb.close();
        }
    }

    pb.finish()
}

#[allow(clippy::too_many_arguments)]
fn append_elliptical_arc(
    pb: &mut PathBuilder,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    start_rad: f32,
    sweep_rad: f32,
    move_first: bool,
) {
    let segs = (sweep_rad.abs() / FRAC_PI_2).ceil().max(1.0) as usize;
    let step = sweep_rad / (segs as f32);
    let alpha = (4.0 / 3.0) * (step * 0.25).tan();

    if move_first {
        pb.move_to(cx + rx * start_rad.cos(), cy + ry * start_rad.sin());
    }

    for i in 0..segs {
        let a0 = start_rad + step * (i as f32);
        let a1 = a0 + step;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();

        let p0x = cx + rx * c0;
        let p0y = cy + ry * s0;
        let p1x = cx + rx * c1;
        let p1y = cy + ry * s1;

        let c1x = p0x - alpha * rx * s0;
        let c1y = p0y + alpha * ry * c0;
        let c2x = p1x + alpha * rx * s1;
        let c2y = p1y - alpha * ry * c1;

        pb.cubic_to(c1x, c1y, c2x, c2y, p1x, p1y);
    }
}

fn rgba_to_skia(c: [f32; 4]) -> Color {
    Color::from_rgba(
        c[0].clamp(0.0, 1.0),
        c[1].clamp(0.0, 1.0),
        c[2].clamp(0.0, 1.0),
        c[3].clamp(0.0, 1.0),
    )
    .unwrap_or(Color::TRANSPARENT)
}

fn unpremultiply_rgba8(pm: &Pixmap) -> Vec<u8> {
    let src = pm.data();
    let mut out = vec![0u8; src.len()];
    for (s, d) in src
        .as_chunks::<4>()
        .0
        .iter()
        .zip(out.as_chunks_mut::<4>().0.iter_mut())
    {
        let a = s[3];
        if a == 0 {
            d[0] = 0;
            d[1] = 0;
            d[2] = 0;
            d[3] = 0;
        } else if a == 255 {
            d[0] = s[0];
            d[1] = s[1];
            d[2] = s[2];
            d[3] = 255;
        } else {
            let inv = 255.0 / (a as f32);
            d[0] = ((s[0] as f32) * inv).round().clamp(0.0, 255.0) as u8;
            d[1] = ((s[1] as f32) * inv).round().clamp(0.0, 255.0) as u8;
            d[2] = ((s[2] as f32) * inv).round().clamp(0.0, 255.0) as u8;
            d[3] = a;
        }
    }
    out
}

/// Fast 3-pass separable box blur approximating a Gaussian blur on premultiplied RGBA8.
fn blur_premultiplied_rgba8(buf: &mut [u8], width: usize, height: usize, blur_radius: f32) {
    if width == 0 || height == 0 || blur_radius <= 0.25 {
        return;
    }
    let sigma = (blur_radius * 0.5).clamp(0.5, 100.0);
    let radii = boxes_for_gauss_3(sigma);
    let mut tmp = vec![0u8; buf.len()];
    for r in radii {
        if r == 0 {
            continue;
        }
        box_blur_h(buf, &mut tmp, width, height, r);
        box_blur_v(&tmp, buf, width, height, r);
    }
}

fn boxes_for_gauss_3(sigma: f32) -> [usize; 3] {
    let w_ideal = (4.0 * sigma * sigma + 1.0).sqrt();
    let mut wl = w_ideal.floor() as i32;
    if wl % 2 == 0 {
        wl -= 1;
    }
    wl = wl.max(1);
    let wu = wl + 2;
    let m_ideal =
        (12.0 * sigma * sigma - 3.0 * (wl * wl) as f32 - 12.0 * wl as f32 - 9.0)
            / (-4.0 * wl as f32 - 4.0);
    let m = m_ideal.round().clamp(0.0, 3.0) as usize;
    let mut out = [0usize; 3];
    for (i, slot) in out.iter_mut().enumerate() {
        let w = if i < m { wl } else { wu };
        *slot = ((w - 1) / 2).max(0) as usize;
    }
    out
}

fn box_blur_h(src: &[u8], dst: &mut [u8], width: usize, height: usize, r: usize) {
    let diam = (2 * r + 1) as u32;
    let half = diam / 2;
    for y in 0..height {
        let row = y * width;
        let mut acc = [0u32; 4];
        let init_end = r.min(width - 1);
        for x in 0..=init_end {
            let i = (row + x) * 4;
            acc[0] += src[i] as u32;
            acc[1] += src[i + 1] as u32;
            acc[2] += src[i + 2] as u32;
            acc[3] += src[i + 3] as u32;
        }
        for x in 0..width {
            let oi = (row + x) * 4;
            dst[oi] = ((acc[0] + half) / diam) as u8;
            dst[oi + 1] = ((acc[1] + half) / diam) as u8;
            dst[oi + 2] = ((acc[2] + half) / diam) as u8;
            dst[oi + 3] = ((acc[3] + half) / diam) as u8;

            let add_x = x + r + 1;
            if add_x < width {
                let ai = (row + add_x) * 4;
                acc[0] += src[ai] as u32;
                acc[1] += src[ai + 1] as u32;
                acc[2] += src[ai + 2] as u32;
                acc[3] += src[ai + 3] as u32;
            }
            if x >= r {
                let si = (row + (x - r)) * 4;
                acc[0] -= src[si] as u32;
                acc[1] -= src[si + 1] as u32;
                acc[2] -= src[si + 2] as u32;
                acc[3] -= src[si + 3] as u32;
            }
        }
    }
}

fn box_blur_v(src: &[u8], dst: &mut [u8], width: usize, height: usize, r: usize) {
    let diam = (2 * r + 1) as u32;
    let half = diam / 2;
    for x in 0..width {
        let mut acc = [0u32; 4];
        let init_end = r.min(height - 1);
        for y in 0..=init_end {
            let i = (y * width + x) * 4;
            acc[0] += src[i] as u32;
            acc[1] += src[i + 1] as u32;
            acc[2] += src[i + 2] as u32;
            acc[3] += src[i + 3] as u32;
        }
        for y in 0..height {
            let oi = (y * width + x) * 4;
            dst[oi] = ((acc[0] + half) / diam) as u8;
            dst[oi + 1] = ((acc[1] + half) / diam) as u8;
            dst[oi + 2] = ((acc[2] + half) / diam) as u8;
            dst[oi + 3] = ((acc[3] + half) / diam) as u8;

            let add_y = y + r + 1;
            if add_y < height {
                let ai = (add_y * width + x) * 4;
                acc[0] += src[ai] as u32;
                acc[1] += src[ai + 1] as u32;
                acc[2] += src[ai + 2] as u32;
                acc[3] += src[ai + 3] as u32;
            }
            if y >= r {
                let si = ((y - r) * width + x) * 4;
                acc[0] -= src[si] as u32;
                acc[1] -= src[si + 1] as u32;
                acc[2] -= src[si + 2] as u32;
                acc[3] -= src[si + 3] as u32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anakot_core::shape::{ShapeShadow, ShapeStripData, ShapeStroke};

    fn count_visible_and_aa_pixels(rgba: &[u8]) -> (usize, usize) {
        let mut visible = 0;
        let mut aa_partial = 0;
        for px in rgba.as_chunks::<4>().0 {
            if px[3] > 0 {
                visible += 1;
            }
            if px[3] > 0 && px[3] < 255 {
                aa_partial += 1;
            }
        }
        (visible, aa_partial)
    }

    #[test]
    fn all_11_shape_primitives_render_non_empty_antialiased_pixels() {
        let mut cache = ShapeRasterCache::new();
        for kind in ShapeKind::ALL {
            let data = ShapeStripData {
                kind,
                width: 120.0,
                height: 120.0,
                corner_radius: 10.0,
                fill: Some("#3584e4".into()),
                stroke: Some(ShapeStroke::new("#ffffff", 3.0)),
                ..ShapeStripData::default()
            };
            let resolved = ResolvedShape::from_strip_data(&data);
            let (w, h, outset, rgba) = cache.get_or_rasterize_tuple(&resolved);
            assert!(w >= 120 && h >= 120, "{kind:?} invalid dims {w}x{h}");
            assert!(outset[0] >= 2.0 && outset[1] >= 2.0);
            assert_eq!(rgba.len(), (w as usize) * (h as usize) * 4);

            let (visible, aa) = count_visible_and_aa_pixels(rgba);
            assert!(
                visible > 1500,
                "{kind:?} produced too few visible pixels: {visible}"
            );
            assert!(
                aa > 20,
                "{kind:?} expected anti-aliased edge pixels, got {aa}"
            );
        }
        assert_eq!(cache.len(), 11);
    }

    #[test]
    fn rounding_strategies_produce_distinct_corners() {
        let mut bufs = Vec::new();
        for strat in RoundingStrategy::ALL {
            let data = ShapeStripData {
                kind: ShapeKind::Rect,
                width: 100.0,
                height: 100.0,
                corner_radius: 28.0,
                rounding_strategy: strat,
                fill: Some("#ff5500".into()),
                ..ShapeStripData::default()
            };
            let resolved = ResolvedShape::from_strip_data(&data);
            bufs.push(rasterize_shape(&resolved).rgba);
        }
        assert_ne!(bufs[0], bufs[1], "Continuous vs Circular must differ");
        assert_ne!(bufs[1], bufs[2], "Circular vs Chamfer must differ");
        assert_ne!(bufs[0], bufs[2], "Continuous vs Chamfer must differ");
    }

    #[test]
    fn ellipse_ring_and_partial_completion_respect_inner_hole_and_sweep() {
        // Donut ring (50% inner radius, 360°): center pixel must be transparent, ring band opaque!
        let ring = ResolvedShape::from_strip_data(&ShapeStripData {
            kind: ShapeKind::Ellipse,
            width: 100.0,
            height: 100.0,
            fill: Some("#00ff66".into()),
            ellipse_inner_radius_percent: 50.0,
            ellipse_completion_degrees: 360.0,
            ..ShapeStripData::default()
        });
        let r = rasterize_shape(&ring);
        let px_at = |x: u32, y: u32| -> [u8; 4] {
            let i = ((y * r.width + x) * 4) as usize;
            [r.rgba[i], r.rgba[i + 1], r.rgba[i + 2], r.rgba[i + 3]]
        };
        let cx = r.width / 2;
        let cy = r.height / 2;
        assert_eq!(px_at(cx, cy)[3], 0, "donut center must be transparent");
        assert!(
            px_at(cx + 38, cy)[3] > 240,
            "donut band should be opaque, got {:?}",
            px_at(cx + 38, cy)
        );

        // 180° half-pie (starts at top -90°, sweeps clockwise to bottom +90° -> right half filled, left half empty).
        let half = ResolvedShape::from_strip_data(&ShapeStripData {
            kind: ShapeKind::Ellipse,
            width: 100.0,
            height: 100.0,
            fill: Some("#ff2244".into()),
            ellipse_inner_radius_percent: 0.0,
            ellipse_completion_degrees: 180.0,
            ..ShapeStripData::default()
        });
        let rh = rasterize_shape(&half);
        let px_h = |x: u32, y: u32| -> [u8; 4] {
            let i = ((y * rh.width + x) * 4) as usize;
            [rh.rgba[i], rh.rgba[i + 1], rh.rgba[i + 2], rh.rgba[i + 3]]
        };
        let hcx = rh.width / 2;
        let hcy = rh.height / 2;
        assert!(px_h(hcx + 25, hcy)[3] > 240, "right half of 180° pie must be filled");
        assert_eq!(px_h(hcx - 25, hcy)[3], 0, "left half of 180° pie must be empty");
    }

    #[test]
    fn drop_shadow_extends_into_decoration_outset_without_clipping() {
        let base = ResolvedShape::from_strip_data(&ShapeStripData {
            kind: ShapeKind::Rect,
            width: 80.0,
            height: 80.0,
            fill: Some("#3584e4".into()),
            ..ShapeStripData::default()
        });
        let with_shadow = ResolvedShape::from_strip_data(&ShapeStripData {
            kind: ShapeKind::Rect,
            width: 80.0,
            height: 80.0,
            fill: Some("#3584e4".into()),
            shadow: Some(ShapeShadow {
                color: "#000000cc".into(),
                distance: 16.0,
                direction_degrees: 0.0, // straight right (+x)
                width: 2.0,
                blur: 10.0,
            }),
            ..ShapeStripData::default()
        });

        assert!(with_shadow.raster_width > base.raster_width + 20);
        let r = rasterize_shape(&with_shadow);
        let ox = ((r.width as f32) - with_shadow.width) * 0.5;
        let cy = r.height / 2;
        // Sample 10px to the right of the nominal right edge: should have soft black shadow alpha!
        let sample_x = (ox + with_shadow.width + 10.0) as u32;
        let i = ((cy * r.width + sample_x) * 4) as usize;
        assert!(
            r.rgba[i + 3] > 40,
            "expected visible drop shadow outside right nominal edge, got {:?}",
            &r.rgba[i..i + 4]
        );
        // Far outer edge pixel must fade cleanly to 0 (never clipped!).
        let edge_i = ((cy * r.width + (r.width - 1)) * 4) as usize;
        assert!(
            r.rgba[edge_i + 3] <= 2,
            "shadow must not clip at texture border, got alpha {}",
            r.rgba[edge_i + 3]
        );
    }

    #[test]
    fn shape_raster_cache_hits_and_evicts_cleanly() {
        let mut cache = ShapeRasterCache::with_capacity(2);
        let s1 = ResolvedShape::from_strip_data(&ShapeStripData::default_for_kind(ShapeKind::Rect));
        let s2 =
            ResolvedShape::from_strip_data(&ShapeStripData::default_for_kind(ShapeKind::Triangle));
        let s3 = ResolvedShape::from_strip_data(&ShapeStripData::default_for_kind(ShapeKind::Heart));

        let h1 = cache.get_or_rasterize(&s1).cache_hash;
        assert_eq!(h1, s1.cache_hash);
        assert_eq!(cache.len(), 1);
        let _ = cache.get_or_rasterize(&s1);
        assert_eq!(cache.len(), 1);
        let _ = cache.get_or_rasterize(&s2);
        assert_eq!(cache.len(), 2);
        let _ = cache.get_or_rasterize(&s3);
        assert_eq!(cache.len(), 2, "cache must enforce max_entries");
    }
}
