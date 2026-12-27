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

    #[test]
    fn review1_high3_sub_viewport_compositing_external_blit_and_white_alpha_glyphs() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };

        let demo = create_demo_project();
        let scene = demo.motion_scenes.values().next().unwrap();

        // 1. Sub-viewport compositing preserves UI pixels outside the stage rectangle.
        let mut ui = UiBatchRenderer::new(&ctx, ctx.surface_format());
        let mut comp = StageCompositor::new(&ctx, ctx.surface_format());
        let target = ctx.create_offscreen_target(320, 180);
        let mut encoder = ctx
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("sub-viewport-test"),
            });

        // Paint whole window solid bright green via UiBatchRenderer first.
        ui.begin_frame(320.0, 180.0, 1.0, 0.0);
        ui.push_rect(UiRect::new(0.0, 0.0, 320.0, 180.0), [0.0, 1.0, 0.0, 1.0]);
        ui.render(&ctx, &mut encoder, &target.view, Some(wgpu::Color::BLACK));

        // Composite MotionScene strictly inside sub-viewport (80, 40, 160, 90).
        comp.render_scene_in_viewport(
            &ctx,
            &mut encoder,
            &target.view,
            scene,
            1.0,
            None,
            Some(UiRect::new(80.0, 40.0, 160.0, 90.0)),
            true,
        );
        ctx.queue().submit(Some(encoder.finish()));

        let pixels = ctx.readback_rgba8(&target).unwrap();
        let px_at = |x: usize, y: usize| -> [u8; 4] {
            let i = (y * 320 + x) * 4;
            [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
        };
        // Pixel outside sub-viewport (10, 10) must remain green UI chrome!
        let outside = px_at(10, 10);
        assert!(outside[1] > 240 && outside[0] < 10 && outside[2] < 10, "outside={outside:?}");
        // Pixel inside sub-viewport (160, 85) must be rendered MotionScene (not pure green)!
        let inside = px_at(160, 85);
        assert!(inside[1] < 220, "inside sub-viewport should render scene, got {inside:?}");

        // 2. Zero-readback OffscreenTarget blit into UiBatchRenderer works in the same encoder.
        let stage_tex = ctx.create_offscreen_target(160, 90);
        let blit_target = ctx.create_offscreen_target(320, 180);
        let mut enc2 = ctx
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("offscreen-blit-test"),
            });
        comp.render_scene(&ctx, &mut enc2, &stage_tex.view, scene, 1.0, None);
        ui.begin_frame(320.0, 180.0, 1.0, 0.0);
        ui.push_rect(UiRect::new(0.0, 0.0, 320.0, 180.0), [1.0, 0.0, 0.0, 1.0]);
        ui.render(&ctx, &mut enc2, &blit_target.view, Some(wgpu::Color::BLACK));
        ui.draw_offscreen_target(
            &ctx,
            &mut enc2,
            &blit_target.view,
            &stage_tex,
            UiRect::new(80.0, 40.0, 160.0, 90.0),
            6.0,
        );
        ctx.queue().submit(Some(enc2.finish()));
        let blit_px = ctx.readback_rgba8(&blit_target).unwrap();
        let b_at = |x: usize, y: usize| -> [u8; 4] {
            let i = (y * 320 + x) * 4;
            [blit_px[i], blit_px[i + 1], blit_px[i + 2], blit_px[i + 3]]
        };
        assert!(b_at(10, 10)[0] > 240 && b_at(10, 10)[2] < 10);
        assert!(b_at(160, 85)[0] < 200, "blitted stage should overwrite center rect");

        // 3. White+alpha RGBA8 glyph mask ([255, 255, 255, cov]) preserves alpha anti-aliasing.
        // Left half of 2x1 atlas has alpha=0 (transparent background), right half has alpha=255 (glyph ink).
        let atlas_rgba: [u8; 8] = [
            255, 255, 255, 0, // pixel 0: white RGB, 0 coverage -> MUST stay transparent
            255, 255, 255, 255, // pixel 1: white RGB, full coverage -> MUST draw glyph color
        ];
        ui.upload_atlas_rgba8(&ctx, 2, 1, &atlas_rgba);
        let glyph_target = ctx.create_offscreen_target(64, 32);
        let mut enc3 = ctx
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("glyph-alpha-test"),
            });
        ui.begin_frame(64.0, 32.0, 1.0, 0.0);
        // Draw quad sampling ONLY the alpha=0 texel on the left (u in 0.0..0.25)
        // and another quad sampling ONLY the alpha=255 texel on the right (u in 0.75..1.0).
        ui.push_glyph(
            UiRect::new(4.0, 4.0, 20.0, 20.0),
            [0.0, 0.0, 0.25, 1.0],
            [1.0, 1.0, 1.0, 1.0],
        );
        ui.push_glyph(
            UiRect::new(36.0, 4.0, 20.0, 20.0),
            [0.75, 0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0, 1.0],
        );
        ui.render(&ctx, &mut enc3, &glyph_target.view, Some(wgpu::Color::BLACK));
        ctx.queue().submit(Some(enc3.finish()));

        let g_px = ctx.readback_rgba8(&glyph_target).unwrap();
        let g_at = |x: usize, y: usize| -> [u8; 4] {
            let i = (y * 64 + x) * 4;
            [g_px[i], g_px[i + 1], g_px[i + 2], g_px[i + 3]]
        };
        let transparent_side = g_at(12, 12);
        let ink_side = g_at(44, 12);
        assert!(
            transparent_side[0] < 10 && transparent_side[1] < 10 && transparent_side[2] < 10,
            "white+alpha=0 glyph pixel must stay black background, got {transparent_side:?}"
        );
        assert!(
            ink_side[0] > 240 && ink_side[1] > 240 && ink_side[2] > 240,
            "white+alpha=255 glyph pixel must render white ink, got {ink_side:?}"
        );
    }
}
