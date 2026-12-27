# Anakot Native — Phase 4 Plan: Lightweight Pure-Rust NLE (`wgpu` + Slang + Custom Nori-Style UI) & Real-Time AI Co-Editor

> **Lead:** L (`t1p`) — planning, branch/worktree orchestration, review/merge, final gate
> **Architect / Core, GPU/Slang & AI Runtime:** Light (`t25`, branch `feat/native-core-engine`, worktree `../AiVideoEditor-light-native`)
> **Frontend / Custom Nori-Style UI & Studio Shell:** Misa (`t26`, branch `feat/native-nori-ui`, worktree `../AiVideoEditor-misa-native`)
> **Tester & Reviewer:** Near (`t27`, reviews Light branch → Misa branch → final `native-rust` gate)
> **Date:** 2026-12-27
> **Status:** Wave 1 Complete > **Status:** Wave 1 Complete — Light (`00767b4`) > **Status:** DRAFT — awaiting user approval before creating `native-rust`, installing `slangc`, or writing code. Misa merged into `native-rust`, running Final Gate before push to `anakot/main`. Verified (PASS) — 78/78 tests, 0 clippy warnings, 22 MB release binary, pushed to `anakot/main`.

---

## 1. Goal & Architectural Direction

Replace the heavy React + Tauri WebView app on a new **`native-rust`** branch with a **lightweight, pure-Rust desktop video editor** built from a clean-room dual reverse-engineering study of:
1. **`soirihiroka/shrimply`** (clean-room architecture & UI study only — **zero GPL-3.0 code copied**): native `winit` + `wgpu` + Slang shader pipeline, custom Nori-inspired GPU UI toolkit, minimalist iMovie/GNOME-style chrome, far-left vertical timeline tool rail, slim vertical preview tool rail, contextual inspector, blue video / emerald audio tracks, corner transition handles, and right-edge stereo dB meter.
2. **CutCode Studio / Anakot** (our existing `src-tauri/src/` + `src/`): multi-provider AI CLI runner (`claude`, `codex`, `agy`, `opencode`), bundled video-editing skills, live filesystem sync, Gemini 3.8 TTS voiceover, FFprobe/waveform/reference-video media tools, and FFmpeg export.

### Non-Negotiable Real-Time AI Co-Editor Guarantees (Wave 1)
1. **Incremental Scene-by-Scene Timeline Streaming:** As soon as the AI finishes Scene 1 (`motion/scene-1.motion.json` + atomic `project.json` update), Scene 1 immediately materializes on the timeline with a subtle live pulse—before Scene 2 begins.
2. **Real-Time Motion & Video Preview While AI Works ("Follow AI" Mode):** Toggleable **Follow AI** mode (ON by default) hot-reloads modified motion scenes and manifest deltas directly onto the `wgpu` stage and auto-jumps/previews each newly landed scene, pausing auto-follow automatically the instant the user manually scrubs.
3. **Non-Blocking Hybrid Chat During Active Runs:** The chat composer is **never locked** while the AI works:
   - Status / check-in prompts (e.g., *"you done?"*, *"status?"*, *"what scene are you on?"*) receive an **instant inline telemetry response** (elapsed time, current phase/file, scenes landed, tool calls) without interrupting the worker.
   - Substantive edit prompts sent mid-run are added to a visible **Queued Follow-ups** strip (editable/removable, auto-dispatched next) with a one-click **Steer Now (Interrupt & Redirect)** button that safely stops the current run while preserving already-committed scenes.
4. **Real-Time Process & Live Code-Edit Stream in Chat:** Active assistant turns auto-expand a live telemetry block showing current phase + elapsed timer, streaming thinking/planning notes, tool-call steps, an inline collapsible **Live Code / Manifest Diff Preview** showing what the AI is writing in real time, and clickable file & scene jump chips.

---

## 2. Git Safety, Prerequisites & Global Constraints

- **Preserve `main` completely:** Do **not** touch, commit, revert, or delete any files on `main` (preserving all legacy React/Tauri source and existing uncommitted edits as read-only reference).
- **Root replacement on `native-rust` only:** After user approval:
  1. L creates branch `native-rust` from `HEAD`.
  2. L commits `PLAN.md` on `native-rust` and replaces the root workspace with the pure-Rust Cargo workspace (removing legacy React/Tauri files on `native-rust` only).
  3. L installs the official Khronos **`shader-slang` (`slangc`)** binary to `~/.local/bin/slangc` so `anakot-slang-build` compiles all `.slang` shaders to WGSL/SPIR-V during `cargo build` / `cargo test`.
