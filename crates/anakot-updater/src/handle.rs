//! Non-blocking, thread-safe updater handle (`UpdaterHandle`) with streaming downloads,
//! instant cancellation, SHA-256 verification, atomic binary installation, and skipped-version state.

use crate::archive::{extract_binary_from_tar_gz, is_tar_gz_asset};
use crate::installer::{
    atomic_install_binary, ensure_install_dir_writable, resolve_executable_target,
    verify_sha256_file,
};
use crate::manifest::{
    is_loopback_url, parse_release_payload, parse_sha256sums, validate_download_url,
    validate_sha256_hex, ParsedReleasePayload,
};
use crate::restart::restart_into_updated_binary as do_restart_into_updated_binary;
use crate::semver::{is_newer_version, normalize_version};
use crate::state::{load_updater_state, save_updater_state};
use crate::types::{
    ReleaseInfo, UpdateCheckResult, UpdateConfig, UpdateError, UpdateEvent, UpdateProgress,
};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Notify;

static DL_SEQ: AtomicU64 = AtomicU64::new(0);
/// Hard cap on streamed release download size (256 MiB).
const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;

struct AtomicFlagGuard {
    flag: Arc<AtomicBool>,
}

impl AtomicFlagGuard {
    fn new(flag: Arc<AtomicBool>) -> Self {
        Self { flag }
    }
}

impl Drop for AtomicFlagGuard {
    fn drop(&mut self) {
        self.flag.store(false, Ordering::Release);
    }
}

/// Thread-safe, non-blocking controller for checking, downloading, verifying, and installing
/// Anakot Native updates on Linux.
#[derive(Clone)]
pub struct UpdaterHandle {
    config: UpdateConfig,
    tx: mpsc::Sender<UpdateEvent>,
    rx: Arc<Mutex<mpsc::Receiver<UpdateEvent>>>,
    cancel_flag: Arc<AtomicBool>,
    cancel_notify: Arc<Notify>,
    checking: Arc<AtomicBool>,
    downloading: Arc<AtomicBool>,
}

impl UpdaterHandle {
    /// Create a new updater handle bound to `config`.
    pub fn new(config: UpdateConfig) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            config,
            tx,
            rx: Arc::new(Mutex::new(rx)),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            cancel_notify: Arc::new(Notify::new()),
            checking: Arc::new(AtomicBool::new(false)),
            downloading: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Borrow the active configuration.
    pub fn config(&self) -> &UpdateConfig {
        &self.config
    }

    /// Non-blocking poll for the next [`UpdateEvent`].
    pub fn try_recv(&self) -> Option<UpdateEvent> {
        let guard = self.rx.lock().ok()?;
        guard.try_recv().ok()
    }

    /// Drain all queued [`UpdateEvent`]s without blocking.
    pub fn drain_events(&self) -> Vec<UpdateEvent> {
        let mut out = Vec::new();
        if let Ok(guard) = self.rx.lock() {
            while let Ok(ev) = guard.try_recv() {
                out.push(ev);
            }
        }
        out
    }

    /// Returns `true` while a background release check is in flight.
    pub fn is_checking(&self) -> bool {
        self.checking.load(Ordering::Acquire)
    }

    /// Returns `true` while a download/verify/install job is active.
    pub fn is_downloading(&self) -> bool {
        self.downloading.load(Ordering::Acquire)
    }

    /// Returns `true` if either a check or download/install is currently running
    /// (useful for keeping the UI event loop awake for live progress updates).
    pub fn is_busy(&self) -> bool {
        self.is_checking() || self.is_downloading()
    }

    /// Trigger a non-blocking background update check.
    ///
    /// - Pass `include_skipped = false` on startup so skipped versions stay quiet
    ///   (emits `UpdateEvent::CheckFinished { manual: false, .. }`).
    /// - Pass `include_skipped = true` when the user explicitly clicks "Check for Updates"
    ///   (emits `UpdateEvent::CheckFinished { manual: true, .. }`).
    pub fn check_for_updates(&self, include_skipped: bool) {
        if self
            .checking
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }

        let config = self.config.clone();
        let tx = self.tx.clone();
        let checking = Arc::clone(&self.checking);

        let spawn_res = std::thread::Builder::new()
            .name("anakot-update-check".to_string())
            .spawn(move || {
                let _guard = AtomicFlagGuard::new(checking);
                let result = run_check_blocking(&config, include_skipped).map_err(|e| e.to_string());
                let _ = tx.send(UpdateEvent::CheckFinished {
                    manual: include_skipped,
                    result,
                });
            });

