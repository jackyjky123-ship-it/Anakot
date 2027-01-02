//! Gemini Interactions REST client for TTS, API-key storage, and secret scrubbing.

use crate::wav_stitcher::normalize_pcm_or_wav;
use anakot_core::{TtsApiKeyStatus, TtsKeySource, TtsModelId, TtsVoiceName};
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use base64::Engine;
use chrono::{DateTime, Utc};
use serde_json::{json, Map, Value};
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

pub const GEMINI_TTS_ENDPOINT: &str =
    "https://generativelanguage.googleapis.com/v1beta/interactions";
pub const GEMINI_API_KEY_ENV: &str = "GEMINI_API_KEY";
pub const SECRETS_FILE_NAME: &str = "secrets.json";
pub const SECRETS_KEY_FIELD: &str = "gemini_api_key";
pub const DEFAULT_RETRY_AFTER_SEC: u64 = 60;
pub const REQUEST_TIMEOUT_SEC: u64 = 120;
const REDACTED_SECRET: &str = "[REDACTED]";

static SECRET_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn scrub_secret(text: &str, secret: &str) -> String {
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        return text.to_string();
    }
    let mut scrubbed = if secret == trimmed {
        text.to_string()
    } else {
        text.replace(secret, REDACTED_SECRET)
    };
    scrubbed = scrubbed.replace(trimmed, REDACTED_SECRET);
    scrubbed
}

pub fn scrub_secrets(text: &str, secrets: &[String]) -> String {
    let mut scrubbed = text.to_string();
    for secret in secrets {
        scrubbed = scrub_secret(&scrubbed, secret);
    }
    scrubbed
}

fn scrub_gemini_error(error: GeminiError, secret: &str) -> GeminiError {
    match error {
        GeminiError::RateLimited {
            retry_after_sec,
            message,
        } => GeminiError::RateLimited {
            retry_after_sec,
            message: scrub_secret(&message, secret),
        },
        GeminiError::Api { status, message } => GeminiError::Api {
            status,
            message: scrub_secret(&message, secret),
        },
        GeminiError::InvalidResponse(message) => {
            GeminiError::InvalidResponse(scrub_secret(&message, secret))
        }
        GeminiError::Network(message) => GeminiError::Network(scrub_secret(&message, secret)),
        GeminiError::MissingApiKey => GeminiError::MissingApiKey,
    }
}

pub fn model_wire_id(model: TtsModelId) -> &'static str {
    match model {
        TtsModelId::Gemini38FlashLiteTts => "gemini-3.8-flash-lite-tts",
        TtsModelId::Gemini38FlashTts => "gemini-3.8-flash-tts",
    }
}

pub fn voice_wire_name(voice: TtsVoiceName) -> &'static str {
    match voice {
        TtsVoiceName::Kore => "Kore",
        TtsVoiceName::Puck => "Puck",
        TtsVoiceName::Charon => "Charon",
        TtsVoiceName::Fenrir => "Fenrir",
        TtsVoiceName::Aoede => "Aoede",
        TtsVoiceName::Leda => "Leda",
        TtsVoiceName::Orus => "Orus",
        TtsVoiceName::Zephyr => "Zephyr",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeminiError {
    RateLimited { retry_after_sec: u64, message: String },
    Api { status: u16, message: String },
    InvalidResponse(String),
    Network(String),
    MissingApiKey,
}

impl fmt::Display for GeminiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GeminiError::RateLimited {
                retry_after_sec,
                message,
            } => write!(f, "RATE_LIMITED:{retry_after_sec}:{message}"),
            GeminiError::Api { status, message } => {
                write!(f, "GEMINI_API_ERROR:{status}:{message}")
            }
            GeminiError::InvalidResponse(message) => {
                write!(f, "INVALID_TTS_RESPONSE:{message}")
            }
            GeminiError::Network(message) => write!(f, "TTS_NETWORK_ERROR:{message}"),
            GeminiError::MissingApiKey => write!(
                f,
                "Gemini API key not configured. Set GEMINI_API_KEY or save a key in Speech settings."
            ),
        }
    }
}

