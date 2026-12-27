# Review 1 — Light (`feat/native-core-engine`, Wave 1 Task 1)

- **Reviewer:** Near (`t27`)
- **Date:** 2026-12-27
- **Worktree:** `/media/spiderweb/DATA/AiVideoEditor-light-native`
- **Plan Reference:** `/media/spiderweb/DATA/AiVideoEditor-native/PLAN.md` (Section 5 & Section 7)
- **Round 1 Commit (`5bbc8ed`):** FAIL (4 High + 2 Medium bugs found)
- **Round 2 Commit (`25a29ff`):** **PASS** (all 6 findings resolved, regression-tested, and verified via adversarial execution)

---

## Round 2 Verification Summary (`25a29ff`)

| Check | Result | Evidence |
| --- | --- | --- |
| `cargo test --workspace` | **PASS** | **65 / 65 unit tests passed** (up from 57, +8 new regression tests across 8 crates), 0 failed, 0 ignored |
| `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | 0 warnings, exit 0 |
| Clean-room hygiene & secrets | **PASS** | Zero GPL-3.0 code copied; zero real API keys/secrets; `0600` secrets permissions & zero-leak `--tts-cli` verified |
| File ownership | **PASS** | `5bbc8ed..25a29ff` modifies only 11 files inside Light's owned crates (`anakot-{agents,core,export,gpu,project}`); zero edits to `anakot-ui`, `anakot-editor`, `PLAN.md`, or `main` |
| Slang shader compilation (`anakot-slang-build`) | **PASS** | Updated `ui_sdf.slang` and `compositor.slang` + `waveform.slang` compile cleanly to WGSL |
| Headless `wgpu` rendering | **PASS** | Sub-viewport compositing, zero-readback `OffscreenTarget` blit, and white+alpha glyph mask pixel readback all verified |
| Adversarial verification harness | **PASS** | All 6 Review 1 reproduction scenarios re-run against `25a29ff` — 100% pass |

---

## Round 1 Findings Resolution Audit

### [HIGH-1] `HybridChatController` edit prompt classification & blank input — **RESOLVED**
- **Fix verified (`crates/anakot-agents/src/hybrid_chat.rs`):**
  - Replaced unanchored `.contains(...)` matching with whole-word/whole-phrase tokenization (`tokenize_lower`, `equals_tokens`, `contains_token_seq`).
  - Expanded imperative `EDIT_START_VERBS` (`update`, `use`, `give`, `set`, `retake`, `check`, etc.) and restricted standalone check-ins (`"update"`, `"eta"`, `"finished"`, etc.) to exact whole-prompt matches.
  - Added `MidRunAction::Ignored` for blank/whitespace-only inputs and updated `steer_now_inline` to return `Option<SteerCommand>`.
- **Verification:** `review1_high1_edit_prompts_never_swallowed_and_blank_input_ignored` passes + adversarial harness confirmed all 8 edit prompts dispatch/queue cleanly and blank input returns `MidRunAction::Ignored`.

### [HIGH-2] `ProjectWatcher` rapid commits & self-write `SceneDiff` baseline — **RESOLVED**
- **Fix verified (`crates/anakot-project/src/watcher.rs`):**
  - Deduplication now keys on `(path, content_hash)` via `is_duplicate_event` so distinct rapid commits within 80ms are never dropped.
  - Suppressed studio self-writes advance `last_manifest` before returning `None`, and `ProjectWatcher::sync_baseline` is exposed for immediate in-app sync.
- **Verification:** `review1_high2_rapid_consecutive_commits_never_dropped` and `review1_high2_suppressed_self_write_advances_baseline_for_subsequent_ai_diff` pass + adversarial harness verified 25ms rapid commits deliver all 4 clips and post-self-write AI diffs contain only `["ai-scene-1"]`.

### [HIGH-3] `anakot-gpu` sub-viewport compositing, external blit API, and glyph mask alpha — **RESOLVED**
- **Fix verified (`crates/anakot-gpu/src/{compositor.rs,ui_batch.rs,lib.rs}`, `shaders/{compositor.slang,ui_sdf.slang}`):**
  - Added `StageCompositor::render_scene_in_viewport` and `render_evaluated_frame_in_viewport(..., viewport: Option<UiRect>, clear_background: bool)` using `LoadOp::Load` + `set_viewport` + `set_scissor_rect` + transition-exempt backdrop quad (`extra.w = 1.0`).
  - Added `UiBatchRenderer::draw_texture_view` and `draw_offscreen_target` for zero-readback GPU blitting of `OffscreenTarget` in the same `CommandEncoder`.
  - Fixed `ui_sdf.slang` glyph coverage to `float cov = sampled.a;` matching standard white+alpha RGBA8 `cosmic-text` masks.
- **Verification:** `review1_high3_sub_viewport_compositing_external_blit_and_white_alpha_glyphs` passes with actual GPU pixel readback assertions for all three behaviors.

### [HIGH-4] `export_timeline_with_wgpu_pipe` stderr deadlock, track priority/hidden, and odd dimensions — **RESOLVED**
- **Fix verified (`crates/anakot-export/src/{pipe_export.rs,lib.rs}`):**
  - Added `validate_pipe_export_options` rejecting empty `output_path`, odd or `< 2` dimensions, and non-finite/non-positive FPS with `ExportError::InvalidRequest`.
  - Added `-nostats` and a concurrent `stderr_thread` draining FFmpeg `stderr` while piping frames (preventing pipe buffer deadlocks).
  - Added `select_active_motion_clip` skipping `track.hidden` and selecting by highest sequencer `channel`.
- **Verification:** `review1_high4_rejects_odd_dimensions_and_honors_hidden_tracks_and_channel_priority` passes + adversarial harness confirmed odd dimensions return `Err(ExportError::InvalidRequest)` and 36-frame MP4 pipe export completes cleanly.

### [MEDIUM-1] `timeline_edit` NaN guard, batch `Overwrite` bisection, and `trim_clip` `NewTrack` — **RESOLVED**
- **Fix verified (`crates/anakot-core/src/timeline_edit.rs`):**
  - Guarded `ripple_trim_to_playhead`, `move_clips`, and `set_intro_outro_transition` against non-finite inputs.
  - `apply_overwrite_collisions` pushes bisected right halves back into `next_fragments` and allocates globally unique IDs via `allocate_unique_id`.
  - `trim_clip` now handles `CollisionMode::NewTrack` by allocating an overflow track on collision.
- **Verification:** `review1_medium1_nan_rejected_batch_overwrite_splits_all_and_trim_new_track` passes + adversarial harness verified sequential double bisection maintains globally unique IDs.

### [MEDIUM-2] `RationalTime` deserialization invariants & `to_frames`/`Add` overflow — **RESOLVED**
- **Fix verified (`crates/anakot-core/src/time.rs`):**
  - Custom `Deserialize` rejects `den == 0` and canonicalizes sign/GCD via `RationalTime::new`.
  - `reduce_and_fit` scales `num` and `den` together by the same divisor when `lcm > i64::MAX`, preserving fractional accuracy (`rel_err = 0.00e0` on `1/4_000_000_007 + 1/4_000_000_009`).
  - `to_frames` handles `den <= 0` and saturates cleanly to `i64::MIN..=i64::MAX`.
- **Verification:** `review1_medium2_deserialize_canonicalizes_and_rejects_zero_den` and `review1_medium2_to_frames_saturates_and_add_preserves_value_on_large_lcm` pass + adversarial harness confirmed all checks.

---

## Informational Notes for Merge / Task 2 (Non-Blocking)

1. **Headless motion text layers in `anakot-export`:** `StageCompositor` still expects caller-uploaded rasterized text textures for `EvaluatedPrimitiveKind::Text`; live preview in `anakot-ui` will render text via `cosmic-text`, while headless export text rasterization can be wired in Wave 1/Wave 2 as needed.
2. **Workspace `.gitignore` (for L):** Add `/target/` to root `.gitignore` on `native-rust` so pure-Rust builds don't show `target/` as untracked.
3. **Merge onto `native-rust` (for L):** `feat/native-core-engine` branched from `252cc14` before `67bd8c3` (`PLAN.md` Option A theme lock) and did not modify `PLAN.md`; merging into `native-rust` will preserve `67bd8c3` cleanly.

---

## Verdict

**PASS** — `feat/native-core-engine` (`25a29ff`) is ready for L to merge into `native-rust` and unblock Misa's Wave 1 Task 2.


---

# Review 2 — Misa (`feat/native-nori-ui`, Wave 1 Task 2)

- **Reviewer:** Near (`t27`)
- **Date:** 2026-12-27
- **Worktree / Commit:** `/media/spiderweb/DATA/AiVideoEditor-misa-native` (`29eaac8`, base `native-rust` `00767b4`)
- **Plan Reference:** `/media/spiderweb/DATA/AiVideoEditor-native/PLAN.md` (Section 6 & Section 7)
- **Verdict:** **FAIL** (1 Critical crash on live Vulkan window launch, 4 High bugs, 3 Medium bugs — must fix before merging into `native-rust`)

---

## Baseline Verification Summary

| Check | Result | Evidence |
| --- | --- | --- |
| `cargo test --workspace` | **PASS** | 74 / 74 tests passed across all 10 crates (`anakot-ui`: 4, `anakot-editor`: 5, Light's 8 crates: 65) |
| `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | 0 warnings, exit 0 |
| File ownership | **PASS** | Only `Cargo.toml` workspace registration + `crates/anakot-ui/**` + `crates/anakot-editor/**` (20 files); zero edits to Light's 8 crates or `main` |
| Clean-room hygiene & Option A visual identity | **PASS** | Matte obsidian/graphite + Anakot Surgical Crimson theme tokens, zero GPL code copied, zero exposed secrets/API keys |
| 1440×900 idle & AI streaming PNG snapshots | **PARTIAL** | Studio layout, typography, waveforms, stereo dB meter, and Live Process Card look strong overall, but 3 concrete visual overlap/clipping bugs were found (see HIGH-4) |
| Live desktop Vulkan/X11 window launch (`./target/debug/anakot`) | **FAIL (CRASH)** | Immediate Frame-1 `wgpu` validation panic on `Bgra8Unorm` swapchain (see CRITICAL-1) |
| Zero-leak TTS CLI (`anakot --tts-cli --status`) | **FAIL** | Ignores `--tts-cli` and attempts to open a GUI window (see HIGH-1) |

