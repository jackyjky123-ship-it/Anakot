//! GPU stage compositor powered by `shaders/compositor.slang`.
//!
//! Renders declarative [`anakot_core::MotionScene`] frames, uploaded media
//! textures, and intro/outro transitions cleanly onto either a windowed preview
//! texture/surface or an offscreen target for headless FFmpeg export.

use crate::context::{GpuContext, GpuError, OffscreenTarget};
use crate::modifiers::ModifierPipeline;
use crate::ui_batch::UiRect;
use crate::COMPOSITOR_WGSL;
use anakot_core::{
    evaluate_scene, EvaluatedFrame, EvaluatedPrimitiveKind, MotionScene, ShapeMaskKind,
    TransitionKind, TransitionPlacement, TransitionPreset, VisualModifier, VisualModifierEffect,
};
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;

/// Active intro or outro transition applied to a stage scene render.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActiveTransition {
    pub kind: TransitionKind,
    pub placement: TransitionPlacement,
    /// Normalized transition progress in `0.0..=1.0` (0 = invisible/off-stage, 1 = fully visible).
    pub progress: f32,
}

/// Active expanded Shrimply-parity transition preset applied to a stage scene render.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActiveTransitionPreset {
    pub preset: TransitionPreset,
    pub placement: TransitionPlacement,
    /// Normalized transition progress in `0.0..=1.0` (0 = invisible/off-stage, 1 = fully visible).
    pub progress: f32,
}

