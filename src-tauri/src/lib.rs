pub mod agents;
pub mod export;
pub mod media;
pub mod models;
pub mod project;
pub mod tts;

/// Environment variable set on child AI agent processes so invocations of the
/// anakot binary without `--tts-cli` never spawn a second desktop GUI window.
pub const HEADLESS_CLI_ENV: &str = "ANAKOT_HEADLESS_CLI";

const CLI_HELP_TEXT: &str = "\
anakot — Desktop AI Video Editor

Headless CLI subcommands:
  anakot --tts-cli --status
  anakot --tts-cli --project-root <dir> (--text <string> | --text-file <path>) [--voice <name>] [--model <id>] [--style <string>]

Notes:
  - Only `--tts-cli` is supported in headless CLI mode.
  - Do not run `anakot` to preview, screenshot, or render frames: saving `project.json` or `motion/*.ts` hot-reloads the running studio automatically.
";

const HEADLESS_GUI_BLOCK_ERROR: &str = "\
Error: anakot is already running as the host desktop studio; launching another GUI instance from an agent shell is blocked.
Only `\"$ANAKOT_CLI_BIN\" --tts-cli` is supported in headless CLI mode. Save `project.json` or `motion/*.ts` directly to update the live preview.
";

pub fn is_headless_cli_env() -> bool {
    std::env::var(HEADLESS_CLI_ENV)
        .map(|value| {
            let trimmed = value.trim();
            !trimmed.is_empty() && trimmed != "0" && !trimmed.eq_ignore_ascii_case("false")
        })
        .unwrap_or(false)
}

/// Evaluate CLI arguments before starting the Tauri desktop GUI.
///
/// Returns `Some(exit_code)` when handled in headless CLI mode (never opening a
/// GUI window), or `None` when the caller should launch the desktop app.
pub fn maybe_run_cli(args: &[String], headless_env: bool) -> Option<i32> {
    match args.get(1).map(String::as_str) {
        Some("--tts-cli") => {
            let cli_args = args.get(2..).unwrap_or(&[]);
            Some(tts::cli::run_from_args(cli_args))
        }
        Some("--help" | "-h" | "help") => {
            print!("{CLI_HELP_TEXT}");
            Some(0)
        }
        Some("--version" | "-V" | "-v") => {
            println!("anakot {}", env!("CARGO_PKG_VERSION"));
            Some(0)
        }
        Some(flag) if flag.starts_with('-') => {
            eprintln!("Unknown CLI option `{flag}`.\n\n{CLI_HELP_TEXT}");
            Some(2)
        }
        _ if headless_env => {
            eprint!("{HEADLESS_GUI_BLOCK_ERROR}");
            Some(2)
        }
        _ => None,
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .manage(project::ProjectWatcherState::default())
        .manage(agents::AgentState::default())
        .invoke_handler(tauri::generate_handler![
            project::create_project,
            project::open_project,
            project::save_project,
            project::read_motion_files,
            project::write_motion_file,
            media::import_media,
            media::extract_reference_video,
            export::export_video,
            agents::detect_ai_providers,
            agents::list_ai_models,
            agents::agent_provider_login,
            agents::pty_spawn,
            agents::pty_write,
            agents::pty_resize,
            agents::pty_kill,
            agents::agent_send_prompt,
            agents::agent_stop,
            agents::read_agent_history,
            agents::append_agent_history,
            agents::save_chat_attachment,
            agents::read_clipboard_images,
            agents::read_project_preferences,
            agents::write_project_preferences,
            agents::list_learned_skill_proposals,
            agents::resolve_learned_skill_proposal,
            tts::tts_synthesize,
            tts::tts_get_quota,
            tts::tts_save_api_key,
            tts::tts_get_api_key_status,
        ])
        .run(tauri::generate_context!())
        .expect("error while running anakot");
}

#[cfg(test)]
mod cli_dispatch_tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn launches_gui_only_when_no_cli_flags_and_not_in_agent_headless_env() {
        assert_eq!(maybe_run_cli(&s(&["anakot"]), false), None);
    }

    #[test]
    fn handles_help_version_and_unknown_flags_without_launching_gui() {
        assert_eq!(maybe_run_cli(&s(&["anakot", "--help"]), false), Some(0));
        assert_eq!(maybe_run_cli(&s(&["anakot", "-h"]), false), Some(0));
        assert_eq!(maybe_run_cli(&s(&["anakot", "--version"]), false), Some(0));
        assert_eq!(maybe_run_cli(&s(&["anakot", "--unknown-flag"]), false), Some(2));
    }

    #[test]
    fn blocks_spawning_gui_from_agent_subshells_even_with_no_args() {
        assert_eq!(maybe_run_cli(&s(&["anakot"]), true), Some(2));
        assert_eq!(maybe_run_cli(&s(&["anakot", "--help"]), true), Some(0));
        assert_eq!(maybe_run_cli(&s(&["anakot", "--tts-cli", "--status"]), true), Some(0));
    }
}
