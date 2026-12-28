# Anakot Native — Phase 5 Plan: Linux Distributable Download & In-App Self-Updater

> **Lead:** L (`t1p`) — planning, worktree orchestration, review/merge, final release build & packaging
> **Architect / Updater Crate & Release Packaging:** Light (`t25`, branch `feat/linux-updater-core`, worktree `../AiVideoEditor-light-updater`)
> **Frontend / Update Modal, Header Badge & Settings UI:** Misa (`t26`, branch `feat/linux-updater-ui`, worktree `../AiVideoEditor-misa-updater`)
> **Tester & Reviewer:** Near (`t27`, reviews Light → Misa → Final Gate + local mock HTTP update-server end-to-end self-update test!)
> **Date:** 2026-12-27
> **Status:** DRAFT — awaiting user approval before creating worktrees or writing code.

---

## 1. Goal

Deliver a **one-file Linux download** for testers and a **safe, zero-reinstall in-app self-updater** backed by GitHub Releases (`https://github.com/jackyjky123-ship-it/swichy_studio`):

1. **Truly Portable Single-File Linux Download:**
   - Verified via `ldd`: `target/release/anakot` (22 MB) dynamically links **only** `libc`, `libm`, and `libgcc_s` (Vulkan/Wayland/X11 are loaded via `dlopen`).
   - Package both a standalone `anakot-linux-x86_64` executable and a clean `anakot-v<version>-linux-x86_64.tar.gz` archive + `SHA256SUMS.txt` + `latest.json` release manifest, plus an optional one-line Linux installer/desktop launcher script (`install-linux.sh`) and a GitHub Actions workflow (`.github/workflows/release-linux.yml`) so every version tag (`v0.1.0`, `v0.1.1`, ...) automatically builds and publishes downloadable Linux update artifacts.
2. **In-App Self-Updater (User Always In Control):**
   - On startup (non-blocking background check, throttled cleanly) and on-demand via **Header Menu → Check for Updates**, Anakot checks GitHub Releases (`https://api.github.com/repos/jackyjky123-ship-it/swichy_studio/releases/latest`, overridable via `ANAKOT_UPDATE_URL` for local testing & custom feeds).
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

---

## 6. Phase 6 Extension (Approved): Razor-Sharp HiDPI Font/UI Fix + Full Shrimply Properties & GPU Modifier Ecosystem

> Merged into the same release milestone before shipping Linux `v0.1.0` so testers receive a razor-sharp, glitch-free, Shrimply-ecosystem NLE with in-app self-updates on Day 1.

### 6.1 Root Causes Eliminated (Zero Blur, Zero Font Glitches)
1. **GPU Shader & Sampler (`crates/anakot-gpu` — Light):**
   - `ui_batch.rs`: separate dedicated **`FilterMode::Nearest` glyph sampler** (zero bilinear smear on 1:1 physical glyph texels) while keeping `FilterMode::Linear` for scaled external stage/image textures.
   - `ui_sdf.slang`: bypass rounded-box SDF edge fading (`outer_a`) completely for glyph quads (`kind == 3 && flags > 0.5`), returning crisp `float4(prim.color.rgb, prim.color.a * sampled.a)` directly; tighten border/rect `aa` from `max(0.75 / scale, 0.5)` to `0.5 / scale` so every 1px border & hairline is razor sharp.
2. **HiDPI Text Rasterizer & Zero-Glitch Atlas (`crates/anakot-ui/src/text.rs` — Misa):**
   - Add `TextRenderer::set_scale_factor(scale_factor: f32)` and rasterize `cosmic-text` glyphs at **real physical `scale_factor`** (`glyph.physical((0.0, 0.0), scale)`), snapping glyph quads to exact physical pixel boundaries (`(pos * scale).round() / scale`), and mapping exact `[ax..ax+gw]` UVs with zero extra `±1px` blur padding.
   - Pre-allocate `2048×2048` RGBA8 glyph atlas up front and **NEVER call `grow_atlas()` or `reset_atlas()` mid-frame** (if nearing full, flag `needs_reset_next_frame` and reset cleanly ONLY inside `begin_frame()` before any glyphs are queued—completely eliminating mid-frame UV corruption / font glitches!).
   - Wire `text.set_scale_factor(scale_factor)` and `text.begin_frame()` in `StudioRenderer::render_frame`.

