//! AI coding agent provider metadata, CLI adapters, binary detection, and model catalog.

use std::collections::{HashMap, HashSet};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use anakot_core::{AiModelInfo, AiProviderId, AiProviderInfo};

use super::pty_manager;

pub const PROVIDER_ORDER: [AiProviderId; 4] = [
    AiProviderId::Claude,
    AiProviderId::Codex,
    AiProviderId::Agy,
    AiProviderId::OpenCode,
];

const VERSION_PROBE_TIMEOUT: Duration = Duration::from_millis(2000);
const AUTH_PROBE_TIMEOUT: Duration = Duration::from_millis(1500);
const MODEL_LIST_TIMEOUT: Duration = Duration::from_millis(20_000);
const MAX_PIPE_BYTES: usize = 64 * 1024;
const MODEL_CACHE_TTL: Duration = Duration::from_secs(300);

pub fn provider_ids() -> [AiProviderId; 4] {
    PROVIDER_ORDER
}

pub fn provider_key(id: AiProviderId) -> &'static str {
    match id {
        AiProviderId::Claude => "claude",
        AiProviderId::Codex => "codex",
        AiProviderId::Agy => "agy",
        AiProviderId::OpenCode => "opencode",
    }
}

pub fn display_name(id: AiProviderId) -> &'static str {
    match id {
        AiProviderId::Claude => "Claude Code",
        AiProviderId::Codex => "Codex",
        AiProviderId::Agy => "Antigravity",
        AiProviderId::OpenCode => "OpenCode",
    }
}

pub fn binary_name(id: AiProviderId) -> &'static str {
    match id {
        AiProviderId::Claude => "claude",
        AiProviderId::Codex => "codex",
        AiProviderId::Agy => "agy",
        AiProviderId::OpenCode => "opencode",
    }
}

pub fn install_hint(id: AiProviderId) -> &'static str {
    match id {
        AiProviderId::Claude => "Install Claude Code CLI and ensure `claude` is on PATH.",
        AiProviderId::Codex => "Install OpenAI Codex CLI (`npm i -g @openai/codex`).",
        AiProviderId::Agy => "Install Antigravity CLI and ensure `agy` is on PATH.",
        AiProviderId::OpenCode => "Install OpenCode CLI and ensure `opencode` is on PATH.",
    }
}

pub fn build_prompt_args(id: AiProviderId, prompt: &str) -> Vec<String> {
    match id {
        AiProviderId::Claude => vec![
            "-p".to_string(),
            prompt.to_string(),
            "--output-format".to_string(),
            "stream-json".to_string(),
            "--verbose".to_string(),
            "--permission-mode".to_string(),
            "acceptEdits".to_string(),
        ],
        AiProviderId::Agy => vec![
            "--output-format".to_string(),
            "stream-json".to_string(),
            "--mode".to_string(),
            "auto".to_string(),
            format!("--print={prompt}"),
        ],
        AiProviderId::OpenCode => vec![
            "run".to_string(),
            "--standalone".to_string(),
            "--format".to_string(),
            "json".to_string(),
            "--auto".to_string(),
            prompt.to_string(),
        ],
        AiProviderId::Codex => vec![
            "exec".to_string(),
            "--json".to_string(),
            prompt.to_string(),
        ],
    }
}

pub fn build_prompt_args_with_model(
    id: AiProviderId,
    prompt: &str,
    model: Option<&str>,
) -> Vec<String> {
    let Some(model) = model.map(str::trim).filter(|value| !value.is_empty()) else {
        return build_prompt_args(id, prompt);
    };
    let model = model.to_string();
    match id {
        AiProviderId::Claude => vec![
            "-p".to_string(),
            prompt.to_string(),
            "--output-format".to_string(),
            "stream-json".to_string(),
            "--verbose".to_string(),
            "--permission-mode".to_string(),
            "acceptEdits".to_string(),
            "--model".to_string(),
            model,
        ],
        AiProviderId::Agy => vec![
            "--output-format".to_string(),
            "stream-json".to_string(),
            "--mode".to_string(),
            "auto".to_string(),
            "--model".to_string(),
            model,
            format!("--print={prompt}"),
        ],
        AiProviderId::OpenCode => vec![
            "run".to_string(),
            "--standalone".to_string(),
            "--format".to_string(),
            "json".to_string(),
            "--auto".to_string(),
            "--model".to_string(),
            model,
            prompt.to_string(),
        ],
        AiProviderId::Codex => vec![
            "exec".to_string(),
            "--json".to_string(),
            "--model".to_string(),
            model,
            prompt.to_string(),
        ],
    }
}

pub fn build_interactive_args(_id: AiProviderId) -> Vec<String> {
    Vec::new()
}