        if let Err(err) = spawn_res {
            self.checking.store(false, Ordering::Release);
            let _ = self.tx.send(UpdateEvent::CheckFinished {
                manual: include_skipped,
                result: Err(format!("failed to spawn update check thread: {err}")),
            });
        }
    }

    /// Start a non-blocking streaming download, SHA-256 verification, optional `.tar.gz`
    /// extraction, and atomic replacement of the target executable.
    pub fn start_download_and_install(&self, release: ReleaseInfo) {
        if self
            .downloading
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }

        self.cancel_flag.store(false, Ordering::SeqCst);

        let config = self.config.clone();
        let tx = self.tx.clone();
        let cancel_flag = Arc::clone(&self.cancel_flag);
        let cancel_notify = Arc::clone(&self.cancel_notify);
        let downloading = Arc::clone(&self.downloading);

        let spawn_res = std::thread::Builder::new()
            .name("anakot-update-download".to_string())
            .spawn(move || {
                let _guard = AtomicFlagGuard::new(downloading);
                match run_download_and_install_blocking(
                    &config,
                    &release,
                    &tx,
                    &cancel_flag,
                    &cancel_notify,
                ) {
                    Ok(exe_path) => {
                        let _ = tx.send(UpdateEvent::Progress(UpdateProgress::ReadyToRestart {
                            exe_path,
                            version: release.version,
                        }));
                    }
                    Err(UpdateError::Cancelled) => {
                        let _ = tx.send(UpdateEvent::Progress(UpdateProgress::Cancelled));
                    }
                    Err(err) => {
                        let _ = tx.send(UpdateEvent::Progress(UpdateProgress::Failed(
                            err.to_string(),
                        )));
                    }
                }
            });

        if let Err(err) = spawn_res {
            self.downloading.store(false, Ordering::Release);
            let _ = self.tx.send(UpdateEvent::Progress(UpdateProgress::Failed(format!(
                "failed to spawn update download thread: {err}"
            ))));
        }
    }

    /// Immediately cancel an in-flight download, deleting any temporary download file
    /// without touching the installed binary.
    pub fn cancel_download(&self) {
        self.cancel_flag.store(true, Ordering::SeqCst);
        self.cancel_notify.notify_waiters();
    }

    /// Persist `version` as skipped in `config.state_path` (`~/.config/anakot/updater.json`).
    pub fn skip_version(&self, version: &str) -> Result<(), UpdateError> {
        let mut state = load_updater_state(&self.config.state_path);
        state.set_skipped_version(version);
        save_updater_state(&self.config.state_path, &state)
    }

    /// Clear any persisted skipped version.
    pub fn clear_skipped_version(&self) -> Result<(), UpdateError> {
        let mut state = load_updater_state(&self.config.state_path);
        state.skipped_version = None;
        save_updater_state(&self.config.state_path, &state)
    }

    /// Read the currently persisted skipped version, if any.
    pub fn skipped_version(&self) -> Option<String> {
        load_updater_state(&self.config.state_path).skipped_version
    }

    /// Relaunch into the updated executable, preserving `--project` arguments.
    pub fn restart_into_updated_binary(
        &self,
        exe_path: &Path,
        args: &[String],
    ) -> Result<(), UpdateError> {
        do_restart_into_updated_binary(exe_path, args)
    }
}

fn build_http_client(
    current_version: &str,
    url: &str,
    allow_http: bool,
    total_timeout: Option<Duration>,
) -> Result<reqwest::Client, UpdateError> {
    let redirect_policy = reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= 10 {
            return attempt.error("too many HTTP redirects");
        }
        if !attempt.url().username().is_empty() || attempt.url().password().is_some() {
            return attempt.error("refusing HTTP redirect containing embedded userinfo");
        }
        if !allow_http && attempt.url().scheme() != "https" {
            return attempt.error("refusing insecure HTTP redirect from HTTPS update URL");
        }
        attempt.follow()
    });

    let mut builder = reqwest::Client::builder()
        .user_agent(format!("anakot-updater/{}", normalize_version(current_version)))
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(60))
        .redirect(redirect_policy);
    if let Some(t) = total_timeout {
        builder = builder.timeout(t);
    }
    if is_loopback_url(url) {
        builder = builder.no_proxy();
    }
    builder
        .build()
        .map_err(|e| UpdateError::Network(format!("failed to build HTTP client: {e}")))
}

fn build_current_thread_runtime() -> Result<tokio::runtime::Runtime, UpdateError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| UpdateError::Network(format!("failed to start async runtime: {e}")))
}

fn run_check_blocking(
    config: &UpdateConfig,
    include_skipped: bool,
) -> Result<UpdateCheckResult, UpdateError> {
    let rt = build_current_thread_runtime()?;
    rt.block_on(run_check_async(config, include_skipped))
}

async fn run_check_async(
    config: &UpdateConfig,
    include_skipped: bool,
) -> Result<UpdateCheckResult, UpdateError> {
    let check_url = config.resolved_check_url();
    let allow_http = is_loopback_url(&check_url);
    validate_download_url(&check_url, allow_http)?;

    let client = build_http_client(
        &config.current_version,
        &check_url,
        allow_http,
        Some(Duration::from_secs(20)),
    )?;
    let mut req = client.get(&check_url);
    let is_github_api = reqwest::Url::parse(&check_url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.eq_ignore_ascii_case("api.github.com")))
        .unwrap_or(false);
    if is_github_api {
        req = req.header("Accept", "application/vnd.github+json");
    }

    let response = req
        .send()
        .await
        .map_err(|e| UpdateError::Network(format!("failed to reach `{check_url}`: {e}")))?;

    if !response.status().is_success() {
        return Err(UpdateError::Network(format!(
            "update endpoint `{check_url}` returned HTTP {}",
            response.status()
        )));
    }

    let body = response
        .text()
        .await
        .map_err(|e| UpdateError::Network(format!("failed to read release metadata: {e}")))?;

    let release = match parse_release_payload(&body, allow_http)? {
        ParsedReleasePayload::Ready(info) => info,
        ParsedReleasePayload::NeedsChecksums {
            mut partial,
            checksums_url,
            latest_json_url,
        } => {
            let resolved_sha = resolve_checksum_for_github_release(
                &client,
                &partial,
                &checksums_url,
                latest_json_url.as_deref(),
                allow_http,
            )
            .await?;
            partial.sha256 = resolved_sha;
            partial
        }
    };

    // Best-effort update of last_checked_at timestamp.
    let mut state = load_updater_state(&config.state_path);
    state.touch_checked_now();
    let _ = save_updater_state(&config.state_path, &state);

    if !is_newer_version(&config.current_version, &release.version)? {
        return Ok(UpdateCheckResult::UpToDate {
            current: normalize_version(&config.current_version),
        });
    }

    if !include_skipped && state.is_version_skipped(&release.version) {
        return Ok(UpdateCheckResult::Skipped(release));
    }

    Ok(UpdateCheckResult::UpdateAvailable(release))
}