impl From<ActiveTransition> for ActiveTransitionPreset {
    fn from(tr: ActiveTransition) -> Self {
        Self {
            preset: TransitionPreset::from(tr.kind),
            placement: tr.placement,
            progress: tr.progress,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct StageGlobalsGpu {
    stage_info: [f32; 4],
    transition: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct StageLayerGpu {
    bounds: [f32; 4],
    transform: [f32; 4],
    color_a: [f32; 4],
    color_b: [f32; 4],
    style: [f32; 4],
    extra: [f32; 4],
    shader_params: [f32; 4],
    uv_rect: [f32; 4],
}

struct MediaTextureEntry {
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

/// Multi-layer `wgpu` compositor backed by `shaders/compositor.slang` and
/// integrated ping-pong [`ModifierPipeline`] (`shaders/modifiers.slang`).
pub struct StageCompositor {
    target_format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    globals_buffer: wgpu::Buffer,
    layers_buffer: wgpu::Buffer,
    layers_capacity: usize,
    bg0_layout: wgpu::BindGroupLayout,
    bg0: wgpu::BindGroup,
    tex_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    fallback_tex: MediaTextureEntry,
    media_textures: HashMap<String, MediaTextureEntry>,
    modifier_pipeline: ModifierPipeline,
    scratch_target: Option<OffscreenTarget>,
}

impl StageCompositor {
    pub fn new(ctx: &GpuContext, target_format: wgpu::TextureFormat) -> Self {
        let device = ctx.device();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("anakot-compositor-shader"),
            source: wgpu::ShaderSource::Wgsl(COMPOSITOR_WGSL.into()),
        });

        let bg0_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("compositor-bg0-layout"),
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

        let tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("compositor-tex-layout"),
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
            label: Some("compositor-pipeline-layout"),
            bind_group_layouts: &[&bg0_layout, &tex_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("compositor-pipeline"),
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
            label: Some("compositor-globals"),
            size: std::mem::size_of::<StageGlobalsGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let layers_capacity = 128;
        let layers_buffer = Self::create_layers_buffer(device, layers_capacity);
        let bg0 = Self::create_bg0(device, &bg0_layout, &globals_buffer, &layers_buffer);

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("compositor-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let fallback_tex = Self::create_media_texture(ctx, &tex_layout, &sampler, 1, 1, &[255, 255, 255, 255]);
        let modifier_pipeline = ModifierPipeline::new(ctx, target_format);

        Self {
            target_format,
            pipeline,
            globals_buffer,
            layers_buffer,
            layers_capacity,
            bg0_layout,
            bg0,
            tex_layout,
            sampler,
            fallback_tex,
            media_textures: HashMap::new(),
            modifier_pipeline,
            scratch_target: None,
        }
    }

    fn create_layers_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("compositor-layers"),
            size: (capacity.max(1) * std::mem::size_of::<StageLayerGpu>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn create_bg0(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        globals: &wgpu::Buffer,
        layers: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("compositor-bg0"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: globals.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: layers.as_entire_binding(),
                },
            ],
        })
    }

    fn create_media_texture(
        ctx: &GpuContext,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> MediaTextureEntry {
        let w = width.max(1);
        let h = height.max(1);
        let texture = ctx.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("compositor-media-tex"),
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
            label: Some("compositor-media-bg"),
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
            ],
        });
        MediaTextureEntry {
            _texture: texture,
            bind_group,
        }
    }

    /// Upload or replace an RGBA8 media frame (decoded video frame, image, or
    /// rasterized text layer) keyed by path/layer ID.
    pub fn upload_media_frame(
        &mut self,
        ctx: &GpuContext,
        key: impl Into<String>,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) {
        let entry =
            Self::create_media_texture(ctx, &self.tex_layout, &self.sampler, width, height, rgba);
        self.media_textures.insert(key.into(), entry);
    }

    pub fn remove_media_frame(&mut self, key: &str) {
        self.media_textures.remove(key);
    }

    pub fn has_media_frame(&self, key: &str) -> bool {
        self.media_textures.contains_key(key)
    }

    /// Render an uploaded media frame texture (decoded video frame or static image)
    /// fitted (`contain`) inside `stage_width x stage_height` with clip transform,
    /// active 29-preset transition, and live GPU [`VisualModifier`] post-processing.
    #[allow(clippy::too_many_arguments)]
    pub fn render_media_frame_with_preset_and_modifiers(
        &mut self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        target: &OffscreenTarget,
        media_key: &str,
        frame_width: u32,
        frame_height: u32,
        stage_width: u32,
        stage_height: u32,
        local_time_sec: f64,
        offset_xy: [f64; 2],
        scale_xy: [f64; 2],
        rotation_deg: f64,
        opacity: f64,
        transition: Option<ActiveTransitionPreset>,
        modifiers: &[VisualModifier],
    ) {
        use anakot_core::{ColorRgba, LayerKind, MotionLayer};
        use std::collections::BTreeMap;

        let sw = stage_width.max(2);
        let sh = stage_height.max(2);
        let src_aspect = (frame_width.max(1) as f64) / (frame_height.max(1) as f64);
        let dst_aspect = (sw as f64) / (sh as f64);
        let (fit_w, fit_h) = if src_aspect > dst_aspect {
            (sw as f64, (sw as f64 / src_aspect).max(1.0))
        } else {
            ((sh as f64 * src_aspect).max(1.0), sh as f64)
        };
        let x = (sw as f64 - fit_w) * 0.5 + offset_xy[0];
        let y = (sh as f64 - fit_h) * 0.5 + offset_xy[1];
        let t = if local_time_sec.is_finite() {
            local_time_sec.max(0.0)
        } else {
            0.0
        };

        let scene = MotionScene {
            version: "1.0".to_string(),
            id: Some("__media_preview__".to_string()),
            name: None,
            width: sw,
            height: sh,
            fps: 30.0,
            duration: (t + 1.0).max(1.0),
            background: ColorRgba::new(0.0667, 0.0667, 0.1059, 1.0),
            layers: vec![MotionLayer {
                id: "__media_layer__".to_string(),
                name: None,
                kind: LayerKind::Image,
                start_time: 0.0,
                end_time: None,
                x,
                y,
                width: fit_w,
                height: fit_h,
                anchor_x: 0.5,
                anchor_y: 0.5,
                scale_x: scale_xy[0],
                scale_y: scale_xy[1],
                rotation: rotation_deg,
                opacity: opacity.clamp(0.0, 1.0),
                corner_radius: 0.0,
                fill: None,
                stroke: None,
                gradient: None,
                text: None,
                image_path: Some(media_key.to_string()),
                shader: None,
                blend_mode: anakot_core::BlendMode::Normal,
                keyframes: BTreeMap::new(),
            }],
        };

        self.render_scene_with_preset_and_modifiers(
            ctx,
            encoder,
            target,
            &scene,
            t,
            transition,
            modifiers,
        );
    }

    /// Evaluate and render a [`MotionScene`] at `time_sec` into the full `target_view`.
    pub fn render_scene(
        &mut self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        scene: &MotionScene,
        time_sec: f64,
        transition: Option<ActiveTransition>,
    ) {
        let frame = evaluate_scene(scene, time_sec);
        self.render_evaluated_frame_in_viewport(
            ctx,
            encoder,
            target_view,
            &frame,
            transition,
            None,
            true,
        );
    }

    /// Evaluate and render a [`MotionScene`] inside an optional sub-rectangle
    /// `viewport` of `target_view` (e.g. the center preview pane of the main
    /// `winit` swapchain) without disturbing pixels outside `viewport`.
    #[allow(clippy::too_many_arguments)]
    pub fn render_scene_in_viewport(
        &mut self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        scene: &MotionScene,
        time_sec: f64,
        transition: Option<ActiveTransition>,
        viewport: Option<UiRect>,
        clear_background: bool,
    ) {
        let frame = evaluate_scene(scene, time_sec);
        self.render_evaluated_frame_in_viewport(
            ctx,
            encoder,
            target_view,
            &frame,
            transition,
            viewport,
            clear_background,
        );
    }

    /// Render a pre-evaluated [`EvaluatedFrame`] into the full `target_view`.
    pub fn render_evaluated_frame(
        &mut self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        frame: &EvaluatedFrame,
        transition: Option<ActiveTransition>,
    ) {
        self.render_evaluated_frame_in_viewport(
            ctx,
            encoder,
            target_view,
            frame,
            transition,
            None,
            true,
        );
    }

    /// Render a pre-evaluated [`EvaluatedFrame`] into `target_view`, optionally
    /// constrained to a sub-rectangle `viewport` (physical pixels) for direct
    /// zero-readback compositing alongside `UiBatchRenderer`.
    ///
    /// - When `viewport` is `Some(rect)`, the render pass uses `LoadOp::Load` and
    ///   restricts drawing with `set_viewport` + `set_scissor_rect` so surrounding
    ///   UI panels remain untouched; if `clear_background` is `true`, the scene's
    ///   background color is painted as an opaque backdrop quad inside `rect`.
    /// - When `viewport` is `None`, `clear_background = true` clears the entire
    ///   target with `frame.background` (`LoadOp::Clear`), while `false` preserves
    ///   prior target contents (`LoadOp::Load`).
    #[allow(clippy::too_many_arguments)]
    pub fn render_evaluated_frame_in_viewport(
        &mut self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        frame: &EvaluatedFrame,
        transition: Option<ActiveTransition>,
        viewport: Option<UiRect>,
        clear_background: bool,
    ) {
        let scene_w = frame.width.max(1) as f32;
        let scene_h = frame.height.max(1) as f32;

        // Compute transition transform & shader params.
        let (trans_code, trans_p, trans_opacity, offset_x, offset_y, zoom_scale) =
            match transition {
                None => (0.0_f32, 1.0_f32, 1.0_f32, 0.0_f32, 0.0_f32, 1.0_f32),
                Some(tr) => {
                    let p = tr.progress.clamp(0.0, 1.0);
                    let inv = 1.0 - p;
                    match tr.kind {
                        TransitionKind::None => (0.0, 1.0, 1.0, 0.0, 0.0, 1.0),
                        TransitionKind::Fade | TransitionKind::Dissolve => {
                            (1.0, p, p, 0.0, 0.0, 1.0)
                        }
                        TransitionKind::SlideLeft => (0.0, p, p.sqrt(), inv * scene_w, 0.0, 1.0),
                        TransitionKind::SlideRight => (0.0, p, p.sqrt(), -inv * scene_w, 0.0, 1.0),
                        TransitionKind::SlideUp => (0.0, p, p.sqrt(), 0.0, inv * scene_h, 1.0),
                        TransitionKind::SlideDown => (0.0, p, p.sqrt(), 0.0, -inv * scene_h, 1.0),
                        TransitionKind::ZoomIn => (1.0, p, p, 0.0, 0.0, 0.85 + 0.15 * p),
                        TransitionKind::ZoomOut => (1.0, p, p, 0.0, 0.0, 1.15 - 0.15 * p),
                        TransitionKind::WipeLeft => (2.0, p, 1.0, 0.0, 0.0, 1.0),
                        TransitionKind::WipeRight => (3.0, p, 1.0, 0.0, 0.0, 1.0),
                        TransitionKind::WipeUp => (4.0, p, 1.0, 0.0, 0.0, 1.0),
                        TransitionKind::WipeDown => (5.0, p, 1.0, 0.0, 0.0, 1.0),
                    }
                }
            };

        let mut gpu_layers: Vec<StageLayerGpu> = Vec::with_capacity(frame.primitives.len() + 1);
        let mut tex_keys: Vec<Option<String>> = Vec::with_capacity(frame.primitives.len() + 1);

        // When targeting a sub-viewport with `clear_background`, draw an opaque
        // backdrop layer spanning the scene so surrounding UI pixels stay intact.
        if viewport.is_some() && clear_background {
            gpu_layers.push(StageLayerGpu {
                bounds: [0.0, 0.0, scene_w, scene_h],
                transform: [0.5, 0.5, 1.0, 1.0],
                color_a: frame.background,
                color_b: [0.0; 4],
                style: [0.0, 0.0, 0.0, 0.0],
                extra: [1.0, 0.0, frame.time_sec as f32, 1.0], // extra.w=1.0 -> ignore transition
                shader_params: [0.0; 4],
                uv_rect: [0.0, 0.0, 1.0, 1.0],
            });
            tex_keys.push(None);
        }

        for prim in &frame.primitives {
            let mut bounds = prim.bounds;
            bounds[0] += offset_x;
            bounds[1] += offset_y;
            let scale = [prim.scale[0] * zoom_scale, prim.scale[1] * zoom_scale];

            match &prim.kind {
                EvaluatedPrimitiveKind::Rect {
                    color,
                    corner_radius,
                    border_color,
                    border_width,
                } => {
                    gpu_layers.push(StageLayerGpu {
                        bounds,
                        transform: [prim.anchor[0], prim.anchor[1], scale[0], scale[1]],
                        color_a: *color,
                        color_b: *border_color,
                        style: [0.0, *corner_radius, *border_width, prim.rotation_rad],
                        extra: [prim.opacity, 0.0, frame.time_sec as f32, 0.0],
                        shader_params: [0.0; 4],
                        uv_rect: [0.0, 0.0, 1.0, 1.0],
                    });
                    tex_keys.push(None);
                }
                EvaluatedPrimitiveKind::Circle {
                    color,
                    border_color,
                    border_width,
                } => {
                    gpu_layers.push(StageLayerGpu {
                        bounds,
                        transform: [prim.anchor[0], prim.anchor[1], scale[0], scale[1]],
                        color_a: *color,
                        color_b: *border_color,
                        style: [1.0, 0.0, *border_width, prim.rotation_rad],
                        extra: [prim.opacity, 0.0, frame.time_sec as f32, 0.0],
                        shader_params: [0.0; 4],
                        uv_rect: [0.0, 0.0, 1.0, 1.0],
                    });
                    tex_keys.push(None);
                }
                EvaluatedPrimitiveKind::Gradient {
                    start_color,
                    end_color,
                    angle_rad,
                    corner_radius,
                } => {
                    gpu_layers.push(StageLayerGpu {
                        bounds,
                        transform: [prim.anchor[0], prim.anchor[1], scale[0], scale[1]],
                        color_a: *start_color,
                        color_b: *end_color,
                        style: [2.0, *corner_radius, 0.0, prim.rotation_rad],
                        extra: [prim.opacity, *angle_rad, frame.time_sec as f32, 0.0],
                        shader_params: [0.0; 4],
                        uv_rect: [0.0, 0.0, 1.0, 1.0],
                    });
                    tex_keys.push(None);
                }
                EvaluatedPrimitiveKind::Image { path, corner_radius } => {
                    gpu_layers.push(StageLayerGpu {
                        bounds,
                        transform: [prim.anchor[0], prim.anchor[1], scale[0], scale[1]],
                        color_a: [1.0, 1.0, 1.0, 1.0],
                        color_b: [0.0; 4],
                        style: [3.0, *corner_radius, 0.0, prim.rotation_rad],
                        extra: [prim.opacity, 0.0, frame.time_sec as f32, 0.0],
                        shader_params: [0.0; 4],
                        uv_rect: [0.0, 0.0, 1.0, 1.0],
                    });
                    tex_keys.push(Some(path.clone()));
                }
                EvaluatedPrimitiveKind::Text { color, .. } => {
                    // If the caller uploaded a rasterized text texture for `layer_id`,
                    // sample it cleanly; otherwise skip raw box fill so `anakot-ui`
                    // can draw crisp cosmic-text glyphs directly over the stage.
                    if self.media_textures.contains_key(&prim.layer_id) {
                        gpu_layers.push(StageLayerGpu {
                            bounds,
                            transform: [prim.anchor[0], prim.anchor[1], scale[0], scale[1]],
                            color_a: *color,
                            color_b: [0.0; 4],
                            style: [3.0, 0.0, 0.0, prim.rotation_rad],
                            extra: [prim.opacity, 0.0, frame.time_sec as f32, 0.0],
                            shader_params: [0.0; 4],
                            uv_rect: [0.0, 0.0, 1.0, 1.0],
                        });
                        tex_keys.push(Some(prim.layer_id.clone()));
                    }
                }
                EvaluatedPrimitiveKind::ShaderQuad {
                    effect,
                    params,
                    color_a,
                    color_b,
                    time_sec,
                } => {
                    let effect_id = match effect.to_ascii_lowercase().as_str() {
                        "grid" => 1.0,
                        "vignette" => 2.0,
                        _ => 0.0,
                    };
                    gpu_layers.push(StageLayerGpu {
                        bounds,
                        transform: [prim.anchor[0], prim.anchor[1], scale[0], scale[1]],
                        color_a: *color_a,
                        color_b: *color_b,
                        style: [4.0, 0.0, 0.0, prim.rotation_rad],
                        extra: [prim.opacity, effect_id, *time_sec, 0.0],
                        shader_params: *params,
                        uv_rect: [0.0, 0.0, 1.0, 1.0],
                    });
                    tex_keys.push(None);
                }
            }
        }

        if gpu_layers.len() > self.layers_capacity {
            let new_cap = gpu_layers.len().next_power_of_two();
            self.layers_buffer = Self::create_layers_buffer(ctx.device(), new_cap);
            self.layers_capacity = new_cap;
            self.bg0 =
                Self::create_bg0(ctx.device(), &self.bg0_layout, &self.globals_buffer, &self.layers_buffer);
        }

        let globals = StageGlobalsGpu {
            stage_info: [scene_w, scene_h, frame.time_sec as f32, scene_w / scene_h],
            transition: [trans_code, trans_p, trans_opacity, 0.0],
        };
        ctx.queue()
            .write_buffer(&self.globals_buffer, 0, bytemuck::bytes_of(&globals));
        if !gpu_layers.is_empty() {
            ctx.queue()
                .write_buffer(&self.layers_buffer, 0, bytemuck::cast_slice(&gpu_layers));
        }

        let bg = frame.background;
        let load = if viewport.is_none() && clear_background {
            wgpu::LoadOp::Clear(wgpu::Color {
                r: bg[0] as f64,
                g: bg[1] as f64,
                b: bg[2] as f64,
                a: bg[3] as f64,
            })
        } else {
            wgpu::LoadOp::Load
        };

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("stage-compositor-pass"),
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

        if let Some(vp) = viewport {
            let x = vp.x.max(0.0);
            let y = vp.y.max(0.0);
            let w = vp.w.max(1.0);
            let h = vp.h.max(1.0);
            pass.set_viewport(x, y, w, h, 0.0, 1.0);
            pass.set_scissor_rect(
                x.floor() as u32,
                y.floor() as u32,
                w.ceil() as u32,
                h.ceil() as u32,
            );
        }

        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bg0, &[]);

        for (idx, tex_key) in tex_keys.iter().enumerate() {
            let bg = tex_key
                .as_deref()
                .and_then(|k| self.media_textures.get(k))
                .map(|entry| &entry.bind_group)
                .unwrap_or(&self.fallback_tex.bind_group);
            pass.set_bind_group(1, bg, &[]);
            pass.draw(0..6, idx as u32..(idx as u32 + 1));
        }
    }

