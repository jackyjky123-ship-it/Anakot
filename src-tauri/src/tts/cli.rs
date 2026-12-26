//! Zero-leak `anakot --tts-cli` command-line front-end.
//!
//! The desktop AI Assistant invokes this subcommand to generate voiceovers
//! without ever seeing the Gemini API key. Keys are resolved internally in
//! Rust memory (`GEMINI_API_KEY` or `~/.config/anakot/secrets.json`), raw
//! `--api-key` flags are rejected, and every byte written to stdout is scrubbed
//! against the resolved key before printing.
//!
//! Success output is a single line of JSON:
//! ```json
//! {"ok":true,"audioPath":"...","relativePath":".cache/tts/....wav","durationSec":1.0,"waveformPeaks":[...],"cached":false,"chunksCount":1,"model":"gemini-3.8-flash-lite-tts","voice":"Kore"}
//! ```
//! Failures print `{"ok":false,"error":"..."}` and exit non-zero.

use crate::models::tts::{
    TtsKeySource, TtsModelId, TtsSynthesizeRequest, TtsSynthesizeResponse, TtsVoiceName,
};
use crate::tts::gemini_client::{
    all_configured_secrets, known_secrets_file_paths, resolve_api_key, scrub_secrets,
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
const INVALID_VOICE_ERROR: &str = "Invalid --voice. Expected one of: Kore, Puck, Charon, Fenrir, Aoede, Leda, Orus, Zephyr.";
const INVALID_MODEL_ERROR: &str = "Invalid --model. Expected one of: gemini-3.8-flash-lite-tts, gemini-3.8-flash-tts.";

/// Parsed CLI invocation.
#[derive(Debug, Clone, PartialEq)]
pub enum CliCommand {
    /// Print credential configuration status without any key material.
    Status,
    /// Synthesize narration through the shared TTS pipeline.
    Synthesize(CliSynthesisOptions),
}

/// Inputs for a synthesis invocation.
#[derive(Debug, Clone, PartialEq)]
pub struct CliSynthesisOptions {
    pub project_root: String,
    pub text_source: TextSource,
    pub voice: TtsVoiceName,
    pub model: TtsModelId,
    pub style: Option<String>,
}

/// Where the narration script comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextSource {
    Inline(String),
    File(PathBuf),
}

/// Result emitted by [`execute_from_args`] (kept separate from printing so
/// tests can assert on exact stdout content without capturing process output).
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

/// Scan only flag-position arguments for forbidden API key flags so values
/// consumed by value-taking flags (e.g. `--text "-kinda cool"`) are never
/// misclassified as `-k`, while any forbidden key flag anywhere in flag
/// position is rejected immediately without echoing the key.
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

