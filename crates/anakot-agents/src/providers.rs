//! AI coding agent provider metadata, CLI adapters, binary detection, and model catalog.

use std::collections::{HashMap, HashSet};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use anakot_core::{AiModelInfo, AiProviderId, AiProviderInfo, AiThinkingLevelInfo};

use super::pty_manager;

pub const PROVIDER_ORDER: [AiProviderId; 4] = [
    AiProviderId::Claude,
    AiProviderId::Codex,
    AiProviderId::Agy,
    AiProviderId::OpenCode,
];

const VERSION_PROBE_TIMEOUT: Duration = Duration::from_millis(2000);
const AUTH_PROBE_TIMEOUT: Duration = Duration::from_millis(3500);
const MODEL_LIST_TIMEOUT: Duration = Duration::from_millis(8_000);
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
    build_prompt_args_with_options(id, prompt, model, None, &[])
}

/// Build provider-specific CLI arguments including optional model, per-provider
/// thinking / reasoning effort level, and attached image/file paths.
pub fn build_prompt_args_with_options(
    id: AiProviderId,
    prompt: &str,
    model: Option<&str>,
    thinking_level: Option<&str>,
    files: &[String],
) -> Vec<String> {
    let model = model
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let thinking = thinking_level
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_ascii_lowercase());

    match id {
        AiProviderId::Claude => {
            let mut args = vec![
                "-p".to_string(),
                prompt.to_string(),
                "--output-format".to_string(),
                "stream-json".to_string(),
                "--verbose".to_string(),
                "--permission-mode".to_string(),
                "acceptEdits".to_string(),
            ];
            if let Some(m) = model {
                args.push("--model".to_string());
                args.push(m);
            }
            if let Some(level) = thinking.as_deref() {
                if matches!(level, "low" | "medium" | "high" | "max") {
                    args.push("--effort".to_string());
                    args.push(level.to_string());
                }
            }
            args
        }
        AiProviderId::Agy => {
            let mut args = vec![
                "--output-format".to_string(),
                "stream-json".to_string(),
                "--mode".to_string(),
                "auto".to_string(),
            ];
            if let Some(m) = model {
                args.push("--model".to_string());
                args.push(m);
            }
            if let Some(level) = thinking.as_deref() {
                let mapped = if level == "off" { "none" } else { level };
                if matches!(mapped, "none" | "low" | "medium" | "high" | "xhigh" | "max") {
                    args.push("--effort".to_string());
                    args.push(mapped.to_string());
                }
            }
            args.push(format!("--print={prompt}"));
            args
        }
        AiProviderId::OpenCode => {
            let mut args = vec![
                "run".to_string(),
                "--standalone".to_string(),
                "--format".to_string(),
                "json".to_string(),
                "--auto".to_string(),
            ];
            if let Some(level) = thinking.as_deref() {
                if !matches!(level, "off" | "none") {
                    args.push("--thinking".to_string());
                }
            }
            if let Some(m) = model {
                args.push("--model".to_string());
                args.push(m);
            }
            for file in files {
                let trimmed = file.trim();
                if !trimmed.is_empty() {
                    args.push("--file".to_string());
                    args.push(trimmed.to_string());
                }
            }
            args.push(prompt.to_string());
            args
        }
        AiProviderId::Codex => {
            let mut args = vec!["exec".to_string(), "--json".to_string()];
            if let Some(m) = model {
                args.push("--model".to_string());
                args.push(m);
            }
            if let Some(level) = thinking.as_deref() {
                if matches!(level, "low" | "medium" | "high" | "xhigh") {
                    args.push("-c".to_string());
                    args.push(format!("model_reasoning_effort=\"{level}\""));
                }
            }
            args.push(prompt.to_string());
            args
        }
    }
}

pub fn build_interactive_args(_id: AiProviderId) -> Vec<String> {
    Vec::new()
}