impl std::error::Error for GeminiError {}

pub fn build_request_body(
    model: TtsModelId,
    voice: TtsVoiceName,
    text: &str,
    style_prompt: Option<&str>,
) -> Value {
    let mut text_part = Map::new();
    text_part.insert("type".to_string(), json!("text"));
    text_part.insert("text".to_string(), json!(text));
    if let Some(style) = style_prompt.map(str::trim).filter(|s| !s.is_empty()) {
        text_part.insert(
            "annotations".to_string(),
            json!([{ "type": "speech_metadata", "style": style }]),
        );
    }

    json!({
        "model": model_wire_id(model),
        "input": [{ "type": "user_input", "content": [Value::Object(text_part)] }],
        "response_format": { "type": "audio" },
        "generation_config": { "speech_config": [{ "voice": voice_wire_name(voice) }] }
    })
}

pub fn build_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(REQUEST_TIMEOUT_SEC))
        .build()
        .map_err(|err| format!("failed to create HTTP client: {err}"))
}

fn sanitize_message(message: &str) -> String {
    message.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn json_error_message(value: &Value) -> Option<String> {
    let candidates = [
        value.get("error").and_then(|e| e.get("message")),
        value.get("error").and_then(|e| e.as_str().map(|_| e)),
        value.get("message"),
    ];
    for candidate in candidates.into_iter().flatten() {
        if let Some(text) = candidate.as_str() {
            let cleaned = sanitize_message(text);
            if !cleaned.is_empty() {
                return Some(cleaned);
            }
        }
    }
    if let Some(details) = value
        .get("error")
        .and_then(|e| e.get("details"))
        .and_then(|d| d.as_array())
    {
        for detail in details {
            if let Some(text) = detail.get("message").and_then(|m| m.as_str()) {
                let cleaned = sanitize_message(text);
                if !cleaned.is_empty() {
                    return Some(cleaned);
                }
            }
        }
    }
    None
}

fn is_audio_mime(mime: &str) -> bool {
    let lower = mime.to_ascii_lowercase();
    lower.contains("audio")
        || lower.contains("pcm")
        || lower.contains("l16")
        || lower.contains("wav")
        || lower.contains("linear")
}

fn is_audio_key(key: &str) -> bool {
    matches!(
        key,
        "audio"
            | "audio_content"
            | "audiocontent"
            | "output_audio"
            | "outputaudio"
            | "audio_data"
            | "audiodata"
            | "audio_base64"
            | "audiobase64"
            | "inline_audio"
            | "inlineaudio"
            | "pcm"
            | "wav"
            | "base64"
    )
}

fn is_container_key(key: &str) -> bool {
    matches!(
        key,
        "inline_data"
            | "inlinedata"
            | "part"
            | "parts"
            | "content"
            | "contents"
            | "outputs"
            | "output"
            | "steps"
            | "response"
            | "result"
            | "message"
            | "candidates"
    )
}

fn collect_audio_candidates(value: &Value, audio_context: bool, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            let type_audio = ["type", "kind", "mime_type", "mimeType", "modality"]
                .iter()
                .filter_map(|key| map.get(*key).and_then(|value| value.as_str()))
                .any(is_audio_mime);
            let context = audio_context || type_audio;

            for (key, child) in map {
                let key_lower = key.to_ascii_lowercase();
                if let Some(text) = child.as_str() {
                    let is_audio_data = is_audio_key(&key_lower)
                        || (matches!(key_lower.as_str(), "data" | "b64" | "encoded") && context);
                    if is_audio_data {
                        out.push(text.to_string());
                    }
                } else if child.is_object() || child.is_array() {
                    let child_context =
                        context || is_audio_key(&key_lower) || is_container_key(&key_lower);
                    collect_audio_candidates(child, child_context, out);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_audio_candidates(item, audio_context, out);
            }
        }
        _ => {}
    }
}

