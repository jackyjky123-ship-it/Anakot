//! Instanced GPU audio waveform and right-edge vertical stereo dB meter
//! renderer driven by `shaders/waveform.slang`.

use crate::context::GpuContext;
use crate::ui_batch::UiRect;
use crate::WAVEFORM_WGSL;
use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct WaveformGlobalsGpu {
    viewport: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct WaveformInstanceGpu {
    rect: [f32; 4],
    clip_rect: [f32; 4],
    color_low: [f32; 4],
    color_high: [f32; 4],
    params: [f32; 4],
}

/// Parameters for drawing a clip's audio waveform inside a timeline rectangle.
#[derive(Debug, Clone, Copy)]
pub struct WaveformDraw<'a> {
    pub rect: UiRect,
    pub clip_rect: Option<UiRect>,
    pub peaks: &'a [f32],
    pub color_low: [f32; 4],
    pub color_high: [f32; 4],
}

/// Parameters for drawing the right-edge vertical stereo dB meter (`-60..0 dB`).
#[derive(Debug, Clone, Copy)]
pub struct StereoMeterDraw {
    pub rect: UiRect,
    pub clip_rect: Option<UiRect>,
    /// Left channel level normalized to `0.0..=1.0` (`-60 dB` .. `0 dB`).
    pub left_norm: f32,
    /// Right channel level normalized to `0.0..=1.0`.
    pub right_norm: f32,
    /// Left peak-hold normalized to `0.0..=1.0`.
    pub left_peak_norm: f32,
    /// Right peak-hold normalized to `0.0..=1.0`.
    pub right_peak_norm: f32,
}

/// Instanced GPU waveform & stereo dB meter renderer.
pub struct WaveformRenderer {
    pipeline: wgpu::RenderPipeline,
    globals_buffer: wgpu::Buffer,
    instances_buffer: wgpu::Buffer,
    instances_capacity: usize,
    bg_layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    viewport: [f32; 4],
    instances: Vec<WaveformInstanceGpu>,
}

