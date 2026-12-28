//! Zero-leak `anakot --tts-cli` command-line front-end.

use crate::gemini_client::{
    all_configured_secrets, known_secrets_file_paths, resolve_api_key, scrub_secrets,
};
use anakot_core::{
    TtsKeySource, TtsModelId, TtsSynthesizeRequest, TtsSynthesizeResponse, TtsVoiceName,
};
use serde::Serialize;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const SECURITY_API_KEY_ERROR: &str = "Security error: API keys must never be passed on the command line (--api-key, --key, and -k are rejected). The Gemini API key is resolved internally from GEMINI_API_KEY or the saved Speech settings secret.";
const SECURITY_SECRETS_FILE_ERROR: &str =
    "Security error: --text-file cannot read the anakot secrets file.";
const SECURITY_INPUT_SECRET_ERROR: &str =
    "Security error: narration input must not contain configured API key material.";
const UNKNOWN_ARGUMENT_ERROR: &str = "Unknown or unexpected argument. Supported flags: --status, --project-root <dir>, --text <string>, --text-file <path>, --voice <name>, --model <id>, --style <string>.";
const INVALID_VOICE_ERROR: &str =
    "Invalid --voice. Expected one of: Kore, Puck, Charon, Fenrir, Aoede, Leda, Orus, Zephyr.";
const INVALID_MODEL_ERROR: &str =
    "Invalid --model. Expected one of: gemini-3.8-flash-lite-tts, gemini-3.8-flash-tts.";

#[derive(Debug, Clone, PartialEq)]
pub enum CliCommand {
    Status,
    Synthesize(CliSynthesisOptions),
}

#[derive(Debug, Clone, PartialEq)]
pub struct CliSynthesisOptions {
    pub project_root: String,
    pub text_source: TextSource,
    pub voice: TtsVoiceName,
    pub model: TtsModelId,
    pub style: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextSource {
    Inline(String),
    File(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliOutcome {
    pub exit_code: i32,
    pub output: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct StatusOutput {
    ok: bool,
    configured: bool,
    source: TtsKeySource,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SuccessOutput {
    ok: bool,
    audio_path: String,
    relative_path: String,
    duration_sec: f64,
    waveform_peaks: Vec<f32>,
    cached: bool,
    chunks_count: usize,
    model: TtsModelId,
    voice: TtsVoiceName,
}

#[derive(Debug, Serialize)]
struct ErrorOutput {
    ok: bool,
    error: String,
}

fn is_forbidden_key_flag(arg: &str) -> bool {
    let flag = arg.split_once('=').map(|(name, _)| name).unwrap_or(arg);
    let lower = flag.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "--api-key"
            | "--apikey"
            | "--api_key"
            | "--gemini-api-key"
            | "--gemini_api_key"
            | "--key"
            | "-k"
    ) || ((arg.starts_with("-k") || arg.starts_with("-K")) && !arg.starts_with("--"))
}

fn takes_separate_value(arg: &str) -> bool {
    !arg.contains('=')
        && matches!(
            arg,
            "--project-root" | "--text" | "--text-file" | "--voice" | "--model" | "--style"
        )
}

fn has_forbidden_key_flag_in_flag_position(args: &[String]) -> bool {
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if is_forbidden_key_flag(arg) {
            return true;
        }
        if takes_separate_value(arg) {
            index += 2;
        } else {
            index += 1;
        }
    }
    false
}

fn value_for_flag(
    flag: &str,
    inline: Option<&str>,
    args: &[String],
    index: &mut usize,
) -> Result<String, String> {
    if let Some(value) = inline {
        return Ok(value.to_string());
    }
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| format!("Missing value for {flag}."))
}

fn parse_voice(value: &str) -> Result<TtsVoiceName, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "kore" => Ok(TtsVoiceName::Kore),
        "puck" => Ok(TtsVoiceName::Puck),
        "charon" => Ok(TtsVoiceName::Charon),
        "fenrir" => Ok(TtsVoiceName::Fenrir),
        "aoede" => Ok(TtsVoiceName::Aoede),
        "leda" => Ok(TtsVoiceName::Leda),
        "orus" => Ok(TtsVoiceName::Orus),
        "zephyr" => Ok(TtsVoiceName::Zephyr),
        _ => Err(INVALID_VOICE_ERROR.to_string()),
    }
}

fn parse_model(value: &str) -> Result<TtsModelId, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "gemini-3.8-flash-lite-tts" => Ok(TtsModelId::Gemini38FlashLiteTts),
        "gemini-3.8-flash-tts" => Ok(TtsModelId::Gemini38FlashTts),
        _ => Err(INVALID_MODEL_ERROR.to_string()),
    }
}