---

## Findings (Ranked by Severity)

### [CRITICAL-1] Live desktop window crashes immediately on Frame 1 on BGRA8 swapchains (`wgpu` format mismatch)
- **File:** `crates/anakot-editor/src/renderer.rs` (`StudioRenderer::new`, line 36)
- **Steps to repeat:**
  Run `./target/debug/anakot --width 1280 --height 720` on a live Linux Vulkan/X11 (or macOS/Windows) display whose swapchain format is `Bgra8Unorm`.
- **Expected result:**
  The native `anakot` studio window opens cleanly and renders the 5-zone studio at 60fps.
- **Actual result (reproduced live on `DISPLAY=:0`):**
  Immediate panic on Frame 1:
  ```
  wgpu error: Validation Error
  In RenderPass::end -> In a set_pipeline command:
  Incompatible color attachments at indices [0]: the RenderPass uses textures with formats
  [Some(Rgba8Unorm)] but the RenderPipeline with 'compositor-pipeline' label uses attachments
  with formats [Some(Bgra8Unorm)]
  ```
  Root cause: `StudioRenderer::new` creates `stage_target = ctx.create_offscreen_target(960, 540)` (which is always `Rgba8Unorm`), then builds `StageCompositor::new(ctx, target_format)` using the window swapchain's `Bgra8Unorm` format instead of `stage_target.format`. Headless snapshot tests masked this because headless `OffscreenTarget` also uses `Rgba8Unorm`.
