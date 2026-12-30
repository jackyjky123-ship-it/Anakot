// Anakot Native Procedural Background Shader (Khronos Slang -> WGSL)
//
// Renders all 10 Shrimply-parity procedural Background generators directly on GPU:
//   0 = SolidColor
//   1 = ColorGradient  (mode: 0=Solid, 1=Linear, 2=Radial, 3=Conic)
//   2 = Grid           (mode: 0=Solid, 1=Dashed, 2=Dotted)
//   3 = WhiteNoise     (mode: 0=Uniform, 1=Gaussian; sub_mode: 0=Gray, 1=RGB, 2=TwoColor)
//   4 = PerlinNoise    (mode: 0=FBM, 1=Ridged, 2=Turbulence)
//   5 = CenteredLines  (radial burst lines with seeded randomness & fade)
//   6 = Rainbow        (mode: 0=Linear, 1=Radial, 2=Conic)
//   7 = Checkerboard   (rotated / soft-edged grid cells)
//   8 = Voronoi        (mode: 0=Cells, 1=Distance, 2=Edges)
//   9 = TestPattern    (mode: 0=SMPTE Bars, 1=Color Bars, 2=Grid Chart)

static const float PI = 3.14159265359;
static const float TAU = 6.28318530718;

struct BackgroundUniform {
    float4 header;     // (kind, mode, sub_mode, seed)
    float4 stage_info; // (width, height, local_time, opacity)
    float4 color_a;
    float4 color_b;
    float4 color_c;
    float4 p0;
    float4 p1;
    float4 p2;
    float4 p3;
};

[[vk::binding(0, 0)]] ConstantBuffer<BackgroundUniform> bg;

struct VsOut {
    float4 position : SV_Position;
    float2 uv : TEXCOORD0;
};

[shader("vertex")]
VsOut vs_main(uint vid : SV_VertexID) {
    float2 pos;
    float2 uv;
    if (vid == 0u) {
        pos = float2(-1.0, -1.0);
        uv = float2(0.0, 1.0);
    } else if (vid == 1u) {
        pos = float2(3.0, -1.0);
        uv = float2(2.0, 1.0);
    } else {
        pos = float2(-1.0, 3.0);
        uv = float2(0.0, -1.0);
    }
    VsOut o;
    o.position = float4(pos, 0.0, 1.0);
    o.uv = uv;
    return o;
}

// ---------------------------------------------------------------------------
// Deterministic Hash & Noise Helpers
// ---------------------------------------------------------------------------

float hash12(float2 p, float seed) {
    float3 p3 = frac(float3(p.x, p.y, p.x) * 0.1031 + seed * 0.0173);
    p3 += dot(p3, p3.yzx + 33.33);
    return frac((p3.x + p3.y) * p3.z);
}

float2 hash22(float2 p, float seed) {
    float3 p3 = frac(float3(p.x, p.y, p.x) * float3(0.1031, 0.1030, 0.0973) + seed * 0.0317);
    p3 += dot(p3, p3.yzx + 33.33);
    return frac((p3.xx + p3.yz) * p3.zy);
}

float hash11(float x, float seed) {
    float p = frac(x * 0.1031 + seed * 0.0713);
    p *= p + 33.33;
    p *= p + p;
    return frac(p);
}

float2 rotate2d(float2 v, float angle) {
    float c = cos(angle);
    float s = sin(angle);
    return float2(v.x * c - v.y * s, v.x * s + v.y * c);
}

float2 grad2(float2 cell, float seed, float evo) {
    float h = hash12(cell, seed) * TAU + evo;
    return float2(cos(h), sin(h));
}

float perlin2d(float2 p, float seed, float evo) {
    float2 i = floor(p);
    float2 f = frac(p);
    float2 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);

    float a = dot(grad2(i + float2(0.0, 0.0), seed, evo), f - float2(0.0, 0.0));
    float b = dot(grad2(i + float2(1.0, 0.0), seed, evo), f - float2(1.0, 0.0));
    float c = dot(grad2(i + float2(0.0, 1.0), seed, evo), f - float2(0.0, 1.0));
    float d = dot(grad2(i + float2(1.0, 1.0), seed, evo), f - float2(1.0, 1.0));

    return lerp(lerp(a, b, u.x), lerp(c, d, u.x), u.y);
}

