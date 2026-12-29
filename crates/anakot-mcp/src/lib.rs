//! Native Model Context Protocol (MCP) server and loopback Live Studio bridge
//! for connecting Anakot Studio to external AI desktop apps (Antigravity App,
//! Claude Desktop, ChatGPT Codex, OpenCode Desktop).

pub mod bridge;
pub mod clients;
pub mod protocol;
pub mod server;
pub mod tools;

use crate::bridge::{default_config_dir, LiveBridgeClient};
use crate::clients::{
    current_anakot_executable, inspect_all_clients, install_for_client, McpClientApp, ALL_CLIENTS,
};
use crate::protocol::serve_stdio;
use crate::server::server_with_default_config;
use serde_json::json;
use std::io;
use std::path::PathBuf;

/// Run the MCP stdio server over stdin/stdout. Strictly keeps stdout clean for
/// JSON-RPC frames only.
pub fn run_stdio_from_args(args: &[String]) -> i32 {
    let mut project_root: Option<PathBuf> = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--project" {
            if let Some(p) = iter.next() {
                project_root = Some(PathBuf::from(p));
            }
        }
    }

    let mut srv = server_with_default_config(project_root.as_deref());
    let stdin = io::stdin();
    let stdout = io::stdout();
    let reader = io::BufReader::new(stdin.lock());
    let writer = io::BufWriter::new(stdout.lock());
    match serve_stdio(reader, writer, &mut srv) {
        Ok(()) => 0,
        Err(err) => {
            eprintln!("anakot --mcp: stdio error: {err}");
            1
        }
    }
}

/// Install MCP configuration for one client (`antigravity`, `claude`, `codex`,
/// `opencode`) or `all`.
pub fn run_cli_install(target: &str) -> i32 {
    let exe = current_anakot_executable();
    let targets: Vec<McpClientApp> = if target.trim().eq_ignore_ascii_case("all") {
        ALL_CLIENTS.to_vec()
    } else if let Some(app) = McpClientApp::parse_id(target) {
        vec![app]
    } else {
        eprintln!(
            "anakot --mcp-install: unknown target `{target}` (use antigravity, claude, codex, opencode, or all)"
        );
        return 2;
    };

    let mut results = Vec::new();
    let mut had_error = false;
    for app in targets {
        match install_for_client(app, &exe) {
            Ok(path) => results.push(json!({
                "client": app.id(),
                "displayName": app.display_name(),
                "ok": true,
                "configPath": path.to_string_lossy().into_owned(),
            })),
            Err(err) => {
                had_error = true;
                results.push(json!({
                    "client": app.id(),
                    "displayName": app.display_name(),
                    "ok": false,
                    "error": err,
                }));
            }
        }
    }

    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "executable": exe.to_string_lossy().into_owned(),
            "results": results,
        }))
        .unwrap_or_default()
    );
    if had_error { 1 } else { 0 }
}

/// Print JSON report of live studio bridge reachability and all client configs.
pub fn run_cli_status() -> i32 {
    let cfg = default_config_dir();
    let exe = current_anakot_executable();
    let live = LiveBridgeClient::connect_from_config_dir(&cfg).filter(|c| c.is_alive());
    let clients: Vec<_> = inspect_all_clients(&exe)
        .into_iter()
        .map(|r| {
            json!({
                "client": r.app.id(),
                "displayName": r.display_name,
                "status": r.status.label(),
                "configPath": r.config_path.to_string_lossy().into_owned(),
            })
        })
        .collect();

    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "executable": exe.to_string_lossy().into_owned(),
            "liveStudioConnected": live.is_some(),
            "livePort": live.as_ref().map(|c| c.port),
            "clients": clients,
        }))
        .unwrap_or_default()
    );
    0
}