- **Severity:** **Critical** (complete crash on live launch)

---

### [HIGH-1] `--tts-cli` entrypoint missing in `anakot` binary (breaks zero-leak Gemini TTS for AI agents)
- **File:** `crates/anakot-editor/src/main.rs` (`parse_args` / `main`, lines 29–80)
- **Steps to repeat:**
  Run `env -u DISPLAY -u WAYLAND_DISPLAY ./target/debug/anakot --tts-cli --status` (the exact command AI agents run via `"$ANAKOT_CLI_BIN" --tts-cli --status` per `SKILL.md` and `anakot-agents/src/dispatcher.rs`).
- **Expected result:**
  Routes directly to `anakot_tts::cli::run_from_args(...)` without initializing `winit` or `wgpu`, printing `{"ok":true,"configured":...,"source":...}` and exiting with the CLI exit code.
- **Actual result (reproduced):**
  `parse_args` ignores `--tts-cli` / `--status`, tries to launch the `winit` desktop window, and exits `1` (`neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set`).
- **Severity:** **High** (breaks zero-leak TTS integration for all AI providers)

---

### [HIGH-2] Event loop sleeps indefinitely when idle — external `ProjectWatcher` edits & provider probe results do not render until user input
- **File:** `crates/anakot-editor/src/app.rs` (`run`, line 47; `about_to_wait`, lines 307–319)
- **Steps to repeat:**
  Open a project folder with `anakot --project <dir>`, leave the app idle (paused, no in-app AI run, pointer stationary), and write an updated `project.json` or `motion/scene-1.motion.json` from an external terminal/AI agent.