float fbm_perlin(float2 p, int octaves, float lac, float pers, int mode, float seed, float evo) {
    float sum = 0.0;
    float amp = 0.5;
    float freq = 1.0;
    float norm = 0.0;
    for (int i = 0; i < 8; i++) {
        if (i >= octaves) break;
        float n = perlin2d(p * freq, seed + float(i) * 19.3, evo * (1.0 + float(i) * 0.15));
        float val;
        if (mode == 1) {
            // Ridged
            val = 1.0 - abs(n * 1.414);
            val = val * val;
        } else if (mode == 2) {
            // Turbulence
            val = abs(n * 1.414);
        } else {
            // Classic FBM normalized to [0, 1]
            val = n * 0.707 + 0.5;
        }
        sum += val * amp;
        norm += amp;
        freq *= lac;
        amp *= pers;
    }
    return clamp(sum / max(norm, 1e-4), 0.0, 1.0);
}

float3 hsl_to_rgb(float h, float s, float l) {
    float hue = frac(h);
    float c = (1.0 - abs(2.0 * l - 1.0)) * s;
    float x = c * (1.0 - abs(fmod(hue * 6.0, 2.0) - 1.0));
    float m = l - 0.5 * c;
    float3 rgb;
    if (hue < 1.0 / 6.0) rgb = float3(c, x, 0.0);
    else if (hue < 2.0 / 6.0) rgb = float3(x, c, 0.0);
    else if (hue < 3.0 / 6.0) rgb = float3(0.0, c, x);
    else if (hue < 4.0 / 6.0) rgb = float3(0.0, x, c);
    else if (hue < 5.0 / 6.0) rgb = float3(x, 0.0, c);
    else rgb = float3(c, 0.0, x);
    return saturate(rgb + m);
}

float4 alpha_over(float4 dst, float4 src) {
    float sa = saturate(src.a);
    float out_a = sa + dst.a * (1.0 - sa);
    float3 out_rgb = (out_a > 1e-5)
        ? (src.rgb * sa + dst.rgb * dst.a * (1.0 - sa)) / out_a
        : float3(0.0, 0.0, 0.0);
    return float4(out_rgb, out_a);
}

// ---------------------------------------------------------------------------
// Generators
// ---------------------------------------------------------------------------

float4 eval_color_gradient(float2 uv, float aspect) {
    int mode = int(bg.header.y + 0.5);
    if (mode == 0) {
        return bg.color_a;
    }
    float2 center = bg.p0.xy;
    float angle = bg.p0.z;
    float scale = max(bg.p0.w, 0.05);
    float curve = max(bg.p1.x, 0.1);
    float2 pos = bg.p1.yz;
    float cycle = bg.p1.w;

    float2 p = (uv - center - pos);
    float t = 0.0;
    if (mode == 1) {
        // Linear
        float2 dir = float2(cos(angle), sin(angle));
        t = dot(p, dir) * scale + 0.5;
    } else if (mode == 2) {
        // Radial
        float2 pa = float2(p.x * aspect, p.y);
        t = length(pa) * 2.0 * scale;
    } else {
        // Conic
        float2 pa = float2(p.x * aspect, p.y);
        float a = atan2(pa.y, pa.x) - angle;
        t = frac(a / TAU) * scale;
    }
    t = frac(t + cycle);
    if (mode != 3 && abs(cycle) < 1e-4) {
        // Keep standard linear/radial clamped cleanly when cycle is 0.
        if (mode == 1) {
            float2 dir = float2(cos(angle), sin(angle));
            t = saturate(dot(p, dir) * scale + 0.5);
        } else {
            float2 pa = float2(p.x * aspect, p.y);
            t = saturate(length(pa) * 2.0 * scale);
        }
    }
    t = pow(saturate(t), curve);
    return lerp(bg.color_a, bg.color_b, t);
}