async fn resolve_checksum_for_github_release(
    client: &reqwest::Client,
    partial: &ReleaseInfo,
    checksums_url: &str,
    latest_json_url: Option<&str>,
    allow_http: bool,
) -> Result<String, UpdateError> {
    let checksum_resp = client
        .get(checksums_url)
        .send()
        .await
        .map_err(|e| UpdateError::Network(format!("failed to fetch checksums `{checksums_url}`: {e}")))?;

    if checksum_resp.status().is_success() {
        let text = checksum_resp
            .text()
            .await
            .map_err(|e| UpdateError::Network(format!("failed to read checksums: {e}")))?;
        if let Some(sha) = parse_sha256sums(&text, &partial.asset_name) {
            return Ok(sha);
        }
        // Fallback if `checksums_url` actually pointed directly to `latest.json`.
        if let Ok(ParsedReleasePayload::Ready(manifest)) = parse_release_payload(&text, allow_http) {
            if manifest.version == partial.version && manifest.asset_name == partial.asset_name {
                return Ok(manifest.sha256);
            }
        }
    }

    if let Some(lj_url) = latest_json_url {
        if lj_url != checksums_url {
            if let Ok(resp) = client.get(lj_url).send().await {
                if resp.status().is_success() {
                    if let Ok(text) = resp.text().await {
                        if let Ok(ParsedReleasePayload::Ready(manifest)) =
                            parse_release_payload(&text, allow_http)
                        {
                            if manifest.version == partial.version
                                && manifest.asset_name == partial.asset_name
                            {
                                return Ok(manifest.sha256);
                            }
                        }
                    }
                }
            }
        }
    }

    Err(UpdateError::MissingChecksum(format!(
        "could not find SHA-256 entry for `{}` in release `{}`",
        partial.asset_name, partial.tag_name
    )))
}

async fn wait_cancelled(flag: &AtomicBool, notify: &Notify) {
    loop {
        let notified = notify.notified();
        if flag.load(Ordering::SeqCst) {
            return;
        }
        notified.await;
        if flag.load(Ordering::SeqCst) {
            return;
        }
    }
}

fn resolve_target_exe(config: &UpdateConfig) -> Result<PathBuf, UpdateError> {
    let raw = if let Some(ref custom) = config.target_exe_override {
        custom.clone()
    } else {
        std::env::current_exe().map_err(UpdateError::Io)?
    };
    Ok(resolve_executable_target(&raw))
}

fn run_download_and_install_blocking(
    config: &UpdateConfig,
    release: &ReleaseInfo,
    tx: &mpsc::Sender<UpdateEvent>,
    cancel_flag: &AtomicBool,
    cancel_notify: &Notify,
) -> Result<PathBuf, UpdateError> {
    let rt = build_current_thread_runtime()?;
    rt.block_on(run_download_and_install_async(
        config,
        release,
        tx,
        cancel_flag,
        cancel_notify,
    ))
}