fn decode_base64_audio(candidate: &str) -> Option<Vec<u8>> {
    let trimmed = candidate.trim();
    if trimmed.is_empty() {
        return None;
    }
    let payload = if let Some(rest) = trimmed.strip_prefix("data:") {
        rest.split_once(',').map(|(_, data)| data).unwrap_or("")
    } else {
        trimmed
    };
    let compact: String = payload.chars().filter(|ch| !ch.is_whitespace()).collect();
    if compact.is_empty() {
        return None;
    }
    STANDARD
        .decode(compact.as_bytes())
        .or_else(|_| STANDARD_NO_PAD.decode(compact.as_bytes()))
        .ok()
}

pub fn extract_audio_from_response_value(value: &Value) -> Result<Vec<Vec<u8>>, String> {
    let mut candidates = Vec::new();
    collect_audio_candidates(value, false, &mut candidates);

    if candidates.is_empty() {
        if let Some(text) = value
            .get("data")
            .or_else(|| value.get("audio"))
            .or_else(|| value.get("base64"))
            .and_then(|v| v.as_str())
        {
            candidates.push(text.to_string());
        }
    }

    let mut decoded = Vec::new();
    for candidate in candidates {
        let Some(bytes) = decode_base64_audio(&candidate) else {
            continue;
        };
        if bytes.is_empty() {
            continue;
        }
        let wav = normalize_pcm_or_wav(bytes)?;
        decoded.push(wav);
    }

    if decoded.is_empty() {
        if let Some(message) = json_error_message(value) {
            return Err(format!("Gemini TTS API error: {message}"));
        }
        return Err("Gemini TTS response did not contain base64 audio data".to_string());
    }
    Ok(decoded)
}

pub fn parse_interactions_response(body: &str) -> Result<Vec<Vec<u8>>, String> {
    let value: Value = serde_json::from_str(body)
        .map_err(|err| format!("invalid Gemini TTS JSON response: {err}"))?;
    extract_audio_from_response_value(&value)
}

fn duration_hint_to_secs(text: &str) -> Option<u64> {
    let trimmed = text.trim().trim_end_matches('s').trim();
    let value: f64 = trimmed.parse().ok()?;
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    Some(value.ceil() as u64)
}

fn find_retry_hint_in_json(value: &Value) -> Option<u64> {
    match value {
        Value::Object(map) => {
            for key in [
                "retryDelay",
                "retry_delay",
                "retryAfter",
                "retry_after",
                "retryAfterSec",
                "retry_after_sec",
            ] {
                if let Some(field) = map.get(key) {
                    if let Some(secs) = field.as_u64() {
                        return Some(secs);
                    }
                    if let Some(secs) = field.as_f64().filter(|v| v.is_finite() && *v >= 0.0) {
                        return Some(secs.ceil() as u64);
                    }
                    if let Some(text) = field.as_str() {
                        if let Some(secs) = duration_hint_to_secs(text) {
                            return Some(secs);
                        }
                    }
                }
            }
            for child in map.values() {
                if let Some(secs) = find_retry_hint_in_json(child) {
                    return Some(secs);
                }
            }
            None
        }
        Value::Array(items) => items.iter().find_map(find_retry_hint_in_json),
        _ => None,
    }
}

pub fn parse_retry_after_sec(header_value: Option<&str>, body: &Value) -> u64 {
    if let Some(header) = header_value {
        let trimmed = header.trim();
        if let Ok(secs) = trimmed.parse::<u64>() {
            return secs;
        }
        if let Ok(date) = DateTime::parse_from_rfc2822(trimmed) {
            let delta = (date.with_timezone(&Utc) - Utc::now()).num_seconds();
            if delta > 0 {
                return delta as u64;
            }
        }
    }
    if let Some(secs) = find_retry_hint_in_json(body) {
        return secs;
    }
    DEFAULT_RETRY_AFTER_SEC
}

pub fn parse_rate_limited_error(retry_after_header: Option<&str>, body: &str) -> GeminiError {
    let parsed: Option<Value> = serde_json::from_str(body).ok();
    let retry_after_sec = match &parsed {
        Some(value) => parse_retry_after_sec(retry_after_header, value),
        None => retry_after_header
            .and_then(|h| h.trim().parse::<u64>().ok())
            .unwrap_or(DEFAULT_RETRY_AFTER_SEC),
    };
    let message = parsed
        .as_ref()
        .and_then(json_error_message)
        .or_else(|| {
            let cleaned = sanitize_message(body);
            if cleaned.is_empty() {
                None
            } else {
                Some(cleaned)
            }
        })
        .unwrap_or_else(|| "Rate limited by Gemini TTS API".to_string());
    GeminiError::RateLimited {
        retry_after_sec,
        message,
    }
}