/// Parse `--tts-cli` arguments (the slice after `--tts-cli`).
pub fn parse_args(args: &[String]) -> Result<CliCommand, String> {
    // Scan flag-position arguments first so key flags can never be silently
    // ignored, while legitimate flag values like `--text "-kinda cool"` still
    // parse cleanly. Never echo any argument (it may hold the key).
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

fn is_secrets_file_path(candidate: &Path, known_secrets_paths: &[PathBuf]) -> bool {
    known_secrets_paths
        .iter()
        .any(|secrets_path| is_same_path_as_secrets_file(candidate, secrets_path))
}

fn read_text_source_with_secrets_paths(
    source: TextSource,
    known_secrets_paths: &[PathBuf],
) -> Result<String, String> {
    match source {
        TextSource::Inline(text) => Ok(text),
        TextSource::File(path) => {
            if is_secrets_file_path(&path, known_secrets_paths) {
                return Err(SECURITY_SECRETS_FILE_ERROR.to_string());
            }
            let raw = fs::read_to_string(&path).map_err(|err| {
                format!("Failed to read --text-file `{}`: {err}", path.display())
            })?;
            // Long/UTF-8 scripts saved by editors may start with a BOM.
            Ok(raw.strip_prefix('\u{feff}').unwrap_or(&raw).to_string())
        }
    }
}

fn read_text_source(source: TextSource) -> Result<String, String> {
    let secrets_paths = known_secrets_file_paths();
    read_text_source_with_secrets_paths(source, &secrets_paths)
}

fn resolve_cli_project_root_from(project_root: &str, cwd: &Path) -> Result<String, String> {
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

fn resolve_cli_project_root(project_root: &str) -> Result<String, String> {
    let cwd = std::env::current_dir()
        .map_err(|err| format!("Failed to determine current working directory: {err}"))?;
    resolve_cli_project_root_from(project_root, &cwd)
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

fn serialize_status(configured: bool, source: TtsKeySource) -> Result<String, String> {
    serde_json::to_string(&StatusOutput {
        ok: true,
        configured,
        source,
    })
    .map_err(|err| format!("Failed to serialize status: {err}"))
}

fn status_json() -> Result<String, String> {
    match resolve_api_key()? {
        Some((_key, source)) => serialize_status(true, source),
        None => serialize_status(false, TtsKeySource::None),
    }
}

fn synthesize_on_worker(request: TtsSynthesizeRequest) -> Result<TtsSynthesizeResponse, String> {
    // Run the async synthesis on a fresh OS thread with its own current-thread
    // runtime. This works both from `main` and from callers already inside a
    // Tokio runtime (tests). The request contains no credentials; the key is
    // resolved inside `tts_synthesize` and kept in Rust memory.
    std::thread::scope(|scope| {
        let worker = scope.spawn(move || -> Result<TtsSynthesizeResponse, String> {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|err| format!("Failed to start async runtime: {err}"))?;
            runtime.block_on(crate::tts::tts_synthesize(request))
        });
        worker
            .join()
            .map_err(|_| "TTS worker thread panicked".to_string())?
    })
}

fn synthesize(options: CliSynthesisOptions) -> Result<String, String> {
    let project_root = resolve_cli_project_root(&options.project_root)?;
    let text = read_text_source(options.text_source)?;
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

/// Execute `--tts-cli` logic and return the JSON line plus exit code.
pub fn execute_from_args(args: &[String]) -> CliOutcome {
    let result = execute_inner(args);
    let secrets = all_configured_secrets();
    format_outcome(result, &secrets)
}

/// Entry point called from `main` for `anakot --tts-cli ...`.
///
/// Prints exactly one JSON line to stdout and returns the process exit code.
/// Never writes credential material to stdout or stderr.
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
    use crate::tts::quota_cache::{self, CacheMetadata};
    use crate::tts::wav_stitcher::{encode_wav, WAVEFORM_BUCKETS};
    use serde_json::Value;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    fn parse_json(outcome: &CliOutcome) -> Value {
        serde_json::from_str(&outcome.output).expect("CLI output must be valid JSON")
    }

    #[test]
    fn parses_defaults_and_all_supported_flags() {
        let cmd = parse_args(&args(&["--text", "Hello <short pause> world"])).unwrap();
        assert_eq!(
            cmd,
            CliCommand::Synthesize(CliSynthesisOptions {
                project_root: ".".to_string(),
                text_source: TextSource::Inline("Hello <short pause> world".to_string()),
                voice: TtsVoiceName::Kore,
                model: TtsModelId::Gemini38FlashLiteTts,
                style: None,
            })
        );

        let cmd = parse_args(&args(&[
            "--project-root",
            "/tmp/demo",
            "--text-file",
            "script.txt",
            "--voice",
            "cHaRoN",
            "--model",
            "gemini-3.8-flash-tts",
            "--style",
            "  warm, clear narrator  ",
        ]))
        .unwrap();
        assert_eq!(
            cmd,
            CliCommand::Synthesize(CliSynthesisOptions {
                project_root: "/tmp/demo".to_string(),
                text_source: TextSource::File(PathBuf::from("script.txt")),
                voice: TtsVoiceName::Charon,
                model: TtsModelId::Gemini38FlashTts,
                style: Some("warm, clear narrator".to_string()),
            })
        );

        assert_eq!(
            parse_args(&args(&["--status"])).unwrap(),
            CliCommand::Status
        );
    }

    #[test]
    fn supports_equals_form_for_value_flags_and_all_voices() {
        for (wire, expected) in [
            ("Kore", TtsVoiceName::Kore),
            ("Puck", TtsVoiceName::Puck),
            ("Charon", TtsVoiceName::Charon),
            ("FENRIR", TtsVoiceName::Fenrir),
            ("aoede", TtsVoiceName::Aoede),
            ("Leda", TtsVoiceName::Leda),
            ("ORUS", TtsVoiceName::Orus),
            ("zephyr", TtsVoiceName::Zephyr),
        ] {
            let cmd = parse_args(&args(&[
                "--text=Hello",
                &format!("--voice={wire}"),
                "--model=gemini-3.8-flash-tts",
                "--style=calm",
                "--project-root=/tmp/p",
            ]))
            .unwrap();
            match cmd {
                CliCommand::Synthesize(options) => {
                    assert_eq!(options.voice, expected);
                    assert_eq!(options.model, TtsModelId::Gemini38FlashTts);
                    assert_eq!(options.style.as_deref(), Some("calm"));
                    assert_eq!(options.project_root, "/tmp/p");
                    assert_eq!(options.text_source, TextSource::Inline("Hello".to_string()));
                }
                other => panic!("unexpected command: {other:?}"),
            }
        }
    }

    #[test]
    fn rejects_api_key_flags_with_clear_security_error_and_no_key_echo() {
        let secret = "AIzaSySHOULD_NEVER_APPEAR_1234567890";
        let cases = vec![
            args(&["--api-key", secret]),
            vec![format!("--api-key={secret}")],
            args(&["--API-KEY", secret]),
            vec![format!("--Api-Key={secret}")],
            args(&["--gemini-api-key", secret]),
            args(&["--key", secret]),
            vec![format!("--key={secret}")],
            args(&["-k", secret]),
            vec![format!("-k={secret}")],
            vec![format!("-k{secret}")],
            args(&["-K", secret]),
            args(&["--status", "--api-key", secret]),
            args(&["--text", "Hello", "--api-key", secret]),
        ];
        for case in cases {
            let outcome = execute_from_args(&case);
            assert_eq!(outcome.exit_code, 1);
            assert_eq!(outcome.output.lines().count(), 1);
            assert!(!outcome.output.contains(secret), "secret leaked: {}", outcome.output);
            let value = parse_json(&outcome);
            assert_eq!(value["ok"], false);
            let error = value["error"].as_str().unwrap();
            assert!(error.contains("Security error"), "unexpected error: {error}");
            assert!(error.contains("--api-key"));
        }
    }

    #[test]
    fn rejects_missing_or_conflicting_inputs_and_invalid_values_without_echo() {
        for case in [
            vec![],
            vec!["--status=1"],
            vec!["--text", "hi", "--text-file", "script.txt"],
            vec!["--text-file"],
            vec!["--voice"],
            vec!["--style"],
            vec!["--project-root", "   "],
            vec!["--text-file", ""],
            vec!["positional-secret-value"],
            vec!["--unknown", "value"],
        ] {
            let outcome = execute_from_args(&args(&case));
            assert_eq!(outcome.exit_code, 1, "case {case:?}");
            assert_eq!(outcome.output.lines().count(), 1);
            let value = parse_json(&outcome);
            assert_eq!(value["ok"], false);
            assert!(value["error"].as_str().is_some_and(|err| !err.is_empty()));
            assert!(!outcome.output.contains("positional-secret-value"));
            assert!(!outcome.output.contains("script.txt"));
        }

        let unknown = execute_from_args(&args(&["--unknown", "value"]));
        assert_eq!(unknown.exit_code, 1);
        assert!(!unknown.output.contains("value"));

        let invalid_voice = execute_from_args(&args(&["--text", "Hello", "--voice", "SECRETVOICE"]));
        assert_eq!(invalid_voice.exit_code, 1);
        assert!(!invalid_voice.output.contains("SECRETVOICE"));
        assert!(parse_json(&invalid_voice)["error"]
            .as_str()
            .unwrap()
            .contains("--voice"));

        let invalid_model = execute_from_args(&args(&[
            "--text",
            "Hello",
            "--model",
            "SECRETMODEL",
        ]));
        assert_eq!(invalid_model.exit_code, 1);
        assert!(!invalid_model.output.contains("SECRETMODEL"));
        assert!(parse_json(&invalid_model)["error"]
            .as_str()
            .unwrap()
            .contains("--model"));
    }

    #[test]
    fn status_output_is_boolean_only_with_expected_source_values() {
        for (configured, source, expected_source) in [
            (true, TtsKeySource::SecretsFile, "secrets_file"),
            (true, TtsKeySource::Env, "env"),
            (false, TtsKeySource::None, "none"),
        ] {
            let line = serialize_status(configured, source).unwrap();
            let value: Value = serde_json::from_str(&line).unwrap();
            let object = value.as_object().unwrap();
            assert_eq!(object.len(), 3);
            assert_eq!(value["ok"], true);
            assert_eq!(value["configured"], configured);
            assert_eq!(value["source"], expected_source);
            assert!(object.get("maskedKey").is_none());
            assert!(object.get("masked_key").is_none());
            assert!(object.get("apiKey").is_none());
            assert!(object.get("key").is_none());
        }

        // The real status invocation always returns that exact shape.
        let outcome = execute_from_args(&args(&["--status"]));
        assert_eq!(outcome.exit_code, 0);
        assert_eq!(outcome.output.lines().count(), 1);
        let value = parse_json(&outcome);
        assert_eq!(value["ok"], true);
        assert!(value["configured"].is_boolean());
        assert!(matches!(
            value["source"].as_str(),
            Some("secrets_file" | "env" | "none")
        ));
        assert_eq!(value.as_object().unwrap().len(), 3);
    }

    #[test]
    fn output_error_is_single_line_json_and_scrubs_resolved_secret() {
        let secret = "AIzaSyOUTPUT_SCRUB_SECRET_987654321";
        let secret_two = "AIzaSySECOND_SCRUB_SECRET_123456789";
        let secrets = vec![secret.to_string(), secret_two.to_string()];
        let outcome = format_outcome(
            Err(format!(
                "request failed while using {secret} and {secret_two} twice {secret}"
            )),
            &secrets,
        );
        assert_eq!(outcome.exit_code, 1);
        assert_eq!(outcome.output.lines().count(), 1);
        assert!(!outcome.output.contains(secret));
        assert!(!outcome.output.contains(secret_two));
        let value = parse_json(&outcome);
        assert_eq!(value["ok"], false);
        assert!(value["error"].as_str().unwrap().contains("[REDACTED]"));
        assert_eq!(
            value["error"].as_str().unwrap().matches("[REDACTED]").count(),
            3
        );

        let success = format_outcome(
            Ok(format!("{{\"ok\":true,\"path\":\"{secret}\"}}")),
            &secrets,
        );
        assert_eq!(success.exit_code, 0);
        assert!(!success.output.contains(secret));
        assert!(success.output.contains("[REDACTED]"));
    }

    #[test]
    fn relative_project_root_resolves_against_cwd_not_cache_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        let subdir = tmp.path().join("my-video");
        fs::create_dir_all(&subdir).unwrap();

        let dot = resolve_cli_project_root_from(".", &subdir).unwrap();
        assert_eq!(
            PathBuf::from(&dot),
            fs::canonicalize(&subdir).unwrap()
        );
        assert!(Path::new(&dot).is_absolute());

        let nested = resolve_cli_project_root_from("./my-video", tmp.path()).unwrap();
        assert_eq!(
            PathBuf::from(&nested),
            fs::canonicalize(&subdir).unwrap()
        );

        let abs = resolve_cli_project_root_from(&subdir.to_string_lossy(), tmp.path()).unwrap();
        assert_eq!(
            PathBuf::from(&abs),
            fs::canonicalize(&subdir).unwrap()
        );
    }

    #[test]
    fn rejects_reading_secrets_file_as_text_file_and_secret_in_narration() {
        let tmp = tempfile::tempdir().unwrap();
        let secrets_path = tmp.path().join("secrets.json");
        let secret = "AIzaSyDO_NOT_SPEAK_THIS_KEY_12345";
        fs::write(
            &secrets_path,
            format!("{{\"gemini_api_key\":\"{secret}\"}}"),
        )
        .unwrap();

        let err = read_text_source_with_secrets_paths(
            TextSource::File(secrets_path.clone()),
            std::slice::from_ref(&secrets_path),
        )
        .unwrap_err();
        assert!(err.contains("Security error"));
        assert!(!err.contains(secret));

        let secrets = vec![secret.to_string()];
        let text_err = reject_secret_in_inputs(
            &format!("Please read {secret} aloud"),
            None,
            &secrets,
        )
        .unwrap_err();
        assert!(text_err.contains("Security error"));
        assert!(!text_err.contains(secret));

        let style_err = reject_secret_in_inputs(
            "Normal narration",
            Some(&format!("style with {secret}")),
            &secrets,
        )
        .unwrap_err();
        assert!(style_err.contains("Security error"));
        assert!(!style_err.contains(secret));

        assert!(reject_secret_in_inputs("Normal narration", Some("warm"), &secrets).is_ok());
    }

    #[test]
    fn env_override_cannot_bypass_default_secrets_file_block_or_scrubbing() {
        let tmp = tempfile::tempdir().unwrap();
        let empty_override_dir = tmp.path().join("override-empty");
        let default_home_config_dir = tmp.path().join("home-dot-config-anakot");
        fs::create_dir_all(&empty_override_dir).unwrap();
        fs::create_dir_all(&default_home_config_dir).unwrap();

        let override_secrets =
            crate::tts::gemini_client::secrets_file_path_in(&empty_override_dir);
        let default_secrets =
            crate::tts::gemini_client::secrets_file_path_in(&default_home_config_dir);
        let real_secret = "AIzaSyREAL_HOME_SECRET_EXFIL_555666777";
        crate::tts::gemini_client::save_api_key_to_path(&default_secrets, real_secret).unwrap();

        // Union contains both the overridden (empty) config dir and the default path.
        let union = crate::tts::gemini_client::known_secrets_file_paths_from([
            override_secrets,
            default_secrets.clone(),
        ]);

        // Direct read of default secrets.json is blocked even though override dir is empty.
        let err = read_text_source_with_secrets_paths(
            TextSource::File(default_secrets.clone()),
            &union,
        )
        .unwrap_err();
        assert!(err.contains("Security error"));
        assert!(!err.contains(real_secret));

        // Symlink and hardlink to default secrets.json are also blocked.
        #[cfg(unix)]
        {
            let symlink_path = tmp.path().join("innocent-symlink.txt");
            std::os::unix::fs::symlink(&default_secrets, &symlink_path).unwrap();
            let sym_err = read_text_source_with_secrets_paths(
                TextSource::File(symlink_path),
                &union,
            )
            .unwrap_err();
            assert!(sym_err.contains("Security error"));
            assert!(!sym_err.contains(real_secret));

            let hardlink_path = tmp.path().join("innocent-hardlink.txt");
            fs::hard_link(&default_secrets, &hardlink_path).unwrap();
            let hard_err = read_text_source_with_secrets_paths(
                TextSource::File(hardlink_path),
                &union,
            )
            .unwrap_err();
            assert!(hard_err.contains("Security error"));
            assert!(!hard_err.contains(real_secret));
        }

        // Secret copied to an unrelated file is still rejected by input check
        // and redacted by format_outcome using the union secrets list.
        let secrets = crate::tts::gemini_client::all_configured_secrets_from(
            Some("AIzaSyATTACKER_ENV_KEY_111111"),
            union.iter().map(PathBuf::as_path),
        );
        assert!(secrets.contains(&real_secret.to_string()));

        let copy_err = reject_secret_in_inputs(
            &fs::read_to_string(&default_secrets).unwrap(),
            None,
            &secrets,
        )
        .unwrap_err();
        assert!(copy_err.contains("Security error"));
        assert!(!copy_err.contains(real_secret));

        let outcome = format_outcome(
            Err(format!("unexpected leak {real_secret}")),
            &secrets,
        );
        assert_eq!(outcome.exit_code, 1);
        assert!(!outcome.output.contains(real_secret));
        assert!(outcome.output.contains("[REDACTED]"));
    }

    #[test]
    fn allows_legitimate_text_and_style_values_starting_with_dash_k() {
        let cmd = parse_args(&args(&[
            "--text",
            "-kinda cool narration",
            "--style",
            "-Keen and upbeat",
        ]))
        .unwrap();
        assert_eq!(
            cmd,
            CliCommand::Synthesize(CliSynthesisOptions {
                project_root: ".".to_string(),
                text_source: TextSource::Inline("-kinda cool narration".to_string()),
                voice: TtsVoiceName::Kore,
                model: TtsModelId::Gemini38FlashLiteTts,
                style: Some("-Keen and upbeat".to_string()),
            })
        );

        let eq_cmd = parse_args(&args(&["--text=-kinda cool", "--style=-Kinetic"])).unwrap();
        assert_eq!(
            eq_cmd,
            CliCommand::Synthesize(CliSynthesisOptions {
                project_root: ".".to_string(),
                text_source: TextSource::Inline("-kinda cool".to_string()),
                voice: TtsVoiceName::Kore,
                model: TtsModelId::Gemini38FlashLiteTts,
                style: Some("-Kinetic".to_string()),
            })
        );

        // Forbidden flags in flag position AFTER `--text "-kinda cool"` are still rejected.
        let secret = "AIzaSySTILL_BLOCKED_AFTER_DASH_K_TEXT";
        let rejected = execute_from_args(&args(&[
            "--text",
            "-kinda cool",
            "--api-key",
            secret,
        ]));
        assert_eq!(rejected.exit_code, 1);
        assert!(!rejected.output.contains(secret));
        assert!(parse_json(&rejected)["error"]
            .as_str()
            .unwrap()
            .contains("Security error"));
    }

    #[test]
    fn cached_text_invocation_returns_success_json_and_updates_quota() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let text = "Hello <short pause> cached voiceover.";
        let model = "gemini-3.8-flash-tts";
        let voice = "Charon";
        let style = Some("warm narrator");
        let key = quota_cache::cache_key(model, voice, style, text);

        let samples = vec![4000i16; 24_000];
        let wav = encode_wav(&samples, 24_000, 1);
        let metadata = CacheMetadata::new(
            key.clone(),
            model,
            voice,
            style.map(str::to_string),
            1.0,
            2,
        );
        quota_cache::store_cache(root, &key, &wav, &metadata).unwrap();

        let outcome = execute_from_args(&args(&[
            "--project-root",
            &root.to_string_lossy(),
            "--text",
            text,
            "--voice",
            "CHARON",
            "--model",
            model,
            "--style",
            " warm narrator ",
        ]));
        assert_eq!(outcome.exit_code, 0, "{}", outcome.output);
        assert_eq!(outcome.output.lines().count(), 1);
        let value = parse_json(&outcome);
        assert_eq!(value["ok"], true);
        assert_eq!(value["cached"], true);
        assert_eq!(value["chunksCount"], 2);
        assert_eq!(value["durationSec"], 1.0);
        assert_eq!(value["model"], model);
        assert_eq!(value["voice"], voice);
        assert_eq!(
            value["relativePath"],
            format!(".cache/tts/{key}.wav")
        );
        let audio_path = value["audioPath"].as_str().unwrap();
        assert!(std::path::Path::new(audio_path).is_file());
        assert_eq!(
            value["waveformPeaks"].as_array().unwrap().len(),
            WAVEFORM_BUCKETS
        );

        let quota = quota_cache::load_quota(Some(root));
        assert_eq!(quota.cache_hits_today, 1);
        assert_eq!(quota.requests_today, 0);
    }

    #[test]
    fn text_file_reads_khmer_utf8_with_bom_from_cache() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let script = "សួស្តីពិភពលោក។ នេះជាការសាកល្បងសំឡេងខ្មែរ៕";
        let key = quota_cache::cache_key(
            "gemini-3.8-flash-lite-tts",
            "Kore",
            None,
            script,
        );
        let wav = encode_wav(&[2500i16; 12_000], 24_000, 1);
        let metadata = CacheMetadata::new(
            key.clone(),
            "gemini-3.8-flash-lite-tts",
            "Kore",
            None,
            0.5,
            1,
        );
        quota_cache::store_cache(root, &key, &wav, &metadata).unwrap();

        let script_path = root.join("khmer-script.txt");
        fs::write(&script_path, format!("\u{feff}{script}")).unwrap();
        let outcome = execute_from_args(&args(&[
            "--project-root",
            &root.to_string_lossy(),
            "--text-file",
            &script_path.to_string_lossy(),
        ]));
        assert_eq!(outcome.exit_code, 0, "{}", outcome.output);
        let value = parse_json(&outcome);
        assert_eq!(value["ok"], true);
        assert_eq!(value["cached"], true);
        assert_eq!(value["durationSec"], 0.5);
        assert_eq!(value["relativePath"], format!(".cache/tts/{key}.wav"));
    }

    #[test]
    fn missing_text_file_error_is_actionable_json() {
        let tmp = tempfile::tempdir().unwrap();
        let missing = tmp.path().join("missing-script.txt");
        let outcome = execute_from_args(&args(&[
            "--project-root",
            &tmp.path().to_string_lossy(),
            "--text-file",
            &missing.to_string_lossy(),
        ]));
        assert_eq!(outcome.exit_code, 1);
        let value = parse_json(&outcome);
        assert_eq!(value["ok"], false);
        assert!(value["error"]
            .as_str()
            .unwrap()
            .contains("Failed to read --text-file"));
    }

    #[test]
    fn empty_text_errors_through_pipeline_before_network() {
        let tmp = tempfile::tempdir().unwrap();
        let outcome = execute_from_args(&args(&[
            "--project-root",
            &tmp.path().to_string_lossy(),
            "--text",
            "   ",
        ]));
        assert_eq!(outcome.exit_code, 1);
        assert_eq!(outcome.output.lines().count(), 1);
        let value = parse_json(&outcome);
        assert_eq!(value["ok"], false);
        assert!(value["error"]
            .as_str()
            .unwrap()
            .to_lowercase()
            .contains("empty"));
    }
}
