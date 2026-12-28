// Anakot Native UI SDF Batch Shader (Khronos Slang -> WGSL)
//
// Supports instanced antialiased rounded rects, borders, soft drop shadows,
// linear gradients, textured/glyph-atlas quads, SDF lines, and circles, with
// per-primitive scissor clip rectangles.
//
// Primitive kinds (params.x):
//   0.0 = RoundedRect (fill + optional border)
//   1.0 = DropShadow  (soft blurred rounded box)
//   2.0 = GradientRect (linear gradient color -> color2 with angle params.z)
//   3.0 = TexturedQuad (RGBA texture or alpha glyph mask in params.w > 0.5)
//   4.0 = SdfLine     (rect.xy = p0, rect.zw = p1, params.y = stroke_width)
//   5.0 = Circle      (rect = bounding box, optional border)

struct UiGlobals {
    float4 viewport_scale; // (width, height, scale_factor, time_sec)
};

struct UiPrimitive {
    float4 rect;          // (x, y, w, h) OR for line: (x0, y0, x1, y1)
    float4 clip_rect;     // (clip_x, clip_y, clip_w, clip_h)
    float4 color;         // primary fill / tint RGBA
    float4 color2;        // gradient end color OR border color RGBA
    float4 border_color;  // border RGBA (used by gradient/textured when needed)
    float4 radii;         // corner radii (tl, tr, br, bl)
    float4 uv_rect;       // (u0, v0, u1, v1)
    float4 params;        // (kind, border_or_width, blur_or_angle, flags)
};

[[vk::binding(0, 0)]] ConstantBuffer<UiGlobals> globals;
[[vk::binding(1, 0)]] StructuredBuffer<UiPrimitive> primitives;
[[vk::binding(0, 1)]] Texture2D<float4> atlas_tex;
[[vk::binding(1, 1)]] SamplerState atlas_samp;
[[vk::binding(2, 1)]] SamplerState atlas_linear_samp;

struct VsOut {
    float4 position : SV_Position;
    float2 screen_px : TEXCOORD0;
    float2 uv : TEXCOORD1;
    nointerpolation uint instance_idx : TEXCOORD2;
};

float2 quad_corner(uint vid) {
    if (vid == 0u) return float2(0.0, 0.0);
    if (vid == 1u || vid == 4u) return float2(1.0, 0.0);
    if (vid == 2u || vid == 3u) return float2(0.0, 1.0);
    return float2(1.0, 1.0);
}

float sd_rounded_box(float2 p, float2 half_size, float4 radii) {
    // radii: x=tl, y=tr, z=br, w=bl (in Y-down screen coordinates)
    float r_right = (p.y < 0.0) ? radii.y : radii.z;
    float r_left  = (p.y < 0.0) ? radii.x : radii.w;
    float r = (p.x > 0.0) ? r_right : r_left;
    float max_r = min(half_size.x, half_size.y);
    r = clamp(r, 0.0, max_r);
    float2 q = abs(p) - half_size + float2(r, r);
    return min(max(q.x, q.y), 0.0) + length(max(q, float2(0.0, 0.0))) - r;
}

float sd_segment(float2 p, float2 a, float2 b) {
    float2 pa = p - a;
    float2 ba = b - a;
    float denom = max(dot(ba, ba), 1e-6);
    float h = clamp(dot(pa, ba) / denom, 0.0, 1.0);
    return length(pa - ba * h);
}

[shader("vertex")]
VsOut vs_main(uint vid : SV_VertexID, uint iid : SV_InstanceID) {
    UiPrimitive prim = primitives[iid];
    float2 corner = quad_corner(vid);
    float kind = prim.params.x;

    float2 min_px;
    float2 max_px;
    if (kind > 3.5 && kind < 4.5) {
        // SDF line: expand bounding box by stroke radius + AA padding.
        float pad = prim.params.y * 0.5 + 2.5;
        min_px = min(prim.rect.xy, prim.rect.zw) - float2(pad, pad);
        max_px = max(prim.rect.xy, prim.rect.zw) + float2(pad, pad);
    } else if (kind > 0.5 && kind < 1.5) {
        // Drop shadow: expand quad by blur radius.
        float pad = max(prim.params.z, 1.0) * 2.5 + 2.0;
        min_px = prim.rect.xy - float2(pad, pad);
        max_px = prim.rect.xy + prim.rect.zw + float2(pad, pad);
    } else if (kind > 2.5 && kind < 3.5 && prim.params.w > 0.5) {
        // Glyph quad: exact 1:1 physical pixel bounds (zero padding bleed).
        min_px = prim.rect.xy;
        max_px = prim.rect.xy + prim.rect.zw;
    } else {
        float pad = 1.5;
        min_px = prim.rect.xy - float2(pad, pad);
        max_px = prim.rect.xy + prim.rect.zw + float2(pad, pad);
    }

    float2 px = lerp(min_px, max_px, corner);
    float2 vp = max(globals.viewport_scale.xy, float2(1.0, 1.0));
    float2 ndc = (px / vp) * 2.0 - 1.0;
    ndc.y = -ndc.y;

    VsOut o;
    o.position = float4(ndc, 0.0, 1.0);
    o.screen_px = px;
    if (kind > 2.5 && kind < 3.5 && prim.params.w > 0.5) {
        o.uv = lerp(prim.uv_rect.xy, prim.uv_rect.zw, corner);
    } else {
        // Map UV cleanly to the unpadded rect bounds so textured quads stay crisp.
        float2 rect_size = max(prim.rect.zw, float2(1e-4, 1e-4));
        float2 local_t = clamp((px - prim.rect.xy) / rect_size, float2(0.0, 0.0), float2(1.0, 1.0));
        o.uv = lerp(prim.uv_rect.xy, prim.uv_rect.zw, local_t);
    }
    o.instance_idx = iid;
    return o;
}

