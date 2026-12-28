//! AI coding agent provider metadata, CLI adapters and binary auto-detection.

use std::collections::{HashMap, HashSet};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::models::agent::{AiModelInfo, AiProviderId, AiProviderInfo};

use super::pty_manager;

/// Stable provider order used by detection results and the UI.
pub const PROVIDER_ORDER: [AiProviderId; 4] = [
    AiProviderId::Claude,
    AiProviderId::Codex,
    AiProviderId::Agy,
    AiProviderId::OpenCode,
];

const VERSION_PROBE_TIMEOUT: Duration = Duration::from_millis(2000);
const AUTH_PROBE_TIMEOUT: Duration = Duration::from_millis(1500);
const MODEL_LIST_TIMEOUT: Duration = Duration::from_millis(20_000);
/// Maximum captured bytes per probe pipe (model catalogs can exceed 4 KB).
const MAX_PIPE_BYTES: usize = 64 * 1024;
/// Live model-catalog results are cached in-memory for five minutes.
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

/// Exact verified prompt-mode flags for each provider CLI.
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

/// Prompt-mode args with an optional provider-specific model override.
/// Empty/whitespace models keep the provider CLI's configured default.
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

/// Interactive PTY mode launches the provider binary directly (no prompt args).
pub fn build_interactive_args(_id: AiProviderId) -> Vec<String> {
    Vec::new()
}