float grid_dash_mask(float along_px, int line_style, float dash_len, float dash_gap, float dash_pos) {
    if (line_style == 0) return 1.0;
    float period = max(dash_len + dash_gap, 2.0);
    float phase = frac((along_px + dash_pos) / period) * period;
    if (line_style == 1) {
        // Dashed
        return 1.0 - smoothstep(dash_len - 0.75, dash_len + 0.75, phase);
    } else {
        // Dotted
        float dot_r = max(min(dash_len * 0.5, period * 0.45), 1.0);
        float d = abs(phase - dot_r);
        return 1.0 - smoothstep(dot_r - 0.75, dot_r + 0.75, d);
    }
}

float4 eval_grid(float2 px, float2 stage) {
    int line_style = int(bg.header.y + 0.5);
    float seed = bg.header.w;
    float2 spacing = max(bg.p0.xy, float2(4.0, 4.0));
    float2 lw = max(bg.p0.zw, float2(0.0, 0.0));
    float2 pos = bg.p1.xy;
    float rot = bg.p1.z;
    float wobble = bg.p1.w;
    float dash_len = max(bg.p2.x, 1.0);
    float dash_gap = max(bg.p2.y, 0.0);
    float dash_pos = bg.p2.z;
    float mid_pad = saturate(bg.p2.w);
    float pad_rand = saturate(bg.p3.x);

    float2 p = rotate2d(px - stage * 0.5 - pos, -rot) + stage * 0.5;
    if (wobble > 1e-4) {
        float wx = sin(p.y * 0.05 + seed) * wobble;
        float wy = cos(p.x * 0.05 + seed * 1.7) * wobble;
        p += float2(wx, wy);
    }

    float2 cell = floor(p / spacing);
    float2 local = p - cell * spacing;
    float2 dist_edge = min(local, spacing - local);

    // Optional middle padding breaks grid lines near cell centers.
    float cell_rand = hash12(cell, seed);
    float eff_pad = saturate(mid_pad * (1.0 - pad_rand * cell_rand));
    float2 frac_uv = local / spacing;
    float pad_mask_h = (eff_pad > 1e-4) ? step(eff_pad * 0.5, abs(frac_uv.x - 0.5)) : 1.0;
    float pad_mask_v = (eff_pad > 1e-4) ? step(eff_pad * 0.5, abs(frac_uv.y - 0.5)) : 1.0;

    float h_cov = (lw.y > 0.01)
        ? (1.0 - smoothstep(lw.y * 0.5 - 0.75, lw.y * 0.5 + 0.75, dist_edge.y))
        : 0.0;
    h_cov *= grid_dash_mask(p.x, line_style, dash_len, dash_gap, dash_pos) * pad_mask_h;

    float v_cov = (lw.x > 0.01)
        ? (1.0 - smoothstep(lw.x * 0.5 - 0.75, lw.x * 0.5 + 0.75, dist_edge.x))
        : 0.0;
    v_cov *= grid_dash_mask(p.y, line_style, dash_len, dash_gap, dash_pos) * pad_mask_v;

    float4 col = bg.color_a;
    col = alpha_over(col, float4(bg.color_b.rgb, bg.color_b.a * h_cov));
    col = alpha_over(col, float4(bg.color_c.rgb, bg.color_c.a * v_cov));
    return col;
}

float4 eval_white_noise(float2 px) {
    int dist = int(bg.header.y + 0.5);
    int cmode = int(bg.header.z + 0.5);
    float seed = bg.header.w;
    float2 pix_sz = max(bg.p0.xy, float2(1.0, 1.0));
    float bright = bg.p0.z;
    float contrast = max(bg.p0.w, 0.0);
    float animated = bg.p1.x;
    float refresh = max(bg.p1.y, 0.001);

    float time_step = (animated > 0.5) ? floor(bg.stage_info.z / refresh) : 0.0;
    float eff_seed = seed + time_step * 13.37;
    float2 cell = floor(px / pix_sz);

    float r1 = hash12(cell, eff_seed);
    float r2 = hash12(cell + float2(17.1, 31.7), eff_seed + 5.1);
    float r3 = hash12(cell + float2(53.3, 11.9), eff_seed + 9.7);

    float n_val = r1;
    if (dist == 1) {
        // Approximate Gaussian via Irwin-Hall (average of 3 uniforms)
        n_val = (r1 + r2 + r3) / 3.0;
    }

    float3 rgb;
    if (cmode == 1) {
        // RGB noise
        rgb = float3(r1, r2, r3);
        rgb = saturate((rgb - 0.5) * contrast + 0.5 + bright);
        return float4(rgb, 1.0);
    } else if (cmode == 2) {
        // TwoColor
        float t = saturate((n_val - 0.5) * contrast + 0.5 + bright);
        return lerp(bg.color_a, bg.color_b, t);
    } else {
        // Grayscale
        float g = saturate((n_val - 0.5) * contrast + 0.5 + bright);
        return float4(g, g, g, 1.0);
    }
}

