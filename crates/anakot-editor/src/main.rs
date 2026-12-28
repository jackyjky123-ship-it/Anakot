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
mod ui_updater;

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
    demo_update_modal: bool,
    demo_modifiers: bool,
}

/// Detect `--tts-cli` anywhere in CLI arguments and return the sub-arguments
/// forwarded to [`anakot_tts::cli::run_from_args`]. Intercepted BEFORE `winit`
/// or `wgpu` initialization so headless AI agents can invoke zero-leak TTS
/// without `DISPLAY` or `WAYLAND_DISPLAY`.
pub fn try_extract_tts_cli_args(raw_args: &[String]) -> Option<Vec<String>> {
    let idx = raw_args.iter().position(|a| a == "--tts-cli")?;
    let mut forwarded = Vec::with_capacity(raw_args.len().saturating_sub(1));
    forwarded.extend_from_slice(&raw_args[..idx]);
    forwarded.extend_from_slice(&raw_args[idx + 1..]);
    Some(forwarded)
}

fn parse_args(raw_args: &[String]) -> CliArgs {
    let mut args = raw_args.iter();
    let mut cli = CliArgs {
        project: None,
        snapshot: None,
        width: 1440,
        height: 900,
        demo_ai_streaming: false,
        demo_update_modal: false,
        demo_modifiers: false,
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
            "--demo-update-modal" => {
                cli.demo_update_modal = true;
            }
            "--demo-modifiers" => {
                cli.demo_modifiers = true;
            }
            "--help" | "-h" => {
                println!(
                    "Anakot Studio — Pure-Rust wgpu + Slang NLE & Real-Time AI Co-Editor\n\
                     \n\
                     USAGE:\n\
                       anakot [--project <dir>] [--width 1440] [--height 900]\n\
                       anakot --snapshot <out.png> [--width 1440] [--height 900] [--demo-ai-streaming] [--demo-update-modal] [--demo-modifiers]\n\
                       anakot --tts-cli [--status | --project-root <dir> --text <string> ...]\n"
                );
                std::process::exit(0);
            }
            _ => {}
        }
    }
    cli
}

