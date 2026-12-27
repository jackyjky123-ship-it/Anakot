// Anakot Native GPU Visual Modifier Post-Process Shader (Khronos Slang -> WGSL)
//
// Executes Shrimply-parity visual modifiers in a ping-pong render pipeline at 60fps.
// Uses explicit `SampleLevel(..., 0.0)` everywhere so all per-effect branches comply
// with strict WGSL/naga uniform control flow rules.
//
// Effect codes (`header.x`):
//   0  = PassThrough Copy
//   1  = ColorCorrection (exposure, brightness, contrast, saturation, temp, tint, hue)
//   2  = ColorGrading    (lift, gamma, gain)
//   3  = Vignette        (intensity, softness, roundness)
//   4  = Invert          (amount)
//   5  = Duotone         (shadow_color, highlight_color, mix)
//   6  = Posterize       (levels)
//   7  = Threshold       (cutoff)
//   8  = GaussianBlur    (separable 9-tap: radius, dir_x, dir_y)
//   9  = DirectionalBlur (radius, angle_rad)
//   10 = RadialBlur      (strength, center_x, center_y)
//   11 = Sharpen         (amount)
//   12 = Crop            (top, bottom, left, right, feather)
//   13 = CameraShake     (amplitude, frequency, rotation_rad)
//   14 = Mirror          (horizontal, vertical)
//   15 = Fisheye         (strength)
//   16 = WaveRipple      (amplitude, frequency, speed)
//   17 = GlowBloom       (threshold, intensity, radius)
//   18 = DropShadow      (offset_x, offset_y, blur, color_a)
//   19 = AlphaOutline    (width, color_a)
//   20 = ChromaticAberration (offset_px, angle_rad)
//   21 = Glitch          (intensity, block_size, rgb_split)
//   22 = FilmGrain       (intensity, size)
//   23 = Pixelate        (block_size)
//   24 = Halftone        (dot_size, contrast)
//   25 = ScanlinesCrt    (density, opacity, curvature)
//   26 = ChromaKey       (key_color=color_a, similarity, smoothness, spill_suppression)
//   27 = LumaKey         (min_luma, max_luma, feather)
//   28 = ShapeMask       (shape_is_ellipse, x, y, w, h, feather, invert)

struct ModifierUniform {
    float4 header;  // (effect_code, width, height, time_sec)
    float4 p0;      // params 0..3
    float4 p1;      // params 4..7
    float4 p2;      // params 8..11
    float4 color_a; // color A RGBA or lift RGB
    float4 color_b; // color B RGBA or gamma RGB
    float4 color_c; // color C RGBA or gain RGB
};

[[vk::binding(0, 0)]] ConstantBuffer<ModifierUniform> u;
[[vk::binding(0, 1)]] Texture2D<float4> src_tex;
[[vk::binding(1, 1)]] SamplerState src_samp;

struct VsOut {
    float4 position : SV_Position;
    float2 uv : TEXCOORD0;
};

[shader("vertex")]
VsOut vs_main(uint vid : SV_VertexID) {
    // Fullscreen triangle covering NDC [-1, 1] x [-1, 1] with Y-down UV [0, 1].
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

float4 sample_src(float2 uv) {
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }
    return src_tex.SampleLevel(src_samp, uv, 0.0);
}

float4 sample_clamped(float2 uv) {
    return src_tex.SampleLevel(src_samp, clamp(uv, float2(0.0, 0.0), float2(1.0, 1.0)), 0.0);
}

float luma(float3 c) {
    return dot(c, float3(0.2126, 0.7152, 0.0722));
}

float hash21(float2 p) {
    float h = dot(p, float2(127.1, 311.7));
    return frac(sin(h) * 43758.5453123);
}

float3 rotate_hue(float3 col, float angle_rad) {
    float c = cos(angle_rad);
    float s = sin(angle_rad);
    float3 k = float3(0.57735026, 0.57735026, 0.57735026);
    return col * c + cross(k, col) * s + k * dot(k, col) * (1.0 - c);
}