float4 eval_perlin_noise(float2 uv, float aspect) {
    int mode = int(bg.header.y + 0.5);
    float seed = bg.header.w;
    float2 scale = max(bg.p0.xy, float2(0.1, 0.1));
    int octaves = clamp(int(bg.p0.z + 0.5), 1, 8);
    float lac = max(bg.p0.w, 1.0);
    float pers = clamp(bg.p1.x, 0.05, 1.0);
    float contrast = max(bg.p1.y, 0.1);
    float2 pos = bg.p1.zw;
    float evo = bg.p2.x;
    float warp_amt = bg.p2.y;
    float warp_scale = max(bg.p2.z, 0.1);

    float2 p = float2((uv.x - 0.5) * aspect, uv.y - 0.5) * scale + pos;
    if (warp_amt > 1e-4) {
        float wx = perlin2d(p * warp_scale + float2(5.2, 1.3), seed + 41.0, evo);
        float wy = perlin2d(p * warp_scale + float2(1.7, 9.2), seed + 83.0, evo);
        p += float2(wx, wy) * warp_amt;
    }

    float n = fbm_perlin(p, octaves, lac, pers, mode, seed, evo);
    float t = saturate((n - 0.5) * contrast + 0.5);
    return lerp(bg.color_a, bg.color_b, t);
}

float4 eval_centered_lines(float2 uv, float aspect) {
    float seed = bg.header.w;
    float2 center = bg.p0.xy;
    float rot = bg.p0.z;
    float count = max(bg.p0.w, 2.0);
    float line_w = clamp(bg.p1.x, 0.01, 1.0);
    float w_rand = saturate(bg.p1.y);
    float len = max(bg.p1.z, 0.02);
    float l_rand = saturate(bg.p1.w);
    float offset = max(bg.p2.x, 0.0);
    float o_rand = saturate(bg.p2.y);
    float a_rand = saturate(bg.p2.z);
    float fade_len = saturate(bg.p2.w);

    float2 d = float2((uv.x - center.x) * aspect, uv.y - center.y);
    float radius = length(d);
    float ang = atan2(d.y, d.x) - rot;
    float norm_ang = frac(ang / TAU);
    float sector_f = norm_ang * count;
    float sector_id = floor(sector_f);
    float sector_local = frac(sector_f) - 0.5;

    float r_a = (hash11(sector_id + 1.0, seed) - 0.5) * a_rand * 0.6;
    float r_w = 1.0 - hash11(sector_id + 17.0, seed) * w_rand * 0.7;
    float r_l = 1.0 - hash11(sector_id + 37.0, seed) * l_rand * 0.6;
    float r_o = 1.0 + (hash11(sector_id + 71.0, seed) - 0.5) * o_rand * 0.8;

    float half_w = max(line_w * r_w * 0.5, 0.005);
    float ang_dist = abs(sector_local - r_a);
    float ang_cov = 1.0 - smoothstep(half_w - 0.02, half_w + 0.02, ang_dist);

    float start_r = offset * r_o;
    float end_r = start_r + len * r_l;
    float f = max(fade_len * len * 0.5, 0.005);
    float rad_in = smoothstep(start_r, start_r + f, radius);
    float rad_out = 1.0 - smoothstep(end_r - f, end_r, radius);
    float cov = saturate(ang_cov * rad_in * rad_out);

    return alpha_over(bg.color_a, float4(bg.color_b.rgb, bg.color_b.a * cov));
}