- **Expected result:**
  The app wakes promptly when external filesystem changes or background provider probe results arrive (e.g., via `EventLoopProxy` wakeup or `ControlFlow::WaitUntil(Instant::now() + 80ms)` while a watcher/probe is active), runs `state.tick()`, hot-reloads the scene onto the GPU stage, and Follow-AI auto-jumps.
- **Actual result:**
  `ControlFlow::Wait` + `about_to_wait` only requests redraws when `is_playing || chat.is_working() || !ai_pulse_clips.is_empty() || toast.is_some() || tts_loading || export_loading`. When idle, `state.tick()` is never invoked until the user moves the mouse or presses a key.
- **Severity:** **High** (breaks live external-edit hot reload & Follow-AI guarantee)

---

### [HIGH-3] Click-through on modals and floating dropdowns; outside click does not dismiss dropdowns
- **Files:**
  - `crates/anakot-editor/src/renderer.rs` (`render_frame`, lines 79–163)
  - `crates/anakot-editor/src/ui_chat.rs` (lines 729–802)
  - `crates/anakot-editor/src/ui_inspector.rs` (lines 250–291)
- **Steps to repeat:**
  1. Open the Export modal (`Ctrl+E`) or Shortcuts modal and click inside it (e.g. `"Start Export"`, the export path input, or the dimmed backdrop).
  2. Open the AI panel's Provider or Model dropdown and click an option overlapping a Scene Jump chip or Live Code Preview toggle.
  3. Open the Inspector's FPS dropdown and click `"60 fps"` overlapping `"Canvas Width"`.
  4. Click anywhere outside an open dropdown (FPS, Provider, or Model).
- **Expected result:**
  The topmost modal/popover intercepts and consumes pointer input so underlying controls never fire; clicking outside a dropdown/modal backdrop closes it cleanly.
- **Actual result:**
  1. All 5 studio panels process `input.mouse_pressed` before modals/popovers render, so clicks inside a modal or dropdown also trigger underlying buttons, text fields, timeline clips, or scrubber.
  2. In `ui_inspector.rs`, clicking an FPS option does not consume `input.mouse_pressed`, so `"Canvas Width"` / `"Canvas Height"` rendered below it in the same frame also receives the click and grabs focus.
  3. Clicking outside an open dropdown leaves `show_fps_dropdown` / `show_provider_menu` / `show_model_menu` stuck open.
- **Severity:** **High** (corrupts interactive state whenever modals or dropdowns are used)

---

### [HIGH-4] Visual clipping & overlap reproduced in rendered PNG snapshots
- **Files:**
  - `crates/anakot-editor/src/ui_chat.rs` (lines 421–428, 538–555)
  - `crates/anakot-editor/src/ui_timeline.rs` (lines 655–680)
  - `crates/anakot-editor/src/ui_preview.rs` (lines 320–340)
- **Steps to repeat:**
  1. Run `cargo run -p anakot-editor -- --snapshot /tmp/anakot-review-ai.png --width 1440 --height 900 --demo-ai-streaming` and inspect the `Live Code / Manifest Preview` box.
  2. Run `cargo run -p anakot-editor -- --snapshot /tmp/anakot-review-idle.png --width 1440 --height 900` and inspect `A1` (`Narration · Demo VO`) and `A2` (`Ambient Synth Bed`).
  3. Run `cargo run -p anakot-editor -- --snapshot /tmp/anakot-review-small.png --width 960 --height 600` and inspect the Transport Bar.
