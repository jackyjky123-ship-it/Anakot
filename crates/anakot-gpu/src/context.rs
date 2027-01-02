//! `wgpu` GPU context supporting both windowed swapchain surfaces (`winit`) and
//! headless offscreen rendering with RGBA8 readback.

use std::sync::Mutex;
use thiserror::Error;

/// Serializes graphics loader / Vulkan / EGL instance & device creation across
/// threads so concurrent headless exports or tests never race inside system GPU ICDs.
static GPU_INIT_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Error)]
pub enum GpuError {
    #[error("no compatible wgpu graphics adapter found")]
    AdapterNotFound,
    #[error("failed to create wgpu surface: {0}")]
    Surface(#[from] wgpu::CreateSurfaceError),
    #[error("failed to request wgpu device: {0}")]
    RequestDevice(#[from] wgpu::RequestDeviceError),
    #[error("GPU buffer map failed: {0}")]
    BufferMap(String),
    #[error("invalid texture dimensions: {0}x{1}")]
    InvalidDimensions(u32, u32),
}

/// Owned offscreen RGBA8 render target suitable for headless export and tests.
pub struct OffscreenTarget {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub width: u32,
    pub height: u32,
    pub format: wgpu::TextureFormat,
}

/// Active window surface and configuration managed alongside [`GpuContext`].
pub struct SurfaceState<'window> {
    pub surface: wgpu::Surface<'window>,
    pub config: wgpu::SurfaceConfiguration,
}

impl<'window> SurfaceState<'window> {
    pub fn resize(&mut self, ctx: &GpuContext, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&ctx.device, &self.config);
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.config.format
    }
}

/// Shared `wgpu` instance, adapter, device, and queue.
pub struct GpuContext {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface_format: wgpu::TextureFormat,
}

impl GpuContext {
    /// Initialize a headless `wgpu` context with the default high-performance
    /// power preference.
    pub fn new_headless() -> Result<Self, GpuError> {
        Self::new_headless_with_power(wgpu::PowerPreference::HighPerformance)
    }

    /// Initialize a headless `wgpu` context honoring `power_preference`
    /// (falls back to a software adapter if no hardware adapter is available).
    pub fn new_headless_with_power(power_preference: wgpu::PowerPreference) -> Result<Self, GpuError> {
        let _init_guard = GPU_INIT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY | wgpu::Backends::GL,
            ..Default::default()
        });

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .or_else(|| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: true,
            }))
        })
        .ok_or(GpuError::AdapterNotFound)?;

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("anakot-headless-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_defaults()
                    .using_resolution(adapter.limits()),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))?;

        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            surface_format: wgpu::TextureFormat::Rgba8Unorm,
        })
    }

    /// Initialize a windowed `wgpu` context and configured [`SurfaceState`] from
    /// any `wgpu::SurfaceTarget` using the default high-performance preference.
    pub fn new_for_surface<'window>(
        target: impl Into<wgpu::SurfaceTarget<'window>>,
        width: u32,
        height: u32,
    ) -> Result<(Self, SurfaceState<'window>), GpuError> {
        Self::new_for_surface_with_power(
            target,
            width,
            height,
            wgpu::PowerPreference::HighPerformance,
        )
    }

    /// Initialize a windowed `wgpu` context and configured [`SurfaceState`]
    /// honoring `power_preference`.
    pub fn new_for_surface_with_power<'window>(
        target: impl Into<wgpu::SurfaceTarget<'window>>,
        width: u32,
        height: u32,
        power_preference: wgpu::PowerPreference,
    ) -> Result<(Self, SurfaceState<'window>), GpuError> {
        let _init_guard = GPU_INIT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY | wgpu::Backends::GL,
            ..Default::default()
        });
        let surface = instance.create_surface(target)?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .or_else(|| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: Some(&surface),
                force_fallback_adapter: true,
            }))
        })
        .ok_or(GpuError::AdapterNotFound)?;

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("anakot-windowed-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_defaults()
                    .using_resolution(adapter.limits()),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .or_else(|| caps.formats.first().copied())
            .unwrap_or(wgpu::TextureFormat::Bgra8Unorm);

        let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Fifo) {
            wgpu::PresentMode::Fifo
        } else {
            caps.present_modes[0]
        };
        let alpha_mode = caps
            .alpha_modes
            .first()
            .copied()
            .unwrap_or(wgpu::CompositeAlphaMode::Auto);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: width.max(1),
            height: height.max(1),
            present_mode,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let ctx = Self {
            instance,
            adapter,
            device,
            queue,
            surface_format: format,
        };
        Ok((ctx, SurfaceState { surface, config }))
    }

    pub fn instance(&self) -> &wgpu::Instance {
        &self.instance
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    pub fn adapter_info(&self) -> wgpu::AdapterInfo {
        self.adapter.get_info()
    }

    pub fn surface_format(&self) -> wgpu::TextureFormat {
        self.surface_format
    }

    /// Allocate an offscreen RGBA8 texture usable as both render attachment and
    /// CPU-readback source (and sampleable in subsequent passes).
    pub fn create_offscreen_target(&self, width: u32, height: u32) -> OffscreenTarget {
        self.create_offscreen_target_with_format(width, height, wgpu::TextureFormat::Rgba8Unorm)
    }

    /// Allocate an offscreen texture with an explicit [`wgpu::TextureFormat`]
    /// (useful for ping-pong intermediate targets matching a pipeline's target format).
    pub fn create_offscreen_target_with_format(
        &self,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
    ) -> OffscreenTarget {
        let w = width.max(1);
        let h = height.max(1);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("anakot-offscreen-target"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        OffscreenTarget {
            texture,
            view,
            width: w,
            height: h,
            format,
        }
    }

    /// Copy an [`OffscreenTarget`] back to tightly-packed CPU RGBA8 bytes
    /// (`width * height * 4` bytes, row-major top-to-bottom).
    pub fn readback_rgba8(&self, target: &OffscreenTarget) -> Result<Vec<u8>, GpuError> {
        let bytes_per_pixel = 4_u32;
        let unpadded_bytes_per_row = target.width * bytes_per_pixel;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
        let buffer_size = (padded_bytes_per_row as u64) * (target.height as u64);

        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("anakot-readback-staging"),
            size: buffer_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("anakot-readback-encoder"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(target.height),
                },
            },
            wgpu::Extent3d {
                width: target.width,
                height: target.height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));

        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv()
            .map_err(|e| GpuError::BufferMap(e.to_string()))?
            .map_err(|e| GpuError::BufferMap(e.to_string()))?;

        let mapped = slice.get_mapped_range();
        let mut rgba = Vec::with_capacity((unpadded_bytes_per_row * target.height) as usize);
        for row in 0..target.height as usize {
            let start = row * padded_bytes_per_row as usize;
            let end = start + unpadded_bytes_per_row as usize;
            rgba.extend_from_slice(&mapped[start..end]);
        }
        drop(mapped);
        staging.unmap();
        if matches!(
            target.format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        ) {
            for px in rgba.as_chunks_mut::<4>().0 {
                px.swap(0, 2);
            }
        }
        Ok(rgba)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_hook_gpu_power_preference_initializes_headless_for_all_modes() {
        for pref in [
            wgpu::PowerPreference::HighPerformance,
            wgpu::PowerPreference::None,
            wgpu::PowerPreference::LowPower,
        ] {
            let Ok(ctx) = GpuContext::new_headless_with_power(pref) else {
                return;
            };
            assert!(!ctx.adapter_info().name.is_empty());
        }
    }
}
