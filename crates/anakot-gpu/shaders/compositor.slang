// Anakot Native Stage Compositor Shader (Khronos Slang -> WGSL)
//
// Composites evaluated MotionScene layers & media textures with transforms
// (scale, rotation around anchor), opacity, rounded corners, linear gradients,
// procedural shader-quad effects, and intro/outro transitions (fade, slide,
// zoom, wipe).
//
// Layer kinds (style.x):
//   0.0 = Solid / RoundedRect (with optional stroke)
//   1.0 = Circle (with optional stroke)
//   2.0 = Linear Gradient
//   3.0 = Textured Image / Video Frame / Rasterized Text
//   4.0 = Procedural ShaderQuad (radial glow / grid / vignette)
//
// Transition kinds (transition.x):
//   0.0 = None
//   1.0 = Fade / Dissolve
//   2.0 = WipeLeft
//   3.0 = WipeRight
//   4.0 = WipeUp
//   5.0 = WipeDown

struct StageGlobals {
    float4 stage_info; // (scene_width, scene_height, time_sec, aspect)
    float4 transition; // (transition_kind, progress_0_to_1, global_opacity, pad)
};

struct StageLayer {
    float4 bounds;        // (x, y, w, h) in scene pixels
    float4 transform;     // (anchor_x, anchor_y, scale_x, scale_y)
    float4 color_a;       // primary fill / start color / tint RGBA
    float4 color_b;       // stroke color / end color / shader secondary RGBA
    float4 style;         // (kind, corner_radius, border_width, rotation_rad)
    float4 extra;         // (opacity, angle_rad_or_effect_id, local_time, pad)
    float4 shader_params; // custom shader quad parameters
    float4 uv_rect;       // (u0, v0, u1, v1)
};

[[vk::binding(0, 0)]] ConstantBuffer<StageGlobals> globals;
[[vk::binding(1, 0)]] StructuredBuffer<StageLayer> layers;
[[vk::binding(0, 1)]] Texture2D<float4> layer_tex;
[[vk::binding(1, 1)]] SamplerState layer_samp;

struct VsOut {
    float4 position : SV_Position;
    float2 local_px : TEXCOORD0;
    float2 uv : TEXCOORD1;
    float2 stage_uv : TEXCOORD2;
    nointerpolation uint layer_idx : TEXCOORD3;
};

float2 quad_corner(uint vid) {
    if (vid == 0u) return float2(0.0, 0.0);
    if (vid == 1u || vid == 4u) return float2(1.0, 0.0);
    if (vid == 2u || vid == 3u) return float2(0.0, 1.0);
    return float2(1.0, 1.0);
}

float sd_rounded_box(float2 p, float2 b, float r) {
    float rad = clamp(r, 0.0, min(b.x, b.y));
    float2 q = abs(p) - b + float2(rad, rad);
    return min(max(q.x, q.y), 0.0) + length(max(q, float2(0.0, 0.0))) - rad;
}

float4 composite_stroke(float4 fill_col, float4 stroke_col, float stroke_cov) {
    float sa = clamp(stroke_cov, 0.0, 1.0) * stroke_col.a;
    float out_a = sa + fill_col.a * (1.0 - sa);
    float3 out_rgb = (out_a > 1e-5)
        ? (stroke_col.rgb * sa + fill_col.rgb * fill_col.a * (1.0 - sa)) / out_a
        : float3(0.0, 0.0, 0.0);
    return float4(out_rgb, out_a);
}

[shader("vertex")]
VsOut vs_main(uint vid : SV_VertexID, uint iid : SV_InstanceID) {
    StageLayer layer = layers[iid];
    float2 corner = quad_corner(vid);
    float2 size = layer.bounds.zw;
    float2 local = corner * size;

    // Transform around anchor point.
    float2 pivot = size * layer.transform.xy;
    float2 rel = (local - pivot) * layer.transform.zw;
    float c = cos(layer.style.w);
    float s = sin(layer.style.w);
    float2 rotated = float2(rel.x * c - rel.y * s, rel.x * s + rel.y * c);
    float2 scene_px = layer.bounds.xy + pivot + rotated;

    float2 stage = max(globals.stage_info.xy, float2(1.0, 1.0));
    float2 stage_uv = scene_px / stage;
    float2 ndc = stage_uv * 2.0 - 1.0;
    ndc.y = -ndc.y;

    VsOut o;
    o.position = float4(ndc, 0.0, 1.0);
    o.local_px = local;
    o.uv = lerp(layer.uv_rect.xy, layer.uv_rect.zw, corner);
    o.stage_uv = stage_uv;
    o.layer_idx = iid;
    return o;
}