fn parse_api_error(status: u16, body: &str) -> GeminiError {
    let message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|value| json_error_message(&value))
        .unwrap_or_else(|| {
            let cleaned = sanitize_message(body);
            if cleaned.is_empty() {
                format!("HTTP {status}")
            } else {
                cleaned
            }
        });
    GeminiError::Api { status, message }
}

pub async fn synthesize_chunk(
    client: &reqwest::Client,
    api_key: &str,
    model: TtsModelId,
    voice: TtsVoiceName,
    text: &str,
    style_prompt: Option<&str>,
) -> Result<Vec<Vec<u8>>, GeminiError> {
    synthesize_chunk_at(
        client,
        GEMINI_TTS_ENDPOINT,
        api_key,
        model,
        voice,
        text,
        style_prompt,
    )
    .await
}

pub async fn synthesize_chunk_at(
    client: &reqwest::Client,
    endpoint: &str,
    api_key: &str,
    model: TtsModelId,
    voice: TtsVoiceName,
    text: &str,
    style_prompt: Option<&str>,
) -> Result<Vec<Vec<u8>>, GeminiError> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err(GeminiError::MissingApiKey);
    }
    let body = build_request_body(model, voice, text, style_prompt);
    let response = client
        .post(endpoint)
        .header("x-goog-api-key", key)
        .header("content-type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|err| GeminiError::Network(scrub_secret(&err.to_string(), key)))?;

    let status = response.status().as_u16();
    let retry_header = response
        .headers()
        .get("retry-after")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let response_body = response
        .text()
        .await
        .map_err(|err| GeminiError::Network(scrub_secret(&err.to_string(), key)))?;

    if status == 429 {
        return Err(scrub_gemini_error(
            parse_rate_limited_error(retry_header.as_deref(), &response_body),
            key,
        ));
    }
    if !(200..300).contains(&status) {
        return Err(scrub_gemini_error(
            parse_api_error(status, &response_body),
            key,
        ));
    }

    parse_interactions_response(&response_body)
        .map_err(|message| GeminiError::InvalidResponse(scrub_secret(&message, key)))
}

pub fn config_dir() -> Result<PathBuf, String> {
    if let Ok(overridden) =
        std::env::var("ANAKOT_CONFIG_DIR").or_else(|_| std::env::var("CUTCODE_CONFIG_DIR"))
    {
        let trimmed = overridden.trim();
        if !trimmed.is_empty() {
            return Ok(PathBuf::from(trimmed));
        }
    }
    dirs::config_dir()
        .map(|dir| dir.join("anakot"))
        .or_else(|| dirs::home_dir().map(|home| home.join(".config").join("anakot")))
        .ok_or_else(|| "could not determine anakot config directory".to_string())
}

pub fn secrets_file_path_in(config_dir: &Path) -> PathBuf {
    config_dir.join(SECRETS_FILE_NAME)
}

pub fn secrets_file_path() -> Result<PathBuf, String> {
    Ok(secrets_file_path_in(&config_dir()?))
}

pub fn known_secrets_file_paths_from(candidates: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut canonical_seen: Vec<PathBuf> = Vec::new();
    for candidate in candidates {
        if candidate.as_os_str().is_empty() {
            continue;
        }
        let canonical = fs::canonicalize(&candidate).ok();
        let already_seen = paths.contains(&candidate)
            || canonical
                .as_ref()
                .is_some_and(|resolved| canonical_seen.contains(resolved));
        if !already_seen {
            if let Some(resolved) = canonical {
                canonical_seen.push(resolved);
            }
            paths.push(candidate);
        }
    }
    paths
}