fn main() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();

    // [HIGH-1] Intercept `--tts-cli` BEFORE winit/wgpu initialization for headless AI runs.
    if let Some(tts_args) = try_extract_tts_cli_args(&raw_args) {
        let code = anakot_tts::cli::run_from_args(&tts_args);
        std::process::exit(code);
    }

    let cli = parse_args(&raw_args);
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

    if cli.demo_modifiers {
        state.seed_demo_modifiers();
    }

    if cli.demo_update_modal {
        state.updater.seed_demo_update_modal();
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

    #[test]
    fn review2_critical1_bgra8_swapchain_with_rgba8_stage_target_renders_cleanly() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        // Simulate a real Vulkan/X11/macOS BGRA8 swapchain texture while StageCompositor
        // renders into its Rgba8Unorm offscreen stage_target.
        let bgra_tex = ctx.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("bgra8-swapchain-sim"),
            size: wgpu::Extent3d {
                width: 1280,
                height: 720,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let bgra_view = bgra_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let mut renderer = StudioRenderer::new(&ctx, wgpu::TextureFormat::Bgra8Unorm);
        let mut state = EditorState::new_demo(false);
        let mut input = InputState::new();

        renderer.render_frame(&ctx, &bgra_view, &mut state, &mut input, 1280.0, 720.0, 1.0);
        ctx.device().poll(wgpu::Maintain::Wait);
    }

    #[test]
    fn review2_high1_tts_cli_flag_extracted_and_executes_headlessly() {
        let raw = vec!["--tts-cli".to_string(), "--status".to_string()];
        let extracted = try_extract_tts_cli_args(&raw).expect("expected --tts-cli match");
        assert_eq!(extracted, vec!["--status".to_string()]);
        let outcome = anakot_tts::cli::execute_from_args(&extracted);
        assert_eq!(outcome.exit_code, 0);
        assert!(outcome.output.contains("\"ok\":true"));

        assert!(try_extract_tts_cli_args(&["--width".to_string(), "1280".to_string()]).is_none());
    }

    #[test]
    fn review2_high3_modal_and_dropdown_intercept_clicks_without_clickthrough() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);
        let mut input = InputState::new();

        // Warm-up layout frame to get exact coordinates.
        let layout =
            renderer.render_frame(&ctx, &target.view, &mut state, &mut input, 1440.0, 900.0, 1.0);

        // 1. Export modal intercepts click on top of play/pause button (underlying button must NOT toggle!).
        state.show_export_modal = true;
        let play_r = renderer.hits.rect_of("transport:play_pause").unwrap();
        let mut click_behind = InputState::new();
        click_behind.mouse_pos = [play_r.x + 8.0, play_r.y + 8.0];
        click_behind.on_left_press();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut click_behind,
            1440.0,
            900.0,
            1.0,
        );
        assert!(!state.is_playing, "modal backdrop click must not trigger transport play");
        assert!(!state.show_export_modal, "clicking modal backdrop closes modal");

        // 2. FPS dropdown click selects 60 fps WITHOUT focusing Canvas Width underneath.
        state.show_fps_dropdown = true;
        let insp_r = layout.inspector.unwrap();
        let fps_btn = ui_inspector::fps_dropdown_trigger_rect(insp_r);
        let mut click_60 = InputState::new();
        // Option index 2 ("60 fps") is at menu_y + 4 + 2 * 28 + 10
        click_60.mouse_pos = [fps_btn.x + 20.0, fps_btn.y + fps_btn.h + 4.0 + 4.0 + 56.0 + 10.0];
        click_60.on_left_press();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut click_60,
            1440.0,
            900.0,
            1.0,
        );
        assert!((state.manifest.fps - 60.0).abs() < 0.1);
        assert!(!state.show_fps_dropdown);
        assert!(
            click_60.focused_field.is_none(),
            "FPS dropdown option click must not click through to Canvas Width input"
        );

        // 3. Clicking outside an open dropdown dismisses it cleanly.
        state.chat.show_provider_menu = true;
        let mut outside = InputState::new();
        outside.mouse_pos = [20.0, 20.0];
        outside.on_left_press();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut outside,
            1440.0,
            900.0,
            1.0,
        );
        assert!(!state.chat.show_provider_menu);
    }

    #[test]
    fn review2_medium1_escape_cancels_header_rename_and_blur_commits_inspector() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);
        let orig_name = state.manifest.name.clone();

        // Escape while editing header title must cancel and restore original title.
        state.editing_header_title = true;
        state.header_title_edit.set_text("Temporary Typo");
        let mut esc_input = InputState::new();
        esc_input.focus("header:title_input");
        esc_input.keys_pressed.push(anakot_ui::KeyAction::Escape);
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut esc_input,
            1440.0,
            900.0,
            1.0,
        );
        assert!(!state.editing_header_title);
        assert_eq!(state.manifest.name, orig_name);

        // Blurring Inspector Canvas Width commits the typed width cleanly.
        state.width_edit.set_text("1280");
        state.prev_focused_field = Some("inspector:canvas_w".to_string());
        let mut blur_input = InputState::new();
        blur_input.blur();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut blur_input,
            1440.0,
            900.0,
            1.0,
        );
        assert_eq!(state.manifest.width, 1280);
    }

    #[test]
    fn review2_medium2_drag_blocks_cross_kind_corruption_and_preserves_multiclip_tracks() {
        use anakot_core::TrackKind;
        use anakot_gpu::UiRect;

        let tracks = vec![
            ("v2".to_string(), TrackKind::Video, UiRect::new(0.0, 0.0, 500.0, 42.0)),
            ("v1".to_string(), TrackKind::Video, UiRect::new(0.0, 46.0, 500.0, 42.0)),
            ("a1".to_string(), TrackKind::Audio, UiRect::new(0.0, 92.0, 500.0, 42.0)),
        ];

        // Single video clip dragged over another Video track succeeds.
        assert_eq!(
            ui_timeline::resolve_drag_target_track(&tracks, 60.0, 1, TrackKind::Video).as_deref(),
            Some("v1")
        );
        // Single video clip dragged over Audio track is blocked (returns None).
        assert_eq!(
            ui_timeline::resolve_drag_target_track(&tracks, 110.0, 1, TrackKind::Video),
            None
        );
        // Multi-clip group drag preserves each clip's source track (returns None).
        assert_eq!(
            ui_timeline::resolve_drag_target_track(&tracks, 60.0, 2, TrackKind::Video),
            None
        );
    }

    #[test]
    fn review2_medium3_real_project_media_bin_welcome_chips_selected_object_and_unique_tracks() {
        use anakot_core::TrackKind;
        use std::collections::HashSet;

        let tmp = tempfile::tempdir().unwrap();
        anakot_project::create_project(tmp.path(), "Real Clean Project").unwrap();
        let mut state = EditorState::open_folder(tmp.path(), false).unwrap();

        // Real empty project has ZERO hardcoded demo media bin items or demo scene chips!
        assert!(state.media_bin.is_empty());
        if let Some(chat::ChatEntry::Assistant { landed_scenes, .. }) = state.chat.messages.first()
        {
            assert!(landed_scenes.is_empty());
        } else {
            panic!("expected welcome assistant message");
        }

        // Globally unique track IDs even after removing a track and calling add_track.
        state.manifest.tracks.retain(|t| t.id != "track-v1");
        state.add_track(TrackKind::Video);
        state.add_track(TrackKind::Video);
        let ids: HashSet<&str> = state.manifest.tracks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids.len(), state.manifest.tracks.len());

        // SelectedObjectRef populated from selected clip IDs.
        let demo = EditorState::new_demo(false);
        let obj = chat::build_selected_object(&demo.manifest, &["clip-scene-1".to_string()])
            .expect("expected SelectedObjectRef");
        assert_eq!(obj.clip_id, "clip-scene-1");
        assert_eq!(obj.track_name.as_deref(), Some("V2"));
        assert_eq!(
            obj.motion_module.as_deref(),
            Some("motion/scene-1-hook.motion.json")
        );
    }

    #[test]
    fn phase5_update_modal_states_and_clickthrough_guard() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);
        let mut input = InputState::new();

        // Warm-up to get underlying transport play button coordinates.
        renderer.render_frame(&ctx, &target.view, &mut state, &mut input, 1440.0, 900.0, 1.0);
        let play_r = renderer.hits.rect_of("transport:play_pause").unwrap();

        // Open demo Update Available modal.
        state.updater.seed_demo_update_modal();
        let mut idle_in = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut idle_in, 1440.0, 900.0, 1.0);
        for key in [
            "modal:update_backdrop",
            "modal:update_card",
            "modal:update_now",
            "modal:update_later",
            "modal:update_skip",
        ] {
            assert!(
                renderer.hits.rect_of(key).is_some(),
                "missing update modal target `{key}`"
            );
        }

        // Click on the backdrop right above transport play button -> must NOT toggle playback!
        let mut click_backdrop = InputState::new();
        click_backdrop.mouse_pos = [play_r.x + 8.0, play_r.y + 8.0];
        click_backdrop.on_left_press();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut click_backdrop,
            1440.0,
            900.0,
            1.0,
        );
        assert!(!state.is_playing, "update modal backdrop click must not click through");
        assert!(!state.updater.modal_open, "backdrop click dismisses Available modal");
        assert!(
            state.updater.available_badge.is_some(),
            "dismissed update keeps header badge"
        );

        // Next frame renders header `Update v0.2.0` pill; clicking it re-opens modal.
        let mut frame2 = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut frame2, 1440.0, 900.0, 1.0);
        let badge_r = renderer
            .hits
            .rect_of("header:update_badge")
            .expect("expected header:update_badge after Later dismiss");
        let mut click_badge = InputState::new();
        click_badge.mouse_pos = [badge_r.x + 12.0, badge_r.y + 10.0];
        click_badge.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_badge, 1440.0, 900.0, 1.0);
        assert!(state.updater.modal_open, "clicking header update badge re-opens modal");

        // Render Downloading, Verifying, ReadyToRestart, and Error states cleanly.
        let rel = state.updater.available_badge.clone().unwrap();
        for phase in [
            ui_updater::UpdaterUiPhase::Downloading {
                release: rel.clone(),
                downloaded_bytes: 12_500_000,
                total_bytes: 23_174_912,
            },
            ui_updater::UpdaterUiPhase::Verifying {
                release: rel.clone(),
            },
            ui_updater::UpdaterUiPhase::ReadyToRestart {
                exe_path: PathBuf::from("/tmp/anakot"),
                version: "0.2.0".into(),
            },
            ui_updater::UpdaterUiPhase::Error {
                message: "SHA-256 mismatch".into(),
                retry_release: Some(rel),
            },
        ] {
            state.updater.phase = phase;
            state.updater.modal_open = true;
            let mut inp = InputState::new();
            renderer.render_frame(&ctx, &target.view, &mut state, &mut inp, 1440.0, 900.0, 1.0);
        }
    }

    #[test]
    fn phase6_inspector_modifier_stack_keyframes_and_scroll() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);
        state.seed_demo_modifiers();
        let mut input = InputState::new();

        // Pass 1 computes content height & registers inspector targets.
        let layout =
            renderer.render_frame(&ctx, &target.view, &mut state, &mut input, 1440.0, 900.0, 1.0);
        let insp_r = layout.inspector.unwrap();
        assert!(
            state.inspector_content_h > insp_r.h,
            "stacked modifiers should exceed viewport to exercise smooth scrolling"
        );
        for key in [
            "inspector:kf:transform.opacity",
            "inspector:blend_mode_btn",
            "inspector:intro_preset",
            "inspector:trans_linked",
        ] {
            assert!(
                renderer.hits.rect_of(key).is_some(),
                "missing inspector hit target `{key}`"
            );
        }

        // Toggle keyframe diamond on transform.opacity -> adds keyframe at playhead!
        let kf_r = renderer.hits.rect_of("inspector:kf:transform.opacity").unwrap();
        let local_t = (state.playhead_sec - state.primary_selected_clip().unwrap().timeline_start)
            .clamp(0.0, state.primary_selected_clip().unwrap().duration);
        assert!(!anakot_core::has_keyframe_at(
            state.primary_selected_clip().unwrap(),
            "transform.opacity",
            local_t
        ));
        let mut click_kf = InputState::new();
        click_kf.mouse_pos = [kf_r.x + 8.0, kf_r.y + 8.0];
        click_kf.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_kf, 1440.0, 900.0, 1.0);
        assert!(anakot_core::has_keyframe_at(
            state.primary_selected_clip().unwrap(),
            "transform.opacity",
            local_t
        ));

        // Mouse wheel scroll inside inspector smoothly advances inspector_scroll_y.
        let mut wheel_in = InputState::new();
        wheel_in.mouse_pos = [insp_r.x + 60.0, insp_r.y + 180.0];
        wheel_in.wheel_delta = [0.0, -6.0];
        renderer.render_frame(&ctx, &target.view, &mut state, &mut wheel_in, 1440.0, 900.0, 1.0);
        assert!(
            state.inspector_scroll_y > 100.0,
            "expected smooth inspector wheel scroll, got {}",
            state.inspector_scroll_y
        );

        // Open + Add Modifier popover and add Pixelate modifier via click.
        state.show_add_modifier_menu = true;
        state.add_modifier_is_audio = false;
        state.modifier_search_edit.set_text("pixelate");
        let mut pop_in = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut pop_in, 1440.0, 900.0, 1.0);
        let pix_r = renderer
            .hits
            .rect_of("popover:add_mod_item:pixelate")
            .expect("expected filtered pixelate modifier item");
        let count_before = state.primary_selected_clip().unwrap().visual_modifiers.len();
        let mut click_pix = InputState::new();
        click_pix.mouse_pos = [pix_r.x + 20.0, pix_r.y + 12.0];
        click_pix.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_pix, 1440.0, 900.0, 1.0);
        assert_eq!(
            state.primary_selected_clip().unwrap().visual_modifiers.len(),
            count_before + 1
        );
        assert!(!state.show_add_modifier_menu);

        // Copy & Ctrl+Shift+V Replace clip properties onto clip-scene-2.
        state.copy_selected_modifiers();
        state.select_single_clip(Some("clip-scene-2".into()));
        state.replace_selected_clip_properties();
        assert_eq!(
            state.primary_selected_clip().unwrap().visual_modifiers.len(),
            count_before + 1
        );

        // Exercise Idle Performance tab and Track Selection inspector view cleanly.
        state.select_single_clip(None);
        state.idle_tab = state::InspectorIdleTab::Performance;
        let mut perf_in = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut perf_in, 1440.0, 900.0, 1.0);
        assert!(state.last_draw_primitives > 20);

        state.select_track(Some("track-v2".into()));
        let mut tr_in = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut tr_in, 1440.0, 900.0, 1.0);
        assert!(renderer.hits.rect_of("inspector:track_solo").is_some());
    }

    #[test]
    fn phase6_hidpi_scale_factor_and_compact_960x600_zero_overlap() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };

        // 1. HiDPI 2.0x scale factor deferred reset runs cleanly inside begin_frame().
        let hi_target = ctx.create_offscreen_target(1920, 1200);
        let mut renderer = StudioRenderer::new(&ctx, hi_target.format);
        let mut state = EditorState::new_demo(false);
        state.seed_demo_modifiers();
        let mut input = InputState::new();
        renderer.render_frame(&ctx, &hi_target.view, &mut state, &mut input, 960.0, 600.0, 2.0);
        assert!((renderer.text.scale_factor() - 2.0).abs() < 0.01);
        assert!(!renderer.text.needs_reset_next_frame());

        // 2. Compact 960x600 with header update badge & modal -> zero overlap!
        let compact_target = ctx.create_offscreen_target(960, 600);
        let mut renderer_c = StudioRenderer::new(&ctx, compact_target.format);
        let mut state_c = EditorState::new_demo(false);
        state_c.updater.seed_demo_update_modal();
        state_c.updater.dismiss_later();
        let mut input_c = InputState::new();
        renderer_c.render_frame(
            &ctx,
            &compact_target.view,
            &mut state_c,
            &mut input_c,
            960.0,
            600.0,
            1.0,
        );

        let title_r = renderer_c.hits.rect_of("header:title").unwrap();
        let ai_status_r = renderer_c.hits.rect_of("header:ai_status").unwrap();
        assert!(
            title_r.x + title_r.w <= ai_status_r.x + 1.0,
            "header title must not overlap AI status pill at 960x600"
        );
        if let Some(badge_r) = renderer_c.hits.rect_of("header:update_badge") {
            assert!(
                title_r.x + title_r.w <= badge_r.x,
                "header update badge must not overlap project title at 960x600"
            );
        }
    }

    #[test]
    fn phase6_review2_high1_scrolled_off_inspector_buttons_never_leak_clicks() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);
        state.seed_demo_modifiers();
        let mut input = InputState::new();

        // Warm-up at scroll_y = 0: `inspector:add_visual_modifier` sits below `insp_rect` over the Timeline!
        let layout =
            renderer.render_frame(&ctx, &target.view, &mut state, &mut input, 1440.0, 900.0, 1.0);
        let insp_r = layout.inspector.unwrap();
        let add_btn = renderer
            .hits
            .rect_of("inspector:add_visual_modifier")
            .expect("expected add_visual_modifier rect");
        assert!(
            add_btn.y >= insp_r.y + insp_r.h - 2.0,
            "add_visual_modifier should be clipped below insp_rect at scroll_y=0"
        );

        // 1. Clicking at that clipped coordinate over the Timeline must NOT open Add Modifier popover!
        let mut click_timeline = InputState::new();
        click_timeline.mouse_pos = [add_btn.x + 12.0, add_btn.y + 10.0];
        click_timeline.on_left_press();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut click_timeline,
            1440.0,
            900.0,
            1.0,
        );
        assert!(
            !state.show_add_modifier_menu,
            "clicking Timeline below Inspector must never trigger scrolled-off Inspector button"
        );

        // 2. Scroll Inspector down so Reset Transform scrolls behind pinned clip tabs; clicking Source tab
        // must switch tabs cleanly without firing the scrolled-up Reset Transform button!
        state.manifest.clips[0].transform.opacity = 0.42;
        let reset_r0 = renderer.hits.rect_of("inspector:reset_transform").unwrap();
        let tab_r = renderer.hits.rect_of("inspector:clip_tab:1").unwrap();
        state.inspector_scroll_y = (reset_r0.y - tab_r.y).max(0.0);

        let mut click_tab = InputState::new();
        click_tab.mouse_pos = [tab_r.x + tab_r.w * 0.5, tab_r.y + tab_r.h * 0.5];
        click_tab.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_tab, 1440.0, 900.0, 1.0);
        assert_eq!(state.clip_tab, state::InspectorClipTab::Source);
        assert!(
            (state.manifest.clips[0].transform.opacity - 0.42).abs() < 1e-4,
            "clicking pinned Inspector tab must not trigger scrolled-up Reset Transform button"
        );
    }

    #[test]
    fn phase6_review2_high2_add_modifier_popover_scrolls_to_bottom_visual_and_audio_items() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);
        state.select_single_clip(Some("clip-scene-1".into()));

        // 1. Visual modifier popover ("All" = 28 items): bottom item `scanlines_crt` unreachable at scroll 0,
        // reachable after scrolling wheel inside popover without scrolling underlying Inspector!
        state.show_add_modifier_menu = true;
        state.add_modifier_is_audio = false;
        state.add_modifier_scroll_y = 0.0;
        let mut inp = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut inp, 1440.0, 900.0, 1.0);
        let pop_r = renderer
            .hits
            .rect_of("popover:add_modifier")
            .expect("expected popover:add_modifier");
        assert!(
            renderer.hits.rect_of("popover:add_mod_item:scanlines_crt").is_none(),
            "scanlines_crt should be below initial popover fold"
        );

        let insp_scroll_before = state.inspector_scroll_y;
        let mut wheel_in = InputState::new();
        wheel_in.mouse_pos = [pop_r.x + 80.0, pop_r.y + 180.0];
        wheel_in.wheel_delta = [0.0, -28.0];
        renderer.render_frame(&ctx, &target.view, &mut state, &mut wheel_in, 1440.0, 900.0, 1.0);
        assert!(state.add_modifier_scroll_y > 200.0);
        assert!(
            (state.inspector_scroll_y - insp_scroll_before).abs() < 1e-4,
            "scrolling over popover must not scroll Inspector underneath"
        );
        let crt_r = renderer
            .hits
            .rect_of("popover:add_mod_item:scanlines_crt")
            .expect("expected scanlines_crt visible after scrolling popover");

        let mut click_crt = InputState::new();
        click_crt.mouse_pos = [crt_r.x + 12.0, crt_r.y + 8.0];
        click_crt.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_crt, 1440.0, 900.0, 1.0);
        assert!(
            state
                .primary_selected_clip()
                .unwrap()
                .visual_modifiers
                .iter()
                .any(|m| m.effect.catalog_key() == "scanlines_crt"),
            "clicking scrolled-to scanlines_crt must append ScanlinesCrt modifier"
        );

        // 2. Audio modifier popover (13 items): scroll down and click bottom `loudness_normalize`.
        let audio_id = state
            .manifest
            .clips
            .iter()
            .find(|c| c.kind == anakot_core::TrackKind::Audio)
            .unwrap()
            .id
            .clone();
        state.select_single_clip(Some(audio_id));
        state.show_add_modifier_menu = true;
        state.add_modifier_is_audio = true;
        state.add_modifier_scroll_y = 0.0;
        let mut inp_a = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut inp_a, 1440.0, 900.0, 1.0);
        let pop_a = renderer.hits.rect_of("popover:add_modifier").unwrap();

        let mut wheel_a = InputState::new();
        wheel_a.mouse_pos = [pop_a.x + 80.0, pop_a.y + 180.0];
        wheel_a.wheel_delta = [0.0, -20.0];
        renderer.render_frame(&ctx, &target.view, &mut state, &mut wheel_a, 1440.0, 900.0, 1.0);
        let lufs_r = renderer
            .hits
            .rect_of("popover:add_mod_item:loudness_normalize")
            .expect("expected loudness_normalize visible after scrolling audio popover");

        let mut click_lufs = InputState::new();
        click_lufs.mouse_pos = [lufs_r.x + 12.0, lufs_r.y + 8.0];
        click_lufs.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_lufs, 1440.0, 900.0, 1.0);
        assert!(
            state
                .primary_selected_clip()
                .unwrap()
                .audio_modifiers
                .iter()
                .any(|m| m.effect.catalog_key() == "loudness_normalize"),
            "clicking scrolled-to loudness_normalize must append LoudnessNormalize audio effect"
        );
    }

    #[test]
    fn phase6_review2_high3_keyframed_transform_and_modifier_sliders_upsert_keyframes_on_drag() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);
        state.seed_demo_modifiers();
        state.playhead_sec = 1.0;

        // Warm-up to get Opacity keyframe diamond & slider rects.
        let mut inp = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut inp, 1440.0, 900.0, 1.0);
        let kf_op = renderer.hits.rect_of("inspector:kf:transform.opacity").unwrap();
        let sl_op = renderer.hits.rect_of("inspector:slider:Opacity").unwrap();

        // 1. Enable keyframe on transform.opacity at t1 = 1.0s.
        let mut click_kf = InputState::new();
        click_kf.mouse_pos = [kf_op.x + 8.0, kf_op.y + 8.0];
        click_kf.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_kf, 1440.0, 900.0, 1.0);
        assert!(anakot_core::has_keyframe_at(
            state.primary_selected_clip().unwrap(),
            "transform.opacity",
            1.0
        ));

        // Drag Opacity slider to ~0.25 at t1 = 1.0s and release.
        let mut drag1 = InputState::new();
        drag1.mouse_pos = [sl_op.x + sl_op.w * 0.25, sl_op.y + sl_op.h * 0.5];
        drag1.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut drag1, 1440.0, 900.0, 1.0);
        let mut rel1 = InputState::new();
        rel1.mouse_pos = drag1.mouse_pos;
        rel1.on_left_release();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut rel1, 1440.0, 900.0, 1.0);

        let v1 = anakot_core::evaluate_clip_property_at(
            state.primary_selected_clip().unwrap(),
            "transform.opacity",
            1.0,
        )
        .unwrap();
        assert!((v1 - 0.25).abs() < 0.05, "expected keyframe at t1=1.0 updated to ~0.25, got {v1}");

        // 2. Scrub to t2 = 2.5s and drag Opacity slider to ~0.85 -> auto-inserts 2nd keyframe!
        state.playhead_sec = 2.5;
        let mut drag2 = InputState::new();
        drag2.mouse_pos = [sl_op.x + sl_op.w * 0.85, sl_op.y + sl_op.h * 0.5];
        drag2.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut drag2, 1440.0, 900.0, 1.0);
        let mut rel2 = InputState::new();
        rel2.mouse_pos = drag2.mouse_pos;
        rel2.on_left_release();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut rel2, 1440.0, 900.0, 1.0);

        let clip = state.primary_selected_clip().unwrap();
        let kfs = clip.keyframes.as_ref().unwrap().get("transform.opacity").unwrap();
        assert_eq!(kfs.len(), 2, "expected 2 opacity keyframes after dragging at t1 and t2");
        let eval_t1 = anakot_core::evaluate_clip_property_at(clip, "transform.opacity", 1.0).unwrap();
        let eval_mid = anakot_core::evaluate_clip_property_at(clip, "transform.opacity", 1.75).unwrap();
        let eval_t2 = anakot_core::evaluate_clip_property_at(clip, "transform.opacity", 2.5).unwrap();
        assert!((eval_t1 - 0.25).abs() < 0.05);
        assert!((eval_t2 - 0.85).abs() < 0.05);
        assert!(eval_mid > eval_t1 + 0.15 && eval_mid < eval_t2 - 0.15);

        // 3. Also verify keyframed VisualModifier slider (`exposure` on ColorCorrection).
        let vmod_id = clip.visual_modifiers[0].id.clone();
        let mod_path = format!("modifier.{vmod_id}.exposure");
        state.playhead_sec = 1.0;
        // Scroll down so ColorCorrection exposure slider is visibly inside scroll_view.
        state.inspector_scroll_y = 420.0;
        let mut warm_m = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut warm_m, 1440.0, 900.0, 1.0);
        let kf_exp = renderer
            .hits
            .rect_of(&format!("inspector:kf:{mod_path}"))
            .expect("expected modifier exposure keyframe diamond");
        let sl_exp = renderer
            .hits
            .rect_of(&format!("inspector:mod_sl:{vmod_id}:exposure"))
            .expect("expected modifier exposure slider");

        let mut click_mkf = InputState::new();
        click_mkf.mouse_pos = [kf_exp.x + 7.0, kf_exp.y + 7.0];
        click_mkf.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_mkf, 1440.0, 900.0, 1.0);

        let mut mdrag1 = InputState::new();
        mdrag1.mouse_pos = [sl_exp.x + sl_exp.w * 0.25, sl_exp.y + sl_exp.h * 0.5];
        mdrag1.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut mdrag1, 1440.0, 900.0, 1.0);
        let mut mrel1 = InputState::new();
        mrel1.mouse_pos = mdrag1.mouse_pos;
        mrel1.on_left_release();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut mrel1, 1440.0, 900.0, 1.0);

        state.playhead_sec = 2.5;
        let mut mdrag2 = InputState::new();
        mdrag2.mouse_pos = [sl_exp.x + sl_exp.w * 0.75, sl_exp.y + sl_exp.h * 0.5];
        mdrag2.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut mdrag2, 1440.0, 900.0, 1.0);
        let mut mrel2 = InputState::new();
        mrel2.mouse_pos = mdrag2.mouse_pos;
        mrel2.on_left_release();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut mrel2, 1440.0, 900.0, 1.0);

        let clip2 = state.primary_selected_clip().unwrap();
        let m_t1 = anakot_core::evaluate_clip_property_at(clip2, &mod_path, 1.0).unwrap();
        let m_t2 = anakot_core::evaluate_clip_property_at(clip2, &mod_path, 2.5).unwrap();
        assert!(
            m_t1 < -1.0 && m_t2 > 1.0,
            "expected exposure keyframes at ~-2.0 and ~+2.0, got t1={m_t1}, t2={m_t2}"
        );
    }

    #[test]
    fn phase6_review2_medium1_medium2_and_low1_fixes() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);
        state.seed_demo_modifiers();

        // [MEDIUM-1] Toggling modifier #0 while scrolled down must NOT truncate inspector_content_h or jump scroll.
        let mut warm = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut warm, 1440.0, 900.0, 1.0);
        let full_h = state.inspector_content_h;
        state.inspector_scroll_y = 260.0;
        let mut warm2 = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut warm2, 1440.0, 900.0, 1.0);

        let mod0_id = state.primary_selected_clip().unwrap().visual_modifiers[0]
            .id
            .clone();
        let en0 = renderer
            .hits
            .rect_of(&format!("inspector:vmod_en:{mod0_id}"))
            .expect("expected vmod_en rect");
        let mut click_en = InputState::new();
        click_en.mouse_pos = [en0.x + 9.0, en0.y + 9.0];
        click_en.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_en, 1440.0, 900.0, 1.0);
        assert!(
            !state.primary_selected_clip().unwrap().visual_modifiers[0].enabled,
            "modifier #0 should be disabled after click"
        );
        assert!(
            (state.inspector_content_h - full_h).abs() < 1.0,
            "inspector_content_h must not truncate on modifier action (got {} vs {})",
            state.inspector_content_h,
            full_h
        );
        assert!((state.inspector_scroll_y - 260.0).abs() < 1.0);

        // [MEDIUM-2] Updater startup_check_pending keeps is_busy() true until CheckFinished is drained.
        let tmp = tempfile::tempdir().unwrap();
        let mut cfg = anakot_updater::UpdateConfig::new("0.1.0");
        cfg.state_path = tmp.path().join("updater.json");
        cfg.manifest_url_override = Some("http://127.0.0.1:1/unreachable".into());
        let mut upd = ui_updater::UpdaterUiState::with_config(cfg, true, vec![]);
        assert!(upd.startup_check_pending);
        assert!(upd.is_busy());
        upd.apply_event(anakot_updater::UpdateEvent::CheckFinished {
            manual: false,
            result: Err("offline".into()),
        });
        assert!(!upd.startup_check_pending);

        // [LOW-1a] Update modal top-right X button is hidden/disabled during Verifying & Installing.
        state.updater.seed_demo_update_modal();
        let rel = state.updater.available_badge.clone().unwrap();
        for locked_phase in [
            ui_updater::UpdaterUiPhase::Verifying {
                release: rel.clone(),
            },
            ui_updater::UpdaterUiPhase::Installing {
                release: rel.clone(),
            },
        ] {
            state.updater.phase = locked_phase;
            state.updater.modal_open = true;
            let mut inp_l = InputState::new();
            renderer.render_frame(&ctx, &target.view, &mut state, &mut inp_l, 1440.0, 900.0, 1.0);
            assert!(
                renderer.hits.rect_of("modal:update_close").is_none(),
                "top-right X close button must not be active during Verifying/Installing"
            );
        }
        state.updater.modal_open = false;

        // [LOW-1b] Standalone clip TextStripData renders cleanly even when no MotionScene is active.
        state.motion_scenes.clear();
        state.manifest.clips[0].text = Some(anakot_core::TextStripData {
            text: "Standalone Styled Caption".into(),
            size: 56.0,
            color: "#e0315a".into(),
            align: anakot_core::TextAlign::Left,
            valign: None,
            wrap_width: None,
            outline: Some(anakot_core::TextOutline {
                width: 2.0,
                color: "#0f0f12".into(),
            }),
            shadow: Some(anakot_core::TextShadow {
                dx: 2.0,
                dy: 3.0,
                blur: 6.0,
                color: "#000000".into(),
            }),
            font_family: Some("Monospace".into()),
            bold: Some(true),
            italic: None,
            box_enabled: Some(true),
            box_color: Some("#15151a".into()),
            box_margin: Some(10.0),
        });
        state.playhead_sec = 1.0;
        let mut txt_in = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut txt_in, 1440.0, 900.0, 1.0);
    }
}
