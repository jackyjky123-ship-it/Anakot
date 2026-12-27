//! Anakot Native Studio (`anakot`) — Lightweight pure-Rust GPU NLE & Real-Time
//! AI Co-Editor.
//!
//! Usage:
//!   anakot                                         # Launch live Vulkan/Wayland/X11 studio
//!   anakot --project <dir>                         # Open and live-watch a project folder
//!   anakot --snapshot <out.png> [--width 1440] [--height 900] [--demo-ai-streaming]

mod app;
mod chat;
mod renderer;
mod state;
mod ui_chat;
mod ui_header;
mod ui_inspector;
mod ui_preview;
mod ui_timeline;

use crate::app::AnakotApp;
use crate::renderer::StudioRenderer;
use crate::state::EditorState;
use std::path::PathBuf;

struct CliArgs {
    project: Option<PathBuf>,
    snapshot: Option<PathBuf>,
    width: u32,
    height: u32,
    demo_ai_streaming: bool,
}

fn parse_args() -> CliArgs {
    let mut args = std::env::args().skip(1);
    let mut cli = CliArgs {
        project: None,
        snapshot: None,
        width: 1440,
        height: 900,
        demo_ai_streaming: false,
    };

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--project" => {
                if let Some(p) = args.next() {
                    cli.project = Some(PathBuf::from(p));
                }
            }
            "--snapshot" => {
                if let Some(p) = args.next() {
                    cli.snapshot = Some(PathBuf::from(p));
                }
            }
            "--width" => {
                if let Some(w) = args.next().and_then(|s| s.parse::<u32>().ok()) {
                    cli.width = w.clamp(640, 3840);
                }
            }
            "--height" => {
                if let Some(h) = args.next().and_then(|s| s.parse::<u32>().ok()) {
                    cli.height = h.clamp(420, 2160);
                }
            }
            "--demo-ai-streaming" => {
                cli.demo_ai_streaming = true;
            }
            "--help" | "-h" => {
                println!(
                    "Anakot Studio — Pure-Rust wgpu + Slang NLE & Real-Time AI Co-Editor\n\
                     \n\
                     USAGE:\n\
                       anakot [--project <dir>] [--width 1440] [--height 900]\n\
                       anakot --snapshot <out.png> [--width 1440] [--height 900] [--demo-ai-streaming]\n"
                );
                std::process::exit(0);
            }
            _ => {}
        }
    }
    cli
}

fn main() {
    let cli = parse_args();
    let is_snapshot = cli.snapshot.is_some();

    let mut state = match &cli.project {
        Some(dir) => match EditorState::open_folder(dir, !is_snapshot) {
            Ok(s) => s,
            Err(err) => {
                eprintln!("anakot: failed to open project `{}`: {err}", dir.display());
                std::process::exit(1);
            }
        },
        None => EditorState::new_demo(!is_snapshot),
    };

    if cli.demo_ai_streaming {
        state.chat.seed_demo_streaming_state();
        state.ai_pulse_clips.insert("clip-scene-2".into(), 0.9);
    }

    if let Some(out_path) = cli.snapshot {
        if let Err(err) =
            StudioRenderer::render_snapshot_png(&mut state, cli.width, cli.height, &out_path)
        {
            eprintln!("anakot: snapshot render failed: {err}");
            std::process::exit(1);
        }
        println!(
            "Saved Anakot Studio snapshot ({}x{}) -> {}",
            cli.width,
            cli.height,
            out_path.display()
        );
        return;
    }

    let app = AnakotApp::new(state, cli.width, cli.height);
    if let Err(err) = app.run() {
        eprintln!("anakot: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anakot_gpu::GpuContext;
    use anakot_ui::InputState;

    #[test]
    fn headless_studio_frame_renders_all_five_zones_and_registers_hit_targets() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);
        state.chat.seed_demo_streaming_state();
        let mut input = InputState::new();

        let layout = renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut input,
            1440.0,
            900.0,
            1.0,
        );

        // Verify all 5 zones are present and properly sized
        assert!(layout.inspector.is_some());
        assert!(layout.ai_panel.is_some());
        assert!(layout.timeline.is_some());
        assert!(layout.preview_stage.w > 200.0);

        // Verify key interactive hit targets registered
        for key in [
            "header:toggle_inspector",
            "header:toggle_timeline",
            "header:toggle_ai",
            "preview:follow_ai",
            "transport:play_pause",
            "transport:scrubber",
            "timeline:tool_magnet",
            "timeline:tool_pointer",
            "timeline:tool_cut",
            "timeline:ruler",
            "chat:composer",
            "chat:send",
            "chat:steer:0",
        ] {
            assert!(
                renderer.hits.rect_of(key).is_some(),
                "missing expected interactive hit target `{key}`"
            );
        }

        // Verify non-black rendered RGBA8 pixels across the studio frame
        let pixels = ctx.readback_rgba8(&target).unwrap();
        assert_eq!(pixels.len(), 1440 * 900 * 4);
        let active_px = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] > 30 || px[1] > 30 || px[2] > 30)
            .count();
        assert!(active_px > 50_000, "expected rich studio UI render, got {active_px}");

        // Exercise interactive pointer scrub on timeline ruler -> auto-pauses Follow AI!
        assert!(state.follow_ai);
        let ruler = renderer.hits.rect_of("timeline:ruler").unwrap();
        let mut scrub_input = InputState::new();
        scrub_input.mouse_pos = [ruler.x + 120.0, ruler.y + 12.0];
        scrub_input.on_left_press();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut scrub_input,
            1440.0,
            900.0,
            1.0,
        );
        assert!(!state.follow_ai, "manual ruler scrub must auto-pause Follow AI");
        assert!(state.follow_ai_paused_by_user);
    }

    #[test]
    fn snapshot_png_writes_valid_png_file() {
        if GpuContext::new_headless().is_err() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("studio.png");
        let mut state = EditorState::new_demo(false);
        StudioRenderer::render_snapshot_png(&mut state, 1280, 720, &out).unwrap();
        let bytes = std::fs::read(&out).unwrap();
        assert!(bytes.len() > 2000);
        // PNG magic header
        assert_eq!(&bytes[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
    }
}