[shader("fragment")]
float4 fs_main(VsOut input) : SV_Target {
    // Sample in uniform control flow for strict WGSL compliance.
    float4 tex_col = layer_tex.Sample(layer_samp, input.uv);

    StageLayer layer = layers[input.layer_idx];
    float2 size = max(layer.bounds.zw, float2(1.0, 1.0));
    float2 half_size = size * 0.5;
    float2 rel = input.local_px - half_size;
    float kind = layer.style.x;
    float corner_r = layer.style.y;
    float border_w = layer.style.z;
    float aa = 1.0;

    float mask = 1.0;
    float4 col = layer.color_a;

    if (kind > 0.5 && kind < 1.5) {
        // 1: Circle
        float radius = min(half_size.x, half_size.y);
        float d = length(rel) - radius;
        mask = 1.0 - smoothstep(-aa, aa, d);
        if (border_w > 0.01) {
            float inner = 1.0 - smoothstep(-aa, aa, d + border_w);
            float stroke_cov = clamp(1.0 - inner, 0.0, 1.0);
            col = composite_stroke(col, layer.color_b, stroke_cov);
        }
    } else {
        float d = sd_rounded_box(rel, half_size, corner_r);
        mask = 1.0 - smoothstep(-aa, aa, d);

        if (kind > 1.5 && kind < 2.5) {
            // 2: Linear Gradient
            float angle = layer.extra.y;
            float2 dir = float2(cos(angle), sin(angle));
            float t = clamp(dot(rel / size, dir) + 0.5, 0.0, 1.0);
            col = lerp(layer.color_a, layer.color_b, t);
        } else if (kind > 2.5 && kind < 3.5) {
            // 3: Textured Quad
            col = tex_col * layer.color_a;
        } else if (kind > 3.5) {
            // 4: Procedural ShaderQuad (0=radial_glow, 1=grid, 2=vignette)
            float2 norm_uv = input.local_px / size;
            float effect_id = layer.extra.y;
            float t = layer.extra.z;
            if (effect_id < 0.5) {
                // Animated soft radial glow
                float2 center = layer.shader_params.xy;
                float radius = max(layer.shader_params.z, 0.1);
                float pulse = 0.92 + 0.08 * sin(t * 2.5);
                float dist = length(norm_uv - center) / (radius * pulse);
                float glow = exp(-dist * dist * 2.2);
                col = lerp(layer.color_b, layer.color_a, glow);
                col.a *= glow;
            } else if (effect_id < 1.5) {
                // Crisp subtle tech grid
                float density = max(layer.shader_params.x, 8.0);
                float2 g = abs(frac(norm_uv * density - 0.5) - 0.5);
                float line_v = 1.0 - smoothstep(0.02, 0.05, min(g.x, g.y));
                col = lerp(layer.color_b, layer.color_a, line_v);
                col.a *= max(line_v, 0.15);
            } else {
                // Soft vignette
                float dist = length(norm_uv - float2(0.5, 0.5)) * 1.414;
                float vig = smoothstep(0.35, 1.0, dist);
                col = float4(layer.color_a.rgb, layer.color_a.a * vig);
            }
        } else if (border_w > 0.01) {
            // 0: RoundedRect with stroke
            float inner = 1.0 - smoothstep(-aa, aa, d + border_w);
            float stroke_cov = clamp(1.0 - inner, 0.0, 1.0);
            col = composite_stroke(col, layer.color_b, stroke_cov);
        }
    }

    // Apply stage-level transition mask (wipe/fade) unless extra.w > 0.5 (stage backdrop).
    float final_alpha;
    if (layer.extra.w > 0.5) {
        final_alpha = col.a * mask * layer.extra.x;
    } else {
        float trans_kind = globals.transition.x;
        float trans_p = clamp(globals.transition.y, 0.0, 1.0);
        float trans_alpha = clamp(globals.transition.z, 0.0, 1.0);
        float wipe = 1.0;
        if (trans_kind > 1.5 && trans_kind < 2.5) {
            wipe = 1.0 - smoothstep(trans_p - 0.02, trans_p + 0.02, input.stage_uv.x);
        } else if (trans_kind > 2.5 && trans_kind < 3.5) {
            wipe = smoothstep(1.0 - trans_p - 0.02, 1.0 - trans_p + 0.02, input.stage_uv.x);
        } else if (trans_kind > 3.5 && trans_kind < 4.5) {
            wipe = 1.0 - smoothstep(trans_p - 0.02, trans_p + 0.02, input.stage_uv.y);
        } else if (trans_kind > 4.5 && trans_kind < 5.5) {
            wipe = smoothstep(1.0 - trans_p - 0.02, 1.0 - trans_p + 0.02, input.stage_uv.y);
        }
        final_alpha = col.a * mask * layer.extra.x * trans_alpha * wipe;
    }
    return float4(col.rgb, final_alpha);
}