pub fn known_secrets_file_paths() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(active) = secrets_file_path() {
        candidates.push(active);
    }
    for var in ["ANAKOT_CONFIG_DIR", "CUTCODE_CONFIG_DIR"] {
        if let Ok(dir) = std::env::var(var) {
            let trimmed = dir.trim();
            if !trimmed.is_empty() {
                candidates.push(secrets_file_path_in(Path::new(trimmed)));
            }
        }
    }
    if let Some(os_config_dir) = dirs::config_dir() {
        candidates.push(secrets_file_path_in(&os_config_dir.join("anakot")));
    }
    if let Some(home_dir) = dirs::home_dir() {
        candidates.push(secrets_file_path_in(
            &home_dir.join(".config").join("anakot"),
        ));
    }
    known_secrets_file_paths_from(candidates)
}

pub fn mask_api_key(api_key: &str) -> Option<String> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        return None;
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() > 6 {
        let prefix: String = chars[..4].iter().collect();
        let suffix: String = chars[chars.len() - 4..].iter().collect();
        Some(format!("{prefix}...{suffix}"))
    } else {
        Some("...".to_string())
    }
}

pub fn read_api_key_from_file(path: &Path) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    let value: Value = serde_json::from_str(&raw).ok()?;
    let key = value.get(SECRETS_KEY_FIELD)?.as_str()?.trim();
    if key.is_empty() {
        None
    } else {
        Some(key.to_string())
    }
}

pub fn resolve_api_key_with(
    env_value: Option<&str>,
    secrets_path: &Path,
) -> Option<(String, TtsKeySource)> {
    if let Some(env_key) = env_value.map(str::trim).filter(|key| !key.is_empty()) {
        return Some((env_key.to_string(), TtsKeySource::Env));
    }
    read_api_key_from_file(secrets_path).map(|key| (key, TtsKeySource::SecretsFile))
}

pub fn resolve_api_key() -> Result<Option<(String, TtsKeySource)>, String> {
    let path = secrets_file_path()?;
    let env_value = std::env::var(GEMINI_API_KEY_ENV).ok();
    Ok(resolve_api_key_with(env_value.as_deref(), &path))
}

pub fn saved_api_key_configured() -> bool {
    secrets_file_path()
        .ok()
        .and_then(|path| read_api_key_from_file(&path))
        .is_some()
}

pub fn is_api_key_configured() -> bool {
    resolve_api_key().ok().flatten().is_some()
}

pub fn all_configured_secrets_from<'a>(
    env_value: Option<&str>,
    secrets_paths: impl IntoIterator<Item = &'a Path>,
) -> Vec<String> {
    let mut secrets = Vec::new();
    if let Some(env_key) = env_value.map(str::trim).filter(|key| !key.is_empty()) {
        secrets.push(env_key.to_string());
    }
    for secrets_path in secrets_paths {
        if let Some(file_key) = read_api_key_from_file(secrets_path) {
            if !secrets.contains(&file_key) {
                secrets.push(file_key);
            }
        }
    }
    secrets
}

pub fn all_configured_secrets() -> Vec<String> {
    let env_value = std::env::var(GEMINI_API_KEY_ENV).ok();
    let paths = known_secrets_file_paths();
    all_configured_secrets_from(env_value.as_deref(), paths.iter().map(PathBuf::as_path))
}

pub fn api_key_status_from(env_value: Option<&str>, secrets_path: &Path) -> TtsApiKeyStatus {
    match resolve_api_key_with(env_value, secrets_path) {
        Some((key, source)) => TtsApiKeyStatus {
            configured: true,
            source,
            masked_key: mask_api_key(&key),
        },
        None => TtsApiKeyStatus {
            configured: false,
            source: TtsKeySource::None,
            masked_key: None,
        },
    }
}

pub fn api_key_status() -> Result<TtsApiKeyStatus, String> {
    let path = secrets_file_path()?;
    let env_value = std::env::var(GEMINI_API_KEY_ENV).ok();
    Ok(api_key_status_from(env_value.as_deref(), &path))
}