- **Clean-room licensing:** Study `soirihiroka/shrimply` concepts, ergonomics, and UX patterns only; write 100% original Rust/Slang code with zero GPL-3.0 code copied.
- **No WebView / Node / React / Tauri:** Zero JS runtime dependencies in the `native-rust` workspace.
- **Strict Rust quality gate:** `cargo test --workspace`, `cargo clippy --workspace --all-targets`, and `cargo build --workspace` must pass cleanly with zero warnings treated as errors in our crates.
- **Zero shared file ownership:** Light and Misa own disjoint crate directories.

---

## 3. Workspace Architecture (`native-rust`)

```text
Cargo.toml                        # Pure-Rust workspace root
crates/
  anakot-slang-build/             # build.rs helper compiling .slang -> WGSL via slangc
  anakot-core/                    # RationalTime, ProjectManifest, JSON MotionScene graph,
                                  # timeline_edit, timeline_snap, immutable undo/redo history
  anakot-project/                 # Atomic project.json + motion/*.motion.json I/O,
                                  # notify watcher with partial-JSON retry & live SceneDiff
  anakot-media/                   # FFprobe metadata, audio waveforms, reference video frames
  anakot-agents/                  # Multi-provider CLI runner, upgraded NDJSON stream parser
                                  # (thinking + tool + live code preview), HybridChatController,
                                  # bundled scene-by-scene AI skill
  anakot-tts/                     # Gemini 3.8 TTS client, chunker, quota cache, WAV stitcher
  anakot-export/                  # Offscreen wgpu frame capture + FFmpeg filter graph & pipe
  anakot-gpu/                     # wgpu Vulkan/Metal/DX12 renderer + Slang shaders
                                  # (ui_sdf, compositor, motion_scene, waveform)
  anakot-ui/                      # Clean-room Nori-inspired GPU UI toolkit
                                  # (winit + taffy + cosmic-text + Shrimply dark theme)
  anakot-editor/                  # Binary crate (`anakot`) — Shrimply NLE + Real-Time AI Dock
skills/
  cutcode-video-editor/           # Updated native AI skill (JSON MotionScene + per-scene commits)
```

---

## 4. Phased Delivery Roadmap

- **Wave 1 (Current — Tasks 1 & 2 below):** Pure-Rust workspace + `slangc` Slang pipeline + reversed CutCode core/project/media/agents/TTS/export + GPU JSON Motion Scene Graph compositor + Custom Nori-style UI toolkit + Full Shrimply studio layout merged with the 4 real-time AI Assistant fixes.
- **Wave 2 (Next after Wave 1 passes):** Real-time FFmpeg video decode ring buffer + `cpal` audio playback engine, interactive Keyframe Curve Graph editor, clip grouping (`Ctrl+G`) & folded nested sequences, beat-detection grid, and full transition preset library (Whip Pan, Crash Zoom, Spin, Bounce Push, Glitch, Wipe, Iris, Dissolve, Text Morph).
- **Wave 3 (Final):** Full Slang GPU Modifier Stack (Color Correction, Crop, Gaussian Blur, Glow, Pixelate, Invert, Chroma Key), Programmatic CLI Editing API (`anakot cli search` / `anakot schema` / `--dry-run`), and External NLE Importers (FCPXML, OTIO, Premiere XML/prproj, DaVinci Resolve, Kdenlive).

---

## 5. Wave 1 — Task 1: Light (Architect — Core, GPU/Slang, Sync & AI Runtime)

**Branch / worktree:** `feat/native-core-engine` (`../AiVideoEditor-light-native`)

**Owned files (ONLY Light edits these):**
- `Cargo.toml` (workspace root)
- `crates/anakot-slang-build/**`
- `crates/anakot-core/**`
- `crates/anakot-project/**`
- `crates/anakot-media/**`
- `crates/anakot-agents/**`
- `crates/anakot-tts/**`
- `crates/anakot-export/**`
- `crates/anakot-gpu/**`
- `skills/cutcode-video-editor/**`

### Concrete Deliverables & Public Interfaces for Misa (Task 2)

1. **`anakot-slang-build`**:
   - `compile_slang_to_wgsl(shader_path: &Path, out_dir: &Path) -> Result<PathBuf, SlangBuildError>`
   - Locates `slangc` (via `SLANGC` env var, `PATH`, or `~/.local/bin/slangc`), emits `cargo:rerun-if-changed`, compiles `.slang` → `.wgsl` cleanly with actionable diagnostics.