- **Expected result:**
  1. All 4 lines in `Live Code / Manifest Preview` render completely with vertical padding.
  2. Audio clip titles are readable without waveform bars slicing across the text.
  3. Transport scrubber never overlaps the timecode readout at smaller supported window sizes (minimum window size is 720×480).
- **Actual result (verified visually in PNGs):**
  1. **`anakot-review-ai.png`:** Line 4 (`"layers": [`) is vertically sliced in half at the bottom of the code preview box because `box_h` equals `measure_wrapped_height(...)` while `inner_code.h = box_h - 8.0` removes 8px of vertical room without adding padding to `box_h`.
  2. **`anakot-review-idle.png` & `anakot-review-ai.png`:** Pass C (`self.waveform.render`) draws over `ui_base` starting at `clip_r.y + 12.0` while clip titles span `clip_r.y + 2.0..18.0`, causing bright emerald waveform bars to paint directly over the bottom half of `"Narration · Demo VO"` and `"Ambient Synth Bed"`.
  3. **`anakot-review-small.png` (960×600):** `slider_w = (tc_r.x - lx - 14.0).max(40.0)` pushes the scrubber knob directly on top of the first `0` of `00:00:01.08 / ...`.
- **Severity:** **High** (visible UI overlap/clipping on primary studio views)

---

### [MEDIUM-1] Text-editing & Inspector slider interaction bugs
- **Files:**
  - `crates/anakot-editor/src/ui_inspector.rs` (lines 206–345, 651–706, 810–872)
  - `crates/anakot-editor/src/ui_header.rs` (lines 113–124)
  - `crates/anakot-editor/src/ui_chat.rs` (lines 686–718)
  - `crates/anakot-ui/src/widgets.rs` (lines 409–419)
- **Steps to repeat / Details:**
  1. **Inspector sliders don't drag:** `Opacity`, `Scale`, and `Volume` pass `dragging: false` to `draw_slider` and have no `ActiveDrag` capture, so dragging the slider knob does nothing after the initial click.
  2. **Escape commits Header project rename:** Pressing `Escape` while editing `header:title_input` calls `input.blur()`, which triggers `!input.is_focused("header:title_input")` in `ui_header.rs` line 113 and **commits** the edited title instead of cancelling.
  3. **Blur discards Inspector text edits:** Typing into `Name`, `Canvas Width`, `Canvas Height`, or `Clip Label` and clicking another field (without pressing Enter) never commits to `state.manifest` and silently reverts on the next `sync_inspector_fields()`.
  4. **Missing composer caret / fixed end-of-line caret:** `chat:composer` renders no caret when focused, and `draw_text_input` always draws the caret at `inner.x + drawn_w` even when `field.cursor` is moved left via ArrowLeft/Home.
- **Severity:** **Medium**

---

### [MEDIUM-2] Timeline drag allows cross-kind track corruption and collapses multi-selected clips onto one track
- **File:** `crates/anakot-editor/src/ui_timeline.rs` (lines 803–817)
- **Steps to repeat:**
  1. Drag a Video MotionScene clip (`Scene 1 · Studio Hook`) down onto Audio track `A1`.
  2. Marquee-select two clips on different tracks (`V2` and `V1`) and drag horizontally.
- **Expected result:**
  1. Dragging constrains clips to compatible track kinds (Video↔Video, Audio↔Audio) so a MotionScene clip cannot be silently turned into an Audio clip and disappear from the stage.
  2. Multi-selected clips maintain their separate tracks when dragged horizontally.
- **Actual result:**
  1. `target_track` accepts any hovered lane regardless of `TrackKind`; `anakot_core::move_clips` overwrites `clip.kind = target_kind`, turning a Video MotionScene into an Audio clip.
  2. Multi-clip drag passes `Some(hovered_track_id)` for all selected clips, collapsing clips from `V2` and `V1` onto the same track.
- **Severity:** **Medium**

---

### [MEDIUM-3] `--project <dir>` loads hardcoded demo Media Bin & Welcome chips; `selected_object` omitted in AI requests; `add_track` ID collision risk
- **Files:**
  - `crates/anakot-editor/src/state.rs` (`from_bundle`, lines 185–208; `add_track`, lines 780–802)
  - `crates/anakot-editor/src/chat.rs` (`ChatUiState::new`, lines 173–195; `dispatch_run`, line 631)