fn write_secret_json(path: &Path, value: &Value) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("invalid secrets path: {}", path.display()))?;
    fs::create_dir_all(parent).map_err(|err| err.to_string())?;

    let sequence = SECRET_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("invalid secrets file name: {}", path.display()))?;
    let tmp_path = parent.join(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        sequence
    ));

    let mut content = serde_json::to_string_pretty(value).map_err(|err| err.to_string())?;
    content.push('\n');

    let write_result = (|| -> std::io::Result<()> {
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&tmp_path)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.to_string());
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600));
    }

    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.to_string());
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }

    Ok(())
}

pub fn save_api_key_to_path(path: &Path, api_key: &str) -> Result<TtsApiKeyStatus, String> {
    let trimmed = api_key.trim();

    let mut map: Map<String, Value> = fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    map.insert(SECRETS_KEY_FIELD.to_string(), json!(trimmed));
    write_secret_json(path, &Value::Object(map))?;

    if trimmed.is_empty() {
        Ok(TtsApiKeyStatus {
            configured: false,
            source: TtsKeySource::None,
            masked_key: None,
        })
    } else {
        Ok(TtsApiKeyStatus {
            configured: true,
            source: TtsKeySource::SecretsFile,
            masked_key: mask_api_key(trimmed),
        })
    }
}

pub fn save_api_key(api_key: &str) -> Result<TtsApiKeyStatus, String> {
    let path = secrets_file_path()?;
    save_api_key_to_path(&path, api_key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wav_stitcher::{encode_wav, TTS_SAMPLE_RATE};

    #[test]
    fn builds_request_body_and_scrubs_secrets() {
        let body = build_request_body(
            TtsModelId::Gemini38FlashLiteTts,
            TtsVoiceName::Kore,
            "Hello",
            Some("warm"),
        );
        assert_eq!(body["model"], "gemini-3.8-flash-lite-tts");
        assert_eq!(body["generation_config"]["speech_config"][0]["voice"], "Kore");

        let wav = encode_wav(&[100, -100, 200], TTS_SAMPLE_RATE, 1);
        let resp = json!({
            "outputs": [{ "type": "audio", "data": STANDARD.encode(&wav) }]
        });
        assert_eq!(parse_interactions_response(&resp.to_string()).unwrap(), vec![wav]);

        let secret = "AIzaSyUNIT_SECRET_123456";
        assert!(!scrub_secret(&format!("err {secret}"), secret).contains(secret));
    }

    #[test]
    fn secrets_file_persists_with_0600_mode() {
        let tmp = tempfile::tempdir().unwrap();
        let path = secrets_file_path_in(tmp.path());
        let status = save_api_key_to_path(&path, "AIzaSyTESTKEY1234").unwrap();
        assert!(status.configured);
        assert_eq!(status.masked_key.as_deref(), Some("AIza...1234"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
    }

    #[test]
    fn integrations_api_key_status_env_precedence_clear_and_0600_permissions() {
        let tmp = tempfile::tempdir().unwrap();
        let path = secrets_file_path_in(tmp.path());

        let empty = api_key_status_from(None, &path);
        assert!(!empty.configured);
        assert_eq!(empty.source, TtsKeySource::None);
        assert!(empty.masked_key.is_none());

        let saved = save_api_key_to_path(&path, "AIzaSyFAKE_KEY_9876").unwrap();
        assert!(saved.configured);
        assert_eq!(saved.source, TtsKeySource::SecretsFile);
        assert_eq!(saved.masked_key.as_deref(), Some("AIza...9876"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        // Environment variable takes precedence over saved secrets.json key.
        let env_wins = api_key_status_from(Some("AIzaSyENV_KEY_4321"), &path);
        assert!(env_wins.configured);
        assert_eq!(env_wins.source, TtsKeySource::Env);
        assert_eq!(env_wins.masked_key.as_deref(), Some("AIza...4321"));

        // Clearing saved key removes it from status when env is unset.
        let cleared = save_api_key_to_path(&path, "").unwrap();
        assert!(!cleared.configured);
        assert_eq!(cleared.source, TtsKeySource::None);
        assert!(cleared.masked_key.is_none());
        assert!(!api_key_status_from(None, &path).configured);
    }
}