2. **`anakot-core`**:
   - `RationalTime { num: i64, den: i64 }` with exact frame math (`from_frames`, `to_seconds`, `snap_to_fps`, `Add`/`Sub`/`Ord`).
   - Reversed `ProjectManifest`, `Track`, `TrackKind` (`Video`, `Audio`, `Caption`, `Comment` + backward-compatible serde aliases for legacy `motion_gfx`/`a_cut`/`b_cut`/`voice`), `Clip`, `Transition` (`intro`, `outro`, `cut`), `Modifier`, `Keyframe`, `Marker`.
   - **Declarative JSON Motion Scene Graph (`motion_scene.rs`):**
     - `MotionScene { version, width, height, fps, duration, background, layers: Vec<MotionLayer> }`
     - Layer kinds: `Rect`, `RoundedRect`, `Circle`, `Text`, `Gradient`, `Image`, `ShaderQuad` (custom Slang effect params), with keyframed transform (`x`, `y`, `scale_x`, `scale_y`, `rotation`, `opacity`) and easings (`Linear`, `EaseIn`, `EaseOut`, `EaseInOut`, `Spring`, `CubicBezier`).
     - Pure evaluator `evaluate_scene(&MotionScene, time_sec: f64) -> EvaluatedFrame` returning GPU-ready draw primitives.
   - **Timeline Editing & Snapping (`timeline_edit.rs`, `timeline_snap.rs`, `history.rs`):**
     - Tools: `Pointer`, `Cut`, `BoxSelect`.
     - Collision modes: `Overwrite`, `Block` (Push/Block), `NewTrack`.
     - Operations: `move_clips`, `trim_clip`, `ripple_trim_to_playhead(Q/W)`, `split_at_playhead(S/Ctrl+K)`, `delete_clips`, `ripple_delete`, `duplicate_clips`, `set_intro_outro_transition`, `compute_snap(query)`.
     - Immutable snapshot Undo/Redo stack (`HistoryStack<ProjectManifest>`).
   - Built-in demo project (`create_demo_project()`) with multi-track Video + Motion Scene + Audio clips so the native app opens immediately into a live playable studio!
3. **`anakot-project`**:
   - Reversed atomic `create_project`, `open_project`, `save_project`, `read_motion_scenes`, `write_motion_scene`.
   - Upgraded `ProjectWatcher` with SHA-256 self-write suppression + **delayed retry on transient partial JSON** (3 retries × 40ms) so non-atomic AI edits never drop a scene update.
   - `diff_manifests(prev: &ProjectManifest, next: &ProjectManifest) -> SceneDiff { added_clip_ids, updated_clip_ids, removed_clip_ids, latest_scene_time: Option<f64>, latest_scene_label: Option<String> }`.
4. **`anakot-agents`**:
   - Reversed Tauri-free multi-provider CLI dispatcher (`Claude`, `Codex`, `Agy`, `OpenCode`), provider detection, model listing, history persistence, and bundled skill materializer.
   - **Upgraded `AgentChatEvent` & `NdjsonParser`**:
     - Adds `Thinking` event kind + optional `code_preview: Option<String>` and `phase: Option<String>` fields so reasoning/plan updates AND live code/JSON diffs from file-write/edit tool calls stream into chat in real time!
   - **`HybridChatController`**:
     - `submit_mid_run_message(text: &str, active_snapshot: &LiveRunSnapshot) -> MidRunAction`:
       - Classifies status/progress queries (*"you done?"*, *"status?"*, *"what are you doing?"*, *"progress?"*) → returns `MidRunAction::InstantStatusReply(String)` grounded in live elapsed seconds, active phase/file, tool count, and landed scenes (zero worker interruption).
       - Substantive instructions → queues into `VecDeque<QueuedPrompt>` (`MidRunAction::Queued { id, position }`) with `remove_queued(id)` and `steer_now(id)` (stops active run cleanly while keeping committed scenes on disk, immediately dispatches steering prompt with timeline context).
   - **Updated Bundled Skill (`skills/cutcode-video-editor/SKILL.md`):**
     - Documents native `motion/*.motion.json` scene schema and **enforces per-scene incremental commits**: finish Scene 1 → write `motion/scene-1.motion.json` → atomically update `project.json` → immediately proceed to Scene 2 → repeat.