- **Details:**
  1. Opening any real project via `--project <dir>` still populates `media_bin` with the 3 hardcoded demo items (pointing to non-existent `motion/scene-1-hook.motion.json`) and populates the AI welcome message with hardcoded demo `Scene 1`/`Scene 2` jump chips.
  2. `ChatUiState::dispatch_run` always passes `selected_object: None`, so `.ai-editor/CONTEXT.md` never receives `## Selected Object` when a clip is selected.
  3. `EditorState::add_track` generates `track-{prefix}-{count}` without checking whether that ID already exists in `next.tracks`.
- **Severity:** **Medium**

---

### [LOW-1] Preview stage text overlays ignore active clip transitions (non-blocking)
- **File:** `crates/anakot-editor/src/ui_preview.rs` (line 360)
- `render_preview_stage_overlay` ignores `_trans`, so during clip intro/outro transitions (`Fade`, `SlideLeft`, `ZoomIn`, `WipeLeft`) the GPU primitives transition while text layers stay static at 100% opacity.

---

## Verdict

**FAIL** — Please fix CRITICAL-1, HIGH-1..4, and MEDIUM-1..3 on `feat/native-nori-ui` and request Review 2 Round 2.


---

## Review 2 — Round 2 (`f40a7be`)

- **Reviewer:** Near (`t27`)
- **Date:** 2026-12-27
- **Commit:** `f40a7be` (`fix(native-ui): resolve all Review 2 findings (CRITICAL-1, HIGH-1..4, MEDIUM-1..3, LOW-1)`)
- **Verdict:** **PASS**

### Round 2 Verification Summary

| Check | Result | Evidence |
| --- | --- | --- |
| `cargo test --workspace` | **PASS** | **80 / 80 tests passed** across all 10 crates (+6 new regression tests in `anakot-editor`), 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | 0 warnings, exit 0 |
| File ownership | **PASS** | `29eaac8..f40a7be` modifies strictly 13 files inside `crates/anakot-ui` and `crates/anakot-editor`; zero edits to Light's 8 crates or `main` |
| Live desktop Vulkan/X11 launch (`DISPLAY=:0`) | **PASS** | Both demo launch (`timeout 3s ./target/debug/anakot --width 1280 --height 720`) and live `--project` hot-reload run exited cleanly with `124` (full duration, zero `wgpu` validation errors, zero panics) |
| Headless `--tts-cli` (`env -u DISPLAY -u WAYLAND_DISPLAY`) | **PASS** | `--tts-cli --status` exited `0` with `{"ok":true,"configured":true,"source":"secrets_file"}`; `--api-key` rejected with exit `1` and zero secret echoed |
| Visual PNG snapshot audit (1440×900 idle, 1440×900 AI streaming, 960×600 compact) | **PASS** | All 3 HIGH-4 visual issues cleanly resolved (see below) |

### Round 1 Findings Resolution Audit

- **[CRITICAL-1] BGRA8 swapchain Frame-1 crash — RESOLVED:** `StudioRenderer::new` now initializes `StageCompositor::new(ctx, stage_target.format)` (`Rgba8Unorm`). Verified live on Vulkan/X11 (`DISPLAY=:0`) and via `review2_critical1_bgra8_swapchain_with_rgba8_stage_target_renders_cleanly`.
- **[HIGH-1] `--tts-cli` entrypoint — RESOLVED:** `try_extract_tts_cli_args` intercepts `--tts-cli` before `winit`/`wgpu` initialization and delegates to `anakot_tts::cli::run_from_args`. Verified headlessly with `DISPLAY` and `WAYLAND_DISPLAY` unset.
- **[HIGH-2] Idle `ControlFlow` wakeup — RESOLVED:** `app.rs` implements `new_events(ResumeTimeReached)` + `ControlFlow::WaitUntil(80ms)` when `has_background_watchers()` is true and calls `poll_background_events()`. Verified with live `--project` external atomic `project.json` update.
- **[HIGH-3] Modal & dropdown click interception & dismissal — RESOLVED:** Modals mask underlying panel input and close on backdrop click; FPS/Provider/Model popovers render and handle clicks before underlying panels, consuming pointer presses and dismissing on outside clicks. Verified by `review2_high3_modal_and_dropdown_intercept_clicks_without_clickthrough`.
- **[HIGH-4] Visual clipping & overlap — RESOLVED (visually verified in fresh PNGs):**
  - `1440×900 --demo-ai-streaming`: All 4 lines of `Live Code / Manifest Preview` render cleanly with bottom padding (zero clipping on line 4).
  - `1440×900` idle & AI streaming: Audio clips `A1`/`A2` render a dedicated 16px dark emerald title strip strictly above the GPU waveforms (zero text/waveform overlap).
  - `960×600` compact: Responsive compact Transport Bar cleanly separates the scrubber slider knob and tabular timecode readout (zero overlap).
