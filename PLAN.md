# Anakot Native — Phase 5 Plan: Linux Distributable Download & In-App Self-Updater

> **Lead:** L (`t1p`) — planning, worktree orchestration, review/merge, final release build & packaging
> **Architect / Updater Crate & Release Packaging:** Light (`t25`, branch `feat/linux-updater-core`, worktree `../AiVideoEditor-light-updater`)
> **Frontend / Update Modal, Header Badge & Settings UI:** Misa (`t26`, branch `feat/linux-updater-ui`, worktree `../AiVideoEditor-misa-updater`)
> **Tester & Reviewer:** Near (`t27`, reviews Light → Misa → Final Gate + local mock HTTP update-server end-to-end self-update test!)
> **Date:** 2026-12-27
> **Status:** DRAFT — awaiting user approval before creating worktrees or writing code.

---

## 1. Goal

Deliver a **one-file Linux download** for testers and a **safe, zero-reinstall in-app self-updater** backed by GitHub Releases (`https://github.com/jackyjky123-ship-it/anakot`):

1. **Truly Portable Single-File Linux Download:**
   - Verified via `ldd`: `target/release/anakot` (22 MB) dynamically links **only** `libc`, `libm`, and `libgcc_s` (Vulkan/Wayland/X11 are loaded via `dlopen`).
   - Package both a standalone `anakot-linux-x86_64` executable and a clean `anakot-v<version>-linux-x86_64.tar.gz` archive + `SHA256SUMS.txt` + `latest.json` release manifest, plus an optional one-line Linux installer/desktop launcher script (`install-linux.sh`) and a GitHub Actions workflow (`.github/workflows/release-linux.yml`) so every version tag (`v0.1.0`, `v0.1.1`, ...) automatically builds and publishes downloadable Linux update artifacts.
2. **In-App Self-Updater (User Always In Control):**
   - On startup (non-blocking background check, throttled cleanly) and on-demand via **Header Menu → Check for Updates**, Anakot checks GitHub Releases (`https://api.github.com/repos/jackyjky123-ship-it/anakot/releases/latest`, overridable via `ANAKOT_UPDATE_URL` for local testing & custom feeds).
   - If a newer semver release exists (`remote > current`), show an unobtrusive **Update Available (`vX.Y.Z`)** badge in the top header and an **Update Available** modal displaying version (`v0.1.0 → v0.2.0`), release notes, and download size, with explicit choices:
     - **`Update Now`**: downloads in background with live progress bar (and a **`Cancel`** button during download that cleanly aborts without touching the installed binary!), verifies SHA-256 digest before touching disk, atomically swaps the running binary via sibling temp file + backup `.bak` + `rename` (with automatic rollback on failure), and offers **`Restart Now`** (re-execs preserving `--project <dir>`) or **`Restart Later`**.
     - **`Later` / `Cancel`**: dismisses the dialog immediately without interrupting editing; the subtle header badge (`Update vX.Y.Z`) stays available whenever the user decides to update later.
     - **`Skip This Version`**: persisted in `~/.config/anakot/updater.json` so that specific version won't auto-pop again (manual *Check for Updates* still shows it).

---

## 2. Security & Reliability Guardrails

- **Mandatory SHA-256 verification:** Never replace the running executable unless the downloaded bytes match the release's `SHA256SUMS.txt` / `latest.json` SHA-256 digest (rejects corrupted or tampered downloads).
- **Atomic swap + rollback:** Stage to `<exe_dir>/.anakot.update.tmp`, set `0o755`, back up current binary to `<exe_dir>/.anakot.prev.bak`, atomically `rename` new binary into place, and automatically restore `.bak` if swap fails. Handles read-only install dirs cleanly with a clear fallback message (e.g., save updated binary to `~/.local/bin/anakot` or explain permission needed).
- **Cancellable download:** Pressing `Cancel` mid-download sets an `AtomicBool` cancel flag, stops the HTTP stream immediately, deletes `.tmp`, and leaves the running app untouched.
- **Zero-crash offline behavior:** Offline/rate-limited startup checks fail silently in the background (never blocking startup or showing annoying error popups unless the user explicitly clicked *Check for Updates*).
- **Zero shared file ownership** between Light and Misa.

