//! Auto-configuration and snippet generation for external AI desktop apps:
//! Antigravity App, Claude Desktop, ChatGPT Codex, and OpenCode Desktop.

use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

pub const SERVER_NAME: &str = "anakot";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum McpClientApp {
    Antigravity,
    ClaudeDesktop,
    Codex,
    OpenCode,
}

pub const ALL_CLIENTS: [McpClientApp; 4] = [
    McpClientApp::Antigravity,
    McpClientApp::ClaudeDesktop,
    McpClientApp::Codex,
    McpClientApp::OpenCode,
];

impl McpClientApp {
    pub fn id(self) -> &'static str {
        match self {
            Self::Antigravity => "antigravity",
            Self::ClaudeDesktop => "claude",
            Self::Codex => "codex",
            Self::OpenCode => "opencode",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Antigravity => "Antigravity App",
            Self::ClaudeDesktop => "Claude Desktop",
            Self::Codex => "ChatGPT Codex",
            Self::OpenCode => "OpenCode Desktop",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Antigravity => "Antigravity",
            Self::ClaudeDesktop => "Claude",
            Self::Codex => "Codex",
            Self::OpenCode => "OpenCode",
        }
    }

    pub fn parse_id(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "antigravity" | "agy" | "antigravity-app" => Some(Self::Antigravity),
            "claude" | "claude-desktop" | "claudedesktop" => Some(Self::ClaudeDesktop),
            "codex" | "chatgpt-codex" | "openai-codex" => Some(Self::Codex),
            "opencode" | "opencode-desktop" | "open-code" => Some(Self::OpenCode),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientConfigStatus {
    NotConfigured,
    Connected,
    OutdatedPath(String),
    ConfigError(String),
}

impl ClientConfigStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::NotConfigured => "Not Connected",
            Self::Connected => "Connected",
            Self::OutdatedPath(_) => "Update Path",
            Self::ConfigError(_) => "Config Error",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ClientReport {
    pub app: McpClientApp,
    pub display_name: String,
    pub config_path: PathBuf,
    pub status: ClientConfigStatus,
    pub snippet: String,
}

pub fn current_anakot_executable() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("anakot"))
}

pub fn config_path_with_dirs(app: McpClientApp, home: &Path, xdg_config: &Path) -> PathBuf {
    match app {
        McpClientApp::Antigravity => {
            let primary = home.join(".gemini").join("config").join("mcp_config.json");
            let legacy = home
                .join(".gemini")
                .join("antigravity")
                .join("mcp_config.json");
            if !primary.exists() && legacy.exists() {
                legacy
            } else {
                primary
            }
        }
        McpClientApp::ClaudeDesktop => {
            #[cfg(target_os = "macos")]
            {
                let _ = xdg_config;
                home.join("Library")
                    .join("Application Support")
                    .join("Claude")
                    .join("claude_desktop_config.json")
            }
            #[cfg(target_os = "windows")]
            {
                let _ = home;
                xdg_config.join("Claude").join("claude_desktop_config.json")
            }
            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            {
                let _ = home;
                xdg_config.join("Claude").join("claude_desktop_config.json")
            }
        }
        McpClientApp::Codex => home.join(".codex").join("config.toml"),
        McpClientApp::OpenCode => xdg_config.join("opencode").join("opencode.json"),
    }
}

pub fn config_path(app: McpClientApp) -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let xdg_config = dirs::config_dir().unwrap_or_else(|| home.join(".config"));
    config_path_with_dirs(app, &home, &xdg_config)
}

pub fn format_snippet(app: McpClientApp, exe_path: &Path) -> String {
    let exe = exe_path.to_string_lossy();
    match app {
        McpClientApp::Antigravity | McpClientApp::ClaudeDesktop => {
            let val = json!({
                "mcpServers": {
                    SERVER_NAME: {
                        "command": exe,
                        "args": ["--mcp"]
                    }
                }
            });
            serde_json::to_string_pretty(&val).unwrap_or_default()
        }
        McpClientApp::OpenCode => {
            let val = json!({
                "$schema": "https://opencode.ai/config.json",
                "mcp": {
                    SERVER_NAME: {
                        "type": "local",
                        "command": [exe, "--mcp"],
                        "enabled": true
                    }
                }
            });
            serde_json::to_string_pretty(&val).unwrap_or_default()
        }
        McpClientApp::Codex => {
            format!(
                "[mcp_servers.{SERVER_NAME}]\ncommand = \"{}\"\nargs = [\"--mcp\"]\n",
                escape_toml_string(&exe)
            )
        }
    }
}