### 6.2 Task 1B — Light (Core & GPU Slang Modifier Ecosystem)
**Branch / worktree:** `feat/shrimply-modifiers-gpu` (`../AiVideoEditor-light-modifiers`, branched from `native-rust` after Light's Phase 5 updater merges)

**Owned files (ONLY Light edits these):**
- `crates/anakot-core/**`
- `crates/anakot-gpu/**`
- `crates/anakot-export/**` (wire `StageCompositor` modifier evaluation through pipe export)

**Concrete Deliverables:**
1. **`anakot-core` Shrimply-Parity Property & Modifier Ecosystem (`modifiers.rs` + `project.rs`):**
   - **`VisualModifier`** (`id`, `enabled`, `effect: VisualModifierEffect`, `keyframes`):
     - **Color & Tone:** `ColorCorrection` (exposure, brightness, contrast, saturation, temperature, tint, hue), `ColorGrading` (lift, gamma, gain), `Vignette` (intensity, softness, roundness), `Invert` (amount), `Duotone` (shadow_color, highlight_color, mix), `Posterize` (levels), `Threshold` (cutoff).
     - **Blur & Focus:** `GaussianBlur` (radius), `DirectionalBlur` (radius, angle_deg), `RadialBlur` (strength, center_x, center_y), `Sharpen` (amount).
     - **Transform & Geometry:** `Crop` (top, bottom, left, right, feather), `CameraShake` (amplitude, frequency, rotation_deg), `Mirror` (horizontal, vertical), `Fisheye` (strength), `WaveRipple` (amplitude, frequency, speed).
     - **Stylize & Effects:** `GlowBloom` (threshold, intensity, radius), `DropShadow` (offset_x, offset_y, blur, color), `AlphaOutline` (width, color), `ChromaticAberration` (offset_px, angle_deg), `Glitch` (intensity, block_size, rgb_split), `FilmGrain` (intensity, size), `Pixelate` (block_size), `Halftone` (dot_size, contrast), `ScanlinesCrt` (density, opacity, curvature).
     - **Keying & Masking:** `ChromaKey` (key_color, similarity, smoothness, spill_suppression), `LumaKey` (min_luma, max_luma, feather), `ShapeMask` (shape: Rect/Ellipse, x, y, w, h, feather, invert).
   - **`AudioModifier`** (`id`, `enabled`, `effect: AudioModifierEffect`):
     - `Gain` (db), `Pan` (-1..1), `ParametricEq` (low_db, mid_db, high_db, mid_freq_hz), `Compressor` (threshold_db, ratio, attack_ms, release_ms), `Limiter` (ceiling_db), `NoiseGate` (threshold_db, range_db), `Filter` (kind: LowPass/HighPass/BandPass, cutoff_hz, resonance), `Reverb` (room_size, damping, mix), `Echo` (delay_ms, feedback, mix), `PitchShift` (semitones), `StereoWidth` (width), `Denoise` (strength), `LoudnessNormalize` (target_lufs).
   - **`BlendMode`** on clips (`Normal`, `Multiply`, `Screen`, `Overlay`, `Add`, `SoftLight`, `Difference`).
   - **Expanded `TransitionKind` (20+ Shrimply-parity presets):** `None`, `Fade`, `Dissolve`, `SlideLeft`, `SlideRight`, `SlideUp`, `SlideDown`, `WhipPan`, `CrashZoom`, `Spin`, `BouncePush`, `Pop`, `Drop`, `Rise`, `Flip`, `Glitch`, `WipeLeft`, `WipeRight`, `Iris`, `ClockWipe`, `ZoomIn`, `ZoomBlur`, `TvOnOff`, `Blur`, `Pixelate`, `Grid`, plus `linked: bool` and `easing: EasingKind`.
   - **Property & Modifier Stack Operations (`timeline_edit.rs` / `modifiers.rs`):**
     - `add_visual_modifier`, `remove_visual_modifier`, `toggle_visual_modifier`, `move_visual_modifier(clip_id, mod_id, delta: i32)`, `update_visual_modifier`, `reset_visual_modifier`
     - `add_audio_modifier`, `remove_audio_modifier`, `toggle_audio_modifier`, `move_audio_modifier`, `update_audio_modifier`
     - `copy_modifiers`, `paste_modifiers`, `replace_clip_properties` (`Ctrl+Shift+V`)
     - `toggle_property_keyframe(clip_id, property_path, time_sec, value, easing)` + `evaluate_clip_property_at(clip, property_path, time_sec)`
   - **Modifier Catalog Metadata (`modifier_catalog()`):** categorized list (`Color & Tone`, `Blur & Focus`, `Transform & Geometry`, `Stylize & Effects`, `Keying & Masking`, `Audio Effects`) with display names, descriptions, and default configs so Misa's `+ Add Modifier` searchable menu is data-driven!
2. **`anakot-gpu` Slang Crisp Fix + Live GPU Modifier Shader (`shaders/modifiers.slang`):**
   - Fix `ui_sdf.slang` + `ui_batch.rs` (`FilterMode::Nearest` glyph sampler, bypass SDF box fade on glyphs, `aa = 0.5 / scale`).
   - New **`shaders/modifiers.slang`** compiled via `anakot-slang-build` into WGSL, driving a real **ping-pong `ModifierPipeline`** inside `StageCompositor` that executes enabled `VisualModifier` cards live on the GPU at 60fps (Color Correction, Grading, Vignette, Invert, Duotone, Posterize, Threshold, Blur, Directional/Radial Blur, Sharpen, Crop, Camera Shake, Mirror, Fisheye, WaveRipple, GlowBloom, Chromatic Aberration, Glitch, Film Grain, Pixelate, Halftone, ScanlinesCrt, ChromaKey, LumaKey, ShapeMask)!
   - Unit + headless Vulkan tests verifying visually distinct pixel changes for ColorCorrection, Invert, Pixelate, Vignette, Crop, ChromaKey, and crisp glyph rendering!

### 6.3 Task 2B — Misa (HiDPI Zero-Glitch Text + Full Scrollable Shrimply Properties Inspector + Phase 5 Self-Updater UI)
**Branch / worktree:** `feat/shrimply-ui-and-updater` (`../AiVideoEditor-misa-phase6`, branched from `native-rust` after Light's Task 1B merges)

**Owned files (ONLY Misa edits these):**
- `crates/anakot-ui/**`
- `crates/anakot-editor/**`

**Concrete Deliverables:**
1. **Razor-Sharp HiDPI Text & Zero-Glitch Atlas (`crates/anakot-ui/src/text.rs` + `renderer.rs`):**
   - Physical-pixel `scale_factor` rasterization, physical pixel snapping, `2048×2048` pre-allocated atlas with deferred next-frame reset (zero mid-frame UV corruption), crisp glyph quads with zero double-padding.
2. **Full Scrollable Shrimply-Style Contextual Properties Inspector (`ui_inspector.rs`):**
   - Smooth mouse-wheel vertical scrolling (`inspector_scroll_y`) with scrollbar indicator and clean clip rects so unlimited stacked modifiers never overflow or clip!
   - **Idle Tabs:** `Project | Info | Performance | Media Bin` (live frame-time ms / FPS / draw calls / clip count readout in `Performance` tab!).
   - **Video / Motion / Image Clip Tabs (`Effect | Source | Info`):**
     - **Transform & Compositing Card:** Position X/Y, Scale X/Y, Rotation, Opacity, Blend Mode picker, each with a clickable **Keyframe diamond (`◆`)** (lights up crimson when keyframed at playhead!) + Reset button.
     - **Transitions Card:** Intro & Outro transition pickers (all 20+ presets), duration sliders, Easing curve selector, Linked toggle.
     - **Stackable Visual Modifier Stack:**
       - Header with **`+ Add Modifier`** button (opens categorized searchable floating popover: Color & Tone, Blur & Focus, Transform & Geometry, Stylize & Effects, Keying & Masking), **`Copy`**, and **`Paste`** buttons (`Ctrl+Shift+V` Replace Properties).
       - Each Modifier Card has: Enable checkbox/switch, Collapse chevron, Title, Move Up (`↑`), Move Down (`↓`), Reset, Delete (`×`), and live draggable sliders / color swatches / toggles for all its parameters—updating the live `wgpu` Preview at 60fps in real time!
   - **Audio Clip Tabs (`Effect | Source | Info`):**
     - Volume (dB), Pan, Fade In/Out, Speed/Pitch + **Stackable Audio Modifier Stack** (`+ Add Audio Effect` with all 13 audio modifiers!).
   - **Text / Caption Clip Tabs (`Text | Effect | Source`):**
     - Multiline Text box, Font Family/Weight, Size, Color swatches, Outline/Stroke, Shadow, Background Box, Alignment, Letter Spacing, Line Height + full Visual Modifier Stack!
   - **Track Selection View:** Visibility, Mute, Solo, Lock, Volume/Pan, Add Track.
3. **Phase 5 In-App Self-Updater UI (`ui_updater.rs` + `ui_header.rs` + `app.rs`):**
   - Non-blocking background startup check (silent when offline) + Header Menu → **Check for Updates**.
   - Subtle Header Badge (`Update vX.Y.Z`) when dismissed via **Later / Cancel**.
   - Topmost click-through-protected **Update Modal**: `Update Now`, `Later`, `Skip Version`, live progress bar + mid-download `Cancel`, `Restart Now` / `Restart Later`, plus `--demo-update-modal` CLI flag for visual snapshot QA!
   - All existing Review 2 fixes preserved (`Bgra8Unorm`/`Rgba8Unorm`, `--tts-cli`, idle watcher wakeup, modal/dropdown click-through guards, zero overlap at 960×600).

---

## 7. Phase 7 (Approved, Local-Only): Full Clean-Room Shrimply Parity + GPU 3D Ray Tracing + User UX Overhaul

> **Mode:** Local-only build & personal Linux installation (`scripts/install-linux.sh`) — **NO public push or release** without explicit user approval.
> **Clean-room rule:** 100% original Rust + Slang code (zero GPL-3.0 code copied). Portable across Vulkan/Metal/DX12 via Slang compute shaders on `wgpu`.
> **Team:**
> - **Lead:** L (`t1p`) — planning, worktree orchestration, verification, merge
> - **Architect (Core, GPU Ray Tracer, DSP, Expressions, CLI, Importers):** Light (`t25`, `opencode`)
> - **Frontend (UX Overhaul, Apple Font, Stopwatch Keyframes, Media Folders, Timeline Overhaul, Ray Tracing UI):** Misa (`t26`, `agy` Gemini Neon High, `accept-edits`)
> - **Tester & Reviewer:** Near (`t27`, `agy` Gemini Neon High)

### 7.1 Wave A — Parallel Core/GPU Ray Tracing (Light) + User UX/Timeline Overhaul (Misa)

#### Task 7A-1 — Light (`feat/phase7-raytrace-and-core`, worktree `/media/spiderweb/DATA/AiVideoEditor-light-modifiers`)
**Owned files (ONLY Light edits these):**
- `Cargo.toml`
- `crates/anakot-core/**`
- `crates/anakot-gpu/**`
- `crates/anakot-export/**`
- `crates/anakot-project/**`

**Concrete Deliverables:**
1. **Media Bin Folders & Smooth Edge-Clamped Timeline Collision (`anakot-core`):**
   - Add `MediaFolder { id: String, name: String, parent_id: Option<String> }` on `ProjectManifest` (`#[serde(default)] media_folders: Vec<MediaFolder>`) and `#[serde(default)] folder_id: Option<String>` on `MediaAsset`, with CRUD helpers (`create_media_folder`, `rename_media_folder`, `delete_media_folder`, `move_media_to_folder`).
   - Add `move_clips_smooth` / smooth edge-clamping for `CollisionMode::Block` in `timeline_edit.rs` so dragging a clip into a neighbor slides flush against the neighbor's start/end boundary instead of rejecting/freezing the drag (while keeping strict zero-overlap invariant on the same track).
2. **Dynamic Property Expressions (`anakot-core/src/expressions.rs`):**
   - Safe, sandboxed, fast math/time expression evaluator (zero arbitrary code execution, finite-output guarded):
     - Variables: `t` (clip local sec), `T` (timeline sec), `dur` (clip duration), `fps`, `value` (static/keyframed base value), `pi`, `tau`.
     - Functions: `sin`, `cos`, `tan`, `abs`, `min`, `max`, `clamp`, `lerp`, `smoothstep`, `pow`, `sqrt`, `floor`, `ceil`, `fract`, `mod`, `wiggle(freq, amp)`.
   - Persist `#[serde(default)] pub expressions: Option<HashMap<String, String>>` on `Clip` and integrate into `evaluate_clip_property_at` + add `set_clip_expression` / `clear_clip_expression` helpers.
3. **Real-Time Audio DSP Effects Engine (`anakot-core/src/audio_dsp.rs` + `anakot-export`):**
   - Pure-Rust stereo `f32` PCM DSP processor executing all 13 `AudioModifierEffect` variants (`Gain`, `Pan`, `ParametricEq`, `Compressor`, `Limiter`, `NoiseGate`, `Filter` LowPass/HighPass/BandPass, `Reverb`, `Echo`, `PitchShift`, `StereoWidth`, `Denoise`, `LoudnessNormalize`) with NaN/Inf sanitization & safe soft-clipping.
   - Wire audio modifier DSP evaluation into `anakot-export` (FFmpeg audio filter/PCM pipeline) with deterministic unit tests verifying observable RMS/spectral/delay/panning changes for every effect.
4. **GPU 3D Ray Tracing / Path Tracer + Slang Denoiser (`anakot-core/src/scene3d.rs` + `anakot-gpu/shaders/raytracer.slang` + `shaders/denoise.slang` + `crates/anakot-gpu/src/raytracer.rs` + `anakot-export`):**
   - `Scene3DData` (`#[serde(default)] pub scene3d: Option<Scene3DData>` on `Clip`, plus `StripType::Scene3D`):
     - `Camera3D` (`position`, `target`, `up`, `fov_deg`, `aperture`, `focus_distance`)
     - `Environment3D` (`sky_zenith`, `sky_horizon`, `ground_color`, `intensity`)
     - `Light3D` (`Point`, `Area`, `Directional` with position/direction, color, intensity, radius)
     - `Material3D` (`albedo`, `metallic`, `roughness`, `emission`, `emission_strength`, `ior`, `transmission`, `use_clip_texture`)
     - `Object3D` (`Sphere`, `Box`, `Plane`, `MediaCard3D`, `TextCard3D`, `ObjMesh` with transform + material + optional OBJ triangle buffer & BVH acceleration)
     - `RenderSettings3D` (`samples_per_frame`, `max_bounces`, `denoise_enabled`, `progressive_accumulation`)
   - Pure-Slang GPU compute path tracer (`shaders/raytracer.slang` → WGSL via `anakot-slang-build`) + Slang edge-preserving A-Trous spatial denoiser (`shaders/denoise.slang`) with temporal accumulation buffer & motion/camera-change reset.
   - Integrate `RayTracerPipeline` cleanly into `StageCompositor` (`anakot-gpu`) and `anakot-export` so 3D ray-traced clips render live on the preview stage AND export to video cleanly!
   - Headless Vulkan tests verifying physically distinct ray-traced renders (diffuse vs mirror reflection vs emissive light vs glass transmission + denoiser pass + NaN sanitization + zero panic on `Bgra8Unorm`/`Rgba8Unorm`).

**Light Done Criteria (Wave A):**
- `cargo test --workspace` passes (with comprehensive unit & headless Vulkan GPU tests for MediaFolders, smooth `Block` clamping, Expressions, all 13 Audio DSP effects, and 3D Ray Tracer + Denoiser).
- `cargo clippy --workspace --all-targets -- -D warnings` passes with 0 warnings.
- Commit cleanly on `feat/phase7-raytrace-and-core` (no stray files, no edits to `anakot-ui` or `anakot-editor`).

#### Task 7A-2 — Misa (`feat/phase7-ux-overhaul`, worktree `/media/spiderweb/DATA/AiVideoEditor-misa-phase6`)
**Owned files (ONLY Misa edits these):**
- `crates/anakot-ui/**`
- `crates/anakot-editor/**`

**Concrete Deliverables (All 4 Direct User-Requested Fixes):**
1. **Apple Font (`SF Pro Display`):**
   - Update `crates/anakot-ui/src/text.rs` to detect and prefer Apple's **`SF Pro Display`** (installed at `~/.local/share/fonts/SF-Pro-Display-Regular.otf`) with fallback chain `"SF Pro Display" → "SF Pro Text" → "SF Pro" → "Helvetica" → Family::SansSerif`, and `"JetBrainsMono Nerd Font" → Family::Monospace` for crisp tabular timecodes.
2. **After Effects / Shrimply Stopwatch (`⏱`) Keyframe System:**
   - Add crisp vector `Icon::Stopwatch` (clock face + top crown + hand) in `crates/anakot-ui/src/icons.rs`.
   - Replace the plain diamond keyframe toggle on every animatable Transform & Modifier property in `ui_inspector.rs` with the **Stopwatch (`⏱`)** toggle:
     - **OFF → ON:** Click stopwatch → lights up active crimson & inserts initial keyframe at playhead; dragging the slider at any other time auto-keys cleanly.
     - **ON → OFF:** Click active stopwatch → disables animation on that property (removes its keyframes while preserving the current evaluated value as static base).
     - When active, show compact **`< ◆ >`** controls right beside the stopwatch: jump to previous keyframe, toggle/add/remove keyframe at playhead (diamond lit when on a keyframe), jump to next keyframe.
3. **Media Bin Folders (`+ Folder`):**
   - In `ui_inspector.rs` Media Bin tab & `state.rs`: add **`+ Folder`** button, inline folder name creation/rename/delete, folder navigation breadcrumb (`All Media / <Folder>`), collapsible folder list, assign/move media items between folders, import directly into the active folder, and add media to timeline cleanly.
4. **Timeline Overlap & Interaction Overhaul (`ui_timeline.rs`, `layout.rs`, `state.rs`):**
   - **Zero-overlap default & smooth drag:** Default `collision_mode` to `CollisionMode::Block` and clamp dragged/trimmed clip edges smoothly flush against adjacent clips on the same track (never visually overlaps, never freezes/feels stuck!).
   - **Working, non-clipping Left Tool Rail:** Compact spacing so all 7 tools (`Magnet N`, `Keyframes K`, `Pointer V`, `Cut C`, `Overwrite Alt+O`, `Block Alt+B`, `New Track Alt+N`) are always visible and clickable (even at `960×600`), with crisp hover tooltips showing name + keyboard shortcut.
   - **Clean Non-Overlapping Track Headers:** Fix adaptive header width & icon spacing so Track Name (`V1`/`A1`), Visibility/Mute, Lock, and `+` Track buttons never overlap; synchronize mouse-wheel vertical scrolling over both headers and track lanes; enforce track lock visually & functionally (locked tracks cannot be dragged, trimmed, or cut).
   - **Crisp Clip Interaction & Management:** Topmost/selected clip wins hit-testing; distinct hover highlights on left/right trim edges; safe corner transition handles (only interactive when clip width ≥ 44px so they never steal trim/move clicks on short clips); working `Cut (C)` laser line & click-split; compact **Timeline Action Bar** (`Split (S)`, `Duplicate (Ctrl+D)`, `Delete (Del)`, `Zoom - / + / Fit`) and a draggable **Horizontal Scrollbar** at the bottom of the tracks pane.

**Misa Done Criteria (Wave A):**
- `cargo test --workspace` passes (including unit/integration tests for SF Pro font resolution fallback, Stopwatch ON/auto-key/OFF/`< ◆ >` nav, Media Bin folder CRUD & move, smooth non-overlapping timeline drag/trim/cut/lock/zoom/scrollbar).
- `cargo clippy --workspace --all-targets -- -D warnings` passes with 0 warnings.
- Visual snapshot verification at `1440×900` and `960×600` (inspecting SF Pro font sharpness, Stopwatch icons, Media Bin folders, clean non-overlapping timeline & tool rail, then deleting `/tmp` PNGs).
- Commit cleanly on `feat/phase7-ux-overhaul`.

---

### 7.2 Wave B — Full Shrimply Parity Integration (After Wave A Merges)

- **Light (`feat/phase7b-cli-importers-scenes`):**
  1. **Programmatic CLI & Headless Render API** (`anakot render --project ... -o out.mp4`, `anakot cli ...` JSON timeline ops, `anakot schema`, `--dry-run`, `anakot bench`).
  2. **Cross-NLE Project Importers** (`crates/anakot-project/src/importers.rs`): `.fcpxml`, `.otio`, `.prproj`, `.drp`/`.drt`, `.kdenlive` → `ProjectManifest`.
  3. **Optional External Scene Clips** (`Blender .blend` & `Manim` scene rendering on timeline tracks when local tools are installed, with graceful clear status if not installed).
- **Misa (`feat/phase7b-raytrace-and-parity-ui`):**
  1. **3D Ray Tracing Inspector & Interactive Viewport Camera Controls:** Add `+ 3D Ray-Traced Scene` clip action, full Scene3D Inspector (Camera, Sky/HDRI, Lights CRUD, Objects CRUD + `.obj` loader, PBR Material sliders/swatches, Samples/Bounces/Denoiser toggle), and viewport orbit/pan/zoom gizmo.
  2. **Property Expression Editor (`fx` pill):** Click `fx` next to any Stopwatch property to enter/test formulas (`sin(t * 2.0) * 50.0`, `wiggle(3, 10)`) with live syntax validation.
  3. **Wire Persisted Media Folders & Smooth Core Clamping** from Light's Wave A `anakot-core` APIs + **Import NLE Project** dialog (`.fcpxml`/`.otio`/`.prproj`/`.drp`/`.kdenlive`) + **Blender/Manim** clip picker.
- **Local PC Installation (After Final Gate PASS):**
  - Build release binary (`scripts/package-linux.sh`) and install locally on user's machine (`scripts/install-linux.sh`) — strictly local, no push or public release.