pub fn parse_args(args: &[String]) -> Result<CliCommand, String> {
    if has_forbidden_key_flag_in_flag_position(args) {
        return Err(SECURITY_API_KEY_ERROR.to_string());
    }

    let mut status = false;
    let mut project_root: Option<String> = None;
    let mut inline_text: Option<String> = None;
    let mut text_file: Option<PathBuf> = None;
    let mut voice = TtsVoiceName::Kore;
    let mut model = TtsModelId::Gemini38FlashLiteTts;
    let mut style: Option<String> = None;

    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if !arg.starts_with('-') || arg == "-" {
            return Err(UNKNOWN_ARGUMENT_ERROR.to_string());
        }
        let (flag, inline_value) = match arg.split_once('=') {
            Some((flag, value)) => (flag, Some(value)),
            None => (arg.as_str(), None),
        };

        match flag {
            "--status" => {
                if inline_value.is_some() {
                    return Err("Flag --status does not take a value.".to_string());
                }
                status = true;
            }
            "--project-root" => {
                let value = value_for_flag(flag, inline_value, args, &mut index)?;
                if value.trim().is_empty() {
                    return Err("--project-root cannot be empty.".to_string());
                }
                project_root = Some(value);
            }
            "--text" => {
                let value = value_for_flag(flag, inline_value, args, &mut index)?;
                inline_text = Some(value);
            }
            "--text-file" => {
                let value = value_for_flag(flag, inline_value, args, &mut index)?;
                if value.trim().is_empty() {
                    return Err("--text-file cannot be empty.".to_string());
                }
                text_file = Some(PathBuf::from(value));
            }
            "--voice" => {
                let value = value_for_flag(flag, inline_value, args, &mut index)?;
                voice = parse_voice(&value)?;
            }
            "--model" => {
                let value = value_for_flag(flag, inline_value, args, &mut index)?;
                model = parse_model(&value)?;
            }
            "--style" => {
                let value = value_for_flag(flag, inline_value, args, &mut index)?;
                let trimmed = value.trim();
                style = if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_string())
                };
            }
            _ => return Err(UNKNOWN_ARGUMENT_ERROR.to_string()),
        }

        index += 1;
    }

    if status {
        return Ok(CliCommand::Status);
    }

    let text_source = match (inline_text, text_file) {
        (Some(_), Some(_)) => {
            return Err("Provide either --text or --text-file, not both.".to_string())
        }
        (Some(text), None) => TextSource::Inline(text),
        (None, Some(path)) => TextSource::File(path),
        (None, None) => {
            return Err(
                "Missing narration input: provide --text <string> or --text-file <path>."
                    .to_string(),
            )
        }
    };

    Ok(CliCommand::Synthesize(CliSynthesisOptions {
        project_root: project_root.unwrap_or_else(|| ".".to_string()),
        text_source,
        voice,
        model,
        style,
    }))
}

fn is_same_path_as_secrets_file(candidate: &Path, secrets_path: &Path) -> bool {
    if candidate == secrets_path {
        return true;
    }
    if let (Ok(left), Ok(right)) = (fs::canonicalize(candidate), fs::canonicalize(secrets_path)) {
        if left == right {
            return true;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(left), Ok(right)) = (fs::metadata(candidate), fs::metadata(secrets_path)) {
            if left.dev() == right.dev() && left.ino() == right.ino() {
                return true;
            }
        }
    }
    false
}

fn read_text_source_with_secrets_paths(
    source: TextSource,
    known_secrets_paths: &[PathBuf],
) -> Result<String, String> {
    match source {
        TextSource::Inline(text) => Ok(text),
        TextSource::File(path) => {
            if known_secrets_paths
                .iter()
                .any(|s| is_same_path_as_secrets_file(&path, s))
            {
                return Err(SECURITY_SECRETS_FILE_ERROR.to_string());
            }
            let raw = fs::read_to_string(&path).map_err(|err| {
                format!("Failed to read --text-file `{}`: {err}", path.display())
            })?;
            Ok(raw.strip_prefix('\u{feff}').unwrap_or(&raw).to_string())
        }
    }
}

fn resolve_cli_project_root(project_root: &str) -> Result<String, String> {
    let cwd = std::env::current_dir()
        .map_err(|err| format!("Failed to determine current working directory: {err}"))?;
    let trimmed = project_root.trim();
    if trimmed.is_empty() {
        return Err("--project-root cannot be empty.".to_string());
    }
    let path = Path::new(trimmed);
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    };
    let normalized = fs::canonicalize(&absolute).unwrap_or(absolute);
    Ok(normalized.to_string_lossy().into_owned())
}