pub fn inspect_client_at(app: McpClientApp, path: &Path, exe_path: &Path) -> ClientReport {
    let status = detect_status_at(app, path, exe_path);
    ClientReport {
        app,
        display_name: app.display_name().to_string(),
        config_path: path.to_path_buf(),
        status,
        snippet: format_snippet(app, exe_path),
    }
}

pub fn inspect_all_clients(exe_path: &Path) -> Vec<ClientReport> {
    ALL_CLIENTS
        .iter()
        .map(|&app| inspect_client_at(app, &config_path(app), exe_path))
        .collect()
}

pub fn install_for_client(app: McpClientApp, exe_path: &Path) -> Result<PathBuf, String> {
    let path = config_path(app);
    install_at(app, &path, exe_path)?;
    Ok(path)
}

pub fn uninstall_for_client(app: McpClientApp) -> Result<PathBuf, String> {
    let path = config_path(app);
    uninstall_at(app, &path)?;
    Ok(path)
}

fn atomic_write_text(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed to create directory: {e}"))?;
        }
    }
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "config".to_string());
    let tmp = path.with_file_name(format!("{file_name}.{}.tmp", uuid::Uuid::new_v4().simple()));
    fs::write(&tmp, content.as_bytes()).map_err(|e| format!("Failed to write temp file: {e}"))?;
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Failed to replace config file: {err}"));
    }
    Ok(())
}

fn read_json_object(path: &Path) -> Result<(Value, bool), String> {
    if !path.exists() {
        return Ok((Value::Object(Map::new()), true));
    }
    let raw = fs::read_to_string(path).map_err(|e| format!("Failed to read config: {e}"))?;
    if raw.trim().is_empty() {
        return Ok((Value::Object(Map::new()), true));
    }
    let val: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("Invalid JSON in {}: {e}", path.display()))?;
    if !val.is_object() {
        return Err(format!(
            "Expected top-level JSON object in {}",
            path.display()
        ));
    }
    Ok((val, false))
}

fn write_json_object(path: &Path, value: &Value) -> Result<(), String> {
    let mut text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    text.push('\n');
    atomic_write_text(path, &text)
}

fn detect_status_at(app: McpClientApp, path: &Path, exe_path: &Path) -> ClientConfigStatus {
    if !path.exists() {
        return ClientConfigStatus::NotConfigured;
    }
    let expected = exe_path.to_string_lossy();
    match app {
        McpClientApp::Antigravity | McpClientApp::ClaudeDesktop => {
            let (root, _) = match read_json_object(path) {
                Ok(v) => v,
                Err(e) => return ClientConfigStatus::ConfigError(e),
            };
            let Some(entry) = root
                .get("mcpServers")
                .and_then(Value::as_object)
                .and_then(|m| m.get(SERVER_NAME))
                .and_then(Value::as_object)
            else {
                return ClientConfigStatus::NotConfigured;
            };
            let cmd = entry.get("command").and_then(Value::as_str).unwrap_or("");
            let has_mcp_arg = entry
                .get("args")
                .and_then(Value::as_array)
                .is_some_and(|args| args.iter().any(|a| a.as_str() == Some("--mcp")));
            if cmd == expected && has_mcp_arg {
                ClientConfigStatus::Connected
            } else {
                ClientConfigStatus::OutdatedPath(cmd.to_string())
            }
        }
        McpClientApp::OpenCode => {
            let (root, _) = match read_json_object(path) {
                Ok(v) => v,
                Err(e) => return ClientConfigStatus::ConfigError(e),
            };
            let Some(entry) = root
                .get("mcp")
                .and_then(Value::as_object)
                .and_then(|m| m.get(SERVER_NAME))
                .and_then(Value::as_object)
            else {
                return ClientConfigStatus::NotConfigured;
            };
            let enabled = entry.get("enabled").and_then(Value::as_bool).unwrap_or(true);
            let cmd_arr = entry.get("command").and_then(Value::as_array);
            let (cmd, has_mcp) = match cmd_arr {
                Some(arr) => (
                    arr.first().and_then(Value::as_str).unwrap_or(""),
                    arr.iter().any(|a| a.as_str() == Some("--mcp")),
                ),
                None => ("", false),
            };
            if enabled && cmd == expected && has_mcp {
                ClientConfigStatus::Connected
            } else {
                ClientConfigStatus::OutdatedPath(cmd.to_string())
            }
        }
        McpClientApp::Codex => {
            let raw = match fs::read_to_string(path) {
                Ok(s) => s,
                Err(e) => return ClientConfigStatus::ConfigError(e.to_string()),
            };
            match parse_codex_anakot_section(&raw) {
                None => ClientConfigStatus::NotConfigured,
                Some((cmd, has_mcp)) if cmd == expected && has_mcp => ClientConfigStatus::Connected,
                Some((cmd, _)) => ClientConfigStatus::OutdatedPath(cmd),
            }
        }
    }
}