pub fn build_login_args(id: AiProviderId, target: Option<&str>) -> Vec<String> {
    match id {
        AiProviderId::Claude => vec!["auth".to_string(), "login".to_string()],
        AiProviderId::Codex => vec!["login".to_string()],
        AiProviderId::Agy => vec!["login".to_string(), "--no-browser".to_string()],
        AiProviderId::OpenCode => {
            let mut args = vec!["auth".to_string(), "login".to_string()];
            if let Some(target) = target.map(str::trim).filter(|value| {
                !value.is_empty()
                    && value
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '/'))
            }) {
                args.push(target.to_string());
            }
            args
        }
    }
}

fn static_models(id: AiProviderId) -> Vec<AiModelInfo> {
    let model = |id: &str, label: &str, hint: &str, recommended: bool| AiModelInfo {
        id: id.to_string(),
        label: label.to_string(),
        hint: Some(hint.to_string()),
        recommended,
    };
    match id {
        AiProviderId::Claude => vec![
            model("sonnet", "Claude Sonnet", "Latest Claude Sonnet alias", true),
            model("opus", "Claude Opus", "Latest Claude Opus alias", false),
            model("haiku", "Claude Haiku", "Fastest Claude Haiku alias", false),
        ],
        AiProviderId::Codex => vec![
            model("gpt-5.3-codex", "GPT-5.3 Codex", "Codex-optimized GPT-5.3", true),
            model("gpt-5.4", "GPT-5.4", "OpenAI GPT-5.4", false),
        ],
        AiProviderId::Agy => vec![
            model(
                "gemini-4-neon-high",
                "Gemini 4 Neon (High)",
                "Google Gemini 4 Neon (High)",
                true,
            ),
            model(
                "claude-sonnet-5-5-high",
                "Claude Sonnet 5.5 (High)",
                "Anthropic Claude Sonnet 5.5 (High)",
                false,
            ),
        ],
        AiProviderId::OpenCode => vec![
            model(
                "anthropic/claude-sonnet-4-5",
                "Claude Sonnet 4.5",
                "Anthropic via OpenCode",
                true,
            ),
            model("openai/gpt-5", "GPT-5", "OpenAI via OpenCode", false),
        ],
    }
}

fn mark_first_recommended(models: &mut [AiModelInfo]) {
    if models.is_empty() || models.iter().any(|item| item.recommended) {
        return;
    }
    if let Some(first) = models.first_mut() {
        first.recommended = true;
    }
}

fn parse_agy_models(stdout: &str) -> Vec<AiModelInfo> {
    let mut models = Vec::new();
    let mut seen = HashSet::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        let Some((id, label)) = trimmed.split_once('\t') else {
            continue;
        };
        let id = id.trim();
        if id.is_empty() || !seen.insert(id.to_string()) {
            continue;
        }
        let label = label.trim();
        models.push(AiModelInfo {
            id: id.to_string(),
            label: if label.is_empty() {
                id.to_string()
            } else {
                label.to_string()
            },
            hint: Some("Antigravity".to_string()),
            recommended: false,
        });
    }
    mark_first_recommended(&mut models);
    models
}

fn parse_opencode_models(stdout: &str) -> Vec<AiModelInfo> {
    let mut models = Vec::new();
    let mut seen = HashSet::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.contains(char::is_whitespace)
            || trimmed.starts_with("http")
        {
            continue;
        }
        let Some((provider, model_part)) = trimmed.split_once('/') else {
            continue;
        };
        if provider.is_empty() || model_part.is_empty() || model_part.starts_with('/') {
            continue;
        }
        if !seen.insert(trimmed.to_string()) {
            continue;
        }
        models.push(AiModelInfo {
            id: trimmed.to_string(),
            label: model_part.to_string(),
            hint: Some(format!("{provider} via OpenCode")),
            recommended: false,
        });
    }
    mark_first_recommended(&mut models);
    models
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ModelCacheKey {
    id: AiProviderId,
    binary: String,
}

struct ModelCacheEntry {
    fetched_at: Instant,
    models: Vec<AiModelInfo>,
}

struct ModelCatalogCache {
    ttl: Duration,
    entries: HashMap<ModelCacheKey, ModelCacheEntry>,
}

impl ModelCatalogCache {
    fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            entries: HashMap::new(),
        }
    }

    fn get(&self, key: &ModelCacheKey, now: Instant) -> Option<Vec<AiModelInfo>> {
        let entry = self.entries.get(key)?;
        if now.saturating_duration_since(entry.fetched_at) < self.ttl {
            Some(entry.models.clone())
        } else {
            None
        }
    }

    fn insert(&mut self, key: ModelCacheKey, models: Vec<AiModelInfo>, now: Instant) {
        self.entries
            .retain(|_, entry| now.saturating_duration_since(entry.fetched_at) < self.ttl);
        self.entries.insert(
            key,
            ModelCacheEntry {
                fetched_at: now,
                models,
            },
        );
    }

    fn clear(&mut self) {
        self.entries.clear();
    }
}

