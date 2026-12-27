//! Pure-Rust `wgpu` rendering engine powered by Khronos Slang shaders compiled
//! to WGSL at build time via `anakot-slang-build`.
//!
//! Public surfaces for `anakot-ui`, `anakot-editor`, and `anakot-export`:
//! - [`GpuContext`]: windowed surface or headless offscreen `wgpu` context + RGBA8 readback.
//! - [`UiBatchRenderer`]: instanced SDF rounded rects, borders, shadows, gradients, lines,
//!   circles, and textured glyph-atlas quads (`shaders/ui_sdf.slang`).
//! - [`StageCompositor`]: multi-layer [`anakot_core::MotionScene`] & media frame compositor
//!   with intro/outro transitions (`shaders/compositor.slang`).
//! - [`WaveformRenderer`]: GPU timeline audio waveforms and right-edge stereo dB meter
//!   (`shaders/waveform.slang`).

pub mod compositor;
pub mod context;
pub mod ui_batch;
pub mod waveform;

pub use compositor::{ActiveTransition, StageCompositor};
pub use context::{GpuContext, GpuError, OffscreenTarget, SurfaceState};
pub use ui_batch::{UiBatchRenderer, UiRect};
pub use waveform::{StereoMeterDraw, WaveformDraw, WaveformRenderer};

/// Compiled WGSL source produced from `shaders/ui_sdf.slang` by `slangc`.
pub const UI_SDF_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/ui_sdf.wgsl"));
/// Compiled WGSL source produced from `shaders/compositor.slang` by `slangc`.
pub const COMPOSITOR_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/compositor.wgsl"));
/// Compiled WGSL source produced from `shaders/waveform.slang` by `slangc`.
pub const WAVEFORM_WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/waveform.wgsl"));

#[cfg(test)]
mod tests {
    use super::*;
    use anakot_core::{create_demo_project, TransitionKind, TransitionPlacement};

    #[test]
    fn compiled_slang_wgsl_sources_contain_vertex_and_fragment_entrypoints() {
        for (name, wgsl) in [
            ("ui_sdf", UI_SDF_WGSL),
            ("compositor", COMPOSITOR_WGSL),
            ("waveform", WAVEFORM_WGSL),
        ] {
            assert!(wgsl.contains("@vertex"), "{name} missing @vertex");
            assert!(wgsl.contains("@fragment"), "{name} missing @fragment");
            assert!(wgsl.contains("vs_main"), "{name} missing vs_main");
            assert!(wgsl.contains("fs_main"), "{name} missing fs_main");
        }
    }

    #[test]
    fn headless_wgpu_pipelines_and_offscreen_motion_scene_render_succeed() {
        let Ok(ctx) = GpuContext::new_headless() else {
            // Gracefully skip GPU execution only if a sandbox has zero Vulkan/software adapter.
            return;
        };

        let mut ui = UiBatchRenderer::new(&ctx, ctx.surface_format());
        let mut comp = StageCompositor::new(&ctx, ctx.surface_format());
        let mut wf = WaveformRenderer::new(&ctx, ctx.surface_format());

        // Render a MotionScene offscreen and verify non-black RGBA8 pixels are produced.
        let demo = create_demo_project();
        let scene = demo.motion_scenes.values().next().unwrap();
        let pixels = comp
            .render_scene_to_rgba8(
                &ctx,
                scene,
                1.0,
                320,
                180,
                Some(ActiveTransition {
                    kind: TransitionKind::Fade,
                    placement: TransitionPlacement::Intro,
                    progress: 0.85,
                }),
            )
            .expect("headless offscreen MotionScene render should succeed");
        assert_eq!(pixels.len(), 320 * 180 * 4);
        let non_zero = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] > 0 || px[1] > 0 || px[2] > 0)
            .count();
        assert!(non_zero > 1000, "expected rendered scene pixels, got {non_zero}");

        // Exercise UiBatchRenderer + WaveformRenderer into an offscreen target.
        let target = ctx.create_offscreen_target(320, 180);
        let mut encoder = ctx
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("headless-test-encoder"),
            });

        ui.begin_frame(320.0, 180.0, 1.0, 0.0);
        ui.push_rounded_rect(
            UiRect::new(16.0, 16.0, 120.0, 40.0),
            [0.21, 0.52, 0.89, 1.0],
            9.0,
            [1.0, 1.0, 1.0, 0.25],
            1.5,
        );
        ui.push_line([10.0, 80.0], [300.0, 80.0], 2.0, [0.95, 0.95, 0.96, 1.0]);
        ui.push_circle(260.0, 36.0, 12.0, [0.18, 0.60, 0.36, 1.0], [0.0; 4], 0.0);
        ui.render(&ctx, &mut encoder, &target.view, Some(wgpu::Color::BLACK));

        wf.begin_frame(320.0, 180.0, 1.0, 0.0);
        wf.push_waveform(&WaveformDraw {
            rect: UiRect::new(16.0, 100.0, 240.0, 56.0),
            clip_rect: None,
            peaks: &[0.2, 0.8, 0.5, 0.95, 0.4, 0.7],
            color_low: [0.18, 0.60, 0.36, 1.0],
            color_high: [0.43, 0.91, 0.61, 1.0],
        });
        wf.push_stereo_meter(&StereoMeterDraw {
            rect: UiRect::new(280.0, 16.0, 24.0, 148.0),
            clip_rect: None,
            left_norm: 0.75,
            right_norm: 0.68,
            left_peak_norm: 0.88,
            right_peak_norm: 0.82,
        });
        wf.render(&ctx, &mut encoder, &target.view);

        ctx.queue().submit(Some(encoder.finish()));
        let ui_pixels = ctx.readback_rgba8(&target).unwrap();
        assert_eq!(ui_pixels.len(), 320 * 180 * 4);
        assert!(ui_pixels.iter().any(|&b| b > 20));
    }
}