float4 eval_rainbow(float2 uv, float aspect) {
    int mode = int(bg.header.y + 0.5);
    float2 center = bg.p0.xy;
    float angle = bg.p0.z;
    float scale = max(bg.p0.w, 0.05);
    float sat = saturate(bg.p1.x);
    float light = saturate(bg.p1.y);
    float cycle = bg.p1.z;
    float2 pos = float2(bg.p1.w, bg.p2.x);

    float2 p = uv - center - pos;
    float hue = 0.0;
    if (mode == 1) {
        float2 pa = float2(p.x * aspect, p.y);
        hue = length(pa) * 2.0 * scale;
    } else if (mode == 2) {
        float2 pa = float2(p.x * aspect, p.y);
        hue = frac((atan2(pa.y, pa.x) - angle) / TAU) * scale;
    } else {
        float2 dir = float2(cos(angle), sin(angle));
        hue = (dot(p, dir) + 0.5) * scale;
    }
    float3 rgb = hsl_to_rgb(hue + cycle, sat, light);
    return float4(rgb, 1.0);
}

float4 eval_checkerboard(float2 px, float2 stage) {
    float2 cell_sz = max(bg.p0.xy, float2(2.0, 2.0));
    float2 pos = bg.p0.zw;
    float rot = bg.p1.x;
    float softness = clamp(bg.p1.y, 0.0, 0.5);

    float2 p = rotate2d(px - stage * 0.5 - pos, -rot) + stage * 0.5;
    float2 g = p / cell_sz;
    float2 cell = floor(g);
    float parity = fmod(abs(cell.x + cell.y), 2.0);

    if (softness > 1e-4) {
        float2 f = frac(g);
        float2 d = min(f, 1.0 - f);
        float edge = smoothstep(0.0, softness, min(d.x, d.y));
        float mix_t = lerp(0.5, parity, edge);
        return lerp(bg.color_a, bg.color_b, mix_t);
    }
    return (parity < 0.5) ? bg.color_a : bg.color_b;
}

float4 eval_voronoi(float2 uv, float aspect) {
    int mode = int(bg.header.y + 0.5);
    float seed = bg.header.w;
    float2 scale = max(bg.p0.xy, float2(0.5, 0.5));
    float jitter = saturate(bg.p0.z);
    float edge_w = max(bg.p0.w, 0.002);
    float2 pos = bg.p1.xy;
    float evo = bg.p1.z;

    float2 p = float2((uv.x - 0.5) * aspect, uv.y - 0.5) * scale + pos;
    float2 ip = floor(p);
    float2 fp = frac(p);

    float d1 = 8.0;
    float d2 = 8.0;
    float cell_id = 0.0;

    for (int j = -1; j <= 1; j++) {
        for (int i = -1; i <= 1; i++) {
            float2 nb = float2(float(i), float(j));
            float2 rnd = hash22(ip + nb, seed);
            float2 anim = 0.5 + 0.5 * sin(evo + TAU * rnd);
            float2 pt = nb + lerp(float2(0.5, 0.5), anim, jitter) - fp;
            float dist = length(pt);
            if (dist < d1) {
                d2 = d1;
                d1 = dist;
                cell_id = hash12(ip + nb, seed + 17.0);
            } else if (dist < d2) {
                d2 = dist;
            }
        }
    }

    if (mode == 1) {
        // Distance
        float t = saturate(d1);
        return lerp(bg.color_a, bg.color_b, t);
    } else if (mode == 2) {
        // Edges
        float edge_dist = d2 - d1;
        float e = 1.0 - smoothstep(edge_w * 0.5, edge_w * 1.5, edge_dist);
        return lerp(bg.color_a, bg.color_b, e);
    } else {
        // Cells
        return lerp(bg.color_a, bg.color_b, cell_id);
    }
}