static MODEL_CACHE: OnceLock<Mutex<ModelCatalogCache>> = OnceLock::new();

fn model_cache() -> &'static Mutex<ModelCatalogCache> {
    MODEL_CACHE.get_or_init(|| Mutex::new(ModelCatalogCache::new(MODEL_CACHE_TTL)))
}

fn lock_cache(cache: &Mutex<ModelCatalogCache>) -> std::sync::MutexGuard<'_, ModelCatalogCache> {
    cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn model_cache_key(id: AiProviderId, custom_binary_path: Option<&str>) -> ModelCacheKey {
    let binary = custom_binary_path
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| format!("custom:{value}"))
        .or_else(|| {
            resolve_binary(id, None)
                .ok()
                .map(|path| path.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| format!("missing:{}", binary_name(id)));
    ModelCacheKey { id, binary }
}

pub fn clear_model_cache() {
    lock_cache(model_cache()).clear();
}

pub fn list_models(id: AiProviderId, custom_binary_path: Option<&str>) -> Vec<AiModelInfo> {
    list_models_with_refresh(id, custom_binary_path, false)
}

pub fn list_models_with_refresh(
    id: AiProviderId,
    custom_binary_path: Option<&str>,
    force_refresh: bool,
) -> Vec<AiModelInfo> {
    let key = model_cache_key(id, custom_binary_path);
    if !force_refresh {
        if let Some(models) = lock_cache(model_cache()).get(&key, Instant::now()) {
            return models;
        }
    }
    let dynamic = match resolve_binary(id, custom_binary_path) {
        Ok(binary) => match id {
            AiProviderId::Agy => run_probe(&binary, &["models"], MODEL_LIST_TIMEOUT)
                .filter(|o| o.success)
                .map(|o| parse_agy_models(&o.stdout))
                .unwrap_or_default(),
            AiProviderId::OpenCode => run_probe(&binary, &["models"], MODEL_LIST_TIMEOUT)
                .filter(|o| o.success)
                .map(|o| parse_opencode_models(&o.stdout))
                .unwrap_or_default(),
            AiProviderId::Claude | AiProviderId::Codex => Vec::new(),
        },
        Err(_) => Vec::new(),
    };
    if dynamic.is_empty() {
        static_models(id)
    } else {
        lock_cache(model_cache()).insert(key, dynamic.clone(), Instant::now());
        dynamic
    }
}

fn resolve_custom_path(custom: &str) -> Option<PathBuf> {
    let trimmed = custom.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = PathBuf::from(trimmed);
    if candidate.is_file() {
        return Some(candidate);
    }
    which::which(trimmed).ok()
}

pub fn resolve_binary(id: AiProviderId, custom_binary_path: Option<&str>) -> Result<PathBuf, String> {
    if let Some(custom) = custom_binary_path.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(path) = resolve_custom_path(custom) {
            return Ok(path);
        }
        return Err(format!(
            "Custom binary for {} was not found at `{}`. {}",
            display_name(id),
            custom,
            install_hint(id)
        ));
    }

    which::which(binary_name(id)).map_err(|_| {
        format!(
            "{} CLI (`{}`) was not found on PATH. {}",
            display_name(id),
            binary_name(id),
            install_hint(id)
        )
    })
}

pub fn detect_providers(custom_paths: Option<&HashMap<String, String>>) -> Vec<AiProviderInfo> {
    std::thread::scope(|scope| {
        let handles: Vec<_> = PROVIDER_ORDER
            .iter()
            .map(|&id| scope.spawn(move || detect_provider(id, custom_paths)))
            .collect();
        handles
            .into_iter()
            .enumerate()
            .map(|(idx, handle)| {
                handle
                    .join()
                    .unwrap_or_else(|_| unavailable_provider(PROVIDER_ORDER[idx]))
            })
            .collect()
    })
}

fn unavailable_provider(id: AiProviderId) -> AiProviderInfo {
    AiProviderInfo {
        id,
        display_name: display_name(id).to_string(),
        binary_name: binary_name(id).to_string(),
        resolved_path: None,
        available: false,
        version: None,
        install_hint: Some(install_hint(id).to_string()),
        authenticated: None,
        auth_hint: None,
    }
}

