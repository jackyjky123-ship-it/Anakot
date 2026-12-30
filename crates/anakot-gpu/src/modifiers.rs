//! Ping-pong GPU visual modifier pipeline backed by `shaders/modifiers.slang`.
//!
//! Uses a single dynamic-offset uniform buffer (aligned to the adapter's
//! `min_uniform_buffer_offset_alignment`, minimum 256 bytes) so any stack of
//! [`VisualModifier`] cards (including two-pass separable Gaussian Blur)
//! encodes into a single `wgpu::CommandEncoder` with zero per-frame buffer
//! allocations.

use crate::context::{GpuContext, OffscreenTarget};
use crate::MODIFIERS_WGSL;
use anakot_core::{ShapeMaskKind, VisualModifier, VisualModifierEffect};
use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct ModifierUniformGpu {
    pub header: [f32; 4],
    pub p0: [f32; 4],
    pub p1: [f32; 4],
    pub p2: [f32; 4],
    pub color_a: [f32; 4],
    pub color_b: [f32; 4],
    pub color_c: [f32; 4],
}

impl ModifierUniformGpu {
    fn base(code: f32, width: u32, height: u32, time_sec: f32) -> Self {
        let safe_code = if code.is_finite() { code } else { 0.0 };
        let safe_time = if time_sec.is_finite() { time_sec } else { 0.0 };
        Self {
            header: [safe_code, width.max(1) as f32, height.max(1) as f32, safe_time],
            p0: [0.0; 4],
            p1: [0.0; 4],
            p2: [0.0; 4],
            color_a: [0.0; 4],
            color_b: [0.0; 4],
            color_c: [0.0; 4],
        }
    }

    fn sanitize_non_finite(&mut self) {
        let scrub = |arr: &mut [f32; 4]| {
            for v in arr.iter_mut() {
                if !v.is_finite() {
                    *v = 0.0;
                }
            }
        };
        scrub(&mut self.header);
        self.header[1] = self.header[1].max(1.0);
        self.header[2] = self.header[2].max(1.0);
        scrub(&mut self.p0);
        scrub(&mut self.p1);
        scrub(&mut self.p2);
        scrub(&mut self.color_a);
        scrub(&mut self.color_b);
        scrub(&mut self.color_c);
    }
}

struct PingPongSlot {
    target: OffscreenTarget,
    tex_bind_group: wgpu::BindGroup,
}

/// Reusable ping-pong post-process pipeline executing enabled [`VisualModifier`]s on GPU.
pub struct ModifierPipeline {
    target_format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    uniform_layout: wgpu::BindGroupLayout,
    tex_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniform_stride: u64,
    uniform_capacity: usize,
    uniform_buffer: wgpu::Buffer,
    uniform_bind_group: wgpu::BindGroup,
    uniform_cursor: usize,
    ping: Option<PingPongSlot>,
    pong: Option<PingPongSlot>,
}