float2 rgb_to_cbcr(float3 rgb) {
    float cb = -0.168736 * rgb.r - 0.331264 * rgb.g + 0.5 * rgb.b;
    float cr =  0.5 * rgb.r - 0.418688 * rgb.g - 0.081312 * rgb.b;
    return float2(cb, cr);
}

[shader("fragment")]
float4 fs_main(VsOut input) : SV_Target {
    int code = int(round(u.header.x));
    float2 res = max(u.header.yz, float2(1.0, 1.0));
    float2 texel = float2(1.0, 1.0) / res;
    float time_sec = u.header.w;
    float2 uv = input.uv;

    // 0: Pass-through copy
    if (code == 0) {
        return sample_clamped(uv);
    }

    // 1: ColorCorrection
    if (code == 1) {
        float4 col = sample_clamped(uv);
        float exposure = u.p0.x;
        float brightness = u.p0.y;
        float contrast = u.p0.z;
        float saturation = u.p0.w;
        float temperature = u.p1.x;
        float tint = u.p1.y;
        float hue_deg = u.p1.z;

        float3 rgb = col.rgb * exp2(exposure);
        rgb += float3(brightness, brightness, brightness);
        rgb = (rgb - 0.5) * contrast + 0.5;
        rgb.r += temperature * 0.18;
        rgb.b -= temperature * 0.18;
        rgb.g += tint * 0.15;
        float y = luma(rgb);
        rgb = lerp(float3(y, y, y), rgb, saturation);
        if (abs(hue_deg) > 0.001) {
            rgb = rotate_hue(rgb, hue_deg * 0.0174532925);
        }
        return float4(clamp(rgb, float3(0.0, 0.0, 0.0), float3(1.0, 1.0, 1.0)), col.a);
    }

    // 2: ColorGrading (Lift / Gamma / Gain)
    if (code == 2) {
        float4 col = sample_clamped(uv);
        float3 lift = u.color_a.rgb;
        float3 gamma = max(u.color_b.rgb, float3(0.05, 0.05, 0.05));
        float3 gain = u.color_c.rgb;
        float3 rgb = col.rgb * gain + lift * (1.0 - col.rgb);
        rgb = clamp(rgb, float3(0.0, 0.0, 0.0), float3(1.0, 1.0, 1.0));
        rgb = pow(rgb, float3(1.0, 1.0, 1.0) / gamma);
        return float4(clamp(rgb, float3(0.0, 0.0, 0.0), float3(1.0, 1.0, 1.0)), col.a);
    }

    // 3: Vignette
    if (code == 3) {
        float4 col = sample_clamped(uv);
        float intensity = u.p0.x;
        float softness = max(u.p0.y, 0.02);
        float roundness = max(u.p0.z, 0.2);
        float2 centered = (uv - float2(0.5, 0.5)) * 2.0;
        float aspect = res.x / res.y;
        centered.x *= lerp(1.0, aspect, clamp(roundness - 0.5, 0.0, 1.0));
        float dist = length(centered);
        float edge0 = max(1.0 - softness, 0.05);
        float vig = smoothstep(edge0, edge0 + softness + 0.35, dist);
        float factor = clamp(1.0 - vig * intensity, 0.0, 1.0);
        return float4(col.rgb * factor, col.a);
    }

    // 4: Invert
    if (code == 4) {
        float4 col = sample_clamped(uv);
        float amount = clamp(u.p0.x, 0.0, 1.0);
        float3 inv = float3(1.0, 1.0, 1.0) - col.rgb;
        return float4(lerp(col.rgb, inv, amount), col.a);
    }

    // 5: Duotone
    if (code == 5) {
        float4 col = sample_clamped(uv);
        float mix_amt = clamp(u.p0.x, 0.0, 1.0);
        float y = clamp(luma(col.rgb), 0.0, 1.0);
        float3 duo = lerp(u.color_a.rgb, u.color_b.rgb, y);
        return float4(lerp(col.rgb, duo, mix_amt), col.a);
    }

    // 6: Posterize
    if (code == 6) {
        float4 col = sample_clamped(uv);
        float levels = clamp(u.p0.x, 2.0, 32.0);
        float steps = max(levels - 1.0, 1.0);
        float3 rgb = floor(col.rgb * steps + 0.5) / steps;
        return float4(clamp(rgb, float3(0.0, 0.0, 0.0), float3(1.0, 1.0, 1.0)), col.a);
    }

    // 7: Threshold
    if (code == 7) {
        float4 col = sample_clamped(uv);
        float cutoff = clamp(u.p0.x, 0.0, 1.0);
        float y = luma(col.rgb);
        float bw = step(cutoff, y);
        return float4(float3(bw, bw, bw), col.a);
    }

    // 8: GaussianBlur (separable 9-tap pass)
    if (code == 8) {
        float radius = max(u.p0.x, 0.0);
        if (radius < 0.05) {
            return sample_clamped(uv);
        }
        float2 axis = u.p0.yz * texel * (radius / 4.0);
        float w0 = 0.22702703;
        float w1 = 0.19459459;
        float w2 = 0.12162162;
        float w3 = 0.05405405;
        float w4 = 0.01621622;
        float4 acc = sample_clamped(uv) * w0;
        acc += (sample_clamped(uv + axis * 1.0) + sample_clamped(uv - axis * 1.0)) * w1;
        acc += (sample_clamped(uv + axis * 2.0) + sample_clamped(uv - axis * 2.0)) * w2;
        acc += (sample_clamped(uv + axis * 3.0) + sample_clamped(uv - axis * 3.0)) * w3;
        acc += (sample_clamped(uv + axis * 4.0) + sample_clamped(uv - axis * 4.0)) * w4;
        return acc;
    }

    // 9: DirectionalBlur
    if (code == 9) {
        float radius = max(u.p0.x, 0.0);
        if (radius < 0.05) {
            return sample_clamped(uv);
        }
        float angle = u.p0.y * 0.0174532925;
        float2 dir = float2(cos(angle), sin(angle)) * texel * (radius / 4.0);
        float4 acc = float4(0.0, 0.0, 0.0, 0.0);
        for (int i = -4; i <= 4; i++) {
            acc += sample_clamped(uv + dir * float(i));
        }
        return acc / 9.0;
    }

    // 10: RadialBlur
    if (code == 10) {
        float strength = clamp(u.p0.x, 0.0, 1.0);
        if (strength < 0.001) {
            return sample_clamped(uv);
        }
        float2 center = u.p0.yz;
        float2 delta = (uv - center) * (strength * 0.25);
        float4 acc = float4(0.0, 0.0, 0.0, 0.0);
        for (int i = 0; i < 9; i++) {
            float t = float(i) / 8.0;
            acc += sample_clamped(uv - delta * t);
        }
        return acc / 9.0;
    }

    // 11: Sharpen
    if (code == 11) {
        float amount = max(u.p0.x, 0.0);
        float4 c = sample_clamped(uv);
        float3 n = sample_clamped(uv + float2(0.0, -texel.y)).rgb;
        float3 s = sample_clamped(uv + float2(0.0,  texel.y)).rgb;
        float3 e = sample_clamped(uv + float2( texel.x, 0.0)).rgb;
        float3 w = sample_clamped(uv + float2(-texel.x, 0.0)).rgb;
        float3 avg = (n + s + e + w) * 0.25;
        float3 sharp = c.rgb + (c.rgb - avg) * (amount * 2.0);
        return float4(clamp(sharp, float3(0.0, 0.0, 0.0), float3(1.0, 1.0, 1.0)), c.a);
    }

    // 12: Crop
    if (code == 12) {
        float4 col = sample_clamped(uv);
        float top = clamp(u.p0.x, 0.0, 0.49);
        float bottom = clamp(u.p0.y, 0.0, 0.49);
        float left = clamp(u.p0.z, 0.0, 0.49);
        float right = clamp(u.p0.w, 0.0, 0.49);
        float feather = max(u.p1.x, 0.0);

        float d_left = uv.x - left;
        float d_right = (1.0 - right) - uv.x;
        float d_top = uv.y - top;
        float d_bottom = (1.0 - bottom) - uv.y;
        float edge_dist = min(min(d_left, d_right), min(d_top, d_bottom));

        float mask;
        if (feather > 0.0005) {
            mask = smoothstep(0.0, feather, edge_dist);
        } else {
            mask = step(0.0, edge_dist);
        }
        return float4(col.rgb * mask, col.a * mask);
    }

    // 13: CameraShake
    if (code == 13) {
        float amp = u.p0.x;
        float freq = max(u.p0.y, 0.1);
        float rot_deg = u.p0.z;
        float t = time_sec * freq;
        float dx = (sin(t * 6.28318) * 0.65 + sin(t * 14.3 + 1.1) * 0.35) * amp * texel.x;
        float dy = (cos(t * 5.7 + 0.7) * 0.65 + cos(t * 12.1 + 2.3) * 0.35) * amp * texel.y;
        float ang = sin(t * 4.9 + 0.4) * rot_deg * 0.0174532925;
        float2 p = uv - float2(0.5, 0.5);
        float c = cos(ang);
        float s = sin(ang);
        float2 r = float2(p.x * c - p.y * s, p.x * s + p.y * c) + float2(0.5 + dx, 0.5 + dy);
        return sample_src(r);
    }

    // 14: Mirror
    if (code == 14) {
        float2 muv = uv;
        if (u.p0.x > 0.5) muv.x = 1.0 - muv.x;
        if (u.p0.y > 0.5) muv.y = 1.0 - muv.y;
        return sample_clamped(muv);
    }

    // 15: Fisheye
    if (code == 15) {
        float strength = u.p0.x;
        float2 p = uv * 2.0 - 1.0;
        float r2 = dot(p, p);
        float factor = 1.0 + strength * r2;
        float2 warped = (p * factor) * 0.5 + 0.5;
        return sample_src(warped);
    }

    // 16: WaveRipple
    if (code == 16) {
        float amp = u.p0.x;
        float freq = u.p0.y;
        float speed = u.p0.z;
        float2 wuv = uv;
        wuv.x += sin(uv.y * freq + time_sec * speed) * amp;
        wuv.y += cos(uv.x * freq + time_sec * speed * 0.85) * amp;
        return sample_clamped(wuv);
    }

    // 17: GlowBloom
    if (code == 17) {
        float threshold = clamp(u.p0.x, 0.0, 1.0);
        float intensity = max(u.p0.y, 0.0);
        float radius = max(u.p0.z, 1.0);
        float4 base = sample_clamped(uv);
        float3 bloom = float3(0.0, 0.0, 0.0);
        float total_w = 0.0;
        for (int ix = -2; ix <= 2; ix++) {
            for (int iy = -2; iy <= 2; iy++) {
                float2 off = float2(float(ix), float(iy)) * texel * (radius * 0.5);
                float3 s = sample_clamped(uv + off).rgb;
                float y = luma(s);
                float bright = max(y - threshold, 0.0) / max(1.0 - threshold, 0.05);
                float w = exp(-0.35 * float(ix * ix + iy * iy));
                bloom += s * bright * w;
                total_w += w;
            }
        }
        bloom /= max(total_w, 1e-4);
        float3 out_rgb = clamp(base.rgb + bloom * intensity, float3(0.0, 0.0, 0.0), float3(1.0, 1.0, 1.0));
        return float4(out_rgb, base.a);
    }

    // 18: DropShadow
    if (code == 18) {
        float2 offset = float2(u.p0.x, u.p0.y) * texel;
        float blur = max(u.p0.z, 0.0);
        float4 fg = sample_clamped(uv);
        float2 sh_uv = uv - offset;
        float sh_a = 0.0;
        if (blur > 0.2) {
            float step_px = blur * 0.5;
            for (int ix = -1; ix <= 1; ix++) {
                for (int iy = -1; iy <= 1; iy++) {
                    sh_a += sample_src(sh_uv + float2(float(ix), float(iy)) * texel * step_px).a;
                }
            }
            sh_a /= 9.0;
        } else {
            sh_a = sample_src(sh_uv).a;
        }
        float shadow_alpha = sh_a * u.color_a.a;
        float out_a = fg.a + shadow_alpha * (1.0 - fg.a);
        float3 out_rgb = (out_a > 1e-5)
            ? (fg.rgb * fg.a + u.color_a.rgb * shadow_alpha * (1.0 - fg.a)) / out_a
            : float3(0.0, 0.0, 0.0);
        return float4(out_rgb, out_a);
    }

    // 19: AlphaOutline
    if (code == 19) {
        float width = max(u.p0.x, 0.0);
        float4 fg = sample_clamped(uv);
        if (width < 0.25) {
            return fg;
        }
        float max_a = fg.a;
        for (int i = 0; i < 8; i++) {
            float ang = float(i) * 0.78539816;
            float2 off = float2(cos(ang), sin(ang)) * texel * width;
            max_a = max(max_a, sample_src(uv + off).a);
        }
        float ring = clamp(max_a - fg.a, 0.0, 1.0) * u.color_a.a;
        float out_a = fg.a + ring * (1.0 - fg.a);
        float3 out_rgb = (out_a > 1e-5)
            ? (fg.rgb * fg.a + u.color_a.rgb * ring * (1.0 - fg.a)) / out_a
            : float3(0.0, 0.0, 0.0);
        return float4(out_rgb, out_a);
    }

    // 20: ChromaticAberration
    if (code == 20) {
        float offset_px = u.p0.x;
        float angle = u.p0.y * 0.0174532925;
        float2 shift = float2(cos(angle), sin(angle)) * texel * offset_px;
        float4 center = sample_clamped(uv);
        float r = sample_clamped(uv + shift).r;
        float g = center.g;
        float b = sample_clamped(uv - shift).b;
        return float4(r, g, b, center.a);
    }

    // 21: Glitch
    if (code == 21) {
        float intensity = clamp(u.p0.x, 0.0, 1.0);
        float block_sz = max(u.p0.y, 2.0);
        float rgb_split = max(u.p0.z, 0.0);
        float band = floor((uv.y * res.y) / block_sz);
        float t_bucket = floor(time_sec * 12.0 + 1.0);
        float rnd = hash21(float2(band, t_bucket));
        float active_band = step(1.0 - intensity * 0.85, rnd);
        float jitter = (hash21(float2(band + 13.7, t_bucket)) - 0.5) * 2.0 * intensity * 0.08 * active_band;
        float2 guv = float2(frac(uv.x + jitter + 1.0), uv.y);
        float split = (rgb_split * (0.35 + 0.65 * active_band) * intensity) * texel.x;
        float r = sample_clamped(guv + float2(split, 0.0)).r;
        float4 center = sample_clamped(guv);
        float b = sample_clamped(guv - float2(split, 0.0)).b;
        return float4(r, center.g, b, center.a);
    }

    // 22: FilmGrain
    if (code == 22) {
        float intensity = clamp(u.p0.x, 0.0, 1.0);
        float grain_sz = max(u.p0.y, 0.5);
        float4 col = sample_clamped(uv);
        float2 cell = floor((uv * res) / grain_sz);
        float n = hash21(cell + float2(floor(time_sec * 24.0) * 17.3, 3.7)) - 0.5;
        float3 rgb = clamp(col.rgb + float3(n, n, n) * (intensity * 0.65), float3(0.0, 0.0, 0.0), float3(1.0, 1.0, 1.0));
        return float4(rgb, col.a);
    }

    // 23: Pixelate
    if (code == 23) {
        float bs = max(u.p0.x, 1.0);
        float2 px = uv * res;
        float2 snapped = (floor(px / bs) + 0.5) * bs;
        return sample_clamped(snapped / res);
    }

    // 24: Halftone
    if (code == 24) {
        float dot_sz = max(u.p0.x, 2.0);
        float contrast = max(u.p0.y, 0.2);
        float4 col = sample_clamped(uv);
        float2 px = uv * res;
        float2 cell = frac(px / dot_sz) - float2(0.5, 0.5);
        float dist = length(cell) * 1.41421356;
        float y = clamp((luma(col.rgb) - 0.5) * contrast + 0.5, 0.0, 1.0);
        float dot_mask = 1.0 - smoothstep(y - 0.08, y + 0.08, dist);
        return float4(col.rgb * (0.25 + 0.75 * dot_mask), col.a);
    }

    // 25: ScanlinesCrt
    if (code == 25) {
        float density = max(u.p0.x, 20.0);
        float opacity = clamp(u.p0.y, 0.0, 1.0);
        float curvature = clamp(u.p0.z, 0.0, 0.6);
        float2 cuv = uv;
        if (curvature > 0.001) {
            float2 p = uv * 2.0 - 1.0;
            p *= 1.0 + curvature * dot(p, p);
            cuv = p * 0.5 + 0.5;
        }
        float4 col = sample_src(cuv);
        float scan = 0.5 + 0.5 * sin(cuv.y * density * 3.14159265);
        float factor = 1.0 - opacity * (1.0 - scan);
        return float4(col.rgb * factor, col.a);
    }

    // 26: ChromaKey
    if (code == 26) {
        float4 col = sample_clamped(uv);
        float sim = clamp(u.p0.x, 0.0, 1.0);
        float smooth_w = max(u.p0.y, 0.001);
        float spill = clamp(u.p0.z, 0.0, 1.0);

        float2 key_cc = rgb_to_cbcr(u.color_a.rgb);
        float2 pix_cc = rgb_to_cbcr(col.rgb);
        float dist = length(pix_cc - key_cc);
        float mask = smoothstep(sim, sim + smooth_w, dist);

        // Suppress color spill along foreground edges by blending toward luma near key hue.
        float3 rgb = col.rgb;
        if (spill > 0.001) {
            float spill_factor = (1.0 - smoothstep(sim, sim + smooth_w * 2.5 + 0.15, dist)) * spill;
            float y = luma(rgb);
            rgb = lerp(rgb, float3(y, y, y), clamp(spill_factor, 0.0, 1.0));
        }
        return float4(rgb * mask, col.a * mask);
    }

    // 27: LumaKey
    if (code == 27) {
        float4 col = sample_clamped(uv);
        float min_l = clamp(u.p0.x, 0.0, 1.0);
        float max_l = clamp(u.p0.y, min_l, 1.0);
        float feather = max(u.p0.z, 0.001);
        float y = luma(col.rgb);
        float lo = smoothstep(min_l - feather, min_l + feather, y);
        float hi = 1.0 - smoothstep(max_l - feather, max_l + feather, y);
        float mask = clamp(lo * hi, 0.0, 1.0);
        return float4(col.rgb * mask, col.a * mask);
    }

    // 28: ShapeMask
    if (code == 28) {
        float4 col = sample_clamped(uv);
        float is_ellipse = u.p0.x;
        float2 center = u.p0.yz;
        float2 half_ext = max(float2(u.p0.w, u.p1.x) * 0.5, float2(0.005, 0.005));
        float feather = max(u.p1.y, 0.001);
        float invert_mask = u.p1.z;

        float2 rel = (uv - center) / half_ext;
        float d;
        if (is_ellipse > 0.5) {
            d = length(rel) - 1.0;
        } else {
            float2 q = abs(rel) - float2(1.0, 1.0);
            d = max(q.x, q.y);
        }
        float mask = 1.0 - smoothstep(-feather, feather, d);
        if (invert_mask > 0.5) {
            mask = 1.0 - mask;
        }
        return float4(col.rgb * mask, col.a * mask);
    }

    return sample_clamped(uv);
}