impl WaveformRenderer {
    pub fn new(ctx: &GpuContext, target_format: wgpu::TextureFormat) -> Self {
        let device = ctx.device();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("anakot-waveform-shader"),
            source: wgpu::ShaderSource::Wgsl(WAVEFORM_WGSL.into()),
        });

        let bg_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("waveform-bg-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("waveform-pipeline-layout"),
            bind_group_layouts: &[&bg_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("waveform-pipeline"),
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

        let globals_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("waveform-globals"),
            size: std::mem::size_of::<WaveformGlobalsGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let instances_capacity = 2048;
        let instances_buffer = Self::create_instances_buffer(device, instances_capacity);
        let bind_group =
            Self::create_bind_group(device, &bg_layout, &globals_buffer, &instances_buffer);

        Self {
            pipeline,
            globals_buffer,
            instances_buffer,
            instances_capacity,
            bg_layout,
            bind_group,
            viewport: [1280.0, 720.0, 1.0, 0.0],
            instances: Vec::with_capacity(512),
        }
    }

    fn create_instances_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("waveform-instances"),
            size: (capacity.max(1) * std::mem::size_of::<WaveformInstanceGpu>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn create_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        globals: &wgpu::Buffer,
        instances: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("waveform-bg"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: globals.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: instances.as_entire_binding(),
                },
            ],
        })
    }

    pub fn begin_frame(&mut self, width: f32, height: f32, scale_factor: f32, time_sec: f32) {
        self.viewport = [width.max(1.0), height.max(1.0), scale_factor.max(1.0), time_sec];
        self.instances.clear();
    }

    /// Queue instanced bars for an audio clip's waveform with crisp fixed-pitch
    /// vertical bars clipped strictly to the visible viewport (never stretching
    /// into wide chunky blocks on long or zoomed-in clips).
    pub fn push_waveform(&mut self, draw: &WaveformDraw<'_>) {
        if draw.peaks.is_empty() || draw.rect.w <= 1.0 || draw.rect.h <= 1.0 {
            return;
        }
        let clip = draw
            .clip_rect
            .map(UiRect::to_array)
            .unwrap_or([0.0, 0.0, 0.0, 0.0]);

        let rect_x0 = draw.rect.x;
        let rect_x1 = draw.rect.x + draw.rect.w;
        let (vis_x0, vis_x1) = if let Some(cr) = draw.clip_rect {
            (rect_x0.max(cr.x - 4.0), rect_x1.min(cr.x + cr.w + 4.0))
        } else {
            (rect_x0, rect_x1)
        };
        if vis_x1 <= vis_x0 {
            return;
        }

        // Fixed crisp DAW bar pitch (~2.8px pitch, ~1.65px vertical bar, ~1.15px gap)
        // matching the fine vertical-comb waveform in the studio design.
        const BAR_PITCH: f32 = 2.8;
        const BAR_WIDTH: f32 = 1.65;
        let total_bars = ((draw.rect.w / BAR_PITCH).floor() as usize).clamp(1, 200_000);
        let step = draw.rect.w / total_bars as f32;
        let bar_w = BAR_WIDTH.min((step * 0.68).max(1.0));
        let inset = (step - bar_w) * 0.5;

        let first_bar = (((vis_x0 - rect_x0) / step).floor().max(0.0) as usize).min(total_bars);
        let last_bar = (((vis_x1 - rect_x0) / step).ceil().max(0.0) as usize).min(total_bars);
        let peak_len = draw.peaks.len();

        for i in first_bar..last_bar {
            let u0 = i as f32 / total_bars as f32;
            let u1 = (i + 1) as f32 / total_bars as f32;
            let amp = sample_waveform_span(draw.peaks, peak_len, u0, u1);
            let x = rect_x0 + i as f32 * step + inset;
            self.instances.push(WaveformInstanceGpu {
                rect: [x, draw.rect.y, bar_w, draw.rect.h],
                clip_rect: clip,
                color_low: draw.color_low,
                color_high: draw.color_high,
                params: [0.0, amp.clamp(0.0, 1.0), 0.0, 1.0],
            });
        }
    }

    /// Queue the two L/R strips for the right-edge stereo dB meter.
    pub fn push_stereo_meter(&mut self, meter: &StereoMeterDraw) {
        if meter.rect.w < 4.0 || meter.rect.h < 4.0 {
            return;
        }
        let clip = meter
            .clip_rect
            .map(UiRect::to_array)
            .unwrap_or([0.0, 0.0, 0.0, 0.0]);
        let gap = 2.0_f32;
        let ch_w = ((meter.rect.w - gap) * 0.5).max(1.5);

        self.instances.push(WaveformInstanceGpu {
            rect: [meter.rect.x, meter.rect.y, ch_w, meter.rect.h],
            clip_rect: clip,
            color_low: [0.18, 0.60, 0.36, 1.0],
            color_high: [0.92, 0.25, 0.25, 1.0],
            params: [
                1.0,
                meter.left_norm.clamp(0.0, 1.0),
                meter.left_peak_norm.clamp(0.0, 1.0),
                0.0,
            ],
        });
        self.instances.push(WaveformInstanceGpu {
            rect: [meter.rect.x + ch_w + gap, meter.rect.y, ch_w, meter.rect.h],
            clip_rect: clip,
            color_low: [0.18, 0.60, 0.36, 1.0],
            color_high: [0.92, 0.25, 0.25, 1.0],
            params: [
                1.0,
                meter.right_norm.clamp(0.0, 1.0),
                meter.right_peak_norm.clamp(0.0, 1.0),
                0.0,
            ],
        });
    }

    /// Draw all queued waveform bars and stereo dB meters over `target_view`.
    pub fn render(
        &mut self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
    ) {
        if self.instances.is_empty() {
            return;
        }
        if self.instances.len() > self.instances_capacity {
            let new_cap = self.instances.len().next_power_of_two();
            self.instances_buffer = Self::create_instances_buffer(ctx.device(), new_cap);
            self.instances_capacity = new_cap;
            self.bind_group = Self::create_bind_group(
                ctx.device(),
                &self.bg_layout,
                &self.globals_buffer,
                &self.instances_buffer,
            );
        }

        let globals = WaveformGlobalsGpu {
            viewport: self.viewport,
        };
        ctx.queue()
            .write_buffer(&self.globals_buffer, 0, bytemuck::bytes_of(&globals));
        ctx.queue().write_buffer(
            &self.instances_buffer,
            0,
            bytemuck::cast_slice(&self.instances),
        );

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("waveform-render-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.draw(0..6, 0..self.instances.len() as u32);
    }
}

/// Sample normalized waveform amplitude over `[u0, u1]` in `0.0..=1.0`:
/// - When multiple peak buckets fall inside a bar (zoomed out), preserve the
///   maximum peak so audio transients stay crisp.
/// - When zoomed in beyond peak resolution, smoothly interpolate between
///   neighboring peaks with a gentle natural acoustic variation so long clips
///   never render as flat-topped staircases.
fn sample_waveform_span(peaks: &[f32], peak_len: usize, u0: f32, u1: f32) -> f32 {
    if peak_len == 0 {
        return 0.0;
    }
    if peak_len == 1 {
        return peaks[0].clamp(0.0, 1.0);
    }
    let last = (peak_len - 1) as f32;
    let f0 = (u0 * last).clamp(0.0, last);
    let f1 = (u1 * last).clamp(0.0, last);
    let i0 = f0.floor() as usize;
    let i1 = f1.ceil() as usize;

    if i1 > i0 + 1 {
        let mut max_p = 0.0_f32;
        for &p in &peaks[i0..=i1.min(peak_len - 1)] {
            if p.is_finite() && p > max_p {
                max_p = p;
            }
        }
        max_p.clamp(0.0, 1.0)
    } else {
        let mid = ((f0 + f1) * 0.5).clamp(0.0, last);
        let lo = mid.floor() as usize;
        let hi = (lo + 1).min(peak_len - 1);
        let frac = mid - lo as f32;
        let a = peaks[lo].clamp(0.0, 1.0);
        let b = peaks[hi].clamp(0.0, 1.0);
        let base = a + (b - a) * frac;
        if base < 0.02 {
            base
        } else {
            // Subtle deterministic micro-envelope (within ±12%) when interpolating
            // deeply zoomed regions so adjacent fine vertical bars feel organic.
            let phase = (mid * 6.2831855 * 1.7 + (u0 * 113.0)).sin();
            (base * (0.91 + 0.09 * phase)).clamp(0.03, 1.0)
        }
    }
}