fn reject_secret_in_inputs(
    text: &str,
    style: Option<&str>,
    secrets: &[String],
) -> Result<(), String> {
    for secret in secrets {
        let trimmed = secret.trim();
        if trimmed.is_empty() {
            continue;
        }
        if text.contains(trimmed) || style.is_some_and(|value| value.contains(trimmed)) {
            return Err(SECURITY_INPUT_SECRET_ERROR.to_string());
        }
    }
    Ok(())
}

fn status_json() -> Result<String, String> {
    let (configured, source) = match resolve_api_key()? {
        Some((_key, source)) => (true, source),
        None => (false, TtsKeySource::None),
    };
    serde_json::to_string(&StatusOutput {
        ok: true,
        configured,
        source,
    })
    .map_err(|err| format!("Failed to serialize status: {err}"))
}

fn synthesize_on_worker(request: TtsSynthesizeRequest) -> Result<TtsSynthesizeResponse, String> {
    std::thread::scope(|scope| {
        let worker = scope.spawn(move || -> Result<TtsSynthesizeResponse, String> {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|err| format!("Failed to start async runtime: {err}"))?;
            runtime.block_on(crate::tts_synthesize(request))
        });
        worker
            .join()
            .map_err(|_| "TTS worker thread panicked".to_string())?
    })
}

fn synthesize(options: CliSynthesisOptions) -> Result<String, String> {
    let project_root = resolve_cli_project_root(&options.project_root)?;
    let secrets_paths = known_secrets_file_paths();
    let text = read_text_source_with_secrets_paths(options.text_source, &secrets_paths)?;
    let secrets = all_configured_secrets();
    reject_secret_in_inputs(&text, options.style.as_deref(), &secrets)?;
    let request = TtsSynthesizeRequest {
        project_root,
        text,
        model: options.model,
        voice: options.voice,
        style_prompt: options.style,
    };
    let response = synthesize_on_worker(request)?;
    let output = SuccessOutput {
        ok: true,
        audio_path: response.audio_path,
        relative_path: response.relative_path,
        duration_sec: response.duration_sec,
        waveform_peaks: response.waveform_peaks,
        cached: response.cached,
        chunks_count: response.chunks_count,
        model: response.model,
        voice: response.voice,
    };
    serde_json::to_string(&output)
        .map_err(|err| format!("Failed to serialize TTS response: {err}"))
}

fn execute_inner(args: &[String]) -> Result<String, String> {
    match parse_args(args)? {
        CliCommand::Status => status_json(),
        CliCommand::Synthesize(options) => synthesize(options),
    }
}

fn format_outcome(result: Result<String, String>, secrets: &[String]) -> CliOutcome {
    match result {
        Ok(output) => CliOutcome {
            exit_code: 0,
            output: scrub_secrets(&output, secrets),
        },
        Err(error) => {
            let scrubbed = scrub_secrets(&error, secrets);
            let line = serde_json::to_string(&ErrorOutput {
                ok: false,
                error: scrubbed,
            })
            .unwrap_or_else(|_| {
                "{\"ok\":false,\"error\":\"failed to serialize error\"}".to_string()
            });
            CliOutcome {
                exit_code: 1,
                output: scrub_secrets(&line, secrets),
            }
        }
    }
}

pub fn execute_from_args(args: &[String]) -> CliOutcome {
    let result = execute_inner(args);
    let secrets = all_configured_secrets();
    format_outcome(result, &secrets)
}

pub fn run_from_args(args: &[String]) -> i32 {
    let outcome = execute_from_args(args);
    let stdout = io::stdout();
    let mut handle = stdout.lock();
    let _ = writeln!(handle, "{}", outcome.output);
    let _ = handle.flush();
    outcome.exit_code
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn rejects_api_key_flags_without_echoing_key() {
        let secret = "AIzaSyNEVER_ECHO_THIS_123456";
        let outcome = execute_from_args(&args(&["--text", "Hello", "--api-key", secret]));
        assert_eq!(outcome.exit_code, 1);
        assert!(!outcome.output.contains(secret));
        assert!(outcome.output.contains("Security error"));
    }

    #[test]
    fn status_command_returns_boolean_only_json() {
        let outcome = execute_from_args(&args(&["--status"]));
        assert_eq!(outcome.exit_code, 0);
        let parsed: serde_json::Value = serde_json::from_str(&outcome.output).unwrap();
        assert_eq!(parsed["ok"], true);
        assert!(parsed["configured"].is_boolean());
        assert!(parsed.get("maskedKey").is_none());
    }
}