pub fn build_login_args(id: AiProviderId, target: Option<&str>) -> Vec<String> {
    match id {
        AiProviderId::Claude => vec!["auth".to_string(), "login".to_string()],
        AiProviderId::Codex => vec!["login".to_string()],
        AiProviderId::Agy => vec!["login".to_string()],
        AiProviderId::OpenCode => {
            let mut args = vec![
                "auth".to_string(),
                "login".to_string(),
                "--standalone".to_string(),
            ];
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

pub fn build_logout_args(id: AiProviderId) -> Vec<String> {
    match id {
        AiProviderId::Claude => vec!["auth".to_string(), "logout".to_string()],
        AiProviderId::Codex => vec!["logout".to_string()],
        AiProviderId::Agy => vec!["logout".to_string()],
        AiProviderId::OpenCode => vec![
            "auth".to_string(),
            "logout".to_string(),
            "--standalone".to_string(),
        ],
    }
}

/// Provider- and model-specific thinking / reasoning effort levels.
pub fn thinking_levels_for(id: AiProviderId, model_id: Option<&str>) -> Vec<AiThinkingLevelInfo> {
    let lvl = |id: &str, label: &str, hint: &str, recommended: bool| AiThinkingLevelInfo {
        id: id.to_string(),
        label: label.to_string(),
        hint: Some(hint.to_string()),
        recommended,
    };
    let model_lower = model_id.unwrap_or("").to_ascii_lowercase();
    match id {
        AiProviderId::Claude => {
            let mut levels = vec![
                lvl("off", "Off", "Direct response without extended thinking", false),
                lvl("low", "Low", "Light reasoning for quick edits", false),
                lvl("medium", "Medium", "Balanced reasoning & speed", true),
                lvl("high", "High", "Deep multi-scene planning", false),
            ];
            if !model_lower.contains("haiku") {
                levels.push(lvl("max", "Max", "Maximum Claude reasoning budget", false));
            }
            levels
        }
        AiProviderId::Codex => vec![
            lvl("low", "Low", "Fast Codex reasoning effort", false),
            lvl("medium", "Medium", "Balanced Codex reasoning", true),
            lvl("high", "High", "Deep Codex code & timeline planning", false),
            lvl("xhigh", "XHigh", "Maximum Codex reasoning effort", false),
        ],
        AiProviderId::Agy => vec![
            lvl("none", "None", "No extra reasoning budget", false),
            lvl("low", "Low", "Quick edits & light reasoning", false),
            lvl("medium", "Medium", "Balanced Antigravity reasoning", false),
            lvl("high", "High", "Deep Antigravity reasoning", true),
            lvl("xhigh", "XHigh", "Extended Antigravity reasoning", false),
            lvl("max", "Max", "Maximum Antigravity effort", false),
        ],
        AiProviderId::OpenCode => vec![
            lvl("off", "Off", "Standard OpenCode response", false),
            lvl("low", "Low", "Show light OpenCode thinking", false),
            lvl("medium", "Medium", "Balanced OpenCode thinking", true),
            lvl("high", "High", "Detailed OpenCode reasoning", false),
            lvl("max", "Max", "Maximum OpenCode thinking", false),
        ],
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
                "opencode/big-pickle",
                "big-pickle",
                "OpenCode built-in model",
                true,
            ),
            model(
                "opencode/deepseek-v4.1-flash-free",
                "deepseek-v4.1-flash-free",
                "OpenCode free model",
                false,
            ),
            model(
                "opencode/mimo-v2.6-flash-free",
                "mimo-v2.6-flash-free",
                "OpenCode free model",
                false,
            ),
            model(
                "opencode/nemotron-3.5-super-vl-free",
                "nemotron-3.5-super-vl-free",
                "OpenCode vision model",
                false,
            ),
            model(
                "opencode/subq-savant-1.4-free",
                "subq-savant-1.4-free",
                "OpenCode free model",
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

/// Instant non-blocking lookup returning cached models if warm, otherwise static
/// defaults (never spawns a subprocess on the UI thread).
pub fn cached_or_static_models(
    id: AiProviderId,
    custom_binary_path: Option<&str>,
) -> Vec<AiModelInfo> {
    let key = model_cache_key(id, custom_binary_path);
    if let Some(models) = lock_cache(model_cache()).get(&key, Instant::now()) {
        return models;
    }
    static_models(id)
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
            AiProviderId::OpenCode => {
                run_probe(&binary, &["models", "--standalone"], MODEL_LIST_TIMEOUT)
                    .filter(|o| o.success)
                    .map(|o| parse_opencode_models(&o.stdout))
                    .unwrap_or_default()
            }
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

fn home_local_bin(name: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let p = PathBuf::from(home).join(".local").join("bin").join(name);
    if p.is_file() {
        Some(p)
    } else {
        None
    }
}

/// Resolve the headless OpenCode CLI binary, avoiding the GUI desktop wrapper
/// (`/usr/bin/opencode` -> `opencode-rune`) when `/usr/share/opencode/opencode-cli`
/// or `opencode-cli` is installed.
fn resolve_opencode_cli() -> Option<PathBuf> {
    if let Ok(path) = which::which("opencode-cli") {
        return Some(path);
    }
    if let Some(p) = home_local_bin("opencode-cli") {
        return Some(p);
    }
    let bundled_cli = PathBuf::from("/usr/share/opencode/opencode-cli");
    if let Ok(path) = which::which("opencode") {
        // On Linux desktop installs, `/usr/bin/opencode` is `opencode-rune` (GUI app),
        // while the real headless CLI lives at `/usr/share/opencode/opencode-cli`.
        if bundled_cli.is_file() && path == Path::new("/usr/bin/opencode") {
            return Some(bundled_cli);
        }
        return Some(path);
    }
    if let Some(home) = std::env::var_os("HOME") {
        let user_oc = PathBuf::from(home).join(".opencode").join("bin").join("opencode");
        if user_oc.is_file() {
            return Some(user_oc);
        }
    }
    if bundled_cli.is_file() {
        return Some(bundled_cli);
    }
    None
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

    if id == AiProviderId::OpenCode {
        if let Some(path) = resolve_opencode_cli() {
            return Ok(path);
        }
    } else if let Ok(path) = which::which(binary_name(id)) {
        return Ok(path);
    } else if let Some(local) = home_local_bin(binary_name(id)) {
        return Ok(local);
    }

    Err(format!(
        "{} CLI (`{}`) was not found on PATH. {}",
        display_name(id),
        binary_name(id),
        install_hint(id)
    ))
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
        resolve_binary(id, None).ok()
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
                    Some("Claude Code is not logged in. Click Login to sign in.".to_string()),
                ),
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
                    Some("Antigravity is not logged in. Click Login to sign in.".to_string()),
                )
            }
        }
        AiProviderId::OpenCode => {
            let Some(output) =
                run_probe(path, &["auth", "list", "--standalone"], AUTH_PROBE_TIMEOUT)
            else {
                return (None, None);
            };
            let combined = format!("{} {}", output.stdout, output.stderr).to_ascii_lowercase();
            if combined.contains("no authenticated") || output.stdout.trim().is_empty() {
                (
                    Some(false),
                    Some("OpenCode is not logged in. Click Login to connect an account.".to_string()),
                )
            } else if output.success {
                (Some(true), None)
            } else {
                (
                    Some(false),
                    Some("OpenCode is not logged in. Click Login to connect an account.".to_string()),
                )
            }
        }
        AiProviderId::Codex => {
            if let Some(output) = run_probe(path, &["login", "status"], AUTH_PROBE_TIMEOUT) {
                if output.success {
                    return (Some(true), None);
                }
                let combined = format!("{} {}", output.stdout, output.stderr).to_ascii_lowercase();
                if combined.contains("not logged") || combined.contains("logged out") {
                    return (
                        Some(false),
                        Some("Codex is not logged in. Click Login to sign in.".to_string()),
                    );
                }
            }
            if std::env::var("OPENAI_API_KEY")
                .map(|v| !v.trim().is_empty())
                .unwrap_or(false)
            {
                return (Some(true), None);
            }
            if let Some(home) = std::env::var_os("HOME") {
                let auth_file = PathBuf::from(home).join(".codex").join("auth.json");
                if auth_file.is_file() {
                    return (Some(true), None);
                }
            }
            (
                Some(false),
                Some("Codex is not logged in. Click Login to sign in.".to_string()),
            )
        }
    }
}

/// Find a desktop terminal emulator on Linux for interactive CLI auth flows.
fn find_terminal_emulator() -> Option<(PathBuf, Vec<&'static str>)> {
    let candidates: [(&str, &[&str]); 8] = [
        ("x-terminal-emulator", &["-e"]),
        ("kitty", &["--"]),
        ("gnome-terminal", &["--"]),
        ("konsole", &["-e"]),
        ("alacritty", &["-e"]),
        ("xfce4-terminal", &["-x"]),
        ("wezterm", &["start", "--"]),
        ("xterm", &["-e"]),
    ];
    for (bin, args) in candidates {
        if let Ok(path) = which::which(bin) {
            return Some((path, args.to_vec()));
        }
        if let Some(local) = home_local_bin(bin) {
            return Some((local, args.to_vec()));
        }
    }
    None
}

/// Execute provider login (called on a background thread; never blocks UI).
/// For browser-based CLIs (`Agy`) runs directly; for interactive terminal logins
/// (`OpenCode`, `Claude`, `Codex`) opens a desktop terminal window when available.
pub fn run_provider_login(
    id: AiProviderId,
    custom_binary_path: Option<&str>,
) -> Result<String, String> {
    let binary = resolve_binary(id, custom_binary_path)?;
    let args = build_login_args(id, None);

    if id != AiProviderId::Agy {
        if let Some((term, term_args)) = find_terminal_emulator() {
            let status = Command::new(&term)
                .args(&term_args)
                .arg(&binary)
                .args(&args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map_err(|e| format!("Failed to launch terminal for {} login: {e}", display_name(id)))?;
            if status.success() {
                return Ok(format!("{} login flow finished.", display_name(id)));
            }
            return Err(format!(
                "{} login exited with status {status}.",
                display_name(id)
            ));
        }
    }

    let output = run_probe(
        &binary,
        &args.iter().map(String::as_str).collect::<Vec<_>>(),
        Duration::from_secs(120),
    )
    .ok_or_else(|| format!("{} login timed out or could not start.", display_name(id)))?;

    let detail = if !output.stdout.trim().is_empty() {
        output.stdout.trim().to_string()
    } else {
        output.stderr.trim().to_string()
    };

    if output.success {
        Ok(if detail.is_empty() {
            format!("Signed in to {}.", display_name(id))
        } else {
            detail
        })
    } else {
        Err(if detail.is_empty() {
            format!("{} login did not complete.", display_name(id))
        } else {
            detail
        })
    }
}

/// Execute provider logout (called on a background thread; never blocks UI).
pub fn run_provider_logout(
    id: AiProviderId,
    custom_binary_path: Option<&str>,
) -> Result<String, String> {
    let binary = resolve_binary(id, custom_binary_path)?;
    let args = build_logout_args(id);
    let output = run_probe(
        &binary,
        &args.iter().map(String::as_str).collect::<Vec<_>>(),
        Duration::from_secs(10),
    )
    .ok_or_else(|| format!("{} logout timed out.", display_name(id)))?;

    let detail = if !output.stdout.trim().is_empty() {
        output.stdout.trim().to_string()
    } else {
        output.stderr.trim().to_string()
    };

    // For OpenCode interactive multi-account logout, fall back to a terminal if CLI asks for input.
    if !output.success && id == AiProviderId::OpenCode {
        if let Some((term, term_args)) = find_terminal_emulator() {
            let status = Command::new(&term)
                .args(&term_args)
                .arg(&binary)
                .args(&args)
                .status()
                .map_err(|e| format!("Failed to launch terminal for OpenCode logout: {e}"))?;
            if status.success() {
                return Ok("Logged out of OpenCode.".to_string());
            }
        }
    }

    if output.success {
        Ok(if detail.is_empty() {
            format!("Logged out of {}.", display_name(id))
        } else {
            detail
        })
    } else {
        Err(if detail.is_empty() {
            format!("{} logout failed.", display_name(id))
        } else {
            detail
        })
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

    #[test]
    fn opencode_static_models_are_opencode_not_claude_or_gpt_and_thinking_levels_are_per_provider() {
        let oc_models = cached_or_static_models(AiProviderId::OpenCode, None);
        assert!(!oc_models.is_empty());
        assert!(
            oc_models.iter().all(|m| m.id.starts_with("opencode/")),
            "OpenCode fallback models must belong to opencode, got: {oc_models:?}"
        );

        // Each provider has its own tailored thinking levels & CLI flags.
        let claude_haiku = thinking_levels_for(AiProviderId::Claude, Some("haiku"));
        let claude_sonnet = thinking_levels_for(AiProviderId::Claude, Some("sonnet"));
        assert!(!claude_haiku.iter().any(|l| l.id == "max"));
        assert!(claude_sonnet.iter().any(|l| l.id == "max"));

        let agy_levels = thinking_levels_for(AiProviderId::Agy, None);
        assert!(agy_levels.iter().any(|l| l.id == "xhigh"));

        let agy_args = build_prompt_args_with_options(
            AiProviderId::Agy,
            "edit",
            Some("gemini-4-neon-high"),
            Some("xhigh"),
            &[],
        );
        assert!(agy_args.windows(2).any(|w| w == ["--effort", "xhigh"]));

        let codex_args = build_prompt_args_with_options(
            AiProviderId::Codex,
            "edit",
            Some("gpt-5.3-codex"),
            Some("high"),
            &[],
        );
        assert!(codex_args
            .iter()
            .any(|a| a == "model_reasoning_effort=\"high\""));

        let oc_args = build_prompt_args_with_options(
            AiProviderId::OpenCode,
            "edit",
            Some("opencode/big-pickle"),
            Some("high"),
            &["/tmp/ref.png".to_string()],
        );
        assert!(oc_args.contains(&"--thinking".to_string()));
        assert!(oc_args.windows(2).any(|w| w == ["--file", "/tmp/ref.png"]));

        assert_eq!(build_logout_args(AiProviderId::Agy), vec!["logout"]);
        assert_eq!(
            build_logout_args(AiProviderId::OpenCode),
            vec!["auth", "logout", "--standalone"]
        );
    }
}