---

## 3. Task 1 — Light (Architect: `anakot-updater` Crate + Packaging & Release Workflow)

**Branch / worktree:** `feat/linux-updater-core` (`../AiVideoEditor-light-updater`, branched from `native-rust`)

**Owned files (ONLY Light edits these):**
- `Cargo.toml` (add `crates/anakot-updater` to workspace members & `[workspace.dependencies]`)
- `crates/anakot-updater/**`
- `scripts/package-linux.sh`
- `scripts/install-linux.sh`
- `.github/workflows/release-linux.yml`

### Public API Produced for Misa (`anakot-updater`)
- `UpdateConfig`: `current_version: String`, `repo_owner: String`, `repo_name: String`, `manifest_url_override: Option<String>` (reads `ANAKOT_UPDATE_URL`), `state_path: PathBuf` (`~/.config/anakot/updater.json`).
- `ReleaseInfo`: `version: String`, `tag_name: String`, `notes: String`, `asset_name: String`, `download_url: String`, `sha256: String`, `size_bytes: u64`, `published_at: Option<String>`.
- `UpdateCheckResult`: `UpToDate { current }`, `UpdateAvailable(ReleaseInfo)`, `Skipped(ReleaseInfo)` (when user previously clicked *Skip This Version* and `include_skipped == false`).
- `UpdateProgress`: `Downloading { downloaded_bytes, total_bytes }`, `Verifying`, `Installing`, `ReadyToRestart { exe_path, version }`, `Cancelled`, `Failed(String)`.
- `UpdaterHandle` (thread-safe non-blocking controller backed by `std::sync::mpsc` + `Arc<AtomicBool>` cancel flag):
  - `check_for_updates(include_skipped: bool)` (background thread; parses both `latest.json` manifest and GitHub Releases API JSON + `SHA256SUMS.txt`)
  - `start_download_and_install(release: ReleaseInfo)` (streaming download with progress + cancel check + SHA-256 verification + atomic `.tar.gz`/raw-ELF extract & swap over `current_exe()`)
  - `cancel_download()`
  - `skip_version(version: &str)` / `clear_skipped_version()`
  - `restart_into_updated_binary(current_args: &[String]) -> Result<!, UpdateError>` (Unix `exec` / clean spawn + exit)
- Strict semver comparison (`0.1.0 < 0.1.1 < 0.2.0`, prerelease handling, strips leading `v`).
- **Packaging (`scripts/package-linux.sh`):** builds `cargo build --release -p anakot-editor`, strips symbols if available (or keeps crisp size), outputs into `dist/`:
  - `dist/anakot-v<ver>-linux-x86_64.tar.gz` (contains `anakot`, `README-LINUX.txt`, `install-linux.sh`)
  - `dist/anakot-linux-x86_64` (direct single-file binary)
  - `dist/SHA256SUMS.txt`
  - `dist/latest.json` (structured update manifest with `version`, `tag`, `notes`, `url`, `sha256`, `sizeBytes`)
- **GitHub Actions (`.github/workflows/release-linux.yml`):** triggers on `v*` tag push (and `workflow_dispatch`), installs `slangc` + Rust stable, runs `cargo test --workspace`, runs `scripts/package-linux.sh`, and uploads all 4 artifacts to the GitHub Release!

### Light Done Criteria
- Unit & integration tests in `anakot-updater` (including **real local HTTP mock server test**: check returns `UpdateAvailable`, download reports progress, bad SHA-256 is rejected with original file untouched, mid-download `cancel_download()` aborts cleanly with `.tmp` removed, valid SHA-256 atomically swaps a dummy executable and preserves `0o755` permissions, `skip_version` persists across reloads).
- `scripts/package-linux.sh` runs cleanly and produces valid `dist/` artifacts with matching `sha256sum -c SHA256SUMS.txt`.
- `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` pass cleanly.