    /// Apply a stack of [`VisualModifier`]s to `src` and write the processed image
    /// into `dst_view` (`dst_size` in physical pixels). Returns the number of GPU passes run.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_visual_modifiers(
        &mut self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        src: &OffscreenTarget,
        dst_view: &wgpu::TextureView,
        dst_size: (u32, u32),
        modifiers: &[VisualModifier],
        time_sec: f32,
    ) -> usize {
        self.modifier_pipeline.apply(
            ctx,
            encoder,
            &src.view,
            dst_view,
            dst_size.0,
            dst_size.1,
            modifiers,
            time_sec,
        )
    }

    /// Evaluate and render a [`MotionScene`] into `target` while executing all enabled
    /// [`VisualModifier`] cards live on GPU via ping-pong `shaders/modifiers.slang`.
    ///
    /// When no modifiers are enabled, renders directly into `target.view` with zero extra passes.
    #[allow(clippy::too_many_arguments)]
    pub fn render_scene_with_modifiers(
        &mut self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        target: &OffscreenTarget,
        scene: &MotionScene,
        time_sec: f64,
        transition: Option<ActiveTransition>,
        modifiers: &[VisualModifier],
    ) {
        let preset_tr = transition.map(ActiveTransitionPreset::from);
        self.render_scene_with_preset_and_modifiers(
            ctx,
            encoder,
            target,
            scene,
            time_sec,
            preset_tr,
            modifiers,
        );
    }

    /// Evaluate and render a [`MotionScene`] into `target` with full 29-preset
    /// [`ActiveTransitionPreset`] support, clip-level transform (`offset_xy`,
    /// `scale_xy`, `opacity`), and live GPU [`VisualModifier`] post-processing.
    #[allow(clippy::too_many_arguments)]
    pub fn render_scene_with_transform_preset_and_modifiers(
        &mut self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        target: &OffscreenTarget,
        scene: &MotionScene,
        time_sec: f64,
        offset_xy: [f32; 2],
        scale_xy: [f32; 2],
        opacity: f32,
        transition: Option<ActiveTransitionPreset>,
        modifiers: &[VisualModifier],
        clear_background: bool,
    ) {
        let safe_time_sec = if time_sec.is_finite() { time_sec } else { 0.0 };
        let mut frame = evaluate_scene(scene, safe_time_sec);
        let safe_op = if opacity.is_finite() {
            opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let has_offset = offset_xy[0].abs() > 1e-4 || offset_xy[1].abs() > 1e-4;
        let has_scale = (scale_xy[0] - 1.0).abs() > 1e-4 || (scale_xy[1] - 1.0).abs() > 1e-4;
        if has_offset || has_scale || (safe_op - 1.0).abs() > 1e-4 {
            let cx = frame.width.max(1) as f32 * 0.5;
            let cy = frame.height.max(1) as f32 * 0.5;
            for prim in &mut frame.primitives {
                if has_scale {
                    let px = prim.bounds[0] + prim.bounds[2] * prim.anchor[0];
                    let py = prim.bounds[1] + prim.bounds[3] * prim.anchor[1];
                    let nx = cx + (px - cx) * scale_xy[0];
                    let ny = cy + (py - cy) * scale_xy[1];
                    prim.bounds[0] = nx - prim.bounds[2] * prim.anchor[0];
                    prim.bounds[1] = ny - prim.bounds[3] * prim.anchor[1];
                    prim.scale[0] *= scale_xy[0];
                    prim.scale[1] *= scale_xy[1];
                }
                prim.bounds[0] += offset_xy[0];
                prim.bounds[1] += offset_xy[1];
                prim.opacity *= safe_op;
            }
        }

        let mut combined_mods: Vec<VisualModifier> = modifiers
            .iter()
            .filter(|m| m.enabled)
            .cloned()
            .collect();

        // Append GPU post-process modifier for shader-driven transition presets.
        let legacy_tr = transition.map(|tr| {
            let p = if tr.progress.is_finite() {
                tr.progress.clamp(0.0, 1.0)
            } else {
                1.0
            };
            let inv = 1.0 - p;
            if inv > 0.001 {
                if let Some(effect) = transition_preset_post_effect(tr.preset, p) {
                    combined_mods.push(VisualModifier::new("__transition_fx__", effect));
                }
            }
            ActiveTransition {
                kind: tr.preset.to_legacy_kind(),
                placement: tr.placement,
                progress: p,
            }
        });

        if combined_mods.is_empty() {
            self.render_evaluated_frame_in_viewport(
                ctx,
                encoder,
                &target.view,
                &frame,
                legacy_tr,
                None,
                clear_background,
            );
            return;
        }

        let w = target.width.max(1);
        let h = target.height.max(1);
        let needs_alloc = self.scratch_target.as_ref().is_none_or(|s| {
            s.width != w || s.height != h || s.format != self.target_format
        });
        if needs_alloc {
            self.scratch_target =
                Some(ctx.create_offscreen_target_with_format(w, h, self.target_format));
        }

        let scratch = self.scratch_target.take().unwrap();
        self.render_evaluated_frame_in_viewport(
            ctx,
            encoder,
            &scratch.view,
            &frame,
            legacy_tr,
            None,
            true,
        );
        self.modifier_pipeline.apply(
            ctx,
            encoder,
            &scratch.view,
            &target.view,
            w,
            h,
            &combined_mods,
            safe_time_sec as f32,
        );
        self.scratch_target = Some(scratch);
    }

    /// Evaluate and render a [`MotionScene`] into `target` with full 29-preset
    /// [`ActiveTransitionPreset`] support and live GPU [`VisualModifier`] post-processing.
    #[allow(clippy::too_many_arguments)]
    pub fn render_scene_with_preset_and_modifiers(
        &mut self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        target: &OffscreenTarget,
        scene: &MotionScene,
        time_sec: f64,
        transition: Option<ActiveTransitionPreset>,
        modifiers: &[VisualModifier],
    ) {
        self.render_scene_with_transform_preset_and_modifiers(
            ctx,
            encoder,
            target,
            scene,
            time_sec,
            [0.0, 0.0],
            [1.0, 1.0],
            1.0,
            transition,
            modifiers,
            true,
        );
    }

    /// Headlessly render a [`MotionScene`] frame to tightly-packed RGBA8 bytes
    /// (used by `anakot-export` FFmpeg pipe and integration tests).
    pub fn render_scene_to_rgba8(
        &mut self,
        ctx: &GpuContext,
        scene: &MotionScene,
        time_sec: f64,
        width: u32,
        height: u32,
        transition: Option<ActiveTransition>,
    ) -> Result<Vec<u8>, GpuError> {
        self.render_scene_with_modifiers_to_rgba8(
            ctx,
            scene,
            time_sec,
            width,
            height,
            transition,
            &[],
        )
    }

    /// Headlessly render a [`MotionScene`] with live GPU [`VisualModifier`]s to
    /// tightly-packed RGBA8 bytes.
    #[allow(clippy::too_many_arguments)]
    pub fn render_scene_with_modifiers_to_rgba8(
        &mut self,
        ctx: &GpuContext,
        scene: &MotionScene,
        time_sec: f64,
        width: u32,
        height: u32,
        transition: Option<ActiveTransition>,
        modifiers: &[VisualModifier],
    ) -> Result<Vec<u8>, GpuError> {
        self.render_scene_with_preset_and_modifiers_to_rgba8(
            ctx,
            scene,
            time_sec,
            width,
            height,
            transition.map(ActiveTransitionPreset::from),
            modifiers,
        )
    }

    /// Headlessly render a [`MotionScene`] with full [`ActiveTransitionPreset`] +
    /// [`VisualModifier`] support to tightly-packed RGBA8 bytes.
    #[allow(clippy::too_many_arguments)]
    pub fn render_scene_with_preset_and_modifiers_to_rgba8(
        &mut self,
        ctx: &GpuContext,
        scene: &MotionScene,
        time_sec: f64,
        width: u32,
        height: u32,
        transition: Option<ActiveTransitionPreset>,
        modifiers: &[VisualModifier],
    ) -> Result<Vec<u8>, GpuError> {
        if width == 0 || height == 0 {
            return Err(GpuError::InvalidDimensions(width, height));
        }
        let target = ctx.create_offscreen_target_with_format(width, height, self.target_format);
        let mut encoder = ctx
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("stage-offscreen-encoder"),
            });
        self.render_scene_with_preset_and_modifiers(
            ctx,
            &mut encoder,
            &target,
            scene,
            time_sec,
            transition,
            modifiers,
        );
        ctx.queue().submit(Some(encoder.finish()));
        ctx.readback_rgba8(&target)
    }
}