- **[MEDIUM-1] Inspector sliders, Escape cancel, blur commit, carets — RESOLVED:** Added `ActiveDrag::{InspectorOpacity, InspectorScale, InspectorVolume}` with undo commit on release, `TextEditResult { changed, submitted, cancelled }`, `commit_blurred_inspector_field`, cursor-positioned caret + selection highlight in `draw_text_input`, and blinking caret in `chat:composer`. Verified by `review2_medium1_escape_cancels_header_rename_and_blur_commits_inspector`.
- **[MEDIUM-2] Timeline drag track constraints — RESOLVED:** `resolve_drag_target_track` enforces matching `TrackKind` for single-clip drags and preserves individual tracks for multi-clip drags. Verified by `review2_medium2_drag_blocks_cross_kind_corruption_and_preserves_multiclip_tracks`.
- **[MEDIUM-3] `--project` dynamic Media Bin/welcome chips, `selected_object`, unique `add_track` — RESOLVED:** Dynamically populates Media Bin & welcome chips from the loaded project, wires `build_selected_object` into `AgentPromptRequest`, and guarantees unique track IDs/names in `add_track`. Verified by `review2_medium3_real_project_media_bin_welcome_chips_selected_object_and_unique_tracks`.
- **[LOW-1] Stage text overlay transitions — RESOLVED:** `render_preview_stage_overlay` now applies active clip transition opacity and slide offset to stage text layers.

### Verdict

**PASS** — `feat/native-nori-ui` (`f40a7be`) is ready for L to merge into `native-rust` and proceed to the Final Gate!


---

# Final Gate — Merged `native-rust` (`96eedca`)

- **Reviewer:** Near (`t27`)
- **Date:** 2026-12-27
- **Workspace:** `/media/spiderweb/DATA/AiVideoEditor-native` (`native-rust` @ `96eedca`)
- **Verdict:** **PASS**

## Final Gate Verification Matrix

| Gate Check | Result | Evidence |
| --- | --- | --- |
| `cargo test --workspace` | **PASS** | **78 / 78 unit tests passed** across all 10 crates (`anakot-agents`: 8, `anakot-core`: 20, `anakot-editor`: 11, `anakot-export`: 4, `anakot-gpu`: 3, `anakot-media`: 6, `anakot-project`: 8, `anakot-slang-build`: 4, `anakot-tts`: 10, `anakot-ui`: 4), 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | 0 warnings, exit 0 |
| `cargo build --release` | **PASS** | Completed cleanly in 2m 36s |
| Release binary size (`target/release/anakot`) | **PASS** | **22 MB** unstripped pure-Rust native binary (zero WebView/Tauri/Node) |
| Headless `./target/release/anakot --tts-cli --status` | **PASS** | Exit 0 without `DISPLAY`/`WAYLAND_DISPLAY`; returned `{"ok":true,"configured":true,"source":"secrets_file"}` |
| Release 1440×900 AI streaming snapshot | **PASS** | Saved `/tmp/anakot-final-gate.png` (510 KB); visually verified crisp across all 5 zones, Live Code Preview, audio title strips, waveforms, and stereo dB meter |
| Live Vulkan/X11 release launch (`DISPLAY=:0`) | **PASS** | `timeout 2s ./target/release/anakot --width 1280 --height 720` ran cleanly (exit `124`, zero `wgpu` validation errors or panics) |
| `main` branch safety | **PASS** | `/media/spiderweb/DATA/AiVideoEditor` remains untouched on `main` (`c3ccea1`) |
