//! GPU procedural Background generator pipeline backed by `shaders/background.slang`.
//!
//! Uses a dynamic-offset uniform ring (reset per frame via [`BackgroundPipeline::begin_frame`])
//! so multiple Background clips composited inside a single `wgpu::CommandEncoder` never
//! overwrite each other's uniforms before `queue.submit()`.

use crate::context::GpuContext;
use crate::BACKGROUND_WGSL;
use anakot_core::ResolvedBackground;
use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct BackgroundUniformGpu {
    header: [f32; 4],
    stage_info: [f32; 4],
    color_a: [f32; 4],
    color_b: [f32; 4],
    color_c: [f32; 4],
    p0: [f32; 4],
    p1: [f32; 4],
    p2: [f32; 4],
    p3: [f32; 4],
}

impl BackgroundUniformGpu {
    fn from_resolved(resolved: &ResolvedBackground, width: u32, height: u32, opacity: f32) -> Self {
        let safe_op = if opacity.is_finite() {
            opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let safe_t = if resolved.local_time.is_finite() {
            resolved.local_time
        } else {
            0.0
        };
        Self {
            header: [
                resolved.kind.gpu_id() as f32,
                resolved.mode as f32,
                resolved.sub_mode as f32,
                resolved.seed as f32,
            ],
            stage_info: [width.max(1) as f32, height.max(1) as f32, safe_t, safe_op],
            color_a: resolved.color_a,
            color_b: resolved.color_b,
            color_c: resolved.color_c,
            p0: resolved.p0,
            p1: resolved.p1,
            p2: resolved.p2,
            p3: resolved.p3,
        }
    }
}

/// Reusable GPU pipeline rendering all 10 procedural Background generators.
pub struct BackgroundPipeline {
    pipeline: wgpu::RenderPipeline,
    uniform_layout: wgpu::BindGroupLayout,
    uniform_stride: u64,
    uniform_capacity: usize,
    uniform_buffer: wgpu::Buffer,
    uniform_bind_group: wgpu::BindGroup,
    uniform_cursor: usize,
}

impl BackgroundPipeline {
    pub fn new(ctx: &GpuContext, target_format: wgpu::TextureFormat) -> Self {
        let device = ctx.device();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("anakot-background-shader"),
            source: wgpu::ShaderSource::Wgsl(BACKGROUND_WGSL.into()),
        });

        let uniform_size = std::mem::size_of::<BackgroundUniformGpu>() as u64;
        let min_align = device.limits().min_uniform_buffer_offset_alignment.max(256) as u64;
        let uniform_stride = uniform_size.div_ceil(min_align) * min_align;

        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("background-uniform-layout"),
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

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("background-pipeline-layout"),
            bind_group_layouts: &[&uniform_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("background-pipeline"),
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
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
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

        let uniform_capacity = 32;
        let (uniform_buffer, uniform_bind_group) = Self::create_uniform_ring(
            device,
            &uniform_layout,
            uniform_stride,
            uniform_size,
            uniform_capacity,
        );

        Self {
            pipeline,
            uniform_layout,
            uniform_stride,
            uniform_capacity,
            uniform_buffer,
            uniform_bind_group,
            uniform_cursor: 0,
        }
    }

    fn create_uniform_ring(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        stride: u64,
        elem_size: u64,
        capacity: usize,
    ) -> (wgpu::Buffer, wgpu::BindGroup) {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("background-uniform-ring"),
            size: stride * capacity.max(1) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("background-uniform-bg"),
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

    /// Reset dynamic uniform ring cursor at the start of each frame / command encoder.
    pub fn begin_frame(&mut self) {
        self.uniform_cursor = 0;
    }

    /// Render a [`ResolvedBackground`] into `target_view` (either clearing to transparent
    /// when rendering into a scratch layer texture, or alpha-blending directly onto an
    /// existing target).
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        resolved: &ResolvedBackground,
        width: u32,
        height: u32,
        opacity: f32,
        clear_transparent: bool,
    ) {
        let slot = self.uniform_cursor;
        if slot >= self.uniform_capacity {
            let new_cap = (self.uniform_capacity * 2).max(slot + 1);
            let elem_size = std::mem::size_of::<BackgroundUniformGpu>() as u64;
            let (buf, bg) = Self::create_uniform_ring(
                ctx.device(),
                &self.uniform_layout,
                self.uniform_stride,
                elem_size,
                new_cap,
            );
            self.uniform_buffer = buf;
            self.uniform_bind_group = bg;
            self.uniform_capacity = new_cap;
        }
        self.uniform_cursor = slot + 1;

        let u = BackgroundUniformGpu::from_resolved(resolved, width, height, opacity);
        let byte_offset = slot as u64 * self.uniform_stride;
        ctx.queue()
            .write_buffer(&self.uniform_buffer, byte_offset, bytemuck::bytes_of(&u));

        let load = if clear_transparent {
            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
        } else {
            wgpu::LoadOp::Load
        };

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("background-generator-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.uniform_bind_group, &[byte_offset as u32]);
        pass.draw(0..3, 0..1);
    }
}