/// Guided account sign-in arguments. The Assistant panel runs these inside a
/// hidden PTY and renders the flow as a step-by-step modal instead of a
/// terminal. `target` is only used by providers that need an integration id.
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
            model(
                "sonnet",
                "Claude Sonnet",
                "Latest Claude Sonnet alias",
                true,
            ),
            model("opus", "Claude Opus", "Latest Claude Opus alias", false),
            model("fable", "Claude Fable", "Latest Claude Fable alias", false),
            model("haiku", "Claude Haiku", "Fastest Claude Haiku alias", false),
        ],
        AiProviderId::Codex => vec![
            model(
                "gpt-5.3-codex",
                "GPT-5.3 Codex",
                "Codex-optimized GPT-5.3",
                true,
            ),
            model(
                "gpt-5.3-codex-spark",
                "GPT-5.3 Codex Spark",
                "Fast Codex-optimized GPT-5.3",
                false,
            ),
            model("gpt-5.4", "GPT-5.4", "OpenAI GPT-5.4", false),
            model("gpt-5.4-pro", "GPT-5.4 Pro", "OpenAI GPT-5.4 Pro", false),
        ],
        AiProviderId::Agy => vec![
            model(
                "gemini-4-neon-high",
                "Gemini 4 Neon (High)",
                "Google Gemini 4 Neon (High)",
                true,
            ),
            model(
                "gemini-helium-high",
                "Gemini Helium (High)",
                "Google Gemini Helium (High)",
                false,
            ),
            model(
                "claude-sonnet-5-5-high",
                "Claude Sonnet 5.5 (High)",
                "Anthropic Claude Sonnet 5.5 (High)",
                false,
            ),
            model(
                "claude-opus-5-5-high",
                "Claude Opus 5.5 (High)",
                "Anthropic Claude Opus 5.5 (High)",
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
            model(
                "anthropic/claude-opus-4-1",
                "Claude Opus 4.1",
                "Anthropic via OpenCode",
                false,
            ),
            model("openai/gpt-5", "GPT-5", "OpenAI via OpenCode", false),
            model(
                "google/gemini-3-pro",
                "Gemini 3 Pro",
                "Google via OpenCode",
                false,
            ),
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
        if trimmed.is_empty() || !trimmed.contains('\t') {
            continue;
        }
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
        // Require a non-empty `provider/model[#variant]` id. Single tokens and
        // absolute/leading-slash paths are log noise, not model catalog rows.
        let Some((provider, model_part)) = trimmed.split_once('/') else {
            continue;
        };
        if provider.is_empty() || model_part.is_empty() || model_part.starts_with('/') {
            continue;
        }
        let (base_name, variant) = match model_part.split_once('#') {
            Some((base, variant)) => {
                if base.is_empty() || variant.is_empty() || variant.contains('#') {
                    continue;
                }
                (base, variant)
            }
            None => (model_part, ""),
        };
        if base_name.is_empty() || base_name.ends_with('#') || !seen.insert(trimmed.to_string()) {
            continue;
        }
        let label = if variant.is_empty() {
            base_name.to_string()
        } else {
            format!("{base_name} ({variant})")
        };
        let hint = if variant.is_empty() {
            format!("{provider} via OpenCode")
        } else {
            format!("{provider} via OpenCode · variant {variant}")
        };
        models.push(AiModelInfo {
            id: trimmed.to_string(),
            label,
            hint: Some(hint),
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
        self.entries.retain(|_, entry| {
            now.saturating_duration_since(entry.fetched_at) < self.ttl
        });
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

fn lock_cache(
    cache: &Mutex<ModelCatalogCache>,
) -> std::sync::MutexGuard<'_, ModelCatalogCache> {
    cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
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

struct FetchedModels {
    models: Vec<AiModelInfo>,
    /// True only when the models came from a successful, non-empty live CLI probe.
    live: bool,
}

fn fetch_models(id: AiProviderId, custom_binary_path: Option<&str>) -> FetchedModels {
    let binary = match resolve_binary(id, custom_binary_path) {
        Ok(path) => path,
        Err(_) => {
            return FetchedModels {
                models: static_models(id),
                live: false,
            };
        }
    };
    let dynamic = match id {
        AiProviderId::Agy => run_probe(&binary, &["models"], MODEL_LIST_TIMEOUT)
            .filter(|output| output.success)
            .map(|output| parse_agy_models(&output.stdout))
            .unwrap_or_default(),
        AiProviderId::OpenCode => run_probe(&binary, &["models"], MODEL_LIST_TIMEOUT)
            .filter(|output| output.success)
            .map(|output| parse_opencode_models(&output.stdout))
            .unwrap_or_default(),
        AiProviderId::Claude | AiProviderId::Codex => Vec::new(),
    };
    if dynamic.is_empty() {
        FetchedModels {
            models: static_models(id),
            live: false,
        }
    } else {
        FetchedModels {
            models: dynamic,
            live: true,
        }
    }
}

fn list_models_with_cache(
    cache: &Mutex<ModelCatalogCache>,
    id: AiProviderId,
    custom_binary_path: Option<&str>,
    force_refresh: bool,
) -> Vec<AiModelInfo> {
    let key = model_cache_key(id, custom_binary_path);
    if !force_refresh {
        let guard = lock_cache(cache);
        if let Some(models) = guard.get(&key, Instant::now()) {
            return models;
        }
    }
    let fetched = fetch_models(id, custom_binary_path);
    // Only cache successful live catalogs. Failed/empty probes and static
    // fallbacks must recover as soon as auth/network/binary state changes.
    if fetched.live && !fetched.models.is_empty() {
        let mut guard = lock_cache(cache);
        guard.insert(key, fetched.models.clone(), Instant::now());
    }
    fetched.models
}

/// Clear the in-memory model catalog cache (e.g. after an account change).
pub fn clear_model_cache() {
    let mut guard = lock_cache(model_cache());
    guard.clear();
}

/// List models offered by a provider. Providers with a model-listing command
/// (`agy models`, `opencode models`) are queried live and cached for five
/// minutes; the rest use the curated catalog. Always returns at least the
/// static catalog on failure.
pub fn list_models(id: AiProviderId, custom_binary_path: Option<&str>) -> Vec<AiModelInfo> {
    list_models_with_cache(model_cache(), id, custom_binary_path, false)
}

/// Same as [`list_models`], optionally bypassing the five-minute TTL cache.
pub fn list_models_with_refresh(
    id: AiProviderId,
    custom_binary_path: Option<&str>,
    force_refresh: bool,
) -> Vec<AiModelInfo> {
    list_models_with_cache(model_cache(), id, custom_binary_path, force_refresh)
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

/// Resolve an executable for a provider, honoring an optional custom binary override.
pub fn resolve_binary(id: AiProviderId, custom_binary_path: Option<&str>) -> Result<PathBuf, String> {
    if let Some(custom) = custom_binary_path {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            if let Some(path) = resolve_custom_path(trimmed) {
                return Ok(path);
            }
            return Err(format!(
                "Custom binary for {} was not found at `{}`. {}",
                display_name(id),
                trimmed,
                install_hint(id)
            ));
        }
    }

    match which::which(binary_name(id)) {
        Ok(path) => Ok(path),
        Err(_) => Err(format!(
            "{} CLI (`{}`) was not found on PATH. {}",
            display_name(id),
            binary_name(id),
            install_hint(id)
        )),
    }
}

/// Detect all providers concurrently in stable order without ever panicking on
/// missing binaries. Each provider is probed on its own thread so detection is
/// bounded by the slowest single CLI (not the sum of all four).
pub fn detect_providers(custom_paths: Option<&HashMap<String, String>>) -> Vec<AiProviderInfo> {
    std::thread::scope(|scope| {
        let handles: Vec<_> = PROVIDER_ORDER
            .iter()
            .map(|&id| scope.spawn(move || detect_provider(id, custom_paths)))
            .collect();
        handles
            .into_iter()
            .enumerate()
            .map(|(index, handle)| {
                handle
                    .join()
                    .unwrap_or_else(|_| unavailable_provider(PROVIDER_ORDER[index]))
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
    let direct = map
        .get(key)
        .or_else(|| map.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v));
    direct
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn detect_provider(
    id: AiProviderId,
    custom_paths: Option<&HashMap<String, String>>,
) -> AiProviderInfo {
    let custom = custom_path_for(id, custom_paths);
    let mut install_hint_override = None;

    let resolved: Option<PathBuf> = if let Some(custom_path) = custom.as_deref() {
        match resolve_custom_path(custom_path) {
            Some(path) => Some(path),
            None => {
                install_hint_override = Some(format!(
                    "Custom path `{}` for {} was not found or is not executable. {}",
                    custom_path,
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
        resolved_path: resolved.map(|path| path.to_string_lossy().into_owned()),
        available,
        version,
        install_hint: if available {
            None
        } else {
            Some(
                install_hint_override
                    .unwrap_or_else(|| install_hint(id).to_string()),
            )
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
    // Own process group so timeout/exit cleanup also kills grandchildren
    // that would otherwise hold stdout/stderr pipes open forever.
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

    // Terminate every descendant in the probe's process group (both on timeout
    // and after the leader exits) before joining the pipe reader threads.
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
    let line = candidate
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    let mut version: String = line.chars().take(160).collect();
    if version.is_empty() {
        return None;
    }
    if version.ends_with('\r') {
        version.pop();
    }
    Some(version)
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
        // Drop the incomplete trailing line so a mid-line/mid-UTF-8 cut can
        // never be parsed into a bogus model id.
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
            let parsed = serde_json::from_str::<serde_json::Value>(output.stdout.trim()).ok();
            let logged_in = parsed
                .as_ref()
                .and_then(|value| value.get("loggedIn"))
                .and_then(serde_json::Value::as_bool);
            match logged_in {
                Some(true) => (Some(true), None),
                Some(false) => (
                    Some(false),
                    Some(
                        "Claude Code is installed but not logged in. Sign in from the Assistant panel."
                            .to_string(),
                    ),
                ),
                None if output.stdout.contains("Not logged in")
                    || output.stderr.contains("Not logged in") =>
                {
                    (
                        Some(false),
                        Some(
                            "Claude Code is installed but not logged in. Sign in from the Assistant panel."
                                .to_string(),
                        ),
                    )
                }
                None => (None, None),
            }
        }
        AiProviderId::Agy => {
            let Some(output) = run_probe(path, &["login", "--status"], AUTH_PROBE_TIMEOUT) else {
                return (None, None);
            };
            if output.success {
                (Some(true), None)
            } else {
                (
                    Some(false),
                    Some(
                        "Antigravity is installed but not signed in. Sign in from the Assistant panel."
                            .to_string(),
                    ),
                )
            }
        }
        AiProviderId::Codex => {
            let output = run_probe(path, &["login", "status"], AUTH_PROBE_TIMEOUT);
            if let Some(output) = output {
                let combined = format!("{}\n{}", output.stdout, output.stderr).to_lowercase();
                if combined.contains("not logged in")
                    || combined.contains("not signed in")
                    || combined.contains("login required")
                    || combined.contains("no account")
                {
                    return (
                        Some(false),
                        Some(
                            "Codex is installed but not logged in. Sign in from the Assistant panel."
                                .to_string(),
                        ),
                    );
                }
                if output.success
                    && (combined.contains("logged in")
                        || combined.contains("signed in")
                        || combined.contains("chatgpt"))
                {
                    return (Some(true), None);
                }
            }
            let codex_dir = std::env::var("CODEX_HOME")
                .map(PathBuf::from)
                .ok()
                .or_else(|| dirs::home_dir().map(|home| home.join(".codex")));
            let has_auth = codex_dir
                .map(|dir| dir.join("auth.json"))
                .and_then(|file| std::fs::metadata(file).ok())
                .is_some_and(|meta| meta.len() > 2);
            if has_auth {
                (Some(true), None)
            } else {
                (
                    Some(false),
                    Some(
                        "Codex is installed but not logged in. Sign in from the Assistant panel."
                            .to_string(),
                    ),
                )
            }
        }
        AiProviderId::OpenCode => {
            if let Some(output) = run_probe(path, &["auth", "list"], AUTH_PROBE_TIMEOUT) {
                let combined = format!("{}\n{}", output.stdout, output.stderr).to_lowercase();
                if output.success
                    && (combined.contains("stored")
                        || combined.contains("logged in")
                        || combined.contains("authenticated"))
                {
                    return (Some(true), None);
                }
                if combined.contains("no credentials")
                    || combined.contains("not logged in")
                    || combined.trim().is_empty()
                {
                    return (
                        Some(false),
                        Some(
                            "OpenCode is installed but not signed in. Sign in from the Assistant panel."
                                .to_string(),
                        ),
                    );
                }
            }
            let data_dir = std::env::var("XDG_DATA_HOME")
                .map(PathBuf::from)
                .ok()
                .or_else(|| dirs::home_dir().map(|home| home.join(".local").join("share")));
            let has_auth = data_dir
                .map(|dir| dir.join("opencode").join("auth.json"))
                .and_then(|file| std::fs::metadata(file).ok())
                .is_some_and(|meta| meta.len() > 2);
            if has_auth {
                (Some(true), None)
            } else {
                (
                    Some(false),
                    Some(
                        "OpenCode is installed but not signed in. Sign in from the Assistant panel."
                            .to_string(),
                    ),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_prompt_args_match_verified_adapter() {
        assert_eq!(
            build_prompt_args(AiProviderId::Claude, "edit my timeline"),
            vec![
                "-p",
                "edit my timeline",
                "--output-format",
                "stream-json",
                "--verbose",
                "--permission-mode",
                "acceptEdits",
            ]
        );
    }

    #[test]
    fn agy_prompt_args_match_verified_adapter() {
        assert_eq!(
            build_prompt_args(AiProviderId::Agy, "add lower third"),
            vec![
                "--output-format",
                "stream-json",
                "--mode",
                "auto",
                "--print=add lower third",
            ]
        );
    }

    #[test]
    fn opencode_prompt_args_match_verified_adapter() {
        assert_eq!(
            build_prompt_args(AiProviderId::OpenCode, "tighten cut"),
            vec![
                "run",
                "--standalone",
                "--format",
                "json",
                "--auto",
                "tighten cut"
            ]
        );
    }

    #[test]
    fn codex_prompt_args_match_verified_adapter() {
        assert_eq!(
            build_prompt_args(AiProviderId::Codex, "fix timing"),
            vec!["exec", "--json", "fix timing"]
        );
    }

    #[test]
    fn model_override_args_are_forwarded_to_each_provider_cli() {
        assert_eq!(
            build_prompt_args_with_model(AiProviderId::Claude, "edit", Some("opus")),
            vec![
                "-p",
                "edit",
                "--output-format",
                "stream-json",
                "--verbose",
                "--permission-mode",
                "acceptEdits",
                "--model",
                "opus",
            ]
        );
        assert_eq!(
            build_prompt_args_with_model(AiProviderId::Codex, "edit", Some("gpt-5-codex")),
            vec!["exec", "--json", "--model", "gpt-5-codex", "edit"]
        );
        assert_eq!(
            build_prompt_args_with_model(AiProviderId::Agy, "edit", Some("gemini-4-neon-high")),
            vec![
                "--output-format",
                "stream-json",
                "--mode",
                "auto",
                "--model",
                "gemini-4-neon-high",
                "--print=edit",
            ]
        );
        assert_eq!(
            build_prompt_args_with_model(
                AiProviderId::OpenCode,
                "edit",
                Some("anthropic/claude-sonnet-4-5"),
            ),
            vec![
                "run",
                "--standalone",
                "--format",
                "json",
                "--auto",
                "--model",
                "anthropic/claude-sonnet-4-5",
                "edit",
            ]
        );
    }

    #[test]
    fn blank_model_override_matches_default_prompt_args() {
        for id in PROVIDER_ORDER {
            assert_eq!(
                build_prompt_args_with_model(id, "edit", None),
                build_prompt_args(id, "edit")
            );
            assert_eq!(
                build_prompt_args_with_model(id, "edit", Some("   ")),
                build_prompt_args(id, "edit")
            );
        }
    }

    #[test]
    fn interactive_adapters_use_bare_binary() {
        for id in PROVIDER_ORDER {
            assert!(build_interactive_args(id).is_empty());
            assert!(!binary_name(id).is_empty());
        }
        assert_eq!(binary_name(AiProviderId::Claude), "claude");
        assert_eq!(binary_name(AiProviderId::Codex), "codex");
        assert_eq!(binary_name(AiProviderId::Agy), "agy");
        assert_eq!(binary_name(AiProviderId::OpenCode), "opencode");
    }

    #[test]
    fn detect_providers_returns_all_four_in_stable_order() {
        let providers = detect_providers(None);
        let ids: Vec<AiProviderId> = providers.iter().map(|p| p.id).collect();
        assert_eq!(
            ids,
            vec![
                AiProviderId::Claude,
                AiProviderId::Codex,
                AiProviderId::Agy,
                AiProviderId::OpenCode,
            ]
        );
        for provider in &providers {
            assert!(!provider.display_name.is_empty());
            assert!(!provider.binary_name.is_empty());
            if !provider.available {
                assert!(provider.install_hint.is_some());
            }
        }
    }

    #[test]
    fn custom_binary_path_override_is_detected() {
        let temp = tempfile::tempdir().unwrap();
        let script = temp.path().join("fake-claude");
        std::fs::write(&script, "#!/bin/sh\necho 'claude 9.9.9-test'\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&script).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&script, perms).unwrap();
        }

        let mut custom = HashMap::new();
        custom.insert(
            "claude".to_string(),
            script.to_string_lossy().into_owned(),
        );
        let providers = detect_providers(Some(&custom));
        let claude = providers
            .iter()
            .find(|p| p.id == AiProviderId::Claude)
            .unwrap();
        assert!(claude.available);
        assert_eq!(
            claude.resolved_path.as_deref(),
            Some(script.to_string_lossy().as_ref())
        );
        assert_eq!(claude.version.as_deref(), Some("claude 9.9.9-test"));
        assert!(claude.install_hint.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn authentication_probes_report_login_state() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().unwrap();
        let claude_script = temp.path().join("fake-claude");
        std::fs::write(
            &claude_script,
            "#!/bin/sh\nif [ \"$1\" = \"auth\" ] && [ \"$2\" = \"status\" ]; then echo '{\"loggedIn\":false}'; exit 1; fi\necho 'claude 9.9.9-test'\n",
        )
        .unwrap();
        let agy_script = temp.path().join("fake-agy");
        std::fs::write(
            &agy_script,
            "#!/bin/sh\nif [ \"$1\" = \"login\" ] && [ \"$2\" = \"--status\" ]; then echo 'Signed in'; exit 0; fi\necho 'agy 1.5.30'\n",
        )
        .unwrap();
        for script in [&claude_script, &agy_script] {
            let mut perms = std::fs::metadata(script).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(script, perms).unwrap();
        }

        let mut custom = HashMap::new();
        custom.insert(
            "claude".to_string(),
            claude_script.to_string_lossy().into_owned(),
        );
        custom.insert(
            "agy".to_string(),
            agy_script.to_string_lossy().into_owned(),
        );
        let providers = detect_providers(Some(&custom));
        let claude = providers
            .iter()
            .find(|p| p.id == AiProviderId::Claude)
            .unwrap();
        assert!(claude.available);
        assert_eq!(claude.authenticated, Some(false));
        assert!(claude
            .auth_hint
            .as_deref()
            .unwrap_or_default()
            .contains("not logged in"));

        let agy = providers
            .iter()
            .find(|p| p.id == AiProviderId::Agy)
            .unwrap();
        assert!(agy.available);
        assert_eq!(agy.authenticated, Some(true));
        assert!(agy.auth_hint.is_none());
    }

    #[test]
    fn missing_custom_binary_reports_clean_unavailable_status() {
        let mut custom = HashMap::new();
        custom.insert(
            "codex".to_string(),
            "/definitely/not/a/real/codex-binary".to_string(),
        );
        let providers = detect_providers(Some(&custom));
        let codex = providers
            .iter()
            .find(|p| p.id == AiProviderId::Codex)
            .unwrap();
        assert!(!codex.available);
        assert!(codex.resolved_path.is_none());
        let hint = codex.install_hint.as_deref().unwrap_or_default();
        assert!(hint.contains("codex"));
    }

    #[test]
    fn login_args_are_guided_for_every_provider() {
        assert_eq!(
            build_login_args(AiProviderId::Claude, None),
            vec!["auth", "login"]
        );
        assert_eq!(build_login_args(AiProviderId::Codex, None), vec!["login"]);
        assert_eq!(
            build_login_args(AiProviderId::Agy, None),
            vec!["login", "--no-browser"]
        );
        assert_eq!(
            build_login_args(AiProviderId::OpenCode, Some("anthropic")),
            vec!["auth", "login", "anthropic"]
        );
        // Unsafe target values are ignored.
        assert_eq!(
            build_login_args(AiProviderId::OpenCode, Some("bad target; rm -rf")),
            vec!["auth", "login"]
        );
    }

    #[test]
    fn live_model_list_output_is_parsed_and_recommended() {
        let agy = parse_agy_models(
            "Fetching available models...\ngemini-helium-high\tGemini Helium (High)\ngemini-4-hydrogen-low\tGemini Hydrogen (Low)\n",
        );
        assert_eq!(agy.len(), 2);
        assert_eq!(agy[0].id, "gemini-helium-high");
        assert_eq!(agy[0].label, "Gemini Helium (High)");
        assert!(agy[0].recommended);
        assert!(!agy[1].recommended);

        let opencode = parse_opencode_models(
            "opencode/deepseek-v4.1-flash-free\nopencode/big-pickle\n",
        );
        assert_eq!(opencode.len(), 2);
        assert_eq!(opencode[0].id, "opencode/deepseek-v4.1-flash-free");
        assert_eq!(opencode[0].label, "deepseek-v4.1-flash-free");
        assert!(opencode[0].recommended);

        let fallback = list_models(AiProviderId::Claude, Some("/no/such/claude"));
        assert!(fallback.len() >= 3);
        assert_eq!(fallback[0].id, "sonnet");
        assert!(fallback[0].recommended);
    }

    #[test]
    fn opencode_variants_and_static_fallbacks_are_understood() {
        let variants = parse_opencode_models(
            "Fetching models...\nopencode/deepseek-v4.1-flash-free#max\nopencode/deepseek-v4.1-flash-free#high\nopencode/deepseek-v4.1-flash-free#max\nhttps://example.com/model\n",
        );
        assert_eq!(variants.len(), 2);
        assert_eq!(variants[0].id, "opencode/deepseek-v4.1-flash-free#max");
        assert_eq!(variants[0].label, "deepseek-v4.1-flash-free (max)");
        assert!(variants[0]
            .hint
            .as_deref()
            .unwrap_or_default()
            .contains("variant max"));
        assert!(variants[0].recommended);
        assert_eq!(variants[1].id, "opencode/deepseek-v4.1-flash-free#high");

        assert_eq!(
            build_prompt_args_with_model(
                AiProviderId::OpenCode,
                "edit",
                Some("opencode/deepseek-v4.1-flash-free#high"),
            ),
            vec![
                "run",
                "--standalone",
                "--format",
                "json",
                "--auto",
                "--model",
                "opencode/deepseek-v4.1-flash-free#high",
                "edit",
            ]
        );

        let claude = static_models(AiProviderId::Claude);
        let claude_ids: Vec<&str> = claude.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(claude_ids[0], "sonnet");
        assert!(claude_ids.contains(&"fable"));
        assert!(claude[0].recommended);

        let codex = static_models(AiProviderId::Codex);
        assert!(codex
            .iter()
            .any(|m| m.id == "gpt-5.3-codex" && m.recommended));
        assert!(codex.iter().any(|m| m.id == "gpt-5.4"));

        let agy = static_models(AiProviderId::Agy);
        let agy_ids: Vec<&str> = agy.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(agy_ids[0], "gemini-4-neon-high");
        assert!(agy[0].recommended);
        assert!(agy_ids.contains(&"gemini-helium-high"));
        assert!(agy_ids.contains(&"claude-sonnet-5-5-high"));
        assert!(!agy_ids.iter().any(|id| id.starts_with("gemini-3")));
    }

    #[test]
    fn model_parsers_reject_noise_and_deduplicate_ids() {
        let opencode = parse_opencode_models(
            "Loading...\n\
             /home/user/.config/opencode/config.json\n\
             opencode/model#\n\
             opencode/model\n\
             opencode/model\n\
             opencode/model#max\n\
             opencode/model#max\n\
             opencode//bad\n\
             opencode/model#max#extra\n\
             openremote/anthropic/claude-sonnet-4-5\n\
             openremote/anthropic/claude-sonnet-4-5\n",
        );
        let ids: Vec<&str> = opencode.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "opencode/model",
                "opencode/model#max",
                "openremote/anthropic/claude-sonnet-4-5",
            ]
        );
        assert!(opencode[0].recommended);
        assert_eq!(opencode[0].hint.as_deref(), Some("opencode via OpenCode"));
        assert_eq!(
            opencode[1].label,
            "model (max)"
        );

        let agy = parse_agy_models(
            "Fetching available models...\n\
             gemini-4-neon-high\tGemini Neon (High)\n\
             gemini-4-neon-high\tDuplicate Label\n\
             gemini-helium-high\tGemini Helium (High)\n\
             gemini-helium-high\tAgain\n",
        );
        let ids: Vec<&str> = agy.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["gemini-4-neon-high", "gemini-helium-high"]);
        assert_eq!(agy[0].label, "Gemini Neon (High)");
        assert!(agy[0].recommended);
    }

    #[test]
    fn read_pipe_reads_large_model_catalogs_up_to_64kb() {
        let catalog = "model-line\n".repeat(2500); // ~27.5 KB
        let read = read_pipe(Some(catalog.as_bytes()));
        assert_eq!(read.len(), catalog.len());
    }

    #[test]
    fn read_pipe_drops_incomplete_trailing_line_when_capped() {
        let line = "opencode/model-long-enough-to-fill-the-pipe\n";
        let mut oversized = String::new();
        while oversized.len() <= MAX_PIPE_BYTES + line.len() {
            oversized.push_str(line);
        }
        let capped = read_pipe(Some(oversized.as_bytes()));
        assert!(capped.len() <= MAX_PIPE_BYTES);
        assert!(capped.ends_with('\n'));
        assert!(capped.lines().all(|row| row == line.trim_end()));
        let parsed = parse_opencode_models(&capped);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "opencode/model-long-enough-to-fill-the-pipe");

        // A multi-byte character split across the byte cap never leaks a
        // replacement char or partial line into the parsed catalog.
        let mut unicode_overflow = String::new();
        let unit = "opencode/model\n";
        while unicode_overflow.len() + unit.len() < MAX_PIPE_BYTES - 8 {
            unicode_overflow.push_str(unit);
        }
        while unicode_overflow.len() < MAX_PIPE_BYTES - 1 {
            unicode_overflow.push('a');
        }
        unicode_overflow.push('—');
        unicode_overflow.push_str("\nopencode/after\n");
        let capped = read_pipe(Some(unicode_overflow.as_bytes()));
        assert!(capped.len() <= MAX_PIPE_BYTES);
        assert!(!capped.contains('\u{FFFD}'));
        assert!(capped.ends_with("opencode/model\n"));
        assert!(parse_opencode_models(&capped)
            .iter()
            .all(|model| model.id == "opencode/model"));

        let no_newline = "x".repeat(MAX_PIPE_BYTES + 4096);
        assert_eq!(read_pipe(Some(no_newline.as_bytes())), "");
    }

    #[cfg(unix)]
    #[test]
    fn model_cache_never_caches_static_or_failed_fetches() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().unwrap();
        let counter = temp.path().join("calls.txt");
        let fail_flag = temp.path().join("fail.flag");
        std::fs::write(&fail_flag, "1").unwrap();
        let script = temp.path().join("fake-opencode");
        let body = format!(
            "#!/bin/sh\nif [ \"$1\" = \"models\" ]; then echo x >> '{}'; if [ -f '{}' ]; then exit 1; fi; echo 'opencode/live-model'; exit 0; fi\nexit 0\n",
            counter.display(),
            fail_flag.display()
        );
        std::fs::write(&script, body).unwrap();
        let mut perms = std::fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).unwrap();
        let path = script.to_string_lossy().into_owned();
        let calls = || {
            std::fs::read_to_string(&counter)
                .map(|text| text.lines().count())
                .unwrap_or(0)
        };

        let cache = Mutex::new(ModelCatalogCache::new(Duration::from_secs(300)));
        let failed = list_models_with_cache(
            &cache,
            AiProviderId::OpenCode,
            Some(path.as_str()),
            false,
        );
        assert!(!failed.iter().any(|model| model.id == "opencode/live-model"));
        assert_eq!(calls(), 1);
        assert!(cache.lock().unwrap().entries.is_empty());

        let failed_again = list_models_with_cache(
            &cache,
            AiProviderId::OpenCode,
            Some(path.as_str()),
            false,
        );
        assert_eq!(failed_again, failed);
        assert_eq!(calls(), 2, "failed probe must not be cached");
        assert!(cache.lock().unwrap().entries.is_empty());

        std::fs::remove_file(&fail_flag).unwrap();
        let live = list_models_with_cache(
            &cache,
            AiProviderId::OpenCode,
            Some(path.as_str()),
            false,
        );
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].id, "opencode/live-model");
        assert_eq!(calls(), 3);
        assert_eq!(cache.lock().unwrap().entries.len(), 1);

        let cached = list_models_with_cache(
            &cache,
            AiProviderId::OpenCode,
            Some(path.as_str()),
            false,
        );
        assert_eq!(cached, live);
        assert_eq!(calls(), 3);

        // Missing binaries also yield uncached static fallbacks.
        let missing_cache = Mutex::new(ModelCatalogCache::new(Duration::from_secs(300)));
        let first = list_models_with_cache(
            &missing_cache,
            AiProviderId::Agy,
            Some("/definitely/missing/agy"),
            false,
        );
        let second = list_models_with_cache(
            &missing_cache,
            AiProviderId::Agy,
            Some("/definitely/missing/agy"),
            false,
        );
        assert_eq!(first, second);
        assert_eq!(first[0].id, "gemini-4-neon-high");
        assert!(missing_cache.lock().unwrap().entries.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn run_probe_kills_process_group_and_never_hangs_on_grandchildren() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().unwrap();
        let make_script = |name: &str, body: &str| {
            let path = temp.path().join(name);
            std::fs::write(&path, body).unwrap();
            let mut perms = std::fs::metadata(&path).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&path, perms).unwrap();
            path
        };

        // Timeout path: foreground + background grandchildren hold pipes open.
        let hanging = make_script(
            "hanging-wrapper",
            "#!/bin/sh\nsleep 30 &\nsleep 30\n",
        );
        let started = Instant::now();
        let result = run_probe(&hanging, &["--version"], Duration::from_millis(150));
        let elapsed = started.elapsed();
        assert!(result.is_none());
        assert!(
            elapsed < Duration::from_secs(2),
            "run_probe hung for {elapsed:?} on orphaned pipe holders"
        );

        // Normal-exit path: a background grandchild must not hold joins open.
        let lingering = make_script(
            "lingering-wrapper",
            "#!/bin/sh\nsleep 30 &\nexit 0\n",
        );
        let started = Instant::now();
        let result = run_probe(&lingering, &["--version"], Duration::from_secs(5));
        let elapsed = started.elapsed();
        assert!(
            result.is_some_and(|output| output.success),
            "wrapper should finish successfully"
        );
        assert!(
            elapsed < Duration::from_secs(2),
            "run_probe hung for {elapsed:?} waiting on orphaned pipes"
        );
    }

    #[cfg(unix)]
    #[test]
    fn model_cache_respects_ttl_and_force_refresh() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().unwrap();
        let counter = temp.path().join("calls.txt");
        let script = temp.path().join("fake-opencode");
        let body = format!(
            "#!/bin/sh\nif [ \"$1\" = \"models\" ]; then echo x >> '{}'; echo 'opencode/model-a'; echo 'opencode/model-b#high'; exit 0; fi\nexit 0\n",
            counter.display()
        );
        std::fs::write(&script, body).unwrap();
        let mut perms = std::fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).unwrap();
        let path = script.to_string_lossy().into_owned();

        let cache = Mutex::new(ModelCatalogCache::new(Duration::from_millis(60)));
        let first = list_models_with_cache(
            &cache,
            AiProviderId::OpenCode,
            Some(path.as_str()),
            false,
        );
        assert_eq!(first.len(), 2);
        assert_eq!(first[1].id, "opencode/model-b#high");
        let calls = || std::fs::read_to_string(&counter).unwrap().lines().count();
        assert_eq!(calls(), 1);

        let cached = list_models_with_cache(
            &cache,
            AiProviderId::OpenCode,
            Some(path.as_str()),
            false,
        );
        assert_eq!(cached, first);
        assert_eq!(calls(), 1);

        let forced = list_models_with_cache(
            &cache,
            AiProviderId::OpenCode,
            Some(path.as_str()),
            true,
        );
        assert_eq!(forced, first);
        assert_eq!(calls(), 2);

        std::thread::sleep(Duration::from_millis(90));
        let refreshed = list_models_with_cache(
            &cache,
            AiProviderId::OpenCode,
            Some(path.as_str()),
            false,
        );
        assert_eq!(refreshed, first);
        assert_eq!(calls(), 3);
    }

    #[cfg(unix)]
    #[test]
    fn detect_providers_probes_all_clis_in_parallel() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().unwrap();
        let mut custom = HashMap::new();
        for id in PROVIDER_ORDER {
            let script = temp.path().join(format!("fake-{}", provider_key(id)));
            std::fs::write(
                &script,
                "#!/bin/sh\nsleep 0.3\nif [ \"$1\" = \"--version\" ]; then echo 'fake 1.0.0'; exit 0; fi\nif [ \"$2\" = \"status\" ]; then echo '{\"loggedIn\":true}'; exit 0; fi\nexit 0\n",
            )
            .unwrap();
            let mut perms = std::fs::metadata(&script).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&script, perms).unwrap();
            custom.insert(
                provider_key(id).to_string(),
                script.to_string_lossy().into_owned(),
            );
        }

        let started = Instant::now();
        let providers = detect_providers(Some(&custom));
        let elapsed = started.elapsed();
        assert_eq!(providers.len(), 4);
        assert!(providers.iter().all(|provider| provider.available));
        // Sequential probing would take ~2.4s (4 providers x 2 probes x 0.3s).
        assert!(
            elapsed < Duration::from_millis(1800),
            "parallel detection took {elapsed:?}"
        );
    }

    #[test]
    fn resolve_binary_error_is_actionable_for_missing_override() {
        let err = resolve_binary(AiProviderId::Codex, Some("/no/such/codex")).unwrap_err();
        assert!(err.contains("Codex"));
        assert!(err.contains("/no/such/codex"));
        assert!(err.contains("not found"));
    }
}