async fn run_download_and_install_async(
    config: &UpdateConfig,
    release: &ReleaseInfo,
    tx: &mpsc::Sender<UpdateEvent>,
    cancel_flag: &AtomicBool,
    cancel_notify: &Notify,
) -> Result<PathBuf, UpdateError> {
    if cancel_flag.load(Ordering::SeqCst) {
        return Err(UpdateError::Cancelled);
    }

    let expected_sha = validate_sha256_hex(&release.sha256)?;
    let allow_http = is_loopback_url(&release.download_url);
    validate_download_url(&release.download_url, allow_http)?;

    let target_exe = resolve_target_exe(config)?;
    // Check writability up front so users in read-only directories get an immediate, clear message.
    let target_dir =
        ensure_install_dir_writable(&target_exe, config.fallback_install_dir.as_deref())?;

    let seq = DL_SEQ.fetch_add(1, Ordering::Relaxed);
    let download_tmp = target_dir.join(format!(
        ".anakot.download.{}.{seq}.tmp",
        std::process::id()
    ));
    let extract_tmp = target_dir.join(format!(
        ".anakot.extract.{}.{seq}.tmp",
        std::process::id()
    ));

    let res = (async {
        let client =
            build_http_client(&config.current_version, &release.download_url, allow_http, None)?;

        let mut response = tokio::select! {
            biased;
            _ = wait_cancelled(cancel_flag, cancel_notify) => {
                return Err(UpdateError::Cancelled);
            }
            resp = client.get(&release.download_url).send() => {
                resp.map_err(|e| UpdateError::Network(format!("download request failed: {e}")))?
            }
        };

        if !response.status().is_success() {
            return Err(UpdateError::Network(format!(
                "download URL returned HTTP {}",
                response.status()
            )));
        }

        let total_bytes = response
            .content_length()
            .filter(|&len| len > 0)
            .unwrap_or(release.size_bytes);

        let mut file = File::create(&download_tmp)?;
        let mut downloaded_bytes: u64 = 0;
        let mut last_emit = Instant::now();
        let mut last_emit_bytes: u64 = 0;

        let _ = tx.send(UpdateEvent::Progress(UpdateProgress::Downloading {
            downloaded_bytes: 0,
            total_bytes,
        }));

        loop {
            if cancel_flag.load(Ordering::SeqCst) {
                drop(file);
                return Err(UpdateError::Cancelled);
            }

            let next_chunk = tokio::select! {
                biased;
                _ = wait_cancelled(cancel_flag, cancel_notify) => {
                    drop(file);
                    return Err(UpdateError::Cancelled);
                }
                chunk = response.chunk() => {
                    chunk.map_err(|e| UpdateError::Network(format!("stream read error: {e}")))?
                }
            };

            let Some(bytes) = next_chunk else {
                break;
            };

            downloaded_bytes = downloaded_bytes.saturating_add(bytes.len() as u64);
            if downloaded_bytes > MAX_DOWNLOAD_BYTES {
                drop(file);
                return Err(UpdateError::Network(format!(
                    "download exceeded maximum allowed size ({} MiB)",
                    MAX_DOWNLOAD_BYTES / (1024 * 1024)
                )));
            }
            file.write_all(&bytes)?;

            let bytes_delta = downloaded_bytes.saturating_sub(last_emit_bytes);
            if last_emit_bytes == 0
                || bytes_delta >= 64 * 1024
                || last_emit.elapsed() >= Duration::from_millis(40)
            {
                let _ = tx.send(UpdateEvent::Progress(UpdateProgress::Downloading {
                    downloaded_bytes,
                    total_bytes: total_bytes.max(downloaded_bytes),
                }));
                last_emit = Instant::now();
                last_emit_bytes = downloaded_bytes;
            }
        }

        file.flush()?;
        file.sync_all()?;
        drop(file);

        // Emit final 100% download progress snapshot.
        let _ = tx.send(UpdateEvent::Progress(UpdateProgress::Downloading {
            downloaded_bytes,
            total_bytes: total_bytes.max(downloaded_bytes),
        }));

        if cancel_flag.load(Ordering::SeqCst) {
            return Err(UpdateError::Cancelled);
        }

        // Mandatory SHA-256 verification before touching the installed executable.
        let _ = tx.send(UpdateEvent::Progress(UpdateProgress::Verifying));
        verify_sha256_file(&download_tmp, &expected_sha)?;

        if cancel_flag.load(Ordering::SeqCst) {
            return Err(UpdateError::Cancelled);
        }

        // Extract `.tar.gz` archive if applicable, or install raw ELF executable directly.
        let _ = tx.send(UpdateEvent::Progress(UpdateProgress::Installing));
        let staged_binary_path = if is_tar_gz_asset(&release.asset_name)
            || is_tar_gz_asset(&release.download_url)
        {
            extract_binary_from_tar_gz(&download_tmp, &extract_tmp)?;
            extract_tmp.as_path()
        } else {
            download_tmp.as_path()
        };

        let installed_path = atomic_install_binary(
            staged_binary_path,
            &target_exe,
            config.fallback_install_dir.as_deref(),
        )?;

        Ok(installed_path)
    })
    .await;

    // Always clean up temporary staging files on success, cancellation, or error.
    let _ = fs::remove_file(&download_tmp);
    let _ = fs::remove_file(&extract_tmp);

    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::build_test_tar_gz;
    use sha2::{Digest, Sha256};
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    #[derive(Clone)]
    struct MockRoute {
        status: u16,
        content_type: &'static str,
        body: Vec<u8>,
        /// Optional delay between tiny chunks to test mid-download cancellation.
        chunk_delay: Option<(usize, Duration)>,
    }

    struct MockHttpServer {
        addr: String,
        stop: Arc<AtomicBool>,
        join: Option<std::thread::JoinHandle<()>>,
    }

    impl MockHttpServer {
        fn start(routes: HashMap<String, MockRoute>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let addr = format!("http://{}", listener.local_addr().unwrap());
            let stop = Arc::new(AtomicBool::new(false));
            let stop_bg = Arc::clone(&stop);

            let join = std::thread::spawn(move || {
                while !stop_bg.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let routes = routes.clone();
                            let stop_conn = Arc::clone(&stop_bg);
                            std::thread::spawn(move || {
                                let _ = stream.set_nonblocking(false);
                                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                                let mut req_buf = [0u8; 4096];
                                let n = stream.read(&mut req_buf).unwrap_or(0);
                                if n == 0 {
                                    return;
                                }
                                let req_str = String::from_utf8_lossy(&req_buf[..n]);
                                let path = req_str
                                    .lines()
                                    .next()
                                    .and_then(|l| l.split_whitespace().nth(1))
                                    .unwrap_or("/");

                                if let Some(route) = routes.get(path) {
                                    let reason = if route.status == 200 { "OK" } else { "ERR" };
                                    let header = format!(
                                        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                        route.status,
                                        reason,
                                        route.content_type,
                                        route.body.len()
                                    );
                                    if stream.write_all(header.as_bytes()).is_err() {
                                        return;
                                    }
                                    if let Some((chunk_sz, delay)) = route.chunk_delay {
                                        for chunk in route.body.chunks(chunk_sz.max(1)) {
                                            if stop_conn.load(Ordering::Relaxed) {
                                                break;
                                            }
                                            if stream.write_all(chunk).is_err() {
                                                break;
                                            }
                                            let _ = stream.flush();
                                            std::thread::sleep(delay);
                                        }
                                    } else {
                                        let _ = stream.write_all(&route.body);
                                        let _ = stream.flush();
                                    }
                                } else {
                                    let _ = stream.write_all(
                                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nnot found",
                                    );
                                }
                            });
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
            });

            Self {
                addr,
                stop,
                join: Some(join),
            }
        }

        fn url(&self, path: &str) -> String {
            format!("{}{}", self.addr, path)
        }
    }

    impl Drop for MockHttpServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(j) = self.join.take() {
                let _ = j.join();
            }
        }
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        hex::encode(Sha256::digest(bytes))
    }

    fn wait_for_event<F>(handle: &UpdaterHandle, timeout: Duration, mut pred: F) -> Vec<UpdateEvent>
    where
        F: FnMut(&UpdateEvent) -> bool,
    {
        let start = Instant::now();
        let mut seen = Vec::new();
        while start.elapsed() < timeout {
            for ev in handle.drain_events() {
                let done = pred(&ev);
                seen.push(ev);
                if done {
                    return seen;
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("timed out waiting for updater event; saw: {seen:?}");
    }

    #[test]
    fn mock_server_end_to_end_check_download_verify_and_atomic_swap() {
        let tmp = tempfile::tempdir().unwrap();
        let target_exe = tmp.path().join("anakot");
        let state_path = tmp.path().join("updater.json");
        fs::write(&target_exe, b"#!/bin/sh\necho v0.1.0\n").unwrap();

        let new_binary = b"#!/bin/sh\necho v0.2.0\n".to_vec();
        let new_sha = sha256_hex(&new_binary);

        let mut routes = HashMap::new();
        routes.insert(
            "/anakot-linux-x86_64".to_string(),
            MockRoute {
                status: 200,
                content_type: "application/octet-stream",
                body: new_binary.clone(),
                chunk_delay: None,
            },
        );
        let server = MockHttpServer::start(routes);

        // Serve latest.json pointing to the server's own binary URL.
        let mut routes2 = HashMap::new();
        let dl_url = server.url("/anakot-linux-x86_64");
        let manifest_json = format!(
            r#"{{
                "version": "0.2.0",
                "tag": "v0.2.0",
                "notes": "In-app Linux self-updater",
                "assetName": "anakot-linux-x86_64",
                "url": "{dl_url}",
                "sha256": "{new_sha}",
                "sizeBytes": {}
            }}"#,
            new_binary.len()
        );
        routes2.insert(
            "/latest.json".to_string(),
            MockRoute {
                status: 200,
                content_type: "application/json",
                body: manifest_json.into_bytes(),
                chunk_delay: None,
            },
        );
        let manifest_server = MockHttpServer::start(routes2);

        let cfg = UpdateConfig {
            current_version: "0.1.0".to_string(),
            repo_owner: "jackyjky123-ship-it".to_string(),
            repo_name: "anakot".to_string(),
            manifest_url_override: Some(manifest_server.url("/latest.json")),
            state_path,
            target_exe_override: Some(target_exe.clone()),
            fallback_install_dir: Some(tmp.path().join("fallback")),
        };

        let handle = UpdaterHandle::new(cfg);
        handle.check_for_updates(false);

        let check_events = wait_for_event(&handle, Duration::from_secs(10), |ev| {
            matches!(ev, UpdateEvent::CheckFinished { .. })
        });
        let release = match check_events.last().unwrap() {
            UpdateEvent::CheckFinished {
                manual: false,
                result: Ok(UpdateCheckResult::UpdateAvailable(info)),
            } => info.clone(),
            other => panic!("expected UpdateAvailable, got {other:?}"),
        };
        assert_eq!(release.version, "0.2.0");

        handle.start_download_and_install(release);
        let dl_events = wait_for_event(&handle, Duration::from_secs(10), |ev| {
            matches!(
                ev,
                UpdateEvent::Progress(
                    UpdateProgress::ReadyToRestart { .. }
                        | UpdateProgress::Failed(_)
                        | UpdateProgress::Cancelled
                )
            )
        });

        assert!(dl_events
            .iter()
            .any(|e| matches!(e, UpdateEvent::Progress(UpdateProgress::Downloading { .. }))));
        assert!(dl_events
            .iter()
            .any(|e| matches!(e, UpdateEvent::Progress(UpdateProgress::Verifying))));
        assert!(dl_events
            .iter()
            .any(|e| matches!(e, UpdateEvent::Progress(UpdateProgress::Installing))));
        assert!(matches!(
            dl_events.last().unwrap(),
            UpdateEvent::Progress(UpdateProgress::ReadyToRestart { exe_path, version })
                if exe_path == &target_exe && version == "0.2.0"
        ));

        // Verify new binary is atomically in place with 0o755 permissions and no leftover .tmp/.bak.
        assert_eq!(fs::read(&target_exe).unwrap(), new_binary);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&target_exe).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o755);
        }
        let leftovers: Vec<_> = fs::read_dir(tmp.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with(".anakot."))
            .collect();
        assert!(leftovers.is_empty(), "leftover temp files: {leftovers:?}");
    }

    #[test]
    fn mock_server_github_api_plus_sha256sums_and_tar_gz_extraction() {
        let tmp = tempfile::tempdir().unwrap();
        let target_exe = tmp.path().join("anakot");
        let state_path = tmp.path().join("updater.json");
        fs::write(&target_exe, b"old-v0.1.0").unwrap();

        let new_binary = b"#!/bin/sh\necho from-tarball-v0.3.0\n";
        let tar_gz_bytes = build_test_tar_gz(&[
            ("anakot-v0.3.0-linux-x86_64/README-LINUX.txt", b"readme"),
            ("anakot-v0.3.0-linux-x86_64/anakot", new_binary),
        ]);
        let tar_sha = sha256_hex(&tar_gz_bytes);

        let mut asset_routes = HashMap::new();
        asset_routes.insert(
            "/anakot-v0.3.0-linux-x86_64.tar.gz".to_string(),
            MockRoute {
                status: 200,
                content_type: "application/gzip",
                body: tar_gz_bytes.clone(),
                chunk_delay: None,
            },
        );
        asset_routes.insert(
            "/SHA256SUMS.txt".to_string(),
            MockRoute {
                status: 200,
                content_type: "text/plain",
                body: format!("{tar_sha}  anakot-v0.3.0-linux-x86_64.tar.gz\n").into_bytes(),
                chunk_delay: None,
            },
        );
        let asset_server = MockHttpServer::start(asset_routes);

        let gh_json = format!(
            r#"{{
                "tag_name": "v0.3.0",
                "body": "Tarball release notes",
                "assets": [
                    {{
                        "name": "anakot-v0.3.0-linux-x86_64.tar.gz",
                        "size": {},
                        "browser_download_url": "{}"
                    }},
                    {{
                        "name": "SHA256SUMS.txt",
                        "size": 100,
                        "browser_download_url": "{}"
                    }}
                ]
            }}"#,
            tar_gz_bytes.len(),
            asset_server.url("/anakot-v0.3.0-linux-x86_64.tar.gz"),
            asset_server.url("/SHA256SUMS.txt"),
        );

        let mut api_routes = HashMap::new();
        api_routes.insert(
            "/releases/latest".to_string(),
            MockRoute {
                status: 200,
                content_type: "application/json",
                body: gh_json.into_bytes(),
                chunk_delay: None,
            },
        );
        let api_server = MockHttpServer::start(api_routes);

        let cfg = UpdateConfig {
            current_version: "0.1.0".to_string(),
            repo_owner: "jackyjky123-ship-it".to_string(),
            repo_name: "anakot".to_string(),
            manifest_url_override: Some(api_server.url("/releases/latest")),
            state_path,
            target_exe_override: Some(target_exe.clone()),
            fallback_install_dir: None,
        };

        let handle = UpdaterHandle::new(cfg);
        handle.check_for_updates(true);
        let evs = wait_for_event(&handle, Duration::from_secs(10), |ev| {
            matches!(ev, UpdateEvent::CheckFinished { .. })
        });
        let release = match evs.last().unwrap() {
            UpdateEvent::CheckFinished {
                manual: true,
                result: Ok(UpdateCheckResult::UpdateAvailable(info)),
            } => info.clone(),
            other => panic!("expected UpdateAvailable, got {other:?}"),
        };
        assert_eq!(release.sha256, tar_sha);

        handle.start_download_and_install(release);
        let dl_evs = wait_for_event(&handle, Duration::from_secs(10), |ev| {
            matches!(
                ev,
                UpdateEvent::Progress(
                    UpdateProgress::ReadyToRestart { .. } | UpdateProgress::Failed(_)
                )
            )
        });
        assert!(matches!(
            dl_evs.last().unwrap(),
            UpdateEvent::Progress(UpdateProgress::ReadyToRestart { .. })
        ));
        assert_eq!(fs::read(&target_exe).unwrap(), new_binary);
    }

    #[test]
    fn mock_server_rejects_bad_sha256_and_leaves_original_binary_untouched() {
        let tmp = tempfile::tempdir().unwrap();
        let target_exe = tmp.path().join("anakot");
        let original = b"original-good-binary";
        fs::write(&target_exe, original).unwrap();

        let mut routes = HashMap::new();
        routes.insert(
            "/tampered".to_string(),
            MockRoute {
                status: 200,
                content_type: "application/octet-stream",
                body: b"corrupted-tampered-bytes".to_vec(),
                chunk_delay: None,
            },
        );
        let server = MockHttpServer::start(routes);

        let cfg = UpdateConfig {
            current_version: "0.1.0".to_string(),
            repo_owner: "jackyjky123-ship-it".to_string(),
            repo_name: "anakot".to_string(),
            manifest_url_override: Some(server.url("/latest.json")),
            state_path: tmp.path().join("updater.json"),
            target_exe_override: Some(target_exe.clone()),
            fallback_install_dir: None,
        };
        let handle = UpdaterHandle::new(cfg);

        let release = ReleaseInfo {
            version: "0.2.0".to_string(),
            tag_name: "v0.2.0".to_string(),
            notes: String::new(),
            asset_name: "anakot-linux-x86_64".to_string(),
            download_url: server.url("/tampered"),
            sha256: "f".repeat(64),
            size_bytes: 24,
            published_at: None,
        };

        handle.start_download_and_install(release);
        let evs = wait_for_event(&handle, Duration::from_secs(10), |ev| {
            matches!(
                ev,
                UpdateEvent::Progress(
                    UpdateProgress::Failed(_) | UpdateProgress::ReadyToRestart { .. }
                )
            )
        });

        match evs.last().unwrap() {
            UpdateEvent::Progress(UpdateProgress::Failed(msg)) => {
                assert!(msg.contains("SHA-256"), "unexpected error: {msg}");
            }
            other => panic!("expected Failed checksum mismatch, got {other:?}"),
        }
        assert_eq!(fs::read(&target_exe).unwrap(), original);
        // Ensure no leftover .tmp files exist.
        let leftovers: Vec<_> = fs::read_dir(tmp.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with(".anakot."))
            .collect();
        assert!(leftovers.is_empty(), "leftover temp files: {leftovers:?}");
    }

    #[test]
    fn mock_server_mid_download_cancel_deletes_tmp_and_keeps_original() {
        let tmp = tempfile::tempdir().unwrap();
        let target_exe = tmp.path().join("anakot");
        let original = b"original-running-binary";
        fs::write(&target_exe, original).unwrap();

        let slow_body = vec![b'A'; 64 * 1024];
        let slow_sha = sha256_hex(&slow_body);

        let mut routes = HashMap::new();
        routes.insert(
            "/slow-binary".to_string(),
            MockRoute {
                status: 200,
                content_type: "application/octet-stream",
                body: slow_body.clone(),
                // 2 KiB every 60 ms -> ~1.9 seconds total; plenty of time to cancel mid-stream.
                chunk_delay: Some((2048, Duration::from_millis(60))),
            },
        );
        let server = MockHttpServer::start(routes);

        let cfg = UpdateConfig {
            current_version: "0.1.0".to_string(),
            repo_owner: "jackyjky123-ship-it".to_string(),
            repo_name: "anakot".to_string(),
            manifest_url_override: Some(server.url("/latest.json")),
            state_path: tmp.path().join("updater.json"),
            target_exe_override: Some(target_exe.clone()),
            fallback_install_dir: None,
        };
        let handle = UpdaterHandle::new(cfg);

        let release = ReleaseInfo {
            version: "0.2.0".to_string(),
            tag_name: "v0.2.0".to_string(),
            notes: String::new(),
            asset_name: "anakot-linux-x86_64".to_string(),
            download_url: server.url("/slow-binary"),
            sha256: slow_sha,
            size_bytes: slow_body.len() as u64,
            published_at: None,
        };

        handle.start_download_and_install(release);

        // Wait until at least one chunk has arrived, then cancel immediately.
        wait_for_event(&handle, Duration::from_secs(5), |ev| {
            matches!(
                ev,
                UpdateEvent::Progress(UpdateProgress::Downloading {
                    downloaded_bytes,
                    ..
                }) if *downloaded_bytes > 0
            )
        });

        handle.cancel_download();

        let evs = wait_for_event(&handle, Duration::from_secs(5), |ev| {
            matches!(
                ev,
                UpdateEvent::Progress(
                    UpdateProgress::Cancelled
                        | UpdateProgress::ReadyToRestart { .. }
                        | UpdateProgress::Failed(_)
                )
            )
        });
        assert!(matches!(
            evs.last().unwrap(),
            UpdateEvent::Progress(UpdateProgress::Cancelled)
        ));

        // Original binary must be completely untouched and all `.tmp` files cleaned up.
        assert_eq!(fs::read(&target_exe).unwrap(), original);
        let leftovers: Vec<_> = fs::read_dir(tmp.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with(".anakot."))
            .collect();
        assert!(leftovers.is_empty(), "leftover temp files after cancel: {leftovers:?}");
    }

    #[test]
    fn mock_server_skip_version_persists_across_reloads() {
        let tmp = tempfile::tempdir().unwrap();
        let state_path = tmp.path().join("updater.json");

        let sha = sha256_hex(b"payload");
        let manifest_json = format!(
            r#"{{
                "version": "0.2.0",
                "tag": "v0.2.0",
                "notes": "Skipped release",
                "assetName": "anakot-linux-x86_64",
                "url": "https://example.com/anakot-linux-x86_64",
                "sha256": "{sha}",
                "sizeBytes": 7
            }}"#
        );
        let mut routes = HashMap::new();
        routes.insert(
            "/latest.json".to_string(),
            MockRoute {
                status: 200,
                content_type: "application/json",
                body: manifest_json.into_bytes(),
                chunk_delay: None,
            },
        );
        let server = MockHttpServer::start(routes);

        let make_cfg = || UpdateConfig {
            current_version: "0.1.0".to_string(),
            repo_owner: "jackyjky123-ship-it".to_string(),
            repo_name: "anakot".to_string(),
            manifest_url_override: Some(server.url("/latest.json")),
            state_path: state_path.clone(),
            target_exe_override: None,
            fallback_install_dir: None,
        };

        // First instance skips 0.2.0.
        let handle1 = UpdaterHandle::new(make_cfg());
        handle1.skip_version("v0.2.0").unwrap();
        assert_eq!(handle1.skipped_version().as_deref(), Some("0.2.0"));

        // Fresh reloaded instance sees Skipped on automatic check (include_skipped = false)...
        let handle2 = UpdaterHandle::new(make_cfg());
        assert_eq!(handle2.skipped_version().as_deref(), Some("0.2.0"));
        handle2.check_for_updates(false);
        let evs_auto = wait_for_event(&handle2, Duration::from_secs(5), |ev| {
            matches!(ev, UpdateEvent::CheckFinished { .. })
        });
        assert!(matches!(
            evs_auto.last().unwrap(),
            UpdateEvent::CheckFinished {
                manual: false,
                result: Ok(UpdateCheckResult::Skipped(info))
            } if info.version == "0.2.0"
        ));

        // ...but still surfaces UpdateAvailable on manual check (include_skipped = true).
        handle2.check_for_updates(true);
        let evs_manual = wait_for_event(&handle2, Duration::from_secs(5), |ev| {
            matches!(ev, UpdateEvent::CheckFinished { .. })
        });
        assert!(matches!(
            evs_manual.last().unwrap(),
            UpdateEvent::CheckFinished {
                manual: true,
                result: Ok(UpdateCheckResult::UpdateAvailable(info))
            } if info.version == "0.2.0"
        ));

        // Clearing skipped version restores automatic detection.
        handle2.clear_skipped_version().unwrap();
        assert_eq!(handle2.skipped_version(), None);
        handle2.check_for_updates(false);
        let evs_cleared = wait_for_event(&handle2, Duration::from_secs(5), |ev| {
            matches!(ev, UpdateEvent::CheckFinished { .. })
        });
        assert!(matches!(
            evs_cleared.last().unwrap(),
            UpdateEvent::CheckFinished {
                manual: false,
                result: Ok(UpdateCheckResult::UpdateAvailable(_))
            }
        ));
    }

    #[test]
    fn mock_server_up_to_date_and_http_error_resilience() {
        let tmp = tempfile::tempdir().unwrap();
        let sha = sha256_hex(b"same-version");
        let manifest_json = format!(
            r#"{{
                "version": "0.2.0",
                "tag": "v0.2.0",
                "url": "https://example.com/anakot-linux-x86_64",
                "sha256": "{sha}",
                "sizeBytes": 12
            }}"#
        );

        let mut routes = HashMap::new();
        routes.insert(
            "/latest.json".to_string(),
            MockRoute {
                status: 200,
                content_type: "application/json",
                body: manifest_json.into_bytes(),
                chunk_delay: None,
            },
        );
        routes.insert(
            "/fail.json".to_string(),
            MockRoute {
                status: 503,
                content_type: "text/plain",
                body: b"service unavailable".to_vec(),
                chunk_delay: None,
            },
        );
        let server = MockHttpServer::start(routes);

        // Current 0.2.0 == Remote 0.2.0 => UpToDate
        let cfg_same = UpdateConfig {
            current_version: "0.2.0".to_string(),
            repo_owner: "jackyjky123-ship-it".to_string(),
            repo_name: "anakot".to_string(),
            manifest_url_override: Some(server.url("/latest.json")),
            state_path: tmp.path().join("updater.json"),
            target_exe_override: None,
            fallback_install_dir: None,
        };
        let handle = UpdaterHandle::new(cfg_same);
        handle.check_for_updates(false);
        let evs = wait_for_event(&handle, Duration::from_secs(5), |ev| {
            matches!(ev, UpdateEvent::CheckFinished { .. })
        });
        assert!(matches!(
            evs.last().unwrap(),
            UpdateEvent::CheckFinished {
                manual: false,
                result: Ok(UpdateCheckResult::UpToDate { current })
            } if current == "0.2.0"
        ));
        assert!(!handle.is_checking());

        // HTTP 503 => clean Err without panicking or sticking busy flag
        let cfg_err = UpdateConfig {
            current_version: "0.1.0".to_string(),
            repo_owner: "jackyjky123-ship-it".to_string(),
            repo_name: "anakot".to_string(),
            manifest_url_override: Some(server.url("/fail.json")),
            state_path: tmp.path().join("updater.json"),
            target_exe_override: None,
            fallback_install_dir: None,
        };
        let handle_err = UpdaterHandle::new(cfg_err);
        handle_err.check_for_updates(true);
        let evs_err = wait_for_event(&handle_err, Duration::from_secs(5), |ev| {
            matches!(ev, UpdateEvent::CheckFinished { .. })
        });
        assert!(matches!(
            evs_err.last().unwrap(),
            UpdateEvent::CheckFinished {
                manual: true,
                result: Err(msg)
            } if msg.contains("503")
        ));
        assert!(!handle_err.is_checking());
    }

    #[cfg(unix)]
    #[test]
    fn mock_server_symlink_in_readonly_dir_updates_writable_real_target() {
        use std::os::unix::fs::{symlink, PermissionsExt};

        // Skip only if running as root (bypasses 0o555 POSIX directory bits).
        if std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("Uid:"))
                    .and_then(|l| l.split_whitespace().nth(2))
                    .map(|euid| euid == "0")
            })
            .unwrap_or(false)
        {
            return;
        }

        let tmp = tempfile::tempdir().unwrap();
        let ro_link_dir = tmp.path().join("ro_links");
        let rw_real_dir = tmp.path().join("rw_real");
        fs::create_dir_all(&ro_link_dir).unwrap();
        fs::create_dir_all(&rw_real_dir).unwrap();

        let real_exe = rw_real_dir.join("anakot");
        let link_exe = ro_link_dir.join("anakot");
        fs::write(&real_exe, b"old-real-v0.1.0").unwrap();
        symlink(&real_exe, &link_exe).unwrap();
        fs::set_permissions(&ro_link_dir, fs::Permissions::from_mode(0o555)).unwrap();

        let new_binary = b"#!/bin/sh\necho symlink-updated-v0.2.0\n".to_vec();
        let new_sha = sha256_hex(&new_binary);
        let mut routes = HashMap::new();
        routes.insert(
            "/anakot-linux-x86_64".to_string(),
            MockRoute {
                status: 200,
                content_type: "application/octet-stream",
                body: new_binary.clone(),
                chunk_delay: None,
            },
        );
        let server = MockHttpServer::start(routes);

        let cfg = UpdateConfig {
            current_version: "0.1.0".to_string(),
            repo_owner: "jackyjky123-ship-it".to_string(),
            repo_name: "anakot".to_string(),
            manifest_url_override: Some(server.url("/latest.json")),
            state_path: tmp.path().join("updater.json"),
            target_exe_override: Some(link_exe.clone()),
            fallback_install_dir: None,
        };
        let handle = UpdaterHandle::new(cfg);

        let release = ReleaseInfo {
            version: "0.2.0".to_string(),
            tag_name: "v0.2.0".to_string(),
            notes: String::new(),
            asset_name: "anakot-linux-x86_64".to_string(),
            download_url: server.url("/anakot-linux-x86_64"),
            sha256: new_sha,
            size_bytes: new_binary.len() as u64,
            published_at: None,
        };

        handle.start_download_and_install(release);
        let evs = wait_for_event(&handle, Duration::from_secs(10), |ev| {
            matches!(
                ev,
                UpdateEvent::Progress(
                    UpdateProgress::ReadyToRestart { .. } | UpdateProgress::Failed(_)
                )
            )
        });

        // Restore dir permissions before assertions so tempdir cleanup always succeeds.
        fs::set_permissions(&ro_link_dir, fs::Permissions::from_mode(0o755)).unwrap();

        let canonical_real = fs::canonicalize(&real_exe).unwrap();
        assert!(matches!(
            evs.last().unwrap(),
            UpdateEvent::Progress(UpdateProgress::ReadyToRestart { exe_path, version })
                if exe_path == &canonical_real && version == "0.2.0"
        ));
        assert_eq!(fs::read(&real_exe).unwrap(), new_binary);
        assert_eq!(fs::read(&link_exe).unwrap(), new_binary);
    }
}