impl ModifierPipeline {
    pub fn new(ctx: &GpuContext, target_format: wgpu::TextureFormat) -> Self {
        let device = ctx.device();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("anakot-modifiers-shader"),
            source: wgpu::ShaderSource::Wgsl(MODIFIERS_WGSL.into()),
        });

        let uniform_size = std::mem::size_of::<ModifierUniformGpu>() as u64;
        let min_align = device.limits().min_uniform_buffer_offset_alignment.max(256) as u64;
        let uniform_stride = uniform_size.div_ceil(min_align) * min_align;

        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("modifiers-uniform-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: std::num::NonZeroU64::new(uniform_size),
                },
                count: None,
            }],
        });

        let tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("modifiers-tex-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("modifiers-pipeline-layout"),
            bind_group_layouts: &[&uniform_layout, &tex_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("modifiers-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("modifiers-linear-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        let uniform_capacity = 256;
        let (uniform_buffer, uniform_bind_group) = Self::create_uniform_buffer(
            device,
            &uniform_layout,
            uniform_stride,
            uniform_size,
            uniform_capacity,
        );

        Self {
            target_format,
            pipeline,
            uniform_layout,
            tex_layout,
            sampler,
            uniform_stride,
            uniform_capacity,
            uniform_buffer,
            uniform_bind_group,
            uniform_cursor: 0,
            ping: None,
            pong: None,
        }
    }

    /// Reset the dynamic uniform ring cursor at the start of each frame / CommandEncoder.
    pub fn begin_frame(&mut self) {
        self.uniform_cursor = 0;
    }

    fn create_uniform_buffer(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        stride: u64,
        elem_size: u64,
        capacity: usize,
    ) -> (wgpu::Buffer, wgpu::BindGroup) {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("modifiers-uniform-ring"),
            size: stride * capacity.max(1) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("modifiers-uniform-bg"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: std::num::NonZeroU64::new(elem_size),
                }),
            }],
        });
        (buffer, bind_group)
    }

    fn create_tex_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("modifiers-src-tex-bg"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        })
    }

    fn ensure_ping_pong(&mut self, ctx: &GpuContext, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        let needs_alloc = self
            .ping
            .as_ref()
            .is_none_or(|p| p.target.width != w || p.target.height != h);
        if needs_alloc {
            let t0 = ctx.create_offscreen_target_with_format(w, h, self.target_format);
            let bg0 =
                Self::create_tex_bind_group(ctx.device(), &self.tex_layout, &self.sampler, &t0.view);
            let t1 = ctx.create_offscreen_target_with_format(w, h, self.target_format);
            let bg1 =
                Self::create_tex_bind_group(ctx.device(), &self.tex_layout, &self.sampler, &t1.view);
            self.ping = Some(PingPongSlot {
                target: t0,
                tex_bind_group: bg0,
            });
            self.pong = Some(PingPongSlot {
                target: t1,
                tex_bind_group: bg1,
            });
        }
    }

    /// Convert a slice of [`VisualModifier`]s into ordered GPU pass uniforms
    /// (skipping disabled modifiers and expanding `GaussianBlur` into 2 separable passes).
    pub(crate) fn encode_passes(
        modifiers: &[VisualModifier],
        width: u32,
        height: u32,
        time_sec: f32,
    ) -> Vec<ModifierUniformGpu> {
        let safe_time = if time_sec.is_finite() { time_sec } else { 0.0 };
        let mut passes = Vec::new();
        for m in modifiers {
            if !m.enabled {
                continue;
            }
            let mut clean_effect = m.effect.clone();
            clean_effect.sanitize();
            push_effect_passes(&mut passes, &clean_effect, width, height, safe_time);
        }
        passes
    }

    /// Execute all enabled `modifiers` reading from `src_view` and writing the final
    /// result into `dst_view`. When `modifiers` has zero enabled entries, executes a
    /// single pass-through copy so `dst_view` always contains the updated frame.
    ///
    /// Returns the number of GPU passes dispatched.
    #[allow(clippy::too_many_arguments)]
    pub fn apply(
        &mut self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        src_view: &wgpu::TextureView,
        dst_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        modifiers: &[VisualModifier],
        time_sec: f32,
    ) -> usize {
        let mut passes = Self::encode_passes(modifiers, width, height, time_sec);
        if passes.is_empty() {
            passes.push(ModifierUniformGpu::base(0.0, width, height, time_sec));
        }

        self.apply_uniform_passes(ctx, encoder, src_view, dst_view, width, height, &passes)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn apply_uniform_passes(
        &mut self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        src_view: &wgpu::TextureView,
        dst_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        passes: &[ModifierUniformGpu],
    ) -> usize {
        if passes.is_empty() {
            return 0;
        }

        let elem_size = std::mem::size_of::<ModifierUniformGpu>() as u64;
        let base_slot = self.uniform_cursor;
        let needed = base_slot + passes.len();
        if needed > self.uniform_capacity {
            let new_cap = needed.next_power_of_two().max(256);
            let (buf, bg) = Self::create_uniform_buffer(
                ctx.device(),
                &self.uniform_layout,
                self.uniform_stride,
                elem_size,
                new_cap,
            );
            self.uniform_buffer = buf;
            self.uniform_bind_group = bg;
            self.uniform_capacity = new_cap;
            self.uniform_cursor = 0;
        }
        let slot_start = self.uniform_cursor;
        self.uniform_cursor += passes.len();

        // Pack all pass uniforms into one stride-aligned byte upload (scrubbing any non-finite floats).
        let stride = self.uniform_stride as usize;
        let mut staging = vec![0u8; stride * passes.len()];
        for (idx, u) in passes.iter().enumerate() {
            let mut safe = *u;
            safe.sanitize_non_finite();
            let bytes = bytemuck::bytes_of(&safe);
            staging[idx * stride..idx * stride + bytes.len()].copy_from_slice(bytes);
        }
        let base_byte_offset = slot_start as u64 * self.uniform_stride;
        ctx.queue()
            .write_buffer(&self.uniform_buffer, base_byte_offset, &staging);

        let src_bg =
            Self::create_tex_bind_group(ctx.device(), &self.tex_layout, &self.sampler, src_view);

        if passes.len() == 1 {
            self.encode_single_pass(encoder, &src_bg, dst_view, base_byte_offset as u32);
            return 1;
        }

        self.ensure_ping_pong(ctx, width, height);
        let ping = self.ping.as_ref().unwrap();
        let pong = self.pong.as_ref().unwrap();

        let last_idx = passes.len() - 1;
        for idx in 0..passes.len() {
            let offset = (base_byte_offset + idx as u64 * self.uniform_stride) as u32;
            let in_bg = if idx == 0 {
                &src_bg
            } else if idx % 2 == 1 {
                &ping.tex_bind_group
            } else {
                &pong.tex_bind_group
            };

            let out_view = if idx == last_idx {
                dst_view
            } else if idx % 2 == 0 {
                &ping.target.view
            } else {
                &pong.target.view
            };

            self.encode_single_pass(encoder, in_bg, out_view, offset);
        }

        passes.len()
    }

    fn encode_single_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        src_bg: &wgpu::BindGroup,
        dst_view: &wgpu::TextureView,
        dynamic_offset: u32,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("visual-modifier-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: dst_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.uniform_bind_group, &[dynamic_offset]);
        pass.set_bind_group(1, src_bg, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn push_effect_passes(
    out: &mut Vec<ModifierUniformGpu>,
    effect: &VisualModifierEffect,
    width: u32,
    height: u32,
    time_sec: f32,
) {
    match *effect {
        VisualModifierEffect::ColorCorrection {
            exposure,
            brightness,
            contrast,
            saturation,
            temperature,
            tint,
            hue,
        } => {
            let mut u = ModifierUniformGpu::base(1.0, width, height, time_sec);
            u.p0 = [exposure, brightness, contrast, saturation];
            u.p1 = [temperature, tint, hue, 0.0];
            out.push(u);
        }
        VisualModifierEffect::ColorGrading { lift, gamma, gain } => {
            let mut u = ModifierUniformGpu::base(2.0, width, height, time_sec);
            u.color_a = [lift[0], lift[1], lift[2], 0.0];
            u.color_b = [gamma[0], gamma[1], gamma[2], 1.0];
            u.color_c = [gain[0], gain[1], gain[2], 1.0];
            out.push(u);
        }
        VisualModifierEffect::Vignette {
            intensity,
            softness,
            roundness,
        } => {
            let mut u = ModifierUniformGpu::base(3.0, width, height, time_sec);
            u.p0 = [intensity, softness, roundness, 0.0];
            out.push(u);
        }
        VisualModifierEffect::Invert { amount } => {
            let mut u = ModifierUniformGpu::base(4.0, width, height, time_sec);
            u.p0 = [amount, 0.0, 0.0, 0.0];
            out.push(u);
        }
        VisualModifierEffect::Duotone {
            shadow_color,
            highlight_color,
            mix,
        } => {
            let mut u = ModifierUniformGpu::base(5.0, width, height, time_sec);
            u.p0 = [mix, 0.0, 0.0, 0.0];
            u.color_a = shadow_color;
            u.color_b = highlight_color;
            out.push(u);
        }
        VisualModifierEffect::Posterize { levels } => {
            let mut u = ModifierUniformGpu::base(6.0, width, height, time_sec);
            u.p0 = [levels, 0.0, 0.0, 0.0];
            out.push(u);
        }
        VisualModifierEffect::Threshold { cutoff } => {
            let mut u = ModifierUniformGpu::base(7.0, width, height, time_sec);
            u.p0 = [cutoff, 0.0, 0.0, 0.0];
            out.push(u);
        }
        VisualModifierEffect::GaussianBlur { radius } => {
            // Two-pass separable Gaussian blur: horizontal then vertical.
            let mut h = ModifierUniformGpu::base(8.0, width, height, time_sec);
            h.p0 = [radius, 1.0, 0.0, 0.0];
            let mut v = ModifierUniformGpu::base(8.0, width, height, time_sec);
            v.p0 = [radius, 0.0, 1.0, 0.0];
            out.push(h);
            out.push(v);
        }
        VisualModifierEffect::DirectionalBlur { radius, angle_deg } => {
            let mut u = ModifierUniformGpu::base(9.0, width, height, time_sec);
            u.p0 = [radius, angle_deg, 0.0, 0.0];
            out.push(u);
        }
        VisualModifierEffect::RadialBlur {
            strength,
            center_x,
            center_y,
        } => {
            let mut u = ModifierUniformGpu::base(10.0, width, height, time_sec);
            u.p0 = [strength, center_x, center_y, 0.0];
            out.push(u);
        }
        VisualModifierEffect::Sharpen { amount } => {
            let mut u = ModifierUniformGpu::base(11.0, width, height, time_sec);
            u.p0 = [amount, 0.0, 0.0, 0.0];
            out.push(u);
        }
        VisualModifierEffect::Crop {
            top,
            bottom,
            left,
            right,
            feather,
        } => {
            let mut u = ModifierUniformGpu::base(12.0, width, height, time_sec);
            u.p0 = [top, bottom, left, right];
            u.p1 = [feather, 0.0, 0.0, 0.0];
            out.push(u);
        }
        VisualModifierEffect::CameraShake {
            amplitude,
            frequency,
            rotation_deg,
        } => {
            let mut u = ModifierUniformGpu::base(13.0, width, height, time_sec);
            u.p0 = [amplitude, frequency, rotation_deg, 0.0];
            out.push(u);
        }
        VisualModifierEffect::Mirror {
            horizontal,
            vertical,
        } => {
            let mut u = ModifierUniformGpu::base(14.0, width, height, time_sec);
            u.p0 = [
                if horizontal { 1.0 } else { 0.0 },
                if vertical { 1.0 } else { 0.0 },
                0.0,
                0.0,
            ];
            out.push(u);
        }
        VisualModifierEffect::Fisheye { strength } => {
            let mut u = ModifierUniformGpu::base(15.0, width, height, time_sec);
            u.p0 = [strength, 0.0, 0.0, 0.0];
            out.push(u);
        }
        VisualModifierEffect::WaveRipple {
            amplitude,
            frequency,
            speed,
        } => {
            let mut u = ModifierUniformGpu::base(16.0, width, height, time_sec);
            u.p0 = [amplitude, frequency, speed, 0.0];
            out.push(u);
        }
        VisualModifierEffect::GlowBloom {
            threshold,
            intensity,
            radius,
        } => {
            let mut u = ModifierUniformGpu::base(17.0, width, height, time_sec);
            u.p0 = [threshold, intensity, radius, 0.0];
            out.push(u);
        }
        VisualModifierEffect::DropShadow {
            offset_x,
            offset_y,
            blur,
            color,
        } => {
            let mut u = ModifierUniformGpu::base(18.0, width, height, time_sec);
            u.p0 = [offset_x, offset_y, blur, 0.0];
            u.color_a = color;
            out.push(u);
        }
        VisualModifierEffect::AlphaOutline { width: stroke_w, color } => {
            let mut u = ModifierUniformGpu::base(19.0, width, height, time_sec);
            u.p0 = [stroke_w, 0.0, 0.0, 0.0];
            u.color_a = color;
            out.push(u);
        }
        VisualModifierEffect::ChromaticAberration {
            offset_px,
            angle_deg,
        } => {
            let mut u = ModifierUniformGpu::base(20.0, width, height, time_sec);
            u.p0 = [offset_px, angle_deg, 0.0, 0.0];
            out.push(u);
        }
        VisualModifierEffect::Glitch {
            intensity,
            block_size,
            rgb_split,
        } => {
            let mut u = ModifierUniformGpu::base(21.0, width, height, time_sec);
            u.p0 = [intensity, block_size, rgb_split, 0.0];
            out.push(u);
        }
        VisualModifierEffect::FilmGrain { intensity, size } => {
            let mut u = ModifierUniformGpu::base(22.0, width, height, time_sec);
            u.p0 = [intensity, size, 0.0, 0.0];
            out.push(u);
        }
        VisualModifierEffect::Pixelate { block_size } => {
            let mut u = ModifierUniformGpu::base(23.0, width, height, time_sec);
            u.p0 = [block_size, 0.0, 0.0, 0.0];
            out.push(u);
        }
        VisualModifierEffect::Halftone { dot_size, contrast } => {
            let mut u = ModifierUniformGpu::base(24.0, width, height, time_sec);
            u.p0 = [dot_size, contrast, 0.0, 0.0];
            out.push(u);
        }
        VisualModifierEffect::ScanlinesCrt {
            density,
            opacity,
            curvature,
        } => {
            let mut u = ModifierUniformGpu::base(25.0, width, height, time_sec);
            u.p0 = [density, opacity, curvature, 0.0];
            out.push(u);
        }
        VisualModifierEffect::ChromaKey {
            key_color,
            similarity,
            smoothness,
            spill_suppression,
        } => {
            let mut u = ModifierUniformGpu::base(26.0, width, height, time_sec);
            u.p0 = [similarity, smoothness, spill_suppression, 0.0];
            u.color_a = key_color;
            out.push(u);
        }
        VisualModifierEffect::LumaKey {
            min_luma,
            max_luma,
            feather,
        } => {
            let mut u = ModifierUniformGpu::base(27.0, width, height, time_sec);
            u.p0 = [min_luma, max_luma, feather, 0.0];
            out.push(u);
        }
        VisualModifierEffect::ShapeMask {
            shape,
            x,
            y,
            w,
            h,
            feather,
            invert,
        } => {
            let mut u = ModifierUniformGpu::base(28.0, width, height, time_sec);
            u.p0 = [
                match shape {
                    ShapeMaskKind::Rect => 0.0,
                    ShapeMaskKind::Ellipse => 1.0,
                },
                x,
                y,
                w,
            ];
            u.p1 = [h, feather, if invert { 1.0 } else { 0.0 }, 0.0];
            out.push(u);
        }
    }
}