5. **`anakot-media`, `anakot-tts`, `anakot-export`**:
   - Cleanly reversed & Tauri-free from `src-tauri/src/{media,tts,export}` with unit tests intact; `anakot-export` supports piping offscreen RGBA frames from `anakot-gpu` into FFmpeg alongside source media/audio.
6. **`anakot-gpu`**:
   - `wgpu` context (`GpuContext`: windowed surface + headless offscreen mode for export & tests).
   - **Real `.slang` shaders** compiled via `anakot-slang-build`:
     - `shaders/ui_sdf.slang`: instanced antialiased rounded rects, borders, subtle elevation shadows, gradients, and crisp lines/playhead geometry.
     - `shaders/compositor.slang`: multi-layer texture + motion quad compositing with blend modes, opacity, transforms, and intro/outro fade/slide/zoom/wipe transitions.
     - `shaders/waveform.slang`: GPU audio waveform bars + right-edge stereo dB meter gradient.
   - High-level `UiBatchRenderer` + `StageCompositor` APIs consumed cleanly by `anakot-ui` and `anakot-editor`.

### Light Done Criteria
- `cargo test --workspace` passes for all Light crates (including Slang shader compilation, rational timebase, timeline edit/snap, watcher partial-write retry + `SceneDiff`, NDJSON live code-preview parsing, `HybridChatController` status vs queue vs steer, and headless `wgpu` shader/pipeline creation test).
- `cargo clippy --workspace --all-targets` passes with zero warnings.

---

## 6. Wave 1 — Task 2: Misa (Frontend — Custom Nori-Style UI Toolkit & Shrimply + AI Studio Shell)

**Branch / worktree:** `feat/native-nori-ui` (`../AiVideoEditor-misa-native`, branched from `native-rust` after Light merges)

**Owned files (ONLY Misa edits these):**
- `crates/anakot-ui/**`
- `crates/anakot-editor/**`

### Concrete Deliverables

1. **`anakot-ui` (Clean-Room Nori-Inspired GPU UI Framework)**:
   - Built directly on `winit` + `taffy` (flexbox/grid layout) + `cosmic-text` (crisp subpixel text shaping & GPU glyph atlas) + `anakot-gpu` (`UiBatchRenderer`).
   - **Anakot Original Studio Theme Tokens (Option A — Shrimply Ergonomics + Anakot Visual Identity)** (`theme.rs`):
     - Matte obsidian/graphite studio surfaces (`#0f0f12` canvas, `#15151a` window, `#1b1b22` panels, `#25252f` pill inputs, `#2f2f3c` crisp borders) — unmistakably Anakot, not an Adwaita/Shrimply color clone.
     - Signature **Anakot Surgical Crimson** (`#e0315a` / `#ff5c82`) for the playhead, active tool highlights, Follow-AI live pulse, and AI Co-Editor accents; original dark-studio track palette (Indigo/Sky `#5c7cfa` for Motion/Video clips, Amber `#f0a538` for B-cut/Overlays, Emerald `#2ecc87` / `#5be5a8` for Audio waveforms, Cyan `#22d3ee` for Captions); `8px` rounded controls / `6px` clips with generous 1080p breathing room.
   - Full interactive desktop input: hover/press/focus states, pointer capture for smooth dragging, wheel scroll & `Ctrl+Wheel` zoom, keyboard shortcuts, full text editing (caret, selection, copy/paste, multiline chat composer), and split-pane resizers.
   - Crisp original geometric icon library (Play, Pause, Rewind, FastForward, Magnet, Pointer, Cut/Scissors, Overwrite, Block, NewTrack, Eye, Volume, Plus, Video, Mic, Export, Menu, Sparkles, Send, Stop, Check, Chevron, Fullscreen, Guides, Follow-AI).