float4 eval_test_pattern(float2 uv, float2 px, float2 stage) {
    int pat = int(bg.header.y + 0.5);
    float bright = max(bg.p0.x, 0.0);
    float sat = max(bg.p0.y, 0.0);
    float show_grid = bg.p0.z;

    float3 rgb = float3(0.1, 0.1, 0.1);
    if (pat == 2) {
        // Calibration Grid Chart
        float2 cell = frac(px / 48.0);
        float2 edge = min(cell, 1.0 - cell) * 48.0;
        float gline = 1.0 - smoothstep(0.5, 1.5, min(edge.x, edge.y));
        float aspect = stage.x / max(stage.y, 1.0);
        float2 c = float2((uv.x - 0.5) * aspect, uv.y - 0.5);
        float ring = 1.0 - smoothstep(0.004, 0.008, abs(length(c) - 0.38));
        float cross = max(
            1.0 - smoothstep(0.5, 1.5, abs(px.x - stage.x * 0.5)),
            1.0 - smoothstep(0.5, 1.5, abs(px.y - stage.y * 0.5))
        );
        rgb = float3(0.16, 0.16, 0.18);
        rgb = lerp(rgb, float3(0.38, 0.38, 0.42), gline);
        rgb = lerp(rgb, float3(0.95, 0.95, 0.95), max(ring, cross));
    } else {
        // 7-bar SMPTE or Full-height Color Bars
        int bar = clamp(int(floor(uv.x * 7.0)), 0, 6);
        float3 top_bars[7] = {
            float3(0.75, 0.75, 0.75), // White/Gray
            float3(0.75, 0.75, 0.00), // Yellow
            float3(0.00, 0.75, 0.75), // Cyan
            float3(0.00, 0.75, 0.00), // Green
            float3(0.75, 0.00, 0.75), // Magenta
            float3(0.75, 0.00, 0.00), // Red
            float3(0.00, 0.00, 0.75)  // Blue
        };
        if (pat == 1 || uv.y < 0.67) {
            rgb = top_bars[bar];
        } else if (uv.y < 0.75) {
            float3 mid_bars[7] = {
                float3(0.00, 0.00, 0.75),
                float3(0.07, 0.07, 0.07),
                float3(0.75, 0.00, 0.75),
                float3(0.07, 0.07, 0.07),
                float3(0.00, 0.75, 0.75),
                float3(0.07, 0.07, 0.07),
                float3(0.75, 0.75, 0.75)
            };
            rgb = mid_bars[bar];
        } else {
            // Bottom PLUGE & luminance blocks
            if (uv.x < 0.18) rgb = float3(0.0, 0.13, 0.30);
            else if (uv.x < 0.36) rgb = float3(1.0, 1.0, 1.0);
            else if (uv.x < 0.54) rgb = float3(0.20, 0.0, 0.42);
            else if (uv.x < 0.72) rgb = float3(0.07, 0.07, 0.07);
            else if (uv.x < 0.86) rgb = float3(0.03, 0.03, 0.03);
            else rgb = float3(0.12, 0.12, 0.12);
        }
    }

    if (show_grid > 0.5) {
        float2 cell = frac(px / 64.0);
        float2 edge = min(cell, 1.0 - cell) * 64.0;
        float gl = 1.0 - smoothstep(0.5, 1.5, min(edge.x, edge.y));
        rgb = lerp(rgb, float3(1.0, 1.0, 1.0), gl * 0.35);
    }

    float luma = dot(rgb, float3(0.2126, 0.7152, 0.0722));
    rgb = lerp(float3(luma, luma, luma), rgb, sat) * bright;
    return float4(saturate(rgb), 1.0);
}

[shader("fragment")]
float4 fs_main(VsOut input) : SV_Target {
    int kind = int(bg.header.x + 0.5);
    float2 stage = max(bg.stage_info.xy, float2(1.0, 1.0));
    float aspect = stage.x / stage.y;
    float2 uv = input.uv;
    float2 px = uv * stage;

    float4 col;
    if (kind == 0) {
        col = bg.color_a;
    } else if (kind == 1) {
        col = eval_color_gradient(uv, aspect);
    } else if (kind == 2) {
        col = eval_grid(px, stage);
    } else if (kind == 3) {
        col = eval_white_noise(px);
    } else if (kind == 4) {
        col = eval_perlin_noise(uv, aspect);
    } else if (kind == 5) {
        col = eval_centered_lines(uv, aspect);
    } else if (kind == 6) {
        col = eval_rainbow(uv, aspect);
    } else if (kind == 7) {
        col = eval_checkerboard(px, stage);
    } else if (kind == 8) {
        col = eval_voronoi(uv, aspect);
    } else {
        col = eval_test_pattern(uv, px, stage);
    }

    col.a *= saturate(bg.stage_info.w);
    return col;
}