---

## 4. Task 2 — Misa (Frontend: Update Modal, Header Badge & Restart UX in `anakot-editor`)

**Branch / worktree:** `feat/linux-updater-ui` (`../AiVideoEditor-misa-updater`, branched from updated `native-rust` after Light merges)

**Owned files (ONLY Misa edits these):**
- `crates/anakot-editor/Cargo.toml` (add `anakot-updater.workspace = true`)
- `crates/anakot-editor/src/**` (add `ui_updater.rs` + wire cleanly into `state.rs`, `app.rs`, `renderer.rs`, `ui_header.rs`, `main.rs`)

### Concrete Deliverables
1. **Non-blocking startup check + manual check:**
   - Fires background `updater.check_for_updates(false)` shortly after launch (never blocks UI; silent if offline).
   - Adds **"Check for Updates"** action inside the Header Menu dropdown (with live status: *"Up to date (v0.1.0)"* or *"Update available: vX.Y.Z"*).
   - Supports `--demo-update-modal` CLI flag (works with `--snapshot`) so Misa and Near can visually verify the Update Available modal & download progress states cleanly!
2. **Header Update Badge (non-intrusive):**
   - When an update is available and the user clicked **Later / Cancel**, show a crisp compact pill in the top header (`Update vX.Y.Z`) that re-opens the Update modal whenever clicked.
3. **Update Modal (`ui_updater.rs`) — Option A Anakot Visual Identity:**
   - Topmost modal layer with click-through protection (backdrop click or `Esc` = **Later / Cancel** when idle; during download, **Cancel Download** aborts cleanly).
   - Displays:
     - Current → New version badge (`v0.1.0 → v0.2.0`), download size (e.g. `22.1 MB`), and scrollable release notes.
     - **Available state buttons:** **`Update Now`** (crimson primary CTA), **`Later`** (secondary), **`Skip Version`** (muted text button).
     - **Downloading / Verifying / Installing state:** crisp progress bar (`12.4 / 22.1 MB · 56%`), status text (`Verifying SHA-256…`), and **`Cancel`** button.
     - **Ready to Restart state:** success badge (`Updated to v0.2.0`), **`Restart Now`** (crimson CTA — relaunches updated binary preserving `--project`), and **`Restart Later`**.
     - **Error state:** clear message (e.g. checksum mismatch / network error) + **`Retry`** and **`Close`** buttons.
4. **Idle wakeup wiring:** `app.rs` wakes while an update check or download is active so progress bars and modals render smoothly even without mouse movement.

### Misa Done Criteria
- Unit/integration tests for Update modal states (Available, Later dismiss keeps header badge, Skip persists, Cancel mid-download, ReadyToRestart, modal click-through guard).
- Visual verification of `--snapshot --demo-update-modal` at `1440x900` and `960x600`.
- `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` pass with 0 warnings.

---

## 5. Review, Final Gate & Publishing the First Linux Download (`v0.1.0`)

1. Near reviews Light's branch → L merges into `native-rust`.
2. Near reviews Misa's branch (including live Vulkan window + local mock HTTP update server end-to-end self-update test + visual snapshot check) → L merges into `native-rust`.
3. Near runs Final Gate on `native-rust`.
4. L builds the Linux release artifacts via `scripts/package-linux.sh` (`dist/anakot-v0.1.0-linux-x86_64.tar.gz`, `dist/anakot-linux-x86_64`, `dist/SHA256SUMS.txt`, `dist/latest.json`) and—with your approval—pushes `native-rust` → `anakot/main` + tags `v0.1.0` so GitHub Actions publishes the downloadable release immediately!