2. **`anakot-editor` (`anakot` native binary)** — Uncluttered Minimalist NLE Ergonomics Merged with Real-Time AI Co-Editor:
   - **Top Minimal 40px Header Bar:**
     - Left: icon toggles for Inspector (`Ctrl+1`), Timeline (`Ctrl+2`), AI Assistant (`Ctrl+3`).
     - Center: click-to-rename project title.
     - Right: live AI status dot (pulses crimson when working), **Export** icon button (`Ctrl+E`), **Shortcuts / Menu** icon button.
   - **Left Contextual Inspector / Media Bin:**
     - Segmented pill tabs adapting to selection:
       - Idle: `Project | Info | Media Bin` (clean horizontal form rows: Name, FPS, Canvas Width, Canvas Height + Media Import/Bin + TTS Voiceover trigger).
       - Clip selected: `Effect | Source | Text` (transform, opacity, intro/outro transition duration & kind, text/motion scene properties, source trim).
   - **Center GPU Preview Stage:**
     - Slim vertical left **Preview Tool Rail**: status check, live FPS readout, playback speed (`x1`, `x0.5`, `x2`), safe-area/guides toggle, **Follow AI** toggle button (ON by default; auto-pauses with subtle toast/indicator if user manually scrubs!).
     - Real-time `wgpu` `StageCompositor` viewport rendering the active `MotionScene` layers & media frames at 60+ fps, hot-reloading immediately on every `ProjectWatchEvent`.
     - Sleek minimalist Transport Bar directly underneath: `<<` `▶/⏸` `>>`, crimson-filled scrubber slider, tabular `HH:MM:SS.FF / HH:MM:SS.FF`, and fullscreen toggle (`F`).
   - **Right Native AI Co-Editor Panel (All 4 Real-Time Fixes):**
     - Provider selector (`Claude`, `Codex`, `Antigravity`, `OpenCode`) & model picker.
     - Scrollable transcript with **auto-expanded Live Process Card** on streaming runs:
       - Live elapsed timer + current phase pill (`00:14 · Editing motion/scene-1.motion.json`).
       - Live streaming thinking/reasoning & tool-call timeline.
       - Inline collapsible **Live Code / Manifest Preview** block updating in real time as files are edited.
       - Clickable **Edited File** & **Scene Landed (`Scene 1 · 00:00 → Preview`)** jump chips.
     - **Always-Unlocked Hybrid Composer**:
       - User can type & press Enter at ANY time while AI is working.
       - Status questions get an immediate inline telemetry reply card.
       - Edit prompts appear in a visible **Queued Follow-ups** bar above the composer with `×` remove and **`Steer Now`** interrupt-and-redirect button.
   - **Bottom Minimalist GPU Timeline:**
     - Far-left vertical icon-only Tool Rail (44px): Magnet (`N`), Keyframes, Pointer (`V`), Cut (`C`), Overwrite (`Alt+O`), Block/Push (`Alt+B`), New Track (`Alt+N`).
     - Compact Indigo `V*` / Emerald `A*` track headers (`[Eye/Speaker] [+] [Camera/Mic]`).
     - Crisp time ruler + **Anakot crimson** pentagonal playhead, smooth 60fps pointer-captured clip drag & trim with magnetic snap guides, marquee box-select, corner intro/outro transition drag handles, emerald GPU waveforms, **live AI-added scene highlight pulse**, and right-edge vertical stereo dB audio meter (`0` to `-60 dB`).

### Misa Done Criteria
- Native binary `cargo run -p anakot-editor` launches cleanly on Vulkan/Wayland/X11 with zero crashes, renders the Shrimply-layout studio + demo project + AI panel at 60fps, and responds smoothly to keyboard shortcuts, timeline drag/trim/cut, Follow-AI live scene updates, and mid-run hybrid chat!
- Unit/integration tests covering UI layout, hit-testing, Follow-AI auto-pause on manual scrub, and live chat queue/telemetry rendering pass under `cargo test --workspace`.
- `cargo clippy --workspace --all-targets` passes with zero warnings.

---

## 7. Review & Verification Protocol (Near)

1. **Review 1 (Light's branch):** Near inspects `git diff`, runs `cargo test --workspace`, `cargo clippy --workspace --all-targets`, verifies Slang shader compilation, partial-JSON watcher retry, `SceneDiff`, NDJSON live code-preview streaming, and `HybridChatController` edge cases; writes verdict to `REVIEW.md`.
2. **Review 2 (Misa's branch):** Near inspects `git diff`, runs full workspace test/clippy/build suite, **launches the live native `anakot` Vulkan window**, exercises timeline drag/trim/cut, Follow-AI live scene reload (simulating an external `project.json` + `motion/scene-1.motion.json` write while running), mid-run hybrid chat (*"you done?"* + queued edit + *Steer Now*), and checks for visual overlap, clipped text, or crashes; writes verdict to `REVIEW.md`.
3. **Final Gate (`native-rust`):** After L merges both approved branches, Near runs `cargo test --workspace && cargo clippy --workspace --all-targets && cargo build --release` and reports PASS/FAIL.