fn custom_path_for(
    id: AiProviderId,
    custom_paths: Option<&HashMap<String, String>>,
) -> Option<String> {
    let map = custom_paths?;
    let key = provider_key(id);
    map.get(key)
        .or_else(|| map.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn detect_provider(
    id: AiProviderId,
    custom_paths: Option<&HashMap<String, String>>,
) -> AiProviderInfo {
    let custom = custom_path_for(id, custom_paths);
    let mut install_hint_override = None;

    let resolved = if let Some(custom_path) = custom.as_deref() {
        match resolve_custom_path(custom_path) {
            Some(path) => Some(path),
            None => {
                install_hint_override = Some(format!(
                    "Custom path `{custom_path}` for {} was not found. {}",
                    display_name(id),
                    install_hint(id)
                ));
                None
            }
        }
    } else {
        which::which(binary_name(id)).ok()
    };

    let version = resolved.as_deref().and_then(probe_version);
    let available = resolved.is_some();
    let (authenticated, auth_hint) = match resolved.as_deref() {
        Some(path) => probe_authentication(id, path),
        None => (None, None),
    };

    AiProviderInfo {
        id,
        display_name: display_name(id).to_string(),
        binary_name: binary_name(id).to_string(),
        resolved_path: resolved.map(|p| p.to_string_lossy().into_owned()),
        available,
        version,
        install_hint: if available {
            None
        } else {
            Some(install_hint_override.unwrap_or_else(|| install_hint(id).to_string()))
        },
        authenticated,
        auth_hint,
    }
}

struct ProbeOutput {
    success: bool,
    stdout: String,
    stderr: String,
}

fn run_probe(path: &Path, args: &[&str], timeout: Duration) -> Option<ProbeOutput> {
    let mut command = Command::new(path);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    pty_manager::configure_new_process_group(&mut command);
    let mut child = command.spawn().ok()?;
    let pid = child.id();

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let stdout_thread = std::thread::spawn(move || read_pipe(stdout_pipe));
    let stderr_thread = std::thread::spawn(move || read_pipe(stderr_pipe));

    let deadline = Instant::now() + timeout;
    let mut status = None;
    loop {
        match child.try_wait() {
            Ok(Some(exit_status)) => {
                status = Some(exit_status);
                break;
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => break,
        }
    }

    pty_manager::terminate_process_group(pid);
    if status.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }

    let stdout = stdout_thread.join().unwrap_or_default();
    let stderr = stderr_thread.join().unwrap_or_default();
    status.map(|exit_status| ProbeOutput {
        success: exit_status.success(),
        stdout,
        stderr,
    })
}

fn probe_version(path: &Path) -> Option<String> {
    let output = run_probe(path, &["--version"], VERSION_PROBE_TIMEOUT)?;
    let candidate = if output.stdout.trim().is_empty() {
        output.stderr
    } else {
        output.stdout
    };
    let line = candidate.lines().map(str::trim).find(|l| !l.is_empty())?;
    let version: String = line.chars().take(160).collect();
    if version.is_empty() {
        None
    } else {
        Some(version.trim_end_matches('\r').to_string())
    }
}

fn read_pipe(pipe: Option<impl Read>) -> String {
    let Some(mut pipe) = pipe else {
        return String::new();
    };
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut truncated = false;
    loop {
        match pipe.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                let remaining = MAX_PIPE_BYTES.saturating_sub(buf.len());
                if remaining > 0 {
                    let take = n.min(remaining);
                    buf.extend_from_slice(&chunk[..take]);
                    if take < n {
                        truncated = true;
                    }
                } else {
                    truncated = true;
                }
            }
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    if truncated {
        match buf.iter().rposition(|&byte| byte == b'\n') {
            Some(last_newline) => buf.truncate(last_newline + 1),
            None => buf.clear(),
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

fn probe_authentication(id: AiProviderId, path: &Path) -> (Option<bool>, Option<String>) {
    match id {
        AiProviderId::Claude => {
            let Some(output) = run_probe(path, &["auth", "status"], AUTH_PROBE_TIMEOUT) else {
                return (None, None);
            };
            let logged_in = serde_json::from_str::<serde_json::Value>(output.stdout.trim())
                .ok()
                .and_then(|v| v.get("loggedIn").and_then(serde_json::Value::as_bool));
            match logged_in {
                Some(true) => (Some(true), None),
                Some(false) => (
                    Some(false),
                    Some("Claude Code is installed but not logged in.".to_string()),
                ),
                None => (None, None),
            }
        }
        AiProviderId::Codex | AiProviderId::Agy | AiProviderId::OpenCode => (None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_verified_prompt_args_for_all_providers() {
        let claude = build_prompt_args_with_model(AiProviderId::Claude, "edit", Some("sonnet"));
        assert!(claude.contains(&"stream-json".to_string()));
        assert!(claude.contains(&"--model".to_string()));

        let codex = build_prompt_args(AiProviderId::Codex, "edit");
        assert_eq!(codex, vec!["exec", "--json", "edit"]);

        let agy = build_prompt_args(AiProviderId::Agy, "edit");
        assert!(agy.contains(&"--print=edit".to_string()));

        let oc = build_prompt_args(AiProviderId::OpenCode, "edit");
        assert!(oc.contains(&"--standalone".to_string()));
    }
}