pub fn install_at(app: McpClientApp, path: &Path, exe_path: &Path) -> Result<(), String> {
    let exe = exe_path.to_string_lossy();
    match app {
        McpClientApp::Antigravity | McpClientApp::ClaudeDesktop => {
            let (mut root, _) = read_json_object(path)?;
            let obj = root
                .as_object_mut()
                .ok_or_else(|| "Top-level JSON must be an object".to_string())?;
            let servers = obj
                .entry("mcpServers".to_string())
                .or_insert_with(|| Value::Object(Map::new()));
            let servers_obj = servers
                .as_object_mut()
                .ok_or_else(|| "`mcpServers` in config must be a JSON object".to_string())?;
            servers_obj.insert(
                SERVER_NAME.to_string(),
                json!({
                    "command": exe,
                    "args": ["--mcp"]
                }),
            );
            write_json_object(path, &root)
        }
        McpClientApp::OpenCode => {
            let (mut root, is_new) = read_json_object(path)?;
            let obj = root
                .as_object_mut()
                .ok_or_else(|| "Top-level JSON must be an object".to_string())?;
            if is_new && !obj.contains_key("$schema") {
                obj.insert(
                    "$schema".to_string(),
                    Value::String("https://opencode.ai/config.json".to_string()),
                );
            }
            let mcp = obj
                .entry("mcp".to_string())
                .or_insert_with(|| Value::Object(Map::new()));
            let mcp_obj = mcp
                .as_object_mut()
                .ok_or_else(|| "`mcp` in opencode.json must be a JSON object".to_string())?;
            mcp_obj.insert(
                SERVER_NAME.to_string(),
                json!({
                    "type": "local",
                    "command": [exe, "--mcp"],
                    "enabled": true
                }),
            );
            write_json_object(path, &root)
        }
        McpClientApp::Codex => {
            let existing = if path.exists() {
                fs::read_to_string(path).map_err(|e| format!("Failed to read config: {e}"))?
            } else {
                String::new()
            };
            let updated = upsert_codex_section(&existing, &exe);
            atomic_write_text(path, &updated)
        }
    }
}

pub fn uninstall_at(app: McpClientApp, path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    match app {
        McpClientApp::Antigravity | McpClientApp::ClaudeDesktop => {
            let (mut root, _) = read_json_object(path)?;
            if let Some(servers) = root.get_mut("mcpServers").and_then(Value::as_object_mut) {
                servers.remove(SERVER_NAME);
            }
            write_json_object(path, &root)
        }
        McpClientApp::OpenCode => {
            let (mut root, _) = read_json_object(path)?;
            if let Some(mcp) = root.get_mut("mcp").and_then(Value::as_object_mut) {
                mcp.remove(SERVER_NAME);
            }
            write_json_object(path, &root)
        }
        McpClientApp::Codex => {
            let existing =
                fs::read_to_string(path).map_err(|e| format!("Failed to read config: {e}"))?;
            let updated = remove_codex_section(&existing);
            atomic_write_text(path, &updated)
        }
    }
}