fn transition_preset_post_effect(
    preset: TransitionPreset,
    progress: f32,
) -> Option<VisualModifierEffect> {
    let inv = (1.0 - progress.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    match preset {
        TransitionPreset::Blur => Some(VisualModifierEffect::GaussianBlur {
            radius: inv * 24.0,
        }),
        TransitionPreset::Pixelate | TransitionPreset::Grid => {
            Some(VisualModifierEffect::Pixelate {
                block_size: 1.0 + inv * 40.0,
            })
        }
        TransitionPreset::ZoomBlur | TransitionPreset::CrashZoom => {
            Some(VisualModifierEffect::RadialBlur {
                strength: inv * 0.65,
                center_x: 0.5,
                center_y: 0.5,
            })
        }
        TransitionPreset::Glitch => Some(VisualModifierEffect::Glitch {
            intensity: inv * 0.9,
            block_size: 14.0,
            rgb_split: inv * 16.0,
        }),
        TransitionPreset::Iris => Some(VisualModifierEffect::ShapeMask {
            shape: ShapeMaskKind::Ellipse,
            x: 0.5,
            y: 0.5,
            w: (progress * 1.45).clamp(0.01, 1.0),
            h: (progress * 1.45).clamp(0.01, 1.0),
            feather: 0.03,
            invert: false,
        }),
        TransitionPreset::TvOnOff => Some(VisualModifierEffect::Crop {
            top: (inv * 0.49).clamp(0.0, 0.49),
            bottom: (inv * 0.49).clamp(0.0, 0.49),
            left: 0.0,
            right: 0.0,
            feather: 0.02,
        }),
        TransitionPreset::WhipPan => Some(VisualModifierEffect::DirectionalBlur {
            radius: inv * 28.0,
            angle_deg: 0.0,
        }),
        _ => None,
    }
}