[shader("fragment")]
float4 fs_main(VsOut input) : SV_Target {
    // Sample texture in uniform control flow for strict WGSL/naga compliance.
    // Glyph masks use nearest-neighbor 1:1 texel sampling; full-color images use
    // a linear sampler so logos stay smooth at arbitrary UI sizes.
    float4 sampled_nearest = atlas_tex.Sample(atlas_samp, input.uv);
    float4 sampled_linear = atlas_tex.Sample(atlas_linear_samp, input.uv);

    UiPrimitive prim = primitives[input.instance_idx];
    float2 p = input.screen_px;

    // Scissor clip rect check (disabled if clip width/height <= 0).
    if (prim.clip_rect.z > 0.0 && prim.clip_rect.w > 0.0) {
        if (p.x < prim.clip_rect.x || p.y < prim.clip_rect.y ||
            p.x > prim.clip_rect.x + prim.clip_rect.z ||
            p.y > prim.clip_rect.y + prim.clip_rect.w) {
            return float4(0.0, 0.0, 0.0, 0.0);
        }
    }

    float scale = max(globals.viewport_scale.z, 1.0);
    float aa = 0.5 / scale;
    float kind = prim.params.x;
    float4 sampled = (kind > 2.5 && kind < 3.5 && prim.params.w > 0.5) ? sampled_nearest : sampled_linear;

    // 3 (glyph flag): Crisp 1:1 glyph mask — bypass rounded-box SDF outer_a fade completely.
    if (kind > 2.5 && kind < 3.5 && prim.params.w > 0.5) {
        return float4(prim.color.rgb, prim.color.a * sampled.a);
    }

    // 4: SDF Line
    if (kind > 3.5 && kind < 4.5) {
        float d = sd_segment(p, prim.rect.xy, prim.rect.zw) - prim.params.y * 0.5;
        float alpha = 1.0 - smoothstep(-aa, aa, d);
        return float4(prim.color.rgb, prim.color.a * alpha);
    }

    float2 center = prim.rect.xy + prim.rect.zw * 0.5;
    float2 half_size = prim.rect.zw * 0.5;
    float2 rel = p - center;

    // 1: Drop Shadow
    if (kind > 0.5 && kind < 1.5) {
        float blur = max(prim.params.z, 1.0);
        float d = sd_rounded_box(rel, half_size, prim.radii);
        float shadow = 1.0 - smoothstep(-blur * 0.35, blur * 1.65, d);
        return float4(prim.color.rgb, prim.color.a * shadow * shadow);
    }

    // 5: Circle / Ellipse
    if (kind > 4.5) {
        float radius = min(half_size.x, half_size.y);
        float d = length(rel) - radius;
        float fill_a = 1.0 - smoothstep(-aa, aa, d);
        float border_w = prim.params.y;
        float4 out_col = float4(prim.color.rgb, prim.color.a * fill_a);
        if (border_w > 0.01) {
            float inner_a = 1.0 - smoothstep(-aa, aa, d + border_w);
            float ring_a = clamp(fill_a - inner_a, 0.0, 1.0);
            float4 bcol = prim.color2;
            out_col.rgb = lerp(out_col.rgb, bcol.rgb, ring_a * bcol.a);
            out_col.a = max(out_col.a, ring_a * bcol.a);
        }
        return out_col;
    }

    // Shared rounded-box SDF for RoundedRect (0), GradientRect (2), TexturedQuad (3).
    float d = sd_rounded_box(rel, half_size, prim.radii);
    float outer_a = 1.0 - smoothstep(-aa, aa, d);
    if (outer_a <= 0.0001) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float4 base_col = prim.color;

    if (kind > 1.5 && kind < 2.5) {
        // 2: Linear Gradient
        float angle = prim.params.z;
        float2 dir = float2(cos(angle), sin(angle));
        float2 norm = rel / max(prim.rect.zw, float2(1.0, 1.0));
        float t = clamp(dot(norm, dir) + 0.5, 0.0, 1.0);
        base_col = lerp(prim.color, prim.color2, t);
    } else if (kind > 2.5 && kind < 3.5) {
        // 3: Textured Quad or Glyph Atlas
        if (prim.params.w > 0.5) {
            // Standard RGBA8 white+alpha glyph coverage mask ([255, 255, 255, cov])
            // matching cosmic-text SwashContent::Mask uploads: coverage lives in `.a`.
            float cov = sampled.a;
            base_col = float4(prim.color.rgb, prim.color.a * cov);
        } else {
            base_col = sampled * prim.color;
        }
    }

    float border_w = prim.params.y;
    if (border_w > 0.01) {
        float inner_a = 1.0 - smoothstep(-aa, aa, d + border_w);
        float4 fill_px = float4(base_col.rgb, base_col.a * inner_a);
        float4 bcol = (kind > 1.5) ? prim.border_color : prim.color2;
        float border_mask = clamp(outer_a - inner_a, 0.0, 1.0);
        float out_a = fill_px.a + bcol.a * border_mask * (1.0 - fill_px.a);
        float3 out_rgb = (out_a > 1e-5)
            ? (fill_px.rgb * fill_px.a + bcol.rgb * (bcol.a * border_mask) * (1.0 - fill_px.a)) / out_a
            : float3(0.0, 0.0, 0.0);
        return float4(out_rgb, out_a);
    }

    return float4(base_col.rgb, base_col.a * outer_a);
}
