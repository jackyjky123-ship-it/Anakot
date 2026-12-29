//! Anakot Native Studio (`anakot`) — Lightweight pure-Rust GPU NLE & Real-Time
//! AI Co-Editor.
//!
//! Usage:
//!   anakot                                         # Launch live Vulkan/Wayland/X11 studio
//!   anakot --project <dir>                         # Open and live-watch a project folder
//!   anakot --snapshot <out.png> [--width 1440] [--height 900] [--demo-ai-streaming]

mod app;
mod audio;
mod branding;
mod chat;
mod quick_add;
mod renderer;
mod settings;
mod state;
mod ui_chat;
mod ui_header;
mod ui_inspector;
mod ui_mcp;
mod ui_preview;
mod ui_properties;
mod ui_settings;
mod ui_timeline;
mod ui_updater;
mod ui_welcome;
mod welcome;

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
    demo_media_folders: bool,
    demo_settings: bool,
    demo_mcp: bool,
    demo_shortcuts: bool,
    welcome: bool,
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

/// Detect `--mcp` anywhere in CLI arguments and return the remaining arguments
/// forwarded to [`anakot_mcp::run_stdio_from_args`]. Intercepted BEFORE `winit`
/// or `wgpu` initialization so stdout stays strictly clean for JSON-RPC frames.
pub fn try_extract_mcp_cli_args(raw_args: &[String]) -> Option<Vec<String>> {
    let idx = raw_args.iter().position(|a| a == "--mcp")?;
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
        demo_media_folders: false,
        demo_settings: false,
        demo_mcp: false,
        demo_shortcuts: false,
        welcome: false,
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
            "--demo-media-folders" => {
                cli.demo_media_folders = true;
            }
            "--demo-settings" => {
                cli.demo_settings = true;
            }
            "--demo-mcp" => {
                cli.demo_mcp = true;
            }
            "--demo-shortcuts" => {
                cli.demo_shortcuts = true;
            }
            "--welcome" => {
                cli.welcome = true;
            }
            "--help" | "-h" => {
                println!(
                    "Anakot Studio — Pure-Rust wgpu + Slang NLE & Real-Time AI Co-Editor\n\
                     \n\
                     USAGE:\n\
                       anakot [--project <dir>] [--welcome] [--width 1440] [--height 900]\n\
                       anakot --snapshot <out.png> [--welcome] [--width 1440] [--height 900] [--demo-ai-streaming] [--demo-update-modal] [--demo-modifiers] [--demo-settings] [--demo-mcp] [--demo-shortcuts]\n\
                       anakot --mcp [--project <dir>]\n\
                       anakot --mcp-install <antigravity|claude|codex|opencode|all>\n\
                       anakot --mcp-status\n\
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

    // Intercept MCP CLI subcommands BEFORE winit/wgpu initialization so stdout stays clean.
    if let Some(mcp_args) = try_extract_mcp_cli_args(&raw_args) {
        let code = anakot_mcp::run_stdio_from_args(&mcp_args);
        std::process::exit(code);
    }
    if let Some(idx) = raw_args.iter().position(|a| a == "--mcp-install") {
        let target = raw_args
            .get(idx + 1)
            .map(String::as_str)
            .unwrap_or("all");
        let code = anakot_mcp::run_cli_install(target);
        std::process::exit(code);
    }
    if raw_args.iter().any(|a| a == "--mcp-status") {
        let code = anakot_mcp::run_cli_status();
        std::process::exit(code);
    }

    let cli = parse_args(&raw_args);
    let is_snapshot = cli.snapshot.is_some();

    let mut state = match &cli.project {
        Some(dir) => match EditorState::open_folder(dir, !is_snapshot) {
            Ok(mut s) => {
                if !is_snapshot {
                    s.record_recent_current();
                }
                s
            }
            Err(err) => {
                eprintln!("anakot: failed to open project `{}`: {err}", dir.display());
                std::process::exit(1);
            }
        },
        None => {
            // Interactive launch with no --project opens the Welcome screen; snapshots keep
            // the studio demo default unless --welcome is explicitly passed.
            if cli.welcome || !is_snapshot {
                EditorState::new_welcome(!is_snapshot)
            } else {
                EditorState::new_demo(!is_snapshot)
            }
        }
    };

    if cli.demo_ai_streaming {
        state.chat.seed_demo_streaming_state();
        state.ai_pulse_clips.insert("clip-scene-2".into(), 0.9);
    }

    if cli.demo_modifiers {
        state.seed_demo_modifiers();
    }

    if cli.demo_media_folders {
        state.select_single_clip(None);
        state.idle_tab = state::InspectorIdleTab::MediaBin;
        if let Some(f1) = state.create_media_bin_folder("Motion Scenes") {
            state.move_media_bin_item_to_folder(0, Some(f1));
        }
        if let Some(f2) = state.create_media_bin_folder("Voiceovers & SFX") {
            if state.media_bin.len() > 2 {
                state.move_media_bin_item_to_folder(2, Some(f2));
            }
        }
    }

    if cli.demo_update_modal {
        state.updater.seed_demo_update_modal();
    }

    if cli.demo_settings {
        state.open_settings();
    }

    if cli.demo_mcp {
        state.open_mcp_modal();
    }

    if cli.demo_shortcuts {
        state.open_shortcuts_modal();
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
            "header:brand",
            "header:toggle_inspector",
            "header:toggle_timeline",
            "header:toggle_ai",
            "preview:follow_ai",
            "transport:play_pause",
            "transport:scrubber",
            "timeline:tool_magnet",
            "timeline:tool_pointer",
            "timeline:tool_select_object",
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
            "inspector:stopwatch:transform.opacity",
            "inspector:blend_mode_btn",
            "inspector:intro_preset",
            "inspector:trans_linked",
        ] {
            assert!(
                renderer.hits.rect_of(key).is_some(),
                "missing inspector hit target `{key}`"
            );
        }

        // Toggle Stopwatch on transform.opacity -> adds keyframe at playhead!
        let kf_r = renderer
            .hits
            .rect_of("inspector:stopwatch:transform.opacity")
            .unwrap();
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
        let mut state2 = EditorState::new_demo(false);
        state2.seed_demo_modifiers();
        state2.manifest.clips[0].transform.opacity = 0.42;
        let mut warm2 = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state2, &mut warm2, 1440.0, 900.0, 1.0);
        let reset_r0 = renderer.hits.rect_of("inspector:reset_transform").unwrap();
        let tab_r = renderer.hits.rect_of("inspector:clip_tab:1").unwrap();
        state2.inspector_scroll_y = (reset_r0.y - tab_r.y).max(0.0);

        let mut click_tab = InputState::new();
        click_tab.mouse_pos = [tab_r.x + tab_r.w * 0.5, tab_r.y + tab_r.h * 0.5];
        click_tab.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state2, &mut click_tab, 1440.0, 900.0, 1.0);
        assert_eq!(state2.clip_tab, state::InspectorClipTab::Source);
        assert!(
            (state2.manifest.clips[0].transform.opacity - 0.42).abs() < 1e-4,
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

        // Warm-up to get Opacity stopwatch & slider rects.
        let mut inp = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut inp, 1440.0, 900.0, 1.0);
        let kf_op = renderer
            .hits
            .rect_of("inspector:stopwatch:transform.opacity")
            .unwrap();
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
            .rect_of(&format!("inspector:stopwatch:{mod_path}"))
            .expect("expected modifier exposure stopwatch button");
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
            color: "#cba6f7".into(),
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

    #[test]
    fn phase7a_stopwatch_on_autokey_off_and_prev_next_navigation() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);
        state.select_single_clip(Some("clip-scene-1".into()));
        state.playhead_sec = 1.0;

        // 1. Initially Stopwatch is OFF: `< ◆ >` nav controls are hidden.
        let mut warm = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut warm, 1440.0, 900.0, 1.0);
        let sw_r = renderer
            .hits
            .rect_of("inspector:stopwatch:transform.opacity")
            .expect("expected stopwatch button");
        assert!(renderer.hits.rect_of("inspector:kf_prev:transform.opacity").is_none());
        let sl_r = renderer.hits.rect_of("inspector:slider:Opacity").unwrap();

        // 2. Click Stopwatch OFF -> ON: inserts initial keyframe at t=1.0 and shows `< ◆ >`.
        let mut click_on = InputState::new();
        click_on.mouse_pos = [sw_r.x + 8.0, sw_r.y + 8.0];
        click_on.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_on, 1440.0, 900.0, 1.0);
        assert!(anakot_core::has_keyframe_at(
            state.primary_selected_clip().unwrap(),
            "transform.opacity",
            1.0
        ));

        // Drag slider to 0.20 at t=1.0, then scrub to t=2.5 and drag to 0.80 (auto-key!).
        let mut d1 = InputState::new();
        d1.mouse_pos = [sl_r.x + sl_r.w * 0.20, sl_r.y + sl_r.h * 0.5];
        d1.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut d1, 1440.0, 900.0, 1.0);
        let mut r1 = InputState::new();
        r1.on_left_release();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut r1, 1440.0, 900.0, 1.0);

        state.playhead_sec = 2.5;
        let mut d2 = InputState::new();
        d2.mouse_pos = [sl_r.x + sl_r.w * 0.80, sl_r.y + sl_r.h * 0.5];
        d2.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut d2, 1440.0, 900.0, 1.0);
        let mut r2 = InputState::new();
        r2.on_left_release();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut r2, 1440.0, 900.0, 1.0);

        // 3. Click `<` (`kf_prev`) at t=2.5 -> jumps playhead to t=1.0!
        let prev_r = renderer
            .hits
            .rect_of("inspector:kf_prev:transform.opacity")
            .expect("expected < prev keyframe button");
        let mut click_prev = InputState::new();
        click_prev.mouse_pos = [prev_r.x + 6.0, prev_r.y + 7.0];
        click_prev.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_prev, 1440.0, 900.0, 1.0);
        assert!(
            (state.playhead_sec - 1.0).abs() < 0.02,
            "expected `<` to jump to t=1.0, got {}",
            state.playhead_sec
        );

        // 4. Click `>` (`kf_next`) at t=1.0 -> jumps playhead to t=2.5!
        let next_r = renderer
            .hits
            .rect_of("inspector:kf_next:transform.opacity")
            .expect("expected > next keyframe button");
        let mut click_next = InputState::new();
        click_next.mouse_pos = [next_r.x + 6.0, next_r.y + 7.0];
        click_next.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_next, 1440.0, 900.0, 1.0);
        assert!(
            (state.playhead_sec - 2.5).abs() < 0.02,
            "expected `>` to jump to t=2.5, got {}",
            state.playhead_sec
        );

        // 5. Scrub to midpoint 1.75s (~0.50 opacity), click Stopwatch ON -> OFF:
        // removes all keyframes while preserving the evaluated ~0.50 value as static opacity!
        state.playhead_sec = 1.75;
        let mut click_off = InputState::new();
        click_off.mouse_pos = [sw_r.x + 8.0, sw_r.y + 8.0];
        click_off.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_off, 1440.0, 900.0, 1.0);
        let clip = state.primary_selected_clip().unwrap();
        assert!(
            clip.keyframes
                .as_ref()
                .and_then(|m| m.get("transform.opacity"))
                .is_none(),
            "turning Stopwatch OFF must clear keyframes"
        );
        assert!(
            (clip.transform.opacity - 0.50).abs() < 0.08,
            "turning Stopwatch OFF must preserve evaluated value as static base, got {}",
            clip.transform.opacity
        );
    }

    #[test]
    fn phase7a_media_bin_folder_crud_navigation_and_move() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);
        state.idle_tab = state::InspectorIdleTab::MediaBin;

        // 1. Create folder via `+ Folder` button & inline confirm.
        let mut inp = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut inp, 1440.0, 900.0, 1.0);
        let add_f = renderer
            .hits
            .rect_of("inspector:media_add_folder")
            .expect("expected + Folder button");
        let mut click_add = InputState::new();
        click_add.mouse_pos = [add_f.x + 12.0, add_f.y + 12.0];
        click_add.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_add, 1440.0, 900.0, 1.0);
        assert!(state.creating_media_folder);

        state.new_folder_name_edit.set_text("B-Roll");
        let confirm_r = renderer
            .hits
            .rect_of("inspector:new_folder_confirm")
            .expect("expected new folder Add button");
        let mut click_ok = InputState::new();
        click_ok.mouse_pos = [confirm_r.x + 12.0, confirm_r.y + 12.0];
        click_ok.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_ok, 1440.0, 900.0, 1.0);
        assert_eq!(state.media_folders.len(), 1);
        let fid = state.media_folders[0].id.clone();
        assert_eq!(state.media_folders[0].name, "B-Roll");

        // 2. Move item 0 into "B-Roll" via state & navigate into folder via click.
        assert!(state.move_media_bin_item_to_folder(0, Some(fid.clone())));
        assert_eq!(state.media_bin[0].folder_id.as_deref(), Some(fid.as_str()));
        let mut frame_f = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut frame_f, 1440.0, 900.0, 1.0);
        let open_r = renderer
            .hits
            .rect_of(&format!("inspector:folder_open:{fid}"))
            .expect("expected folder open row");
        let mut click_open = InputState::new();
        click_open.mouse_pos = [open_r.x + 16.0, open_r.y + 12.0];
        click_open.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_open, 1440.0, 900.0, 1.0);
        assert_eq!(state.active_media_folder_id.as_deref(), Some(fid.as_str()));

        // 3. Breadcrumb back to root, rename folder, then delete folder (item preserved at root).
        let mut frame_in = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut frame_in, 1440.0, 900.0, 1.0);
        let back_r = renderer
            .hits
            .rect_of("inspector:media_breadcrumb_root")
            .expect("expected All Media breadcrumb");
        let mut click_back = InputState::new();
        click_back.mouse_pos = [back_r.x + 10.0, back_r.y + 10.0];
        click_back.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_back, 1440.0, 900.0, 1.0);
        assert!(state.active_media_folder_id.is_none());

        assert!(state.rename_media_bin_folder(&fid, "Motion Assets"));
        assert_eq!(state.media_folders[0].name, "Motion Assets");

        assert!(state.delete_media_bin_folder(&fid));
        assert!(state.media_folders.is_empty());
        assert!(
            state.media_bin[0].folder_id.is_none(),
            "deleting folder must preserve media items at root"
        );
    }

    #[test]
    fn phase7a_timeline_smooth_block_drag_trim_cut_lock_toolrail_and_scrollbar() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };

        // 1. Default collision mode is Block + smooth edge-clamping prevents overlap without freezing.
        let mut state = EditorState::new_demo(false);
        assert_eq!(state.collision_mode, anakot_core::CollisionMode::Block);
        let initial = state.manifest.clone();
        let c1_init = initial.clips.iter().find(|c| c.id == "clip-scene-1").unwrap();
        let c2_init = initial.clips.iter().find(|c| c.id == "clip-scene-2").unwrap();
        // Drag clip-scene-1 past clip-scene-2: must slide flush against c2.timeline_start (not freeze!).
        state.preview_move_clips(&initial, &["clip-scene-1".into()], 2.0, None);
        let c1_moved = state.manifest.clips.iter().find(|c| c.id == "clip-scene-1").unwrap();
        assert!(
            (c1_moved.timeline_end() - c2_init.timeline_start).abs() < 1e-4,
            "expected smooth flush clamp at {}, got end {}",
            c2_init.timeline_start,
            c1_moved.timeline_end()
        );
        assert!(c1_moved.timeline_start >= c1_init.timeline_start);

        // Trim clip-scene-1 end past clip-scene-2: must clamp flush at c2.timeline_start.
        state.preview_trim_clip(&initial, "clip-scene-1", anakot_core::TrimEdge::End, 6.0);
        let c1_trimmed = state.manifest.clips.iter().find(|c| c.id == "clip-scene-1").unwrap();
        assert!((c1_trimmed.timeline_end() - c2_init.timeline_start).abs() < 1e-4);

        // 2. At compact 960x600: ALL 8 tool rail buttons fit inside the relocated preview tool rail
        // with zero clipping, and Track Header elements (`select`, `vis`, `lock`, `add`) have ZERO
        // horizontal overlap!
        let compact = ctx.create_offscreen_target(960, 600);
        let mut renderer = StudioRenderer::new(&ctx, compact.format);
        let mut st_c = EditorState::new_demo(false);
        let mut inp_c = InputState::new();
        let layout =
            renderer.render_frame(&ctx, &compact.view, &mut st_c, &mut inp_c, 960.0, 600.0, 1.0);
        let rail = layout.preview_tool_rail;
        assert!(
            rail.x >= layout.preview_stage.x + layout.preview_stage.w - 1.0
                || rail.x + rail.w >= layout.preview_stage.x + layout.preview_stage.w,
            "tool rail must sit at the right edge of the preview center zone"
        );
        for key in [
            "timeline:tool_magnet",
            "timeline:tool_keyframes",
            "timeline:tool_pointer",
            "timeline:tool_select_object",
            "timeline:tool_cut",
            "timeline:mode_overwrite",
            "timeline:mode_block",
            "timeline:mode_new_track",
        ] {
            let r = renderer
                .hits
                .rect_of(key)
                .unwrap_or_else(|| panic!("missing tool rail button `{key}` at 960x600"));
            assert!(
                r.y >= rail.y && r.y + r.h <= rail.y + rail.h + 0.5,
                "tool `{key}` ({r:?}) clipped outside tool rail ({rail:?}) at 960x600"
            );
        }

        let name_r = renderer.hits.rect_of("track:select:track-v2").unwrap();
        let vis_r = renderer.hits.rect_of("track:vis:track-v2").unwrap();
        let lock_r = renderer.hits.rect_of("track:lock:track-v2").unwrap();
        let add_r = renderer.hits.rect_of("track:add:track-v2").unwrap();
        assert!(name_r.x + name_r.w <= vis_r.x + 0.5);
        assert!(vis_r.x + vis_r.w <= lock_r.x + 0.5);
        assert!(lock_r.x + lock_r.w <= add_r.x + 0.5);

        // 3. Track Lock blocks Cut tool edits, unlocking allows Cut split cleanly.
        let mut click_lock = InputState::new();
        click_lock.mouse_pos = [lock_r.x + 10.0, lock_r.y + 10.0];
        click_lock.on_left_press();
        renderer.render_frame(&ctx, &compact.view, &mut st_c, &mut click_lock, 960.0, 600.0, 1.0);
        assert!(st_c.manifest.tracks.iter().find(|t| t.id == "track-v2").unwrap().locked);

        let clips_before = st_c.manifest.clips.len();
        st_c.active_tool = anakot_core::TimelineTool::Cut;
        let clip_r = renderer.hits.rect_of("clip:clip-scene-1").unwrap();
        let mut try_cut = InputState::new();
        try_cut.mouse_pos = [clip_r.x + clip_r.w * 0.5, clip_r.y + clip_r.h * 0.5];
        try_cut.on_left_press();
        renderer.render_frame(&ctx, &compact.view, &mut st_c, &mut try_cut, 960.0, 600.0, 1.0);
        assert_eq!(st_c.manifest.clips.len(), clips_before, "locked track must block Cut tool");

        // Unlock & Cut succeeds!
        let mut unlock_click = InputState::new();
        unlock_click.mouse_pos = [lock_r.x + 10.0, lock_r.y + 10.0];
        unlock_click.on_left_press();
        renderer.render_frame(&ctx, &compact.view, &mut st_c, &mut unlock_click, 960.0, 600.0, 1.0);
        let mut cut_now = InputState::new();
        cut_now.mouse_pos = [clip_r.x + clip_r.w * 0.5, clip_r.y + clip_r.h * 0.5];
        cut_now.on_left_press();
        renderer.render_frame(&ctx, &compact.view, &mut st_c, &mut cut_now, 960.0, 600.0, 1.0);
        assert_eq!(st_c.manifest.clips.len(), clips_before + 1, "unlocked Cut tool must split clip");

        // 4. Zoom action bar & draggable Horizontal Scrollbar work cleanly.
        let zoom_in = renderer.hits.rect_of("timeline:zoom_in").unwrap();
        let pps0 = st_c.pixels_per_sec;
        let mut click_zi = InputState::new();
        click_zi.mouse_pos = [zoom_in.x + 8.0, zoom_in.y + 8.0];
        click_zi.on_left_press();
        renderer.render_frame(&ctx, &compact.view, &mut st_c, &mut click_zi, 960.0, 600.0, 1.0);
        assert!(st_c.pixels_per_sec > pps0);

        let htrack = renderer.hits.rect_of("timeline:hscroll_track").unwrap();
        let mut click_hs = InputState::new();
        click_hs.mouse_pos = [htrack.x + htrack.w * 0.85, htrack.y + htrack.h * 0.5];
        click_hs.on_left_press();
        renderer.render_frame(&ctx, &compact.view, &mut st_c, &mut click_hs, 960.0, 600.0, 1.0);
        assert!(st_c.scroll_x_sec > 0.1, "horizontal scrollbar click/drag must scroll timeline");
    }

    #[test]
    fn select_object_tool_drag_populates_chat_composer_chip_and_overlay() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);
        let mut input = InputState::new();
        let layout =
            renderer.render_frame(&ctx, &target.view, &mut state, &mut input, 1440.0, 900.0, 1.0);

        // Activate the relocated Adobe-style Select Object tool button.
        let tool_r = renderer
            .hits
            .rect_of("timeline:tool_select_object")
            .expect("select object tool button");
        let mut click_tool = InputState::new();
        click_tool.mouse_pos = [tool_r.x + tool_r.w * 0.5, tool_r.y + tool_r.h * 0.5];
        click_tool.on_left_press();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut click_tool,
            1440.0,
            900.0,
            1.0,
        );
        assert!(state.select_object_mode, "clicking tool must enable select-object mode");
        assert_eq!(state.active_tool, anakot_core::TimelineTool::Pointer);

        // Drag a small region over the center hero card on the preview stage.
        let stage = layout.preview_stage;
        let cx = stage.x + stage.w * 0.5;
        let cy = stage.y + stage.h * 0.5;
        let mut press = InputState::new();
        press.mouse_pos = [cx, cy];
        press.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut press, 1440.0, 900.0, 1.0);
        assert!(
            matches!(state.active_drag, Some(state::ActiveDrag::StageObjectSelect { .. })),
            "press inside stage must start StageObjectSelect drag"
        );
        assert!(state.stage_selection_rect.is_some());

        let mut release = InputState::new();
        release.mouse_pos = [cx + 5.0, cy + 5.0];
        release.on_left_release();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut release, 1440.0, 900.0, 1.0);

        let sel = state
            .stage_selected_object
            .clone()
            .expect("drag over hero card must select an object");
        assert!(!sel.object_id.is_empty());
        assert!(!sel.name.is_empty());
        assert_eq!(state.selected_clip_ids, vec![sel.clip_id.clone()]);
        let chat_sel = state
            .chat
            .selected_object
            .clone()
            .expect("stage selection must populate chat.selected_object");
        assert_eq!(chat_sel.clip_id, sel.clip_id);
        assert_eq!(chat_sel.name, sel.name);
        let expected_prefix = format!("Edit selected object \"{}\" — ", sel.name);
        assert!(
            state.chat.composer.text.starts_with(&expected_prefix),
            "composer must be auto-filled, got {:?}",
            state.chat.composer.text
        );
        let clear_r = renderer
            .hits
            .rect_of("chat:selected_object_clear")
            .expect("selected-object chip must render in AI chat");
        assert!(renderer.hits.rect_of("chat:selected_object_chip").is_some());

        // Explicit chip removal clears both chip and SelectedObjectRef context.
        let mut clear_click = InputState::new();
        clear_click.mouse_pos = [clear_r.x + clear_r.w * 0.5, clear_r.y + clear_r.h * 0.5];
        clear_click.on_left_press();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut clear_click,
            1440.0,
            900.0,
            1.0,
        );
        assert!(state.stage_selected_object.is_none());
        assert!(state.chat.selected_object.is_none());
    }

    #[test]
    fn media_bin_import_uses_native_picker_buttons_instead_of_path_text_input() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);
        state.select_single_clip(None);
        state.idle_tab = state::InspectorIdleTab::MediaBin;
        let mut input = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut input, 1440.0, 900.0, 1.0);
        assert!(renderer.hits.rect_of("inspector:media_import_btn").is_some());
        assert!(renderer.hits.rect_of("inspector:media_import_folder_btn").is_some());
        assert!(
            renderer.hits.rect_of("inspector:media_import_input").is_none(),
            "typed path input must be replaced by native OS chooser buttons"
        );
    }

    #[test]
    fn welcome_lists_recent_projects_and_enters_studio_on_new_or_recent() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let tmp = tempfile::tempdir().unwrap();
        let cfg_dir = tmp.path().join("cfg");
        let projects_dir = tmp.path().join("projects");
        let existing_root = tmp.path().join("Existing Project");
        anakot_project::create_project(&existing_root, "Existing Project").unwrap();

        let old_cfg = std::env::var_os("ANAKOT_CONFIG_DIR");
        let old_projects = std::env::var_os("ANAKOT_PROJECTS_DIR");
        std::env::set_var("ANAKOT_CONFIG_DIR", &cfg_dir);
        std::env::set_var("ANAKOT_PROJECTS_DIR", &projects_dir);

        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);
        state.welcome_active = true;
        state.welcome_recent = vec![welcome::RecentProject {
            name: "Existing Project".into(),
            path: existing_root.clone(),
            last_opened: "2026-12-28T00:00:00Z".into(),
        }];
        let mut input = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut input, 1440.0, 900.0, 1.0);

        assert!(renderer.hits.rect_of("welcome:new_project").is_some());
        assert!(renderer.hits.rect_of("welcome:open_project").is_some());
        let recent_r = renderer
            .hits
            .rect_of("welcome:recent:0")
            .expect("recent project row must be registered");
        let pixels = ctx.readback_rgba8(&target).unwrap();
        let active_px = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] > 30 || px[1] > 30 || px[2] > 30)
            .count();
        assert!(active_px > 2_000, "welcome screen must render visible chrome");

        // Clicking a recent project enters the Studio editor on that project.
        let mut click_recent = InputState::new();
        click_recent.mouse_pos = [recent_r.x + 40.0, recent_r.y + 20.0];
        click_recent.on_left_press();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut click_recent,
            1440.0,
            900.0,
            1.0,
        );
        assert!(!state.welcome_active, "recent click must enter Studio");
        assert_eq!(state.manifest.name, "Existing Project");
        assert_eq!(
            state.project_root.as_deref(),
            Some(existing_root.as_path())
        );
        let persisted = crate::welcome::load_recent_projects_from(
            &crate::welcome::config_dir().join("recent_projects.json"),
        );
        assert_eq!(persisted[0].name, "Existing Project");

        // Re-open welcome and click New Project: creates a fresh project folder and enters Studio.
        state.welcome_active = true;
        renderer.render_frame(&ctx, &target.view, &mut state, &mut input, 1440.0, 900.0, 1.0);
        let new_r = renderer.hits.rect_of("welcome:new_project").unwrap();
        let mut click_new = InputState::new();
        click_new.mouse_pos = [new_r.x + new_r.w * 0.5, new_r.y + new_r.h * 0.5];
        click_new.on_left_press();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut click_new,
            1440.0,
            900.0,
            1.0,
        );
        assert!(!state.welcome_active, "New Project must enter Studio");
        let root = state.project_root.clone().expect("new project root");
        assert!(root.join("project.json").is_file());
        assert!(root.starts_with(projects_dir.canonicalize().unwrap_or(projects_dir.clone())));
        // Render a post-click Studio frame to confirm the editor swaps in cleanly.
        renderer.render_frame(&ctx, &target.view, &mut state, &mut input, 1440.0, 900.0, 1.0);
        assert!(renderer.hits.rect_of("timeline:tool_select_object").is_some());

        match old_cfg {
            Some(v) => std::env::set_var("ANAKOT_CONFIG_DIR", v),
            None => std::env::remove_var("ANAKOT_CONFIG_DIR"),
        }
        match old_projects {
            Some(v) => std::env::set_var("ANAKOT_PROJECTS_DIR", v),
            None => std::env::remove_var("ANAKOT_PROJECTS_DIR"),
        }
    }

    #[test]
    fn preview_stage_renders_real_mp4_video_clip_frames_at_playhead() {
        let Ok(ffmpeg) = anakot_media::waveform::ffmpeg_binary() else {
            return;
        };
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };

        let tmp = tempfile::tempdir().unwrap();
        let video_path = tmp.path().join("preview_sample.mp4");
        let status = std::process::Command::new(&ffmpeg)
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:s=320x180:d=1:r=24",
                "-f",
                "lavfi",
                "-i",
                "color=c=lime:s=320x180:d=1:r=24",
                "-filter_complex",
                "[0:v][1:v]concat=n=2:v=1:a=0[v]",
                "-map",
                "[v]",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&video_path)
            .status()
            .unwrap();
        assert!(status.success(), "ffmpeg sample generation failed");

        let mut state = EditorState::new_demo(false);
        state.manifest.clips.clear();
        let mut clip = anakot_core::Clip::new(
            "clip-video-1",
            "track-v2",
            anakot_core::TrackKind::Video,
            "preview_sample.mp4",
            0.0,
            2.0,
        );
        clip.source_path = Some(video_path.to_string_lossy().into_owned());
        state.manifest.clips.push(clip);

        let target = ctx.create_offscreen_target(1280, 720);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        renderer.set_media_sync_mode(true);
        let mut input = InputState::new();

        // At t=0.25s -> red frame inside preview stage.
        state.playhead_sec = 0.25;
        let layout = renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut input,
            1280.0,
            720.0,
            1.0,
        );
        assert_eq!(state.stage_media_status, Some(state::StageMediaStatus::Ready));
        let px_red = ctx.readback_rgba8(&target).unwrap();
        let cx = (layout.preview_stage.x + layout.preview_stage.w * 0.5) as usize;
        let cy = (layout.preview_stage.y + layout.preview_stage.h * 0.5) as usize;
        let idx = (cy * 1280 + cx) * 4;
        assert!(
            px_red[idx] > 180 && px_red[idx + 1] < 60,
            "expected red preview frame at 0.25s, got {:?}",
            &px_red[idx..idx + 4]
        );

        // At t=1.5s -> green frame inside preview stage.
        state.playhead_sec = 1.5;
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut input,
            1280.0,
            720.0,
            1.0,
        );
        assert_eq!(state.stage_media_status, Some(state::StageMediaStatus::Ready));
        let px_green = ctx.readback_rgba8(&target).unwrap();
        assert!(
            px_green[idx + 1] > 180 && px_green[idx] < 60,
            "expected green preview frame at 1.5s, got {:?}",
            &px_green[idx..idx + 4]
        );

        // Missing file -> Error status (not silent empty stage).
        state.manifest.clips[0].source_path = Some(tmp.path().join("missing.mp4").to_string_lossy().into_owned());
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut input,
            1280.0,
            720.0,
            1.0,
        );
        assert!(
            matches!(state.stage_media_status, Some(state::StageMediaStatus::Error(_))),
            "expected Error status for missing file, got {:?}",
            state.stage_media_status
        );
    }

    #[test]
    fn after_effects_timeline_quick_add_ruler_and_visual_tab_polish() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);
        state.select_single_clip(Some("clip-scene-1".into()));

        // Seed two keyframes on transform.opacity and expand track keyframes so sub-lane renders.
        let mut next = state.manifest.clone();
        let _ = anakot_core::toggle_property_keyframe(
            &mut next,
            "clip-scene-1",
            "transform.opacity",
            0.5,
            0.25,
            anakot_core::EasingType::EaseInOut,
        );
        let _ = anakot_core::toggle_property_keyframe(
            &mut next,
            "clip-scene-1",
            "transform.opacity",
            2.0,
            1.0,
            anakot_core::EasingType::EaseInOut,
        );
        state.commit_manifest(next);
        state.show_keyframes = true;
        state.expanded_tracks.insert("track-v2".into());

        // Turn on Ruler & verify quick-add icons, Transform pills, clock icons, and `<>` buttons.
        let mut inp = InputState::new();
        let layout =
            renderer.render_frame(&ctx, &target.view, &mut state, &mut inp, 1440.0, 900.0, 1.0);

        for key in [
            "preview:ruler",
            "track:add_text:track-v2",
            "track:add_shape:track-v2",
            "track:add_effect:track-v2",
            "track:add_image:track-v2",
            "inspector:compositing_toggle",
            "inspector:transform_toggle",
            "inspector:transitions_toggle",
            "inspector:scale_lock",
            "inspector:pill:PosX",
            "inspector:pill:PosY",
            "inspector:pill:AnchorX",
            "inspector:pill:ShearX",
            "inspector:pill:Rotation",
            "inspector:stopwatch:transform.opacity",
            "inspector:expr_toggle:transform.opacity",
            "inspector:stopwatch:transform.x",
            "inspector:stopwatch:transform.originX",
            "inspector:stopwatch:transform.scaleX",
            "inspector:stopwatch:transform.shearX",
            "inspector:stopwatch:transform.rotation",
        ] {
            assert!(
                renderer.hits.rect_of(key).is_some(),
                "missing expected UI hit target `{key}`"
            );
        }

        // Toggle Ruler via button & drag a measurement vector across preview stage.
        let ruler_btn = renderer.hits.rect_of("preview:ruler").unwrap();
        let mut click_ruler = InputState::new();
        click_ruler.mouse_pos = [ruler_btn.x + 10.0, ruler_btn.y + 10.0];
        click_ruler.on_left_press();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut click_ruler,
            1440.0,
            900.0,
            1.0,
        );
        assert!(state.show_ruler);

        let stage = layout.preview_stage;
        let mut m_press = InputState::new();
        m_press.mouse_pos = [stage.x + stage.w * 0.25, stage.y + stage.h * 0.35];
        m_press.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut m_press, 1440.0, 900.0, 1.0);
        let mut m_drag = InputState::new();
        m_drag.mouse_pos = [stage.x + stage.w * 0.68, stage.y + stage.h * 0.62];
        m_drag.mouse_down = true;
        renderer.render_frame(&ctx, &target.view, &mut state, &mut m_drag, 1440.0, 900.0, 1.0);
        assert!(state.ruler_measure.is_some());

        // Quick-add Effect (selection-first chooser) and Text Layer directly from track header icons.
        let fx_btn = renderer.hits.rect_of("track:add_effect:track-v2").unwrap();
        let mut m_rel = InputState::new();
        m_rel.mouse_pos = m_drag.mouse_pos;
        m_rel.on_left_release();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut m_rel, 1440.0, 900.0, 1.0);

        let clips_before = state.manifest.clips.len();
        let mods_before = state
            .primary_selected_clip()
            .unwrap()
            .visual_modifiers
            .len();
        state.playhead_sec = 4.5;
        let mut click_fx = InputState::new();
        click_fx.mouse_pos = [fx_btn.x + 8.0, fx_btn.y + 8.0];
        click_fx.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_fx, 1440.0, 900.0, 1.0);
        // Effect quick-add NEVER creates a fake Effect Layer clip; it opens the searchable chooser.
        assert_eq!(state.manifest.clips.len(), clips_before);
        assert!(state.show_add_modifier_menu);
        assert_eq!(state.clip_tab, state::InspectorClipTab::Effect);
        // Render frame so chooser popover renders and focuses search input, then pick a modifier.
        let mut pop_frame = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut pop_frame, 1440.0, 900.0, 1.0);
        assert_eq!(pop_frame.focused_field.as_deref(), Some("popover:add_mod_search"));
        let added_mod_id = state
            .append_visual_modifier_and_reveal("clip-scene-1", "color_correction")
            .expect("should append visual modifier onto eligible selected clip");
        assert_eq!(state.manifest.clips.len(), clips_before);
        let sel_after_fx = state.primary_selected_clip().unwrap();
        assert_eq!(sel_after_fx.id, "clip-scene-1");
        assert_eq!(sel_after_fx.visual_modifiers.len(), mods_before + 1);
        assert!(sel_after_fx.visual_modifiers.iter().any(|m| m.id == added_mod_id));

        let txt_btn = renderer.hits.rect_of("track:add_text:track-v2").unwrap();
        state.playhead_sec = 6.0;
        let mut click_txt = InputState::new();
        click_txt.mouse_pos = [txt_btn.x + 8.0, txt_btn.y + 8.0];
        click_txt.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_txt, 1440.0, 900.0, 1.0);
        assert_eq!(state.manifest.clips.len(), clips_before + 1);
        let added_txt = state.primary_selected_clip().unwrap();
        assert_eq!(added_txt.strip_type, Some(anakot_core::StripType::Text));
        assert!((added_txt.duration - 4.0).abs() < 1e-6);
        assert!(added_txt.intro_transition.is_none() && added_txt.outro_transition.is_none());
        assert!(added_txt.fade_in.is_none() && added_txt.fade_out.is_none());
        assert!(!state.prop_text_collapsed && state.prop_transform_collapsed);

        // Switch back to clip-scene-1 so the Visual tab + AE keyframe sub-lane + Ruler are all visible
        // in our verification snapshot PNG!
        state.select_single_clip(Some("clip-scene-1".into()));
        state.playhead_sec = 1.25;
        let mut hover_in = InputState::new();
        hover_in.mouse_pos = [stage.x + stage.w * 0.52, stage.y + stage.h * 0.45];
        renderer.render_frame(&ctx, &target.view, &mut state, &mut hover_in, 1440.0, 900.0, 1.0);

        let snap_path = std::env::temp_dir().join("anakot-ui-verify.png");
        if let Some(parent) = snap_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let rgba = ctx.readback_rgba8(&target).unwrap();
        renderer::write_rgba8_png(&snap_path, 1440, 900, &rgba).unwrap();
    }

    #[test]
    fn settings_modal_persists_toggles_and_logo_returns_to_welcome() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let tmp = tempfile::tempdir().unwrap();
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);
        state.settings_store_path = tmp.path().join("settings.json");
        state.settings = settings::AppSettings::default();
        state.apply_settings();

        let mut idle = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut idle, 1440.0, 900.0, 1.0);
        let settings_btn = renderer
            .hits
            .rect_of("header:settings")
            .expect("header should expose a Settings gear button");
        let logo_btn = renderer
            .hits
            .rect_of("header:brand")
            .expect("header should expose the clickable Anakot logo");

        // Open Settings from the header gear button.
        let mut click_settings = InputState::new();
        click_settings.mouse_pos = [settings_btn.x + 14.0, settings_btn.y + 14.0];
        click_settings.on_left_press();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut click_settings,
            1440.0,
            900.0,
            1.0,
        );
        assert!(state.show_settings_modal, "gear button opens Settings modal");
        for key in [
            "modal:settings_card",
            "settings:toggle_guides",
            "settings:toggle_ruler",
            "settings:toggle_magnet",
            "settings:toggle_follow_ai",
            "settings:toggle_auto_updates",
            "settings:check_updates",
            "settings:reset_defaults",
            "settings:done",
        ] {
            assert!(
                renderer.hits.rect_of(key).is_some(),
                "missing settings target `{key}`"
            );
        }

        // Toggle Safe-Area Guides and confirm it applies live and persists to disk.
        let guides_btn = renderer.hits.rect_of("settings:toggle_guides").unwrap();
        let mut click_guides = InputState::new();
        click_guides.mouse_pos = [guides_btn.x + 20.0, guides_btn.y + 18.0];
        click_guides.on_left_press();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut click_guides,
            1440.0,
            900.0,
            1.0,
        );
        assert!(state.settings.show_guides);
        assert!(state.show_guides);
        let persisted =
            settings::AppSettings::load_from(&state.settings_store_path);
        assert!(persisted.show_guides, "toggle must persist to settings.json");

        // Done closes the settings modal.
        let done_btn = renderer.hits.rect_of("settings:done").unwrap();
        let mut click_done = InputState::new();
        click_done.mouse_pos = [done_btn.x + 20.0, done_btn.y + 14.0];
        click_done.on_left_press();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut click_done,
            1440.0,
            900.0,
            1.0,
        );
        assert!(!state.show_settings_modal);

        // Header menu also has a Settings row.
        let menu_btn = renderer.hits.rect_of("header:menu").unwrap();
        let mut click_menu = InputState::new();
        click_menu.mouse_pos = [menu_btn.x + 14.0, menu_btn.y + 14.0];
        click_menu.on_left_press();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut click_menu,
            1440.0,
            900.0,
            1.0,
        );
        let mut idle2 = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut idle2, 1440.0, 900.0, 1.0);
        assert!(
            renderer.hits.rect_of("header_menu:settings").is_some(),
            "header menu must expose Settings"
        );
        state.show_header_menu = false;
        let mut idle3 = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut idle3, 1440.0, 900.0, 1.0);

        // Clicking the studio logo returns to the Welcome / Recent Projects screen.
        let mut click_logo = InputState::new();
        click_logo.mouse_pos = [logo_btn.x + 10.0, logo_btn.y + 10.0];
        click_logo.on_left_press();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut click_logo,
            1440.0,
            900.0,
            1.0,
        );
        assert!(state.welcome_active, "clicking the logo returns to Welcome");
        let mut welcome_frame = InputState::new();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut welcome_frame,
            1440.0,
            900.0,
            1.0,
        );
        assert!(
            renderer.hits.rect_of("welcome:settings").is_some(),
            "Welcome screen must expose Settings"
        );
        assert!(
            renderer.hits.rect_of("welcome:check_updates").is_some(),
            "Welcome screen must expose Check for Updates"
        );

        // Settings can also be opened from the Welcome screen (and render above it).
        let w_settings = renderer.hits.rect_of("welcome:settings").unwrap();
        let mut click_w_settings = InputState::new();
        click_w_settings.mouse_pos = [w_settings.x + 14.0, w_settings.y + 14.0];
        click_w_settings.on_left_press();
        renderer.render_frame(
            &ctx,
            &target.view,
            &mut state,
            &mut click_w_settings,
            1440.0,
            900.0,
            1.0,
        );
        assert!(state.show_settings_modal);
        assert!(renderer.hits.rect_of("modal:settings_card").is_some());
        assert!(renderer.hits.rect_of("settings:check_updates").is_some());
    }

    #[test]
    fn mcp_cli_flag_extracted_and_modal_renders_with_live_bridge_integration() {
        // 1. CLI extraction for --mcp
        let raw = vec![
            "--mcp".to_string(),
            "--project".to_string(),
            "/tmp/proj".to_string(),
        ];
        assert_eq!(
            try_extract_mcp_cli_args(&raw),
            Some(vec!["--project".to_string(), "/tmp/proj".to_string()])
        );
        assert!(try_extract_mcp_cli_args(&["--width".to_string(), "1280".to_string()]).is_none());

        // 2. Live bridge + EditorState::poll_mcp_bridge integration (hermetic tempdir)
        let tmp = tempfile::tempdir().unwrap();
        let mut state = EditorState::new_demo(false);
        state.settings_store_path = tmp.path().join("settings.json");
        state.mcp_bridge = Some(
            anakot_mcp::bridge::LiveBridgeServer::start(
                tmp.path().to_path_buf(),
                None,
                Some(state.manifest.name.clone()),
            )
            .unwrap(),
        );
        let client = anakot_mcp::bridge::LiveBridgeClient::connect_from_config_dir(tmp.path())
            .expect("client connects to live bridge");
        let seek_client = client.clone();
        let seek_thread = std::thread::spawn(move || {
            seek_client
                .call(anakot_mcp::bridge::LiveBridgeCommand::ControlStudio(
                    anakot_mcp::bridge::StudioControlAction::Seek { time_sec: 3.5 },
                ))
                .unwrap()
        });
        let mut polled = false;
        for _ in 0..50 {
            if state.poll_mcp_bridge() {
                polled = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        assert!(polled);
        assert_eq!(seek_thread.join().unwrap()["ok"], true);
        assert!((state.playhead_sec - 3.5).abs() < 0.01);

        // CommitManifest pulses clip and supports Undo
        let orig_count = state.manifest.clips.len();
        let mut next_m = state.manifest.clone();
        next_m.clips.push(anakot_core::Clip::new(
            "clip-mcp-live",
            "track-v2",
            anakot_core::TrackKind::Video,
            "MCP Live Scene",
            5.0,
            2.0,
        ));
        let commit_thread = std::thread::spawn(move || {
            client
                .call(anakot_mcp::bridge::LiveBridgeCommand::CommitManifest {
                    manifest: next_m,
                    toast: Some("Landed via MCP".into()),
                    pulse_clip_ids: vec!["clip-mcp-live".into()],
                    focus_time_sec: Some(5.0),
                    focus_label: Some("MCP Live Scene".into()),
                })
                .unwrap()
        });
        for _ in 0..50 {
            if state.poll_mcp_bridge() && state.manifest.clips.len() == orig_count + 1 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        assert_eq!(commit_thread.join().unwrap()["committed"], true);
        assert_eq!(state.manifest.clips.len(), orig_count + 1);
        assert!(state.ai_pulse_clips.contains_key("clip-mcp-live"));
        assert!((state.playhead_sec - 5.0).abs() < 0.01);
        state.undo();
        assert_eq!(state.manifest.clips.len(), orig_count);

        // 3. Headless GPU UI test for MCP modal at 1440x900 and 960x600
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut idle = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut idle, 1440.0, 900.0, 1.0);
        let mcp_btn = renderer
            .hits
            .rect_of("chat:mcp_connect")
            .expect("AI panel header must expose MCP button");
        let play_r = renderer.hits.rect_of("transport:play_pause").unwrap();

        let mut click_mcp = InputState::new();
        click_mcp.mouse_pos = [mcp_btn.x + 12.0, mcp_btn.y + 10.0];
        click_mcp.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_mcp, 1440.0, 900.0, 1.0);
        assert!(state.show_mcp_modal);
        for key in [
            "modal:mcp_card",
            "modal:close_mcp",
            "mcp:toggle_bridge",
            "mcp:refresh",
            "mcp:copy_cmd",
            "mcp:done",
            "mcp:copy:0",
            "mcp:copy:1",
            "mcp:copy:2",
            "mcp:copy:3",
        ] {
            assert!(
                renderer.hits.rect_of(key).is_some(),
                "missing MCP modal target `{key}`"
            );
        }

        // Backdrop click-through guard prevents toggling playback underneath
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
        assert!(!state.is_playing);
        assert!(!state.show_mcp_modal);

        // Compact 960x600 renders cleanly without panic
        state.open_mcp_modal();
        let small = ctx.create_offscreen_target(960, 600);
        let mut small_r = StudioRenderer::new(&ctx, small.format);
        let mut small_in = InputState::new();
        small_r.render_frame(&ctx, &small.view, &mut state, &mut small_in, 960.0, 600.0, 1.0);
        assert!(small_r.hits.rect_of("modal:mcp_card").is_some());
    }

    #[test]
    fn add_text_and_v_move_tool_moves_text_on_stage_with_undo_redo_and_keyframes() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);
        state.playhead_sec = 1.0;

        // 1. Add a text layer on track-v2 while clip-scene-1 ALREADY occupies t=1.0s on track-v2!
        // It must auto-place on an unobstructed track (no overlap on track-v2).
        state.add_text_layer_on_track("track-v2");
        let txt_id = state.primary_selected_clip().unwrap().id.clone();
        let txt_track = state.primary_selected_clip().unwrap().track_id.clone();
        assert_ne!(
            txt_track, "track-v2",
            "adding text over an occupied track must pick an unobstructed track or overflow track"
        );
        assert_eq!(state.clip_tab, state::InspectorClipTab::Text);

        // 2. Activate Pointer (V) tool (clearing any ruler or select-object mode).
        state.show_ruler = true;
        state.select_object_mode = true;
        let mut key_v = InputState::new();
        key_v.keys_pressed.push(anakot_ui::KeyAction::Character("v".into()));
        app::dispatch_global_shortcuts(&mut state, &mut key_v);
        assert_eq!(state.active_tool, anakot_core::TimelineTool::Pointer);
        assert!(!state.show_ruler);
        assert!(!state.select_object_mode);

        // 3. Render one frame to get stage rect; text has valign=Middle -> y_frac=0.42, centered X.
        let mut warm = InputState::new();
        let layout =
            renderer.render_frame(&ctx, &target.view, &mut state, &mut warm, 1440.0, 900.0, 1.0);
        let stage = layout.preview_stage;
        let start_x = stage.x + stage.w * 0.5;
        let start_y = stage.y + stage.h * 0.45;

        // Press on the text layer and drag by (+120, -60) logical px.
        let mut press = InputState::new();
        press.mouse_pos = [start_x, start_y];
        press.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut press, 1440.0, 900.0, 1.0);
        assert!(
            matches!(&state.active_drag, Some(state::ActiveDrag::MoveStageClip { clip_id, .. }) if clip_id == &txt_id),
            "clicking text on preview stage in Pointer (V) mode must grab the text clip itself, got {:?}",
            state.active_drag
        );

        let mut drag = InputState::new();
        drag.mouse_pos = [start_x + 120.0, start_y - 60.0];
        drag.mouse_down = true;
        renderer.render_frame(&ctx, &target.view, &mut state, &mut drag, 1440.0, 900.0, 1.0);

        let mut release = InputState::new();
        release.mouse_pos = drag.mouse_pos;
        release.on_left_release();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut release, 1440.0, 900.0, 1.0);

        let moved_clip = state.manifest.clips.iter().find(|c| c.id == txt_id).unwrap();
        let expected_dx = 120.0 * (state.manifest.width as f64 / stage.w as f64);
        let expected_dy = -60.0 * (state.manifest.height as f64 / stage.h as f64);
        assert!(
            (moved_clip.transform.x - expected_dx).abs() < 2.0,
            "expected transform.x ~{expected_dx:.1}, got {:.1}",
            moved_clip.transform.x
        );
        assert!(
            (moved_clip.transform.y - expected_dy).abs() < 2.0,
            "expected transform.y ~{expected_dy:.1}, got {:.1}",
            moved_clip.transform.y
        );

        // 4. Undo restores (0, 0); Redo restores the moved position!
        state.undo();
        let undone = state.manifest.clips.iter().find(|c| c.id == txt_id).unwrap();
        assert!(undone.transform.x.abs() < 1e-4 && undone.transform.y.abs() < 1e-4);
        state.redo();
        let redone = state.manifest.clips.iter().find(|c| c.id == txt_id).unwrap();
        assert!((redone.transform.x - expected_dx).abs() < 2.0);
        assert!((redone.transform.y - expected_dy).abs() < 2.0);

        // 5. Expand Transform in contextual Text panel, keyframe Position (syncs X & Y),
        // scrub to t=2.5s, drag on stage -> auto-keys BOTH X & Y!
        state.prop_transform_collapsed = false;
        let mut warm_fx = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut warm_fx, 1440.0, 900.0, 1.0);
        // Scroll down if Transform stopwatch is below initial viewport height.
        if renderer.hits.rect_of("inspector:stopwatch:transform.x").is_none() {
            state.inspector_scroll_y = 260.0;
            let mut warm_fx2 = InputState::new();
            renderer.render_frame(&ctx, &target.view, &mut state, &mut warm_fx2, 1440.0, 900.0, 1.0);
        }
        let sw_pos = renderer
            .hits
            .rect_of("inspector:stopwatch:transform.x")
            .expect("Position stopwatch");
        let mut click_sw = InputState::new();
        click_sw.mouse_pos = [sw_pos.x + 8.0, sw_pos.y + 8.0];
        click_sw.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_sw, 1440.0, 900.0, 1.0);

        let kf_clip = state.manifest.clips.iter().find(|c| c.id == txt_id).unwrap();
        assert!(anakot_core::has_keyframe_at(kf_clip, "transform.x", 0.0));
        assert!(
            anakot_core::has_keyframe_at(kf_clip, "transform.y", 0.0),
            "Position stopwatch must also keyframe transform.y in sync"
        );

        state.playhead_sec = 2.5;
        let drag_start_x = start_x + 120.0;
        let drag_start_y = start_y - 60.0;
        let mut p2 = InputState::new();
        p2.mouse_pos = [drag_start_x, drag_start_y];
        p2.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut p2, 1440.0, 900.0, 1.0);
        let mut d2 = InputState::new();
        d2.mouse_pos = [drag_start_x - 80.0, drag_start_y + 40.0];
        d2.mouse_down = true;
        renderer.render_frame(&ctx, &target.view, &mut state, &mut d2, 1440.0, 900.0, 1.0);
        let mut r2 = InputState::new();
        r2.mouse_pos = d2.mouse_pos;
        r2.on_left_release();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut r2, 1440.0, 900.0, 1.0);

        let kf_clip2 = state.manifest.clips.iter().find(|c| c.id == txt_id).unwrap();
        assert_eq!(kf_clip2.keyframes.as_ref().unwrap()["transform.x"].len(), 2);
        assert_eq!(kf_clip2.keyframes.as_ref().unwrap()["transform.y"].len(), 2);
    }

    #[test]
    fn text_blur_commit_tool_mutual_exclusion_magnet_end_snap_and_text_track_drag() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);

        // 1. Typing in Text Inspector input and blurring commits text instead of losing it.
        state.add_text_layer_on_track("track-v2");
        let txt_id = state.primary_selected_clip().unwrap().id.clone();
        state.clip_text_edit.set_text("Committed Title");
        state.prev_focused_field = Some("inspector:clip_text_input".to_string());
        let mut blur_in = InputState::new();
        blur_in.blur();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut blur_in, 1440.0, 900.0, 1.0);
        let txt_clip = state.manifest.clips.iter().find(|c| c.id == txt_id).unwrap();
        assert_eq!(
            txt_clip.text.as_ref().unwrap().text,
            "Committed Title",
            "blurring inspector:clip_text_input must commit edited text"
        );

        // 2. Cut tool (C) disables Ruler & Select Object and does NOT start MarqueeSelect on empty click.
        state.show_ruler = true;
        state.select_object_mode = true;
        let mut key_c = InputState::new();
        key_c.keys_pressed.push(anakot_ui::KeyAction::Character("c".into()));
        app::dispatch_global_shortcuts(&mut state, &mut key_c);
        assert_eq!(state.active_tool, anakot_core::TimelineTool::Cut);
        assert!(!state.show_ruler);
        assert!(!state.select_object_mode);

        let mut warm = InputState::new();
        let layout =
            renderer.render_frame(&ctx, &target.view, &mut state, &mut warm, 1440.0, 900.0, 1.0);
        let tl_tracks = layout.timeline_tracks.unwrap();
        let mut empty_click = InputState::new();
        empty_click.mouse_pos = [tl_tracks.x + tl_tracks.w - 20.0, tl_tracks.y + tl_tracks.h - 10.0];
        empty_click.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut empty_click, 1440.0, 900.0, 1.0);
        assert!(
            !matches!(state.active_drag, Some(state::ActiveDrag::MarqueeSelect { .. })),
            "Cut tool must not start MarqueeSelect on empty timeline click"
        );

        // 3. Magnet Snap snaps BOTH start edge AND end edge of a dragged clip.
        state.magnet_snap = true;
        state.playhead_sec = 10.0;
        let snapped = state.snap_clip_range(7.96, 2.0, &[]); // end = 9.96 -> snaps to playhead 10.0!
        assert!(
            ((snapped + 2.0) - 10.0).abs() < 1e-4,
            "expected end edge to snap to 10.0, got end {}",
            snapped + 2.0
        );

        // 4. Text clips can be dragged between Video and Caption tracks, while Video->Audio stays blocked.
        let tracks = vec![
            ("v2".to_string(), anakot_core::TrackKind::Video, anakot_gpu::UiRect::new(0.0, 0.0, 500.0, 40.0)),
            ("t1".to_string(), anakot_core::TrackKind::Caption, anakot_gpu::UiRect::new(0.0, 44.0, 500.0, 40.0)),
            ("a1".to_string(), anakot_core::TrackKind::Audio, anakot_gpu::UiRect::new(0.0, 88.0, 500.0, 40.0)),
        ];
        assert_eq!(
            ui_timeline::resolve_drag_target_track_for_clip(&tracks, 60.0, 1, anakot_core::TrackKind::Video, true).as_deref(),
            Some("t1")
        );
        assert_eq!(
            ui_timeline::resolve_drag_target_track_for_clip(&tracks, 100.0, 1, anakot_core::TrackKind::Video, true),
            None
        );
        assert_eq!(
            ui_timeline::resolve_drag_target_track_for_clip(&tracks, 60.0, 1, anakot_core::TrackKind::Video, false),
            None
        );
    }

    #[test]
    fn slice_c_quick_add_track_header_visibility_placement_locked_hidden_and_undo() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);

        // Ensure demo has Video, Caption, and Audio tracks visible in timeline headers.
        let has_caption = state
            .manifest
            .tracks
            .iter()
            .any(|t| t.kind == anakot_core::TrackKind::Caption);
        let caption_track_id = if has_caption {
            state
                .manifest
                .tracks
                .iter()
                .find(|t| t.kind == anakot_core::TrackKind::Caption)
                .unwrap()
                .id
                .clone()
        } else {
            let mut next = state.manifest.clone();
            next.tracks.push(anakot_core::Track {
                id: "track-t1".into(),
                kind: anakot_core::TrackKind::Caption,
                name: "T1".into(),
                muted: false,
                hidden: false,
                locked: false,
                order: -1,
                channel: Some(10),
            });
            state.commit_manifest(next);
            "track-t1".to_string()
        };
        let audio_track_id = state
            .manifest
            .tracks
            .iter()
            .find(|t| t.kind == anakot_core::TrackKind::Audio)
            .expect("demo has an audio track")
            .id
            .clone();

        // Give timeline plenty of height so Video, Caption, and Audio headers are all visible.
        state.layout_cfg.timeline_height = 360.0;
        let mut warm = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut warm, 1440.0, 900.0, 1.0);

        // 1. Track header icon visibility: Video = 4, Caption = Text only, Audio = none.
        for key in [
            "track:add_text:track-v2",
            "track:add_shape:track-v2",
            "track:add_effect:track-v2",
            "track:add_image:track-v2",
        ] {
            assert!(
                renderer.hits.rect_of(key).is_some(),
                "Video row must expose `{key}`"
            );
        }
        assert!(
            renderer
                .hits
                .rect_of(&format!("track:add_text:{caption_track_id}"))
                .is_some(),
            "Caption row must expose Text quick-add button"
        );
        for forbidden in [
            format!("track:add_shape:{caption_track_id}"),
            format!("track:add_effect:{caption_track_id}"),
            format!("track:add_image:{caption_track_id}"),
            format!("track:add_text:{audio_track_id}"),
            format!("track:add_shape:{audio_track_id}"),
            format!("track:add_effect:{audio_track_id}"),
            format!("track:add_image:{audio_track_id}"),
        ] {
            assert!(
                renderer.hits.rect_of(&forbidden).is_none(),
                "unexpected quick-add button `{forbidden}`"
            );
        }

        // 2. Locked track refuses Text, Shape, Effect, and Image with message & ZERO mutation.
        let mut lock_m = state.manifest.clone();
        lock_m
            .tracks
            .iter_mut()
            .find(|t| t.id == "track-v2")
            .unwrap()
            .locked = true;
        state.commit_manifest(lock_m);
        let locked_manifest_snapshot = state.manifest.clone();
        let undo_before_locked = state.history.can_undo();

        let mut warm2 = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut warm2, 1440.0, 900.0, 1.0);
        for btn_key in [
            "track:add_text:track-v2",
            "track:add_shape:track-v2",
            "track:add_effect:track-v2",
            "track:add_image:track-v2",
        ] {
            let r = renderer.hits.rect_of(btn_key).unwrap();
            let mut click = InputState::new();
            click.mouse_pos = [r.x + 8.0, r.y + 8.0];
            click.on_left_press();
            renderer.render_frame(&ctx, &target.view, &mut state, &mut click, 1440.0, 900.0, 1.0);
            assert_eq!(state.manifest, locked_manifest_snapshot, "locked track `{btn_key}` mutated manifest");
            let toast_msg = state.toast.as_ref().map(|(m, _)| m.as_str()).unwrap_or("");
            assert!(
                toast_msg.to_ascii_lowercase().contains("locked"),
                "locked track `{btn_key}` must explain refusal in toast, got `{toast_msg}`"
            );
            assert!(!state.has_background_watchers(), "locked track must not open Image file dialog");
            assert!(!state.show_add_modifier_menu, "locked track must not open Effect chooser");
        }
        assert_eq!(state.history.can_undo(), undo_before_locked);

        // Unlock track-v2 for placement tests.
        let mut unlock_m = state.manifest.clone();
        unlock_m
            .tracks
            .iter_mut()
            .find(|t| t.id == "track-v2")
            .unwrap()
            .locked = false;
        state.commit_manifest(unlock_m);

        // 3. Shape quick-add on occupied V2 at t=1.0s elevates above active base visual (or creates
        //    overflow Video track), creates 4s Shape with zero transitions, names destination in toast,
        //    scrolls inspector to top, and pushes exactly ONE undo entry.
        state.playhead_sec = 1.0;
        state.inspector_scroll_y = 180.0;
        let clips_before = state.manifest.clips.len();
        let tracks_before = state.manifest.tracks.len();
        let mut warm3 = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut warm3, 1440.0, 900.0, 1.0);
        let shp_btn = renderer.hits.rect_of("track:add_shape:track-v2").unwrap();
        let mut click_shp = InputState::new();
        click_shp.mouse_pos = [shp_btn.x + 8.0, shp_btn.y + 8.0];
        click_shp.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_shp, 1440.0, 900.0, 1.0);

        assert_eq!(state.manifest.clips.len(), clips_before + 1);
        let shape_clip = state.primary_selected_clip().unwrap().clone();
        assert_eq!(shape_clip.strip_type, Some(anakot_core::StripType::Shape));
        assert_eq!(shape_clip.kind, anakot_core::TrackKind::Video);
        assert!(shape_clip.shape.is_some());
        assert!((shape_clip.timeline_start - 1.0).abs() < 1e-6);
        assert!((shape_clip.duration - 4.0).abs() < 1e-6);
        assert!(shape_clip.intro_transition.is_none() && shape_clip.outro_transition.is_none());
        assert!(shape_clip.fade_in.is_none() && shape_clip.fade_out.is_none());
        assert_ne!(shape_clip.track_id, "track-v2");
        let base_ch = anakot_core::channel_of_track(
            state.manifest.tracks.iter().find(|t| t.id == "track-v2").unwrap(),
            &state.manifest.tracks,
        );
        let dest_track = state
            .manifest
            .tracks
            .iter()
            .find(|t| t.id == shape_clip.track_id)
            .unwrap();
        assert_eq!(dest_track.kind, anakot_core::TrackKind::Video);
        assert!(
            anakot_core::channel_of_track(dest_track, &state.manifest.tracks) > base_ch,
            "Shape must be placed strictly above active base visual"
        );
        let toast = state
            .toast
            .as_ref()
            .map(|(m, _)| m.clone())
            .unwrap_or_default();
        assert!(
            toast.contains(&dest_track.name) && toast.contains("occupied"),
            "moved placement toast must name destination & reason, got `{toast}`"
        );
        assert!((state.inspector_scroll_y - 0.0).abs() < 1e-3);

        // Single undo removes both clip AND overflow track cleanly.
        state.undo();
        assert_eq!(state.manifest.clips.len(), clips_before);
        assert_eq!(state.manifest.tracks.len(), tracks_before);

        // 4. Text on Caption stays Caption family (never crosses track families) + Hidden track warning.
        let mut hide_cap = state.manifest.clone();
        hide_cap
            .tracks
            .iter_mut()
            .find(|t| t.id == caption_track_id)
            .unwrap()
            .hidden = true;
        state.commit_manifest(hide_cap);
        state.playhead_sec = 2.0;
        let mut warm4 = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut warm4, 1440.0, 900.0, 1.0);
        let cap_txt_btn = renderer
            .hits
            .rect_of(&format!("track:add_text:{caption_track_id}"))
            .unwrap();
        let mut click_cap = InputState::new();
        click_cap.mouse_pos = [cap_txt_btn.x + 8.0, cap_txt_btn.y + 8.0];
        click_cap.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_cap, 1440.0, 900.0, 1.0);
        let cap_clip = state.primary_selected_clip().unwrap();
        assert_eq!(cap_clip.track_id, caption_track_id);
        assert_eq!(cap_clip.kind, anakot_core::TrackKind::Caption);
        assert_eq!(cap_clip.strip_type, Some(anakot_core::StripType::Text));
        let hidden_toast = state.toast.as_ref().map(|(m, _)| m.as_str()).unwrap_or("");
        assert!(
            hidden_toast.to_ascii_lowercase().contains("hidden"),
            "adding to a hidden track must warn in toast, got `{hidden_toast}`"
        );
    }

    #[test]
    fn slice_c_effect_quick_add_eligibility_chooser_append_and_reveal() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);
        state.layout_cfg.timeline_height = 340.0;

        // 1. Ineligible: no selection on track-v2 -> explains why & mutates nothing.
        state.select_single_clip(None);
        let snap0 = state.manifest.clone();
        let mut warm = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut warm, 1440.0, 900.0, 1.0);
        let fx_v2 = renderer.hits.rect_of("track:add_effect:track-v2").unwrap();
        let mut click = InputState::new();
        click.mouse_pos = [fx_v2.x + 8.0, fx_v2.y + 8.0];
        click.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click, 1440.0, 900.0, 1.0);
        assert!(!state.show_add_modifier_menu);
        assert_eq!(state.manifest, snap0);
        assert!(state
            .toast
            .as_ref()
            .map(|(m, _)| m.as_str())
            .unwrap_or("")
            .contains("Select"));

        // 2. Ineligible: Text clip selected on its own track -> refuses & mutates nothing.
        state.playhead_sec = 7.0;
        let txt_id = quick_add::add_text_layer(&mut state, "track-v2").unwrap();
        let txt_track = state
            .manifest
            .clips
            .iter()
            .find(|c| c.id == txt_id)
            .unwrap()
            .track_id
            .clone();
        let snap_txt = state.manifest.clone();
        assert!(!quick_add::trigger_effect_quick_add(&mut state, &txt_track));
        assert!(!state.show_add_modifier_menu);
        assert_eq!(state.manifest, snap_txt);
        assert!(state
            .toast
            .as_ref()
            .map(|(m, _)| m.as_str())
            .unwrap_or("")
            .contains("Text"));

        // 3. Ineligible: Shape clip selected on its own track -> refuses & mutates nothing.
        state.playhead_sec = 12.0;
        let shp_id = quick_add::add_shape_layer(&mut state, "track-v2").unwrap();
        let shp_track = state
            .manifest
            .clips
            .iter()
            .find(|c| c.id == shp_id)
            .unwrap()
            .track_id
            .clone();
        let snap_shp = state.manifest.clone();
        assert!(!quick_add::trigger_effect_quick_add(&mut state, &shp_track));
        assert!(!state.show_add_modifier_menu);
        assert_eq!(state.manifest, snap_shp);
        assert!(state
            .toast
            .as_ref()
            .map(|(m, _)| m.as_str())
            .unwrap_or("")
            .contains("Shape"));

        // 4. Ineligible: selected clip is on a DIFFERENT track than clicked row.
        state.select_single_clip(Some("clip-scene-1".into()));
        let other_video_track = state
            .manifest
            .tracks
            .iter()
            .find(|t| t.kind == anakot_core::TrackKind::Video && t.id != "track-v2")
            .unwrap()
            .id
            .clone();
        assert!(!quick_add::trigger_effect_quick_add(&mut state, &other_video_track));
        assert!(!state.show_add_modifier_menu);

        // 5. Eligible: primary selected Motion clip on track-v2, even when modifiers were collapsed
        //    and Info tab was active -> opens searchable chooser, appends 1 modifier, keeps selection,
        //    switches to Visual tab, expands modifiers, and reveals/scrolls to the new effect card.
        state.clip_tab = state::InspectorClipTab::Info;
        state.modifiers_collapsed = true;
        state.inspector_scroll_y = 0.0;
        // Seed a few modifiers first so the newly appended card starts below the viewport fold.
        for key in ["color_correction", "color_grading", "pixelate"] {
            let _ = state.append_visual_modifier_and_reveal("clip-scene-1", key);
        }
        state.pending_effect_reveal = None;
        state.clip_tab = state::InspectorClipTab::Info;
        state.modifiers_collapsed = true;
        state.inspector_scroll_y = 0.0;

        let clips_before = state.manifest.clips.len();
        let mods_before = state.primary_selected_clip().unwrap().visual_modifiers.len();
        let mut warm2 = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut warm2, 1440.0, 900.0, 1.0);
        let fx_btn = renderer.hits.rect_of("track:add_effect:track-v2").unwrap();
        let mut click_fx = InputState::new();
        click_fx.mouse_pos = [fx_btn.x + 8.0, fx_btn.y + 8.0];
        click_fx.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_fx, 1440.0, 900.0, 1.0);
        assert!(state.show_add_modifier_menu);
        assert_eq!(state.manifest.clips.len(), clips_before);

        // Render popover frame -> search box focuses and clicking an item appends 1 modifier + reveals.
        let mut pop_in = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut pop_in, 1440.0, 900.0, 1.0);
        assert_eq!(pop_in.focused_field.as_deref(), Some("popover:add_mod_search"));
        let item_r = renderer
            .hits
            .rect_of("popover:add_mod_item:vignette")
            .expect("searchable chooser must list visual modifiers");
        let mut pick = InputState::new();
        pick.mouse_pos = [item_r.x + 12.0, item_r.y + 10.0];
        pick.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut pick, 1440.0, 900.0, 1.0);

        assert!(!state.show_add_modifier_menu);
        assert_eq!(state.manifest.clips.len(), clips_before);
        assert_eq!(state.primary_selected_clip().unwrap().id, "clip-scene-1");
        assert_eq!(
            state.primary_selected_clip().unwrap().visual_modifiers.len(),
            mods_before + 1
        );
        assert_eq!(state.clip_tab, state::InspectorClipTab::Effect);
        assert!(!state.modifiers_collapsed);
        // Layout may consume `pending_effect_reveal` on the same frame or the next frame;
        // render one extra settle frame if still pending, then verify scroll revealed the card.
        if state.pending_effect_reveal.is_some() {
            let mut reveal_in = InputState::new();
            renderer.render_frame(&ctx, &target.view, &mut state, &mut reveal_in, 1440.0, 900.0, 1.0);
        }
        assert!(state.pending_effect_reveal.is_none());
        assert!(
            state.inspector_scroll_y > 0.0,
            "revealing the appended effect card below the fold must scroll inspector down"
        );

        // Single undo removes the appended modifier.
        state.undo();
        assert_eq!(
            state.primary_selected_clip().unwrap().visual_modifiers.len(),
            mods_before
        );
    }

    #[test]
    fn slice_c_image_quick_add_capture_cancel_failure_revalidate_and_dedup() {
        let tmp = tempfile::tempdir().unwrap();
        let mut state = EditorState::new_demo(false);
        state.project_root = Some(tmp.path().to_path_buf());
        state.select_single_clip(Some("clip-scene-1".into()));
        state.clip_tab = state::InspectorClipTab::Info;

        // 1. Failure path (missing image file): zero history entries, selection & panel unchanged.
        let snap_before_fail = state.manifest.clone();
        let bin_before_fail = state.media_bin.len();
        let failed = quick_add::add_image_layer_from_path_at(
            &mut state,
            "track-v2",
            1.5,
            &tmp.path().join("does-not-exist.png"),
        );
        assert!(failed.is_none());
        assert_eq!(state.manifest, snap_before_fail);
        assert_eq!(state.media_bin.len(), bin_before_fail);
        assert_eq!(state.primary_selected_clip().unwrap().id, "clip-scene-1");
        assert_eq!(state.clip_tab, state::InspectorClipTab::Info);

        // 2. Async import failure path via `add_image_layer_async` + `poll_background_events`:
        //    zero history entries, zero clips added, selection & panel unchanged.
        state.add_image_layer_async(
            "track-v2".into(),
            1.25,
            tmp.path().join("also-missing.png"),
        );
        for _ in 0..50 {
            state.poll_background_events();
            if !state.media_importing {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        assert!(!state.media_importing);
        assert_eq!(state.manifest, snap_before_fail);
        assert_eq!(state.media_bin.len(), bin_before_fail);
        assert_eq!(state.primary_selected_clip().unwrap().id, "clip-scene-1");
        assert_eq!(state.clip_tab, state::InspectorClipTab::Info);

        // Write a real 16x16 PNG fixture for valid import tests.
        let png_path = tmp.path().join("overlay_badge.png");
        let rgba = vec![240u8; 16 * 16 * 4];
        renderer::write_rgba8_png(&png_path, 16, 16, &rgba).unwrap();

        // 3. Revalidate lock on completion: track locked after click -> zero mutation.
        let mut lock_m = state.manifest.clone();
        lock_m
            .tracks
            .iter_mut()
            .find(|t| t.id == "track-v2")
            .unwrap()
            .locked = true;
        state.commit_manifest(lock_m);
        let locked_snap = state.manifest.clone();
        assert!(
            quick_add::add_image_layer_from_path_at(&mut state, "track-v2", 1.25, &png_path)
                .is_none()
        );
        assert_eq!(state.manifest, locked_snap);
        // Unlock track-v2 again.
        let mut unlock_m = state.manifest.clone();
        unlock_m
            .tracks
            .iter_mut()
            .find(|t| t.id == "track-v2")
            .unwrap()
            .locked = false;
        state.commit_manifest(unlock_m);

        // 4. Valid import with playhead moved AFTER capture: places at captured playhead (1.25s),
        //    elevates above active base visual on V2, adds asset to media bin ONCE, selects Image,
        //    opens Visual tab at top, and commits 1 undo entry.
        let captured_playhead = 1.25;
        state.playhead_sec = 9.5; // user scrubbed elsewhere before dialog completed
        state.inspector_scroll_y = 220.0;
        let clips_before = state.manifest.clips.len();
        let bin_before = state.media_bin.len();
        let img_id = quick_add::add_image_layer_from_path_at(
            &mut state,
            "track-v2",
            captured_playhead,
            &png_path,
        )
        .expect("valid PNG import should succeed");
        assert_eq!(state.manifest.clips.len(), clips_before + 1);
        assert_eq!(state.media_bin.len(), bin_before + 1);
        let img_clip = state.primary_selected_clip().unwrap().clone();
        assert_eq!(img_clip.id, img_id);
        assert_eq!(img_clip.strip_type, Some(anakot_core::StripType::Image));
        assert!((img_clip.timeline_start - captured_playhead).abs() < 1e-6);
        assert!((img_clip.duration - 4.0).abs() < 1e-6);
        assert!(img_clip.intro_transition.is_none() && img_clip.outro_transition.is_none());
        assert_ne!(img_clip.track_id, "track-v2");
        assert_eq!(state.clip_tab, state::InspectorClipTab::Effect);
        assert!((state.inspector_scroll_y - 0.0).abs() < 1e-3);
        assert!(state.pending_inspector_scroll_top);

        // Completing a second image layer for the same project asset deduplicates the media bin entry.
        let bin_after_first = state.media_bin.len();
        let existing_rel = img_clip.source_path.clone().unwrap();
        let existing_meta = anakot_core::MediaMetadata {
            asset_path: tmp.path().join(&existing_rel).to_string_lossy().into_owned(),
            file_name: img_clip.name.clone(),
            relative_path: existing_rel.clone(),
            kind: anakot_core::TrackKind::Video,
            duration: 4.0,
            width: Some(16),
            height: Some(16),
            fps: None,
            video_codec: None,
            audio_codec: None,
            has_audio: false,
            has_video: true,
            waveform_peaks: None,
        };
        let img_id_2 = quick_add::complete_image_layer_import(&mut state, "track-v2", 6.0, existing_meta)
            .expect("second placement of same image asset should still add a new clip");
        assert_ne!(img_id_2, img_id);
        assert_eq!(
            state.media_bin.len(),
            bin_after_first,
            "same image asset must be added to media bin only once"
        );

        // Undo removes second image clip cleanly in 1 step.
        state.undo();
        assert!(!state.manifest.clips.iter().any(|c| c.id == img_id_2));
        assert!(state.manifest.clips.iter().any(|c| c.id == img_id));
    }

    #[test]
    fn slice_c_contextual_properties_text_live_draft_shape_controls_and_drag_coalescing() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);
        let mut state = EditorState::new_demo(false);

        // 1. Add Text layer -> Contextual Text panel (NO tabs, NO Apply button, content focused).
        state.playhead_sec = 1.0;
        let txt1_id = quick_add::add_text_layer(&mut state, "track-v2").unwrap();
        // Attach a legacy visual modifier on the Text clip to confirm the panel hides it yet preserves data.
        let mut with_legacy_mod = state.manifest.clone();
        let legacy_mod_id = anakot_core::add_visual_modifier(
            &mut with_legacy_mod,
            &txt1_id,
            anakot_core::VisualModifierEffect::from_catalog_key("color_correction").unwrap(),
        )
        .unwrap();
        state.commit_manifest(with_legacy_mod);
        state.pending_text_focus_clip_id = Some(txt1_id.clone());

        let mut focus_in = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut focus_in, 1440.0, 900.0, 1.0);
        assert_eq!(
            focus_in.focused_field.as_deref(),
            Some("inspector:clip_text_input"),
            "new Text clip must focus content field"
        );
        assert!(
            renderer.hits.rect_of("inspector:clip_tab:0").is_none(),
            "Text contextual panel must have NO Visual/Playback/Info tabs"
        );
        assert!(
            renderer.hits.rect_of("inspector:add_visual_modifier").is_none(),
            "inert Text modifier stack must be hidden"
        );
        assert!(renderer.hits.rect_of("inspector:prop_text_toggle").is_some());
        assert!(renderer.hits.rect_of("inspector:transform_toggle").is_some());
        assert!(renderer.hits.rect_of("inspector:transitions_toggle").is_some());
        assert!(renderer.hits.rect_of("inspector:prop_details_toggle").is_some());

        // 2. Live typing -> Escape reverts with 0 undo entries.
        let orig_text = state
            .manifest
            .clips
            .iter()
            .find(|c| c.id == txt1_id)
            .unwrap()
            .text
            .as_ref()
            .unwrap()
            .text
            .clone();
        let mut type_in = InputState::new();
        type_in.focus("inspector:clip_text_input");
        type_in.keys_pressed.push(anakot_ui::KeyAction::Character("A".into()));
        type_in.keys_pressed.push(anakot_ui::KeyAction::Character("B".into()));
        renderer.render_frame(&ctx, &target.view, &mut state, &mut type_in, 1440.0, 900.0, 1.0);
        assert_eq!(
            state.manifest.clips.iter().find(|c| c.id == txt1_id).unwrap().text.as_ref().unwrap().text,
            "AB",
            "typing updates Text clip live without Apply button"
        );
        let mut esc_in = InputState::new();
        esc_in.focus("inspector:clip_text_input");
        esc_in.keys_pressed.push(anakot_ui::KeyAction::Escape);
        renderer.render_frame(&ctx, &target.view, &mut state, &mut esc_in, 1440.0, 900.0, 1.0);
        assert_eq!(
            state.manifest.clips.iter().find(|c| c.id == txt1_id).unwrap().text.as_ref().unwrap().text,
            orig_text,
            "Escape must revert live draft"
        );

        // 3. Multi-character live typing + Enter commits ONE undo entry.
        state.clip_text_edit.set_text("");
        for ch in ["H", "e", "l", "l", "o"] {
            let mut k = InputState::new();
            k.focus("inspector:clip_text_input");
            k.keys_pressed.push(anakot_ui::KeyAction::Character(ch.into()));
            renderer.render_frame(&ctx, &target.view, &mut state, &mut k, 1440.0, 900.0, 1.0);
        }
        let mut enter_in = InputState::new();
        enter_in.focus("inspector:clip_text_input");
        enter_in.keys_pressed.push(anakot_ui::KeyAction::Enter);
        renderer.render_frame(&ctx, &target.view, &mut state, &mut enter_in, 1440.0, 900.0, 1.0);
        assert_eq!(
            state.manifest.clips.iter().find(|c| c.id == txt1_id).unwrap().text.as_ref().unwrap().text,
            "Hello"
        );
        state.undo();
        assert_eq!(
            state.manifest.clips.iter().find(|c| c.id == txt1_id).unwrap().text.as_ref().unwrap().text,
            orig_text,
            "single undo must revert entire coalesced text edit"
        );
        state.redo();
        assert_eq!(
            state.manifest.clips.iter().find(|c| c.id == txt1_id).unwrap().text.as_ref().unwrap().text,
            "Hello"
        );

        // 4. Selection switch syncs draft and never leaks previous clip's draft; legacy modifier preserved!
        state.playhead_sec = 6.0;
        let txt2_id = quick_add::add_text_layer(&mut state, "track-v2").unwrap();
        state.update_text_draft_live(&txt2_id, "Second Clip Draft".into());
        state.clip_text_edit.set_text("Second Clip Draft");
        state.select_single_clip(Some(txt1_id.clone()));
        assert_eq!(state.clip_text_edit.text, "Hello");
        assert_eq!(
            state.manifest.clips.iter().find(|c| c.id == txt2_id).unwrap().text.as_ref().unwrap().text,
            "Second Clip Draft"
        );
        let txt1 = state.manifest.clips.iter().find(|c| c.id == txt1_id).unwrap();
        assert!(
            txt1.visual_modifiers.iter().any(|m| m.id == legacy_mod_id),
            "existing modifier data on Text clip must be preserved when hidden"
        );

        // 5. Shape contextual panel: NO tabs, NO Effects/Transitions, NO keyframes on shape params,
        //    Radius shown for RoundedRectangle & hidden for Rectangle/Ellipse, single-commit slider drag.
        state.playhead_sec = 1.0;
        let shp_id = quick_add::add_shape_layer(&mut state, "track-v2").unwrap();
        let mut shp_warm = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut shp_warm, 1440.0, 900.0, 1.0);
        assert!(renderer.hits.rect_of("inspector:clip_tab:0").is_none());
        assert!(renderer.hits.rect_of("inspector:transitions_toggle").is_none());
        assert!(renderer.hits.rect_of("inspector:add_visual_modifier").is_none());
        assert!(renderer.hits.rect_of("inspector:prop_shape_toggle").is_some());
        assert!(renderer.hits.rect_of("inspector:shape_kind:0").is_some());
        assert!(renderer.hits.rect_of("inspector:shape_kind:1").is_some());
        assert!(renderer.hits.rect_of("inspector:shape_kind:2").is_some());
        assert!(renderer.hits.rect_of("inspector:slider:ShapeCornerRadius").is_some());

        // Drag Corner Radius slider across multiple frames -> commits ONCE on release!
        let orig_radius = state
            .manifest
            .clips
            .iter()
            .find(|c| c.id == shp_id)
            .unwrap()
            .shape
            .as_ref()
            .unwrap()
            .corner_radius;
        let rad_sl = renderer
            .hits
            .rect_of("inspector:slider:ShapeCornerRadius")
            .unwrap();
        let mut press_sl = InputState::new();
        press_sl.mouse_pos = [rad_sl.x + rad_sl.w * 0.5, rad_sl.y + rad_sl.h * 0.5];
        press_sl.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut press_sl, 1440.0, 900.0, 1.0);
        for frac in [0.65_f32, 0.80, 0.90] {
            let mut drag_sl = InputState::new();
            drag_sl.mouse_pos = [rad_sl.x + rad_sl.w * frac, rad_sl.y + rad_sl.h * 0.5];
            drag_sl.mouse_down = true;
            renderer.render_frame(&ctx, &target.view, &mut state, &mut drag_sl, 1440.0, 900.0, 1.0);
        }
        let mut rel_sl = InputState::new();
        rel_sl.mouse_pos = [rad_sl.x + rad_sl.w * 0.90, rad_sl.y + rad_sl.h * 0.5];
        rel_sl.on_left_release();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut rel_sl, 1440.0, 900.0, 1.0);
        let dragged_radius = state
            .manifest
            .clips
            .iter()
            .find(|c| c.id == shp_id)
            .unwrap()
            .shape
            .as_ref()
            .unwrap()
            .corner_radius;
        assert!((dragged_radius - orig_radius).abs() > 10.0);
        state.undo();
        let undone_radius = state
            .manifest
            .clips
            .iter()
            .find(|c| c.id == shp_id)
            .unwrap()
            .shape
            .as_ref()
            .unwrap()
            .corner_radius;
        assert!(
            (undone_radius - orig_radius).abs() < 1e-3,
            "multi-frame slider drag must coalesce into a single undo entry"
        );

        // Switching shape kind to Ellipse hides Corner Radius control.
        let ell_btn = renderer.hits.rect_of("inspector:shape_kind:2").unwrap();
        let mut click_ell = InputState::new();
        click_ell.mouse_pos = [ell_btn.x + 8.0, ell_btn.y + 8.0];
        click_ell.on_left_press();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut click_ell, 1440.0, 900.0, 1.0);
        let mut after_ell = InputState::new();
        renderer.render_frame(&ctx, &target.view, &mut state, &mut after_ell, 1440.0, 900.0, 1.0);
        assert_eq!(
            state.manifest.clips.iter().find(|c| c.id == shp_id).unwrap().shape.as_ref().unwrap().kind,
            anakot_core::ShapeKind::Ellipse
        );
        assert!(
            renderer.hits.rect_of("inspector:slider:ShapeCornerRadius").is_none(),
            "Corner Radius must only show for RoundedRectangle"
        );
    }

    #[test]
    fn slice_c_ui_snapshots_at_210_316_420_widths_and_stage_shape() {
        let Ok(ctx) = GpuContext::new_headless() else {
            return;
        };
        let target = ctx.create_offscreen_target(1440, 900);
        let mut renderer = StudioRenderer::new(&ctx, target.format);

        let tmp = tempfile::tempdir().unwrap();
        let out_dir = std::env::var("ANAKOT_SLICE_C_SNAPSHOT_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| tmp.path().to_path_buf());
        std::fs::create_dir_all(&out_dir).unwrap();

        // 1. Contextual Text Inspector snapshots at 210px, 316px, and 420px.
        let mut text_state = EditorState::new_demo(false);
        text_state.playhead_sec = 1.0;
        let txt_id = quick_add::add_text_layer(&mut text_state, "track-v2").unwrap();
        text_state.update_text_draft_live(&txt_id, "Contextual Properties".into());
        text_state.clip_text_edit.set_text("Contextual Properties");
        text_state.commit_text_draft();
        text_state.prop_text_extras_expanded = true;

        for width in [210.0_f32, 316.0, 420.0] {
            text_state.layout_cfg.inspector_width = width;
            text_state.inspector_scroll_y = 0.0;
            let mut inp = InputState::new();
            renderer.render_frame(&ctx, &target.view, &mut text_state, &mut inp, 1440.0, 900.0, 1.0);
            let mut inp2 = InputState::new();
            renderer.render_frame(&ctx, &target.view, &mut text_state, &mut inp2, 1440.0, 900.0, 1.0);
            let rgba = ctx.readback_rgba8(&target).unwrap();
            let path = out_dir.join(format!("slice_c_text_inspector_{}px.png", width as u32));
            renderer::write_rgba8_png(&path, 1440, 900, &rgba).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            assert!(bytes.len() > 2000 && bytes[0..8] == [137, 80, 78, 71, 13, 10, 26, 10]);
        }

        // 2. Contextual Shape Inspector snapshots at 210px, 316px, and 420px with Shape rendered on stage.
        let mut shape_state = EditorState::new_demo(false);
        shape_state.playhead_sec = 1.0;
        let shp_id = quick_add::add_shape_layer(&mut shape_state, "track-v2").unwrap();
        let mut next = shape_state.manifest.clone();
        if let Some(c) = next.clips.iter_mut().find(|c| c.id == shp_id) {
            if let Some(s) = c.shape.as_mut() {
                s.fill = Some("#3584e4".into());
                s.stroke = Some(anakot_core::ShapeStroke::new("#f9e2af", 6.0));
                s.width = 560.0;
                s.height = 300.0;
                s.corner_radius = 28.0;
            }
        }
        shape_state.commit_manifest(next);

        for width in [210.0_f32, 316.0, 420.0] {
            shape_state.layout_cfg.inspector_width = width;
            shape_state.inspector_scroll_y = 0.0;
            let mut inp = InputState::new();
            renderer.render_frame(&ctx, &target.view, &mut shape_state, &mut inp, 1440.0, 900.0, 1.0);
            let mut inp2 = InputState::new();
            renderer.render_frame(&ctx, &target.view, &mut shape_state, &mut inp2, 1440.0, 900.0, 1.0);
            let rgba = ctx.readback_rgba8(&target).unwrap();
            let path = out_dir.join(format!("slice_c_shape_inspector_{}px.png", width as u32));
            renderer::write_rgba8_png(&path, 1440, 900, &rgba).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            assert!(bytes.len() > 2000 && bytes[0..8] == [137, 80, 78, 71, 13, 10, 26, 10]);
        }
    }
}
