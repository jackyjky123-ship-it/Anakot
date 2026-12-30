//! Instanced GPU UI batch renderer driven by `shaders/ui_sdf.slang`.
//!
//! Designed for `anakot-ui` (clean-room Nori-style GPU UI toolkit): supports
//! antialiased rounded rects, borders, soft elevation shadows, linear gradients,
//! SDF lines, circles, textured quads, a dynamic glyph-atlas texture, and a
//! nested clip-rectangle stack.

use crate::context::{GpuContext, OffscreenTarget};
use crate::UI_SDF_WGSL;
use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

/// Logical-pixel rectangle used across `anakot-gpu` and `anakot-ui`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct UiRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl UiRect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub const fn to_array(self) -> [f32; 4] {
        [self.x, self.y, self.w, self.h]
    }

    pub fn intersect(self, other: Self) -> Self {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = (self.x + self.w).min(other.x + other.w);
        let y1 = (self.y + self.h).min(other.y + other.h);
        Self {
            x: x0,
            y: y0,
            w: (x1 - x0).max(0.0),
            h: (y1 - y0).max(0.0),
        }
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px <= self.x + self.w && py <= self.y + self.h
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct UiGlobalsGpu {
    viewport_scale: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct UiPrimitiveGpu {
    rect: [f32; 4],
    clip_rect: [f32; 4],
    color: [f32; 4],
    color2: [f32; 4],
    border_color: [f32; 4],
    radii: [f32; 4],
    uv_rect: [f32; 4],
    params: [f32; 4],
}

const KIND_ROUNDED_RECT: f32 = 0.0;
const KIND_DROP_SHADOW: f32 = 1.0;
const KIND_GRADIENT_RECT: f32 = 2.0;
const KIND_TEXTURED_QUAD: f32 = 3.0;
const KIND_SDF_LINE: f32 = 4.0;
const KIND_CIRCLE: f32 = 5.0;

/// Immediate-mode instanced UI renderer backed by `shaders/ui_sdf.slang`.
pub struct UiBatchRenderer {
    pipeline: wgpu::RenderPipeline,
    globals_buffer: wgpu::Buffer,
    primitives_buffer: wgpu::Buffer,
    primitives_capacity: usize,
    bind_group_0_layout: wgpu::BindGroupLayout,
    bind_group_0: wgpu::BindGroup,
    atlas_bind_group_layout: wgpu::BindGroupLayout,
    atlas_texture: wgpu::Texture,
    /// Nearest-neighbor sampler for 1:1 physical-pixel glyph atlas (zero bilinear blur).
    atlas_sampler: wgpu::Sampler,
    /// Linear sampler for scaled external stage/video/image textures.
    linear_sampler: wgpu::Sampler,
    atlas_bind_group: wgpu::BindGroup,
    atlas_size: (u32, u32),
    viewport: [f32; 4],
    clip_stack: Vec<UiRect>,
    primitives: Vec<UiPrimitiveGpu>,
}

impl UiBatchRenderer {
    pub fn new(ctx: &GpuContext, target_format: wgpu::TextureFormat) -> Self {
        let device = ctx.device();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("anakot-ui-sdf-shader"),
            source: wgpu::ShaderSource::Wgsl(UI_SDF_WGSL.into()),
        });

        let bind_group_0_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("ui-sdf-bg0-layout"),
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

        let atlas_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("ui-sdf-atlas-layout"),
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
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui-sdf-pipeline-layout"),
            bind_group_layouts: &[&bind_group_0_layout, &atlas_bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui-sdf-pipeline"),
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
            label: Some("ui-sdf-globals"),
            size: std::mem::size_of::<UiGlobalsGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let primitives_capacity = 1024;
        let primitives_buffer = Self::create_primitives_buffer(device, primitives_capacity);
        let bind_group_0 =
            Self::create_bind_group_0(device, &bind_group_0_layout, &globals_buffer, &primitives_buffer);

        let atlas_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ui-atlas-nearest-sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ui-external-linear-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        let (atlas_texture, atlas_bind_group) =
            Self::create_atlas(
                ctx,
                &atlas_bind_group_layout,
                &atlas_sampler,
                &linear_sampler,
                1,
                1,
                &[255, 255, 255, 255],
            );

        Self {
            pipeline,
            globals_buffer,
            primitives_buffer,
            primitives_capacity,
            bind_group_0_layout,
            bind_group_0,
            atlas_bind_group_layout,
            atlas_texture,
            atlas_sampler,
            linear_sampler,
            atlas_bind_group,
            atlas_size: (1, 1),
            viewport: [1280.0, 720.0, 1.0, 0.0],
            clip_stack: Vec::new(),
            primitives: Vec::with_capacity(512),
        }
    }

    fn create_primitives_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui-sdf-primitives"),
            size: (capacity.max(1) * std::mem::size_of::<UiPrimitiveGpu>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn create_bind_group_0(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        globals: &wgpu::Buffer,
        primitives: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui-sdf-bg0"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: globals.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: primitives.as_entire_binding(),
                },
            ],
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn create_atlas(
        ctx: &GpuContext,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        linear_sampler: &wgpu::Sampler,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> (wgpu::Texture, wgpu::BindGroup) {
        let w = width.max(1);
        let h = height.max(1);
        let texture = ctx.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("ui-glyph-atlas"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        if rgba.len() == (w * h * 4) as usize {
            ctx.queue().write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = ctx.device().create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui-atlas-bg"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(linear_sampler),
                },
            ],
        });
        (texture, bind_group)
    }

    /// Replace or resize the RGBA8 glyph/icon texture atlas.
    pub fn upload_atlas_rgba8(&mut self, ctx: &GpuContext, width: u32, height: u32, rgba: &[u8]) {
        if self.atlas_size != (width, height) {
            let (tex, bg) = Self::create_atlas(
                ctx,
                &self.atlas_bind_group_layout,
                &self.atlas_sampler,
                &self.linear_sampler,
                width,
                height,
                rgba,
            );
            self.atlas_texture = tex;
            self.atlas_bind_group = bg;
            self.atlas_size = (width, height);
        } else if rgba.len() == (width * height * 4) as usize {
            self.update_atlas_region(ctx, 0, 0, width, height, rgba);
        }
    }

    /// Update a sub-rectangle of the existing RGBA8 glyph/icon atlas.
    pub fn update_atlas_region(
        &self,
        ctx: &GpuContext,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) {
        if width == 0 || height == 0 || rgba.len() != (width * height * 4) as usize {
            return;
        }
        ctx.queue().write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.atlas_texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }

    pub fn atlas_size(&self) -> (u32, u32) {
        self.atlas_size
    }

    /// Begin a new immediate-mode UI frame.
    pub fn begin_frame(&mut self, width: f32, height: f32, scale_factor: f32, time_sec: f32) {
        self.viewport = [width.max(1.0), height.max(1.0), scale_factor.max(1.0), time_sec];
        self.clip_stack.clear();
        self.primitives.clear();
    }

    /// Push a clip rectangle (intersected with any currently active clip).
    pub fn push_clip(&mut self, rect: UiRect) {
        let next = match self.clip_stack.last().copied() {
            Some(prev) => prev.intersect(rect),
            None => rect,
        };
        self.clip_stack.push(next);
    }

    pub fn pop_clip(&mut self) {
        self.clip_stack.pop();
    }

    fn current_clip(&self) -> [f32; 4] {
        self.clip_stack
            .last()
            .map(|r| r.to_array())
            .unwrap_or([0.0, 0.0, 0.0, 0.0])
    }

    /// Returns `true` when an active clip rectangle on the stack has zero area
    /// (e.g. a scrolled-off child widget intersected with its scroll viewport).
    ///
    /// `ui_sdf.slang` treats `clip_rect.z <= 0 || clip_rect.w <= 0` as "no clip",
    /// so we must early-cull any primitives emitted under an empty clip rect to
    /// prevent scrolled-off content from leaking over pinned headers/tabs/logos.
    fn is_clipped_empty(&self) -> bool {
        self.clip_stack
            .last()
            .is_some_and(|r| r.w <= 0.0 || r.h <= 0.0)
    }

    pub fn primitive_count(&self) -> usize {
        self.primitives.len()
    }

    pub fn push_rect(&mut self, rect: UiRect, color: [f32; 4]) {
        self.push_rounded_rect(rect, color, 0.0, [0.0; 4], 0.0);
    }

    pub fn push_rounded_rect(
        &mut self,
        rect: UiRect,
        fill_color: [f32; 4],
        radius: f32,
        border_color: [f32; 4],
        border_width: f32,
    ) {
        self.push_rounded_rect_radii(
            rect,
            fill_color,
            [radius; 4],
            border_color,
            border_width,
        );
    }

    pub fn push_rounded_rect_radii(
        &mut self,
        rect: UiRect,
        fill_color: [f32; 4],
        radii: [f32; 4],
        border_color: [f32; 4],
        border_width: f32,
    ) {
        if self.is_clipped_empty() {
            return;
        }
        self.primitives.push(UiPrimitiveGpu {
            rect: rect.to_array(),
            clip_rect: self.current_clip(),
            color: fill_color,
            color2: border_color,
            border_color,
            radii,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            params: [KIND_ROUNDED_RECT, border_width.max(0.0), 0.0, 0.0],
        });
    }

    pub fn push_shadow(&mut self, rect: UiRect, radius: f32, blur: f32, color: [f32; 4]) {
        if self.is_clipped_empty() {
            return;
        }
        self.primitives.push(UiPrimitiveGpu {
            rect: rect.to_array(),
            clip_rect: self.current_clip(),
            color,
            color2: [0.0; 4],
            border_color: [0.0; 4],
            radii: [radius; 4],
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            params: [KIND_DROP_SHADOW, 0.0, blur.max(1.0), 0.0],
        });
    }

    pub fn push_gradient_rect(
        &mut self,
        rect: UiRect,
        start_color: [f32; 4],
        end_color: [f32; 4],
        angle_rad: f32,
        radius: f32,
        border: Option<([f32; 4], f32)>,
    ) {
        if self.is_clipped_empty() {
            return;
        }
        let (border_color, border_width) = border.unwrap_or(([0.0; 4], 0.0));
        self.primitives.push(UiPrimitiveGpu {
            rect: rect.to_array(),
            clip_rect: self.current_clip(),
            color: start_color,
            color2: end_color,
            border_color,
            radii: [radius; 4],
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            params: [KIND_GRADIENT_RECT, border_width.max(0.0), angle_rad, 0.0],
        });
    }

    pub fn push_line(&mut self, p0: [f32; 2], p1: [f32; 2], stroke_width: f32, color: [f32; 4]) {
        if self.is_clipped_empty() {
            return;
        }
        self.primitives.push(UiPrimitiveGpu {
            rect: [p0[0], p0[1], p1[0], p1[1]],
            clip_rect: self.current_clip(),
            color,
            color2: [0.0; 4],
            border_color: [0.0; 4],
            radii: [0.0; 4],
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            params: [KIND_SDF_LINE, stroke_width.max(0.5), 0.0, 0.0],
        });
    }

    pub fn push_circle(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        fill_color: [f32; 4],
        border_color: [f32; 4],
        border_width: f32,
    ) {
        if self.is_clipped_empty() {
            return;
        }
        let d = radius.max(0.5) * 2.0;
        self.primitives.push(UiPrimitiveGpu {
            rect: [cx - radius, cy - radius, d, d],
            clip_rect: self.current_clip(),
            color: fill_color,
            color2: border_color,
            border_color,
            radii: [radius; 4],
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            params: [KIND_CIRCLE, border_width.max(0.0), 0.0, 0.0],
        });
    }

    /// Push a textured quad sampling from the uploaded RGBA8 atlas.
    pub fn push_textured_quad(
        &mut self,
        rect: UiRect,
        uv_rect: [f32; 4],
        tint: [f32; 4],
        radius: f32,
    ) {
        if self.is_clipped_empty() {
            return;
        }
        self.primitives.push(UiPrimitiveGpu {
            rect: rect.to_array(),
            clip_rect: self.current_clip(),
            color: tint,
            color2: [0.0; 4],
            border_color: [0.0; 4],
            radii: [radius; 4],
            uv_rect,
            params: [KIND_TEXTURED_QUAD, 0.0, 0.0, 0.0],
        });
    }

    /// Push a glyph quad tinted by `color` sampling from the RGBA8 glyph atlas.
    ///
    /// Atlas pixel format contract: standard white+alpha coverage masks
    /// (`[255, 255, 255, coverage]`, matching `cosmic-text` `SwashContent::Mask`).
    /// The shader reads `sampled.a` as the anti-aliased glyph coverage. For full-color
    /// emoji/bitmaps, use [`Self::push_textured_quad`].
    pub fn push_glyph(&mut self, rect: UiRect, uv_rect: [f32; 4], color: [f32; 4]) {
        if self.is_clipped_empty() {
            return;
        }
        self.primitives.push(UiPrimitiveGpu {
            rect: rect.to_array(),
            clip_rect: self.current_clip(),
            color,
            color2: [0.0; 4],
            border_color: [0.0; 4],
            radii: [0.0; 4],
            uv_rect,
            params: [KIND_TEXTURED_QUAD, 0.0, 0.0, 1.0],
        });
    }

    /// Zero-readback GPU helper to draw an external `wgpu::TextureView` (such as
    /// a `StageCompositor` offscreen preview texture) into `rect` of `target_view`,
    /// with optional rounded corners (`radius`) and tint.
    ///
    /// Uses dedicated per-call uniform/storage buffers so it is completely safe
    /// to call inside the same `CommandEncoder` before or after [`Self::render`].
    #[allow(clippy::too_many_arguments)]
    pub fn draw_texture_view(
        &self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        texture_view: &wgpu::TextureView,
        rect: UiRect,
        radius: f32,
        tint: [f32; 4],
    ) {
        let device = ctx.device();
        let globals = UiGlobalsGpu {
            viewport_scale: self.viewport,
        };
        let prim = UiPrimitiveGpu {
            rect: rect.to_array(),
            clip_rect: self.current_clip(),
            color: tint,
            color2: [0.0; 4],
            border_color: [0.0; 4],
            radii: [radius.max(0.0); 4],
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            params: [KIND_TEXTURED_QUAD, 0.0, 0.0, 0.0],
        };

        let globals_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ui-blit-globals"),
            contents: bytemuck::bytes_of(&globals),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let prim_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ui-blit-primitive"),
            contents: bytemuck::bytes_of(&prim),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let bg0 = Self::create_bind_group_0(device, &self.bind_group_0_layout, &globals_buf, &prim_buf);
        let bg1 = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui-blit-tex-bg"),
            layout: &self.atlas_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(texture_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.linear_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.linear_sampler),
                },
            ],
        });

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ui-external-texture-blit-pass"),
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
        pass.set_bind_group(0, &bg0, &[]);
        pass.set_bind_group(1, &bg1, &[]);
        pass.draw(0..6, 0..1);
    }

    /// Convenience wrapper around [`Self::draw_texture_view`] for blitting a
    /// [`StageCompositor`] [`OffscreenTarget`] directly onto a UI panel rect.
    pub fn draw_offscreen_target(
        &self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        offscreen: &OffscreenTarget,
        rect: UiRect,
        radius: f32,
    ) {
        self.draw_texture_view(
            ctx,
            encoder,
            target_view,
            &offscreen.view,
            rect,
            radius,
            [1.0, 1.0, 1.0, 1.0],
        );
    }

    /// Flush all queued primitives into `target_view`. Pass `clear_color = Some(...)`
    /// for the first pass on a frame, or `None` to composite over existing content.
    pub fn render(
        &mut self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        clear_color: Option<wgpu::Color>,
    ) {
        let load = match clear_color {
            Some(c) => wgpu::LoadOp::Clear(c),
            None => wgpu::LoadOp::Load,
        };

        if self.primitives.is_empty() {
            if clear_color.is_some() {
                let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("ui-sdf-clear-pass"),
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
            }
            return;
        }

        if self.primitives.len() > self.primitives_capacity {
            let new_cap = self.primitives.len().next_power_of_two();
            self.primitives_buffer = Self::create_primitives_buffer(ctx.device(), new_cap);
            self.primitives_capacity = new_cap;
            self.bind_group_0 = Self::create_bind_group_0(
                ctx.device(),
                &self.bind_group_0_layout,
                &self.globals_buffer,
                &self.primitives_buffer,
            );
        }

        let globals = UiGlobalsGpu {
            viewport_scale: self.viewport,
        };
        ctx.queue()
            .write_buffer(&self.globals_buffer, 0, bytemuck::bytes_of(&globals));
        ctx.queue().write_buffer(
            &self.primitives_buffer,
            0,
            bytemuck::cast_slice(&self.primitives),
        );

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ui-sdf-render-pass"),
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
        pass.set_bind_group(0, &self.bind_group_0, &[]);
        pass.set_bind_group(1, &self.atlas_bind_group, &[]);
        pass.draw(0..6, 0..self.primitives.len() as u32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_clip_intersection_culls_scrolled_off_primitives() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let mut batch = UiBatchRenderer::new(&ctx, wgpu::TextureFormat::Rgba8Unorm);
        batch.begin_frame(1440.0, 900.0, 1.0, 0.0);

        // Scroll viewport below header + tabs
        batch.push_clip(UiRect::new(0.0, 96.0, 316.0, 500.0));
        // Child widget scrolled completely above scroll_view (overlaps header/logo/tabs)
        batch.push_clip(UiRect::new(12.0, 10.0, 200.0, 24.0));
        assert!(batch.is_clipped_empty());

        batch.push_rect(UiRect::new(12.0, 10.0, 200.0, 24.0), [1.0; 4]);
        batch.push_glyph(UiRect::new(14.0, 12.0, 10.0, 12.0), [0.0, 0.0, 1.0, 1.0], [1.0; 4]);
        batch.push_line([12.0, 10.0], [100.0, 10.0], 1.0, [1.0; 4]);
        batch.push_circle(20.0, 20.0, 6.0, [1.0; 4], [0.0; 4], 0.0);
        assert_eq!(
            batch.primitive_count(),
            0,
            "primitives inside an empty intersected clip must be culled so they never leak over tabs/logo"
        );
        batch.pop_clip();

        // Visible child inside scroll_view still renders normally.
        batch.push_clip(UiRect::new(12.0, 120.0, 200.0, 24.0));
        assert!(!batch.is_clipped_empty());
        batch.push_rect(UiRect::new(12.0, 120.0, 200.0, 24.0), [1.0; 4]);
        assert_eq!(batch.primitive_count(), 1);
        batch.pop_clip();
        batch.pop_clip();
    }
}
