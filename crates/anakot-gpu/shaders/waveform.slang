// Anakot Native Waveform & Right-Edge Stereo dB Meter Shader (Khronos Slang -> WGSL)
//
// Mode (params.x):
//   0.0 = Audio clip waveform bar (Catppuccin green mirrored bar with rounded cap)
//   1.0 = Vertical stereo dB meter strip (-60 dB .. 0 dB green -> yellow -> red
//         Catppuccin gradient with active fill level + peak-hold indicator)

struct WaveformGlobals {
    float4 viewport; // (width, height, scale_factor, time_sec)
};

struct WaveformInstance {
    float4 rect;       // (x, y, w, h) in logical pixels
    float4 clip_rect;  // scissor clip rect (disabled if w/h <= 0)
    float4 color_low;  // base Catppuccin green (#a6e3a1)
    float4 color_high; // highlight green (#c6f0c2) or warm accents for dB meter
    float4 params;     // (mode, amplitude_or_level_0_1, peak_hold_0_1, corner_radius)
};

[[vk::binding(0, 0)]] ConstantBuffer<WaveformGlobals> globals;
[[vk::binding(1, 0)]] StructuredBuffer<WaveformInstance> instances;

struct VsOut {
    float4 position : SV_Position;
    float2 screen_px : TEXCOORD0;
    float2 local_uv : TEXCOORD1;
    nointerpolation uint idx : TEXCOORD2;
};

float2 quad_corner(uint vid) {
    if (vid == 0u) return float2(0.0, 0.0);
    if (vid == 1u || vid == 4u) return float2(1.0, 0.0);
    if (vid == 2u || vid == 3u) return float2(0.0, 1.0);
    return float2(1.0, 1.0);
}

[shader("vertex")]
VsOut vs_main(uint vid : SV_VertexID, uint iid : SV_InstanceID) {
    WaveformInstance inst = instances[iid];
    float2 corner = quad_corner(vid);
    float2 px = inst.rect.xy + corner * inst.rect.zw;
    float2 vp = max(globals.viewport.xy, float2(1.0, 1.0));
    float2 ndc = (px / vp) * 2.0 - 1.0;
    ndc.y = -ndc.y;

    VsOut o;
    o.position = float4(ndc, 0.0, 1.0);
    o.screen_px = px;
    o.local_uv = corner;
    o.idx = iid;
    return o;
}

[shader("fragment")]
float4 fs_main(VsOut input) : SV_Target {
    WaveformInstance inst = instances[input.idx];
    float2 p = input.screen_px;

    if (inst.clip_rect.z > 0.0 && inst.clip_rect.w > 0.0) {
        if (p.x < inst.clip_rect.x || p.y < inst.clip_rect.y ||
            p.x > inst.clip_rect.x + inst.clip_rect.z ||
            p.y > inst.clip_rect.y + inst.clip_rect.w) {
            return float4(0.0, 0.0, 0.0, 0.0);
        }
    }

    float mode = inst.params.x;

    if (mode > 0.5) {
        // Vertical stereo dB meter: y=1 at bottom (-60 dB), y=0 at top (0 dB).
        float height_norm = 1.0 - input.local_uv.y;
        float level = clamp(inst.params.y, 0.0, 1.0);
        float peak = clamp(inst.params.z, 0.0, 1.0);

        // Smooth Catppuccin green -> yellow (-12 dB -> 0.80) -> red (-3 dB -> 0.95).
        float3 green = float3(0.65, 0.89, 0.63);
        float3 yellow = float3(0.98, 0.89, 0.69);
        float3 red   = float3(0.95, 0.55, 0.66);

        float3 grad = lerp(green, yellow, smoothstep(0.65, 0.84, height_norm));
        grad = lerp(grad, red, smoothstep(0.86, 0.96, height_norm));

        // Subtle horizontal LED segmentation ticks.
        float seg = smoothstep(0.06, 0.18, frac(height_norm * 30.0));
        float active = 1.0 - smoothstep(level - 0.008, level + 0.008, height_norm);
        float peak_tick = (peak > 0.01)
            ? (1.0 - smoothstep(0.010, 0.022, abs(height_norm - peak)))
            : 0.0;

        float3 bg = float3(0.067, 0.067, 0.106);
        float3 rgb = lerp(bg, grad * (0.85 + 0.15 * seg), active);
        rgb = lerp(rgb, float3(0.80, 0.84, 0.96), peak_tick);
        return float4(rgb, 1.0);
    }

    // Mode 0: Crisp DAW-style center-mirrored vertical audio waveform bar.
    float amp = clamp(inst.params.y, 0.04, 1.0);
    float dist_from_center = abs(input.local_uv.y - 0.5) * 2.0;
    float feather = max(0.03, 1.5 / max(inst.rect.w, 1.0));
    float bar_mask = 1.0 - smoothstep(amp - feather, amp + feather, dist_from_center);
    // Subtle continuous center spine so silent regions read cleanly like a pro NLE.
    float spine_mask = (1.0 - smoothstep(0.03, 0.11, dist_from_center)) * 0.35;
    float mask = max(bar_mask, spine_mask);
    float core_t = clamp(1.0 - (dist_from_center / max(amp, 0.05)), 0.0, 1.0);
    float3 col = lerp(inst.color_low.rgb, inst.color_high.rgb, pow(core_t, 0.7));
    return float4(col, inst.color_low.a * mask);
}