fn escape_toml_string(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('"', "\\\"")
}

fn unescape_toml_basic_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn is_toml_header(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    if trimmed.starts_with('[') && trimmed.ends_with(']') && !trimmed.starts_with("[[") {
        Some(trimmed[1..trimmed.len() - 1].trim())
    } else {
        None
    }
}

fn is_anakot_header(header: &str, include_subtables: bool) -> bool {
    let exact = format!("mcp_servers.{SERVER_NAME}");
    let quoted = format!("mcp_servers.\"{SERVER_NAME}\"");
    if header == exact || header == quoted {
        return true;
    }
    if include_subtables {
        let exact_sub = format!("{exact}.");
        let quoted_sub = format!("{quoted}.");
        return header.starts_with(&exact_sub) || header.starts_with(&quoted_sub);
    }
    false
}

fn parse_toml_string_value(raw: &str) -> Option<String> {
    let t = raw.trim();
    if let Some(rest) = t.strip_prefix('"') {
        let end = rest.rfind('"')?;
        Some(unescape_toml_basic_string(&rest[..end]))
    } else if let Some(rest) = t.strip_prefix('\'') {
        let end = rest.rfind('\'')?;
        Some(rest[..end].to_string())
    } else {
        None
    }
}

fn parse_codex_anakot_section(content: &str) -> Option<(String, bool)> {
    let mut in_section = false;
    let mut found_section = false;
    let mut command = String::new();
    let mut has_mcp_arg = false;

    for line in content.lines() {
        if let Some(hdr) = is_toml_header(line) {
            if is_anakot_header(hdr, false) {
                in_section = true;
                found_section = true;
            } else {
                in_section = false;
            }
            continue;
        }
        if !in_section {
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((key, val)) = trimmed.split_once('=') {
            match key.trim() {
                "command" => {
                    if let Some(parsed) = parse_toml_string_value(val) {
                        command = parsed;
                    }
                }
                "args" if val.contains("\"--mcp\"") || val.contains("'--mcp'") => {
                    has_mcp_arg = true;
                }
                _ => {}
            }
        }
    }

    if found_section {
        Some((command, has_mcp_arg))
    } else {
        None
    }
}

fn upsert_codex_section(existing: &str, exe_path: &str) -> String {
    let block = format!(
        "[mcp_servers.{SERVER_NAME}]\ncommand = \"{}\"\nargs = [\"--mcp\"]\n",
        escape_toml_string(exe_path)
    );

    let mut out_lines: Vec<String> = Vec::new();
    let mut skipping = false;
    let mut replaced = false;

    for line in existing.lines() {
        if let Some(hdr) = is_toml_header(line) {
            if is_anakot_header(hdr, false) {
                if !replaced {
                    out_lines.push(block.trim_end().to_string());
                    replaced = true;
                }
                skipping = true;
                continue;
            } else {
                skipping = false;
            }
        }
        if !skipping {
            out_lines.push(line.to_string());
        }
    }

    if replaced {
        let mut res = out_lines.join("\n");
        if !res.ends_with('\n') {
            res.push('\n');
        }
        res
    } else if existing.trim().is_empty() {
        block
    } else {
        let mut res = existing.trim_end_matches('\n').to_string();
        res.push_str("\n\n");
        res.push_str(&block);
        res
    }
}

fn remove_codex_section(existing: &str) -> String {
    let mut out_lines: Vec<String> = Vec::new();
    let mut skipping = false;
    for line in existing.lines() {
        if let Some(hdr) = is_toml_header(line) {
            skipping = is_anakot_header(hdr, true);
            if skipping {
                continue;
            }
        }
        if !skipping {
            out_lines.push(line.to_string());
        }
    }
    let mut res = out_lines.join("\n");
    while res.contains("\n\n\n") {
        res = res.replace("\n\n\n", "\n\n");
    }
    let trimmed = res.trim();
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("{trimmed}\n")
    }
}
