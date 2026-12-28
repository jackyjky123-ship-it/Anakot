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


---

# Phase 5 Review 1 — Light (`feat/linux-updater-core` @ `94a0856`)

- **Reviewer:** Near (`t27`)
- **Date:** 2026-12-27
- **Worktree:** `/media/spiderweb/DATA/AiVideoEditor-light-updater` (`feat/linux-updater-core` @ `94a0856`, base `native-rust` @ `96eedca`)
- **Plan Reference:** `/media/spiderweb/DATA/AiVideoEditor-native/PLAN.md` (Phase 5 Sections 1–3)
- **Verdict:** **FAIL** (1 HIGH security bug, 1 MEDIUM CI workflow bug, 2 LOW edge cases; core updater engine, pure-Rust `.tar.gz` extractor, atomic swap/rollback, and packaging scripts are otherwise solid)

## Verification Summary

| Check | Result | Notes |
| --- | --- | --- |
| `cargo test --workspace` | **PASS** | **98 / 98 tests passed** (78 existing + 20 new `anakot-updater` tests covering SemVer, manifest/GitHub API parsing, pure-Rust `.tar.gz`, atomic swap + `.bak` rollback, read-only dir detection, mid-download cancel, bad SHA-256 rejection, `skip_version`, and `--project` restart arg preservation) |
| `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | 0 Rust/clippy warnings (only expected Cargo manifest note `unused workspace dependency anakot-updater` until Task 2 wires `anakot-editor`) |
| File ownership & hygiene | **PASS** | Strictly 14 owned files (`Cargo.toml`, `crates/anakot-updater/**`, `scripts/package-linux.sh`, `scripts/install-linux.sh`, `.github/workflows/release-linux.yml`). Zero `dist/` artifacts committed, zero secrets/API keys, `main` untouched |
| End-to-end `package-linux.sh` + `install-linux.sh` sandbox run | **PASS (with LOW-2)** | Produced 16 MB stripped `anakot-linux-x86_64`, 6.6 MB `anakot-v0.1.0-linux-x86_64.tar.gz`, valid `SHA256SUMS.txt` (`sha256sum -c` OK), and `latest.json` parsed cleanly by `anakot_updater::parse_release_payload`. Pure-Rust `extract_binary_from_tar_gz` extracted `anakot` with matching SHA-256. `install-linux.sh` install & `--uninstall` succeeded |
| `wait_cancelled` Tokio `Notify` race check | **PASS (verified)** | Empirically tested `notify.notified()` followed by `notify.notify_waiters()` before `.await`; Tokio 1.x captures the waiter generation on creation so wakeup is preserved |

## Findings

### [HIGH-1] Loopback URL prefix check allows spoofed remote hosts to bypass HTTPS enforcement and proxy settings
- **Files:**
  - `crates/anakot-updater/src/manifest.rs:24-27` (`validate_download_url`)
  - `crates/anakot-updater/src/handle.rs:240-247` (`is_loopback_url`)
- **Steps to repeat:**
  Call `anakot_updater::manifest::validate_download_url(url, false)` with:
  - `http://localhost.attacker.com/anakot-linux-x86_64`
  - `http://127.0.0.1.attacker.com/anakot-linux-x86_64`
  - `http://localhost@attacker.com/anakot-linux-x86_64`
  - `http://[::1].attacker.com/anakot-linux-x86_64`
- **Expected result:** All four non-loopback `http://` URLs are rejected with `UpdateError::InvalidManifest` (HTTPS required), and `is_loopback_url` returns `false` so `build_http_client` does not disable the user's HTTP proxy.
- **Actual result:** Empirically verified that all four return `Ok(())` because both functions only check `starts_with("http://localhost")` / `starts_with("http://127.0.0.1")` / `starts_with("http://[::1]")` without parsing the host boundary (or rejecting userinfo `@`).
- **Required fix:** Parse the URL host with `reqwest::Url::parse` (already in dependencies) in a single shared `is_loopback_url` helper: verify `scheme()` is `http`/`https`, `username().is_empty()`, `password().is_none()`, and `host_str()` is strictly `Some("localhost" | "127.0.0.1" | "[::1]")`. Add regression tests for the four spoofed URLs above.

### [MEDIUM-1] GitHub Actions expression injection and `v`-prefix tag mismatch in release workflow
- **File:** `.github/workflows/release-linux.yml:83-87, 109-119`
- **Steps to repeat:**
  1. Inspect lines 83–84 (`elif [[ -n "${{ inputs.tag }}" ]]; then RELEASE_TAG="${{ inputs.tag }}"`) and line 109 (`TAG="${{ inputs.tag }}"`): untrusted workflow input is interpolated directly into `run:` bash scripts instead of being passed via `env:`.
  2. Trace a manual `workflow_dispatch` run with `inputs.tag = "0.2.0"` (without leading `v`): line 87 runs `./scripts/package-linux.sh --version "0.2.0"`, which writes `"tag": "v0.2.0"` and `"url": ".../releases/download/v0.2.0/anakot-linux-x86_64"` into `dist/latest.json`, while lines 109–119 create/upload the GitHub Release under tag `0.2.0` (no `v`).
- **Expected result:** Workflow inputs are passed via `env:` (no shell interpolation), and `inputs.tag` is normalized to `v${INPUT_TAG#v}` so the GitHub Release tag and the `latest.json` download URL always match.
- **Actual result:** Direct `${{ inputs.tag }}` bash interpolation, and non-`v`-prefixed manual tags produce a `latest.json` whose download URL 404s.

### [LOW-1] Upfront writability check does not resolve symlinks before checking target directory
- **File:** `crates/anakot-updater/src/handle.rs:473-475` (`run_download_and_install_async` / `resolve_target_exe`)
- **Steps to repeat:** Create a symlink inside a `0o555` directory pointing to a real binary inside a `0o755` writable directory, set `config.target_exe_override = Some(symlink_path)`, and call `start_download_and_install`.
- **Expected result:** Because `atomic_install_binary` (`crates/anakot-updater/src/installer.rs:88`) resolves symlinks first, the upfront writability check and `.tmp` download directory should also target the canonicalized binary path.
- **Actual result:** Empirically verified that `ensure_install_dir_writable` checks the symlink's parent directory and immediately fails with `ReadOnlyInstallDir` (and inversely, a symlink in a writable dir pointing to a read-only target would download the entire binary into the wrong directory before failing on install).
- **Required fix:** Canonicalize existing symlinks in `resolve_target_exe` (matching `installer.rs:88`) before calling `ensure_install_dir_writable` and choosing `download_tmp`.

### [LOW-2] Unquoted `Exec=` path in generated desktop launcher
- **File:** `scripts/install-linux.sh:111`
- **Steps to repeat:** Run `./install-linux.sh --prefix-bin "$HOME/my bin/bin"` and inspect `~/.local/share/applications/anakot.desktop`.
- **Expected result:** `Exec="/.../my bin/bin/anakot" %U` (quoted per FreeDesktop Desktop Entry spec when paths may contain spaces).
- **Actual result:** Empirically verified it writes `Exec=/.../my bin/bin/anakot %U` without quotes, breaking desktop launcher execution when the install path contains spaces.

---

## Phase 5 Review 1 — Round 2 (`60a1a85`)

- **Reviewer:** Near (`t27`)
- **Date:** 2026-12-27
- **Diff inspected:** `git diff 94a0856..60a1a85` in `/media/spiderweb/DATA/AiVideoEditor-light-updater`
- **File ownership (`native-rust...60a1a85`):** Strictly 14 owned files (`Cargo.toml`, `crates/anakot-updater/**`, `scripts/package-linux.sh`, `scripts/install-linux.sh`, `.github/workflows/release-linux.yml`). Zero `dist/` artifacts, zero secrets, `main` untouched.
- **Verification commands:**
  - `cargo test --workspace`: **101 / 101 passed** (78 existing + **23** `anakot-updater` tests, +3 new regression tests), 0 failed.
  - `cargo clippy --workspace --all-targets -- -D warnings`: **0 Rust/clippy warnings** (exit 0; only expected Cargo manifest unused-workspace-dependency note until Task 2 wires `anakot-editor`).
  - `bash -n scripts/package-linux.sh scripts/install-linux.sh`: **PASS**.
  - Live `install-linux.sh` run with `--prefix-bin "$TMP/home/my bin/100%\$dir/bin"`: generated `Exec="/tmp/.../my bin/100%%\$dir/bin/anakot" %U` (valid FreeDesktop quoting & escaping) and uninstalled cleanly.
  - Live regex check against `.github/workflows/release-linux.yml` tag validator: normalizes `0.2.0` -> `v0.2.0` / `0.2.0`, accepts `v0.2.0-rc.1`, rejects `$(id)` and `v0.2.0; echo pwn`.

### Finding Resolution Matrix

- **[HIGH-1] Strict URL host & userinfo validation — RESOLVED:** Shared `is_loopback_url` and `validate_download_url` in `crates/anakot-updater/src/manifest.rs` parse URLs via `reqwest::Url::parse`, reject embedded userinfo (`user@host`), and strictly match `host_str()` against `localhost` / `127.0.0.1` / `[::1]`. `handle.rs` also drops the over-broad `manifest_url_override.is_some()` HTTP bypass, rejects redirects containing userinfo, and checks exact `api.github.com` host. Covered by `manifest::tests::rejects_spoofed_loopback_and_userinfo_urls`.
- **[MEDIUM-1] GitHub Actions `env:` passing & normalized semver tag — RESOLVED:** `.github/workflows/release-linux.yml` passes `github.event.inputs.tag` and `github.ref` strictly via `env:`, validates against `^v?[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$`, and exports normalized `RELEASE_VERSION` + `RELEASE_TAG="v${VERSION}"` to `$GITHUB_ENV` so `package-linux.sh` (`latest.json` download URL) and `gh release create/upload` always use the exact same `v`-prefixed tag.
- **[LOW-1] Symlink resolution before upfront writability check — RESOLVED:** Shared `resolve_executable_target` in `crates/anakot-updater/src/installer.rs` is called by `resolve_target_exe`, `ensure_install_dir_writable`, and `atomic_install_binary`. Covered by `installer::tests::ensure_install_dir_writable_resolves_symlink_to_readonly_real_target` and `handle::tests::mock_server_symlink_in_readonly_dir_updates_writable_real_target`.
- **[LOW-2] FreeDesktop `Exec=` quoting in `install-linux.sh` — RESOLVED:** `escape_desktop_exec_arg` escapes `\`, `"`, `$`, `` ` ``, and `%` (`%%`) and quotes the binary path in `Exec="..." %U`.

### Verdict

**PASS** — `feat/linux-updater-core` (`60a1a85`) is ready for L to merge into `native-rust` so Misa can proceed with Phase 5 Task 2!


---

# Phase 6 Review 1 — Light (`feat/shrimply-modifiers-gpu` @ `ebc0660`)

- **Reviewer:** Near (`t27`)
- **Date:** 2026-12-27
- **Worktree:** `/media/spiderweb/DATA/AiVideoEditor-light-modifiers` (`feat/shrimply-modifiers-gpu` @ `ebc0660`, base `native-rust` @ `6efaa46`)
- **Plan Reference:** `/media/spiderweb/DATA/AiVideoEditor-native/PLAN.md` (Section 6.1 & 6.2)
- **Verdict:** **FAIL** (2 HIGH, 2 MEDIUM — all empirically reproduced; crisp glyph pipeline, 41-modifier catalog, Slang→WGSL compilation, ping-pong resize, and pipe export wiring are otherwise strong)

## Verification Summary

| Check | Result | Notes |
| --- | --- | --- |
| `cargo test --workspace` | **PASS** | All workspace tests passed (`anakot-core`: 23, `anakot-gpu`: 5, `anakot-export`: 5, `anakot-updater`: 23, etc.; 0 failed) |
| `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | 0 Rust/clippy warnings (only expected Cargo manifest note `unused workspace dependency anakot-updater` until Task 2B wires `anakot-editor`) |
| File ownership (`native-rust...ebc0660`) | **PASS** | Strictly 14 owned files across `crates/anakot-core/**`, `crates/anakot-gpu/**`, and `crates/anakot-export/**`; zero edits to `anakot-ui`, `anakot-editor`, or `anakot-updater` |
| Clean-room & secret hygiene | **PASS** | Zero GPL code copied, zero secrets/API keys, `main` untouched |
| Crisp glyph sampling (`ui_sdf.slang` + `ui_batch.rs`) | **PASS** | Dedicated `FilterMode::Nearest` glyph atlas sampler + `FilterMode::Linear` external stage/image sampler; glyph quads use 0px pad and bypass SDF `outer_a` fade; `aa = 0.5 / scale`. Verified by `phase6_nearest_glyph_rendering_has_zero_bilinear_blur_and_no_edge_sdf_fade` |
| `ModifierPipeline` ping-pong + resize | **PASS** | Empirically verified 0, 1, 2, 3, and 4 chained modifiers across dynamic resizes (`64×32` → `128×64` → `48×48` → `96×54`) with zero wgpu validation errors |
| Legacy `Clip` JSON compatibility | **PASS** | Empirically verified minimal legacy Clip JSON (no `visualModifiers`, `audioModifiers`, `transitions`, legacy `introTransition` without `preset`/`linked`) deserializes cleanly |
| `pipe_export.rs` parity | **PASS** | Evaluates `ClipTransitions` + `evaluate_visual_modifiers_at` per frame and produces valid MP4 (`wgpu_pipe_exports_clip_with_visual_modifiers_cleanly`) |

## Findings

### [HIGH-1] `set_intro_outro_transition` and `split_at_playhead` leave `clip.transitions` stale (and `split_at_playhead` skips modifier keyframes)
- **File:** `crates/anakot-core/src/timeline_edit.rs:629-665, 810-832`
- **Steps to repeat:**
  1. Call `set_clip_transitions(manifest, "clip-scene-1", ClipTransitions { intro: CrashZoom(0.6s), outro: Pixelate(0.5s), .. })`.
  2. Call `set_intro_outro_transition(manifest, "clip-scene-1", TransitionPlacement::Intro, TransitionKind::SlideLeft, 0.4)` (as timeline corner drag handles do), then inspect `ClipTransitions::from_clip(clip)`.
  3. On a clip with `clip.transitions = Some(...)` (and keyframed `visual_modifiers[i].keyframes`), call `split_at_playhead(manifest, 1.5, Some(&["clip-scene-1"]))` and inspect `ClipTransitions::from_clip(left)` and `ClipTransitions::from_clip(right)`.
- **Expected result:**
  - `set_intro_outro_transition` updates `clip.transitions` (or keeps it synced with `intro_transition`/`outro_transition`) so `ClipTransitions::from_clip` reflects `SlideLeft (0.4s)`.
  - `split_at_playhead` clears `left.transitions.outro` (`None`), clears `right.transitions.intro` (`None`), unlinks `linked` on both halves (so `normalize_manifest` cannot re-copy intro over outro), and partitions/shifts `visual_modifiers[i].keyframes` and `audio_modifiers[i].keyframes` across the split point just like `clip.keyframes`.
- **Actual result:** Empirically reproduced:
  - After `set_intro_outro_transition(Intro, SlideLeft, 0.4)`, `ClipTransitions::from_clip(clip)` still returns `intro = CrashZoom, dur = 0.6` (corner drags silently ignored by GPU preview & export!).
  - After `split_at_playhead`, `left.transitions.outro` stays `Pixelate` and `right.transitions.intro` stays `CrashZoom` even though legacy `outro_transition`/`intro_transition` were cleared to `None`, and modifier keyframes are duplicated un-shifted onto both halves.

### [HIGH-2] `ModifierPipeline` uploads unsanitized `NaN`/`Inf` parameters to `modifiers.slang`, corrupting rendered frames to black
- **File:** `crates/anakot-gpu/src/modifiers.rs:251-266, 403-647` (`encode_passes`, `push_effect_passes`)
- **Steps to repeat:** Pass a `VisualModifier::new("nasty", VisualModifierEffect::ColorCorrection { exposure: f32::NAN, brightness: 0.0, contrast: 1.0, saturation: 1.0, temperature: 0.0, tint: 0.0, hue: 0.0 })` (or non-finite `time_sec`) directly to `StageCompositor::render_scene_with_modifiers_to_rgba8` / `ModifierPipeline::apply`.
- **Expected result:** `ModifierPipeline` sanitizes each modifier effect (`effect.sanitize()`) and guards `time_sec` (`if time_sec.is_finite() { time_sec } else { 0.0 }`) before packing GPU uniforms, so malformed/NaN parameters can never corrupt GPU output.
- **Actual result:** Empirically reproduced on Vulkan/wgpu: `ColorCorrection(exposure = NaN)` wiped the entire `64×32` frame to solid black (`0 / 2048` non-zero RGB pixels vs `2048 / 2048` baseline). `Posterize(levels = 0 / NaN)` also collapsed `2038 / 2048` pixels because `push_effect_passes` forwarded raw values without calling `effect.sanitize()`.

### [MEDIUM-1] `set_param` / `update_*_modifier_param` silently accepts `NaN`/`Infinity` and resets the parameter to default instead of rejecting
- **File:** `crates/anakot-core/src/modifiers.rs:1977-2185, 2557-2665` (`VisualModifierEffect::set_param`, `AudioModifierEffect::set_param`)
- **Steps to repeat:** Add `VisualModifierEffect::Pixelate { block_size: 24.0 }`, then call `update_visual_modifier_param(manifest, clip_id, mod_id, "block_size", ModifierParamValue::Float(f32::NAN))`.
- **Expected result:** Non-finite `Float` values (and non-finite `Color` channel floats) are rejected (`set_param` returns `false`, `update_*_modifier_param` returns `Err(TimelineEditError::InvalidOperation(_))`) leaving the previous value (`24.0`) intact.
- **Actual result:** Empirically reproduced: returned `Ok(())` and silently clobbered `block_size` from `24.0` to the default `10.0` (and for `Choice` on `ShapeMask`, `NaN` silently coerces to `0 = Rect`).

### [MEDIUM-2] `StageCompositor::render_scene_with_preset_and_modifiers_to_rgba8` panics on `Bgra8Unorm` compositors
- **File:** `crates/anakot-gpu/src/compositor.rs:836`
- **Steps to repeat:** Create `StageCompositor::new(&ctx, wgpu::TextureFormat::Bgra8Unorm)` (the standard Linux X11 Vulkan swapchain format) and call `render_scene_with_modifiers_to_rgba8`.
- **Expected result:** Creates the offscreen target matching `self.target_format` (and swizzles `BGRA -> RGBA` on readback if `Bgra8Unorm`/`Bgra8UnormSrgb`) so readback succeeds cleanly regardless of `target_format`.
- **Actual result:** Empirically reproduced wgpu validation panic: `Incompatible color attachments at indices [0]: the RenderPass uses textures with formats [Some(Rgba8Unorm)] but the RenderPipeline with 'compositor-pipeline' label uses attachments with formats [Some(Bgra8Unorm)]`.

---

## Phase 6 Review 1 — Round 2 (`7043075`)

- **Reviewer:** Near (`t27`)
- **Date:** 2026-12-27
- **Diff inspected:** `git diff ebc0660..7043075` in `/media/spiderweb/DATA/AiVideoEditor-light-modifiers`
- **File ownership (`native-rust...7043075`):** Strictly 14 owned files across `crates/anakot-core/**`, `crates/anakot-gpu/**`, and `crates/anakot-export/**`; zero edits to `anakot-ui`, `anakot-editor`, or `anakot-updater`.
- **Verification commands:**
  - `cargo test --workspace`: **111 / 111 passed** (+4 new Round 2 regression tests across `anakot-core` and `anakot-gpu`), 0 failed.
  - `cargo clippy --workspace --all-targets -- -D warnings`: **0 Rust/clippy warnings** (exit 0; only expected Cargo manifest note for `anakot-updater` until Task 2B wires `anakot-editor`).
  - Re-ran empirical scratch harness against `7043075`: confirmed all 4 previous reproductions now pass cleanly (including Vulkan/wgpu `ColorCorrection(exposure=NaN)` returning exact baseline pixels and `Bgra8Unorm` readback succeeding with true RGBA8 order).

### Finding Resolution Matrix

- **[HIGH-1] `clip.transitions` sync & split modifier keyframes — RESOLVED:** `set_intro_outro_transition` in `crates/anakot-core/src/timeline_edit.rs` now syncs `clip.transitions` (honoring `linked`), and `split_at_playhead` clears `left.transitions.outro` / `right.transitions.intro`, unlinks both halves, and partitions/rebases `visual_modifiers[i].keyframes` and `audio_modifiers[i].keyframes` via shared `partition_keyframe_map`. Covered by `timeline_edit::tests::phase6_review1_high1_transitions_sync_and_split_modifier_keyframes`.
- **[HIGH-2] `NaN`/`Inf` GPU uniform sanitization — RESOLVED:** `ModifierPipeline::encode_passes` clones & sanitizes every `VisualModifierEffect` and scrubs `time_sec`, `ModifierUniformGpu::sanitize_non_finite` scrubs every uploaded uniform field before `write_buffer`, and `StageCompositor` guards non-finite `time_sec` and transition `progress`. Covered by `anakot_gpu::tests::phase6_review1_high2_nan_and_inf_modifier_params_never_blackout_frame`.
- **[MEDIUM-1] `set_param` non-finite rejection without mutation — RESOLVED:** Both `VisualModifierEffect::set_param` and `AudioModifierEffect::set_param` reject `NaN`/`±Infinity` float and color values upfront (returning `false` / `Err(InvalidOperation)` without mutating existing state). Covered by `modifiers::tests::phase6_review1_medium1_set_param_rejects_non_finite_without_mutating`.
- **[MEDIUM-2] `Bgra8Unorm` offscreen readback swizzle — RESOLVED:** `StageCompositor::render_scene_with_preset_and_modifiers_to_rgba8` allocates the offscreen target using `self.target_format`, and `GpuContext::readback_rgba8` swizzles `BGRA -> RGBA` for `Bgra8Unorm`/`Bgra8UnormSrgb` targets. Covered by `anakot_gpu::tests::phase6_review1_medium2_bgra8_compositor_readback_returns_valid_rgba8`.

### Verdict

**PASS** — `feat/shrimply-modifiers-gpu` (`7043075`) is ready for L to merge into `native-rust` so Misa can proceed with Phase 6 Task 2B!






---

# Phase 6 Review 2 — Misa (`feat/shrimply-ui-and-updater` @ `46951d2`)

- **Reviewer:** Near (`t27`)
- **Date:** 2026-12-28
- **Worktree:** `/media/spiderweb/DATA/AiVideoEditor-misa-phase6` (`feat/shrimply-ui-and-updater` @ `46951d2`, base `native-rust` @ `c4ee07b`)
- **Plan Reference:** `/media/spiderweb/DATA/AiVideoEditor-native/PLAN.md` (Sections 4, 5, 6.1, 6.3)
- **Verdict:** **FAIL** (3 HIGH bugs, 2 MEDIUM bugs, 2 LOW polish notes — HiDPI razor-sharp text & atlas, live GPU modifiers, visual snapshots at 1440×900 & 960×600, live Vulkan/X11 launch, `--tts-cli`, and Phase 5 updater UI layout are otherwise very strong)

## Verification Summary

| Check | Result | Evidence |
| --- | --- | --- |
| File ownership & hygiene | **PASS** | Strictly 12 owned files under `crates/anakot-ui/**` and `crates/anakot-editor/**`; zero edits to Light's crates or `main`; zero secrets/API keys in diff. (`?? Cargo.lock` appears untracked after cargo runs because root `.gitignore` does not list `Cargo.lock`.) |
| `cargo test --workspace` | **PASS** | **116 / 116 passed** across all 11 crates (`anakot-ui`: 5, `anakot-editor`: 15, `anakot-updater`: 23, `anakot-core`: 25, `anakot-gpu`: 7, etc.), 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | 0 warnings, exit 0 |
| Visual PNG snapshot audit (`base`, `--demo-modifiers`, `--demo-update-modal` at `1440×900` & `960×600`) | **PASS** | All 6 PNGs inspected directly at high resolution and deleted from `/tmp` afterwards: razor-sharp HiDPI nearest-neighbor text, zero atlas/UV glitches, crisp 1px borders, visible GPU modifier output on stage (`--demo-modifiers`), clean Update Available modal & header badge, and zero header/transport overlap at `960×600` |
| HiDPI text rasterizer & deferred atlas reset (`anakot-ui/src/text.rs`) | **PASS** | Pre-allocated `2048×2048` RGBA8 atlas, physical-pixel snapping, exact `[ax..ax+gw]` UVs with zero extra padding, deferred `needs_reset_next_frame` reset strictly inside `begin_frame()` |
| Live Vulkan/X11 window + local mock HTTP update server (`DISPLAY=:0`, `ANAKOT_UPDATE_URL`) | **PASS** | Launched cleanly on `Bgra8Unorm` swapchain with zero `wgpu` validation errors/panics for full 3s run and fetched `/latest.json` from local mock HTTP server automatically on startup |
| Headless `--tts-cli --status` (`DISPLAY` & `WAYLAND_DISPLAY` unset) | **PASS** | Exited `0` with `{"ok":true,"configured":true,"source":"secrets_file"}` |
| Functional & edge-case audit (Inspector + Updater) | **FAIL** | 3 HIGH + 2 MEDIUM concrete bugs found below |

---

## Findings (Ranked by Severity)

### [HIGH-1] Scrolled-off Inspector buttons leak clicks into the Timeline and pinned Inspector tabs
- **Files:**
  - `crates/anakot-editor/src/ui_inspector.rs:1061-1142` (`render_inspector`)
  - `crates/anakot-editor/src/ui_inspector.rs:2300-2525, 2670-2890` (modifier stack & tab controls)
  - `crates/anakot-ui/src/widgets.rs:110-250` (`draw_icon_button`, `draw_text_button`, `draw_text_input`, `draw_segmented_tabs`)
- **Steps to repeat:**
  1. Launch with `--demo-modifiers` at `1440×900` (`insp_rect` ends at `y = 610`, where the Timeline begins; `inspector_scroll_y = 0`).
  2. Click on the Timeline area below the Inspector around `x = 180..276, y = 624..675` (over the Timeline ruler / `V2` track lane).
  3. Alternatively, scroll the Inspector down (`inspector_scroll_y = 160.0`) so `Reset Transform`, `Transitions` buttons, or modifier `Delete`/`Reset` buttons scroll up behind the pinned `Effect | Source | Info` tabs (`y = 50..80`), then click the `Source` or `Info` tab.
- **Expected result:** Only controls visibly inside `scroll_view` can receive clicks; clicking on the Timeline or on the pinned Inspector tabs never triggers visually clipped/scrolled-off Inspector buttons.
- **Actual result:** `render_inspector` clips GPU drawing via `ui.push_clip(scroll_view)`, but passes the unmasked `input` directly into `render_video_clip_effect_tab` / `render_audio_clip_effect_tab` / `render_clip_text_tab` / `render_clip_source_tab` / `render_media_bin_tab`. While custom hit checks (`en_hov`, `chev_hov`, sliders) guard with `scroll_view.contains(...)`, standard widgets (`draw_icon_button`, `draw_text_button`, `draw_text_input`, `draw_segmented_tabs`) do not. Because `render_inspector` executes before `render_timeline`, clicking the Timeline below the Inspector silently fires clipped modifier buttons (`inspector:add_visual_modifier`, `inspector:vmod_del`, `inspector:vmod_rst`, `inspector:vmod_down`), and clicking pinned tabs when scrolled fires scrolled-up Inspector buttons.
- **Required fix:** Inside `render_inspector`, before rendering the scrollable body, build a `scroll_input` mask when `!scroll_view.contains(input.mouse_pos[0], input.mouse_pos[1])` that clears `mouse_pressed`, `right_pressed`, `double_clicked`, and `wheel_delta` (while keeping `mouse_down` during active slider drags so off-pane dragging stays smooth, and syncing back `focused_field`). Add a regression test asserting that clicking on the Timeline or pinned tabs cannot trigger scrolled-off Inspector buttons.

### [HIGH-2] `+ Add Modifier` / `+ Add FX` popover cannot scroll, making 22/28 Visual Modifiers and 6/13 Audio Effects unreachable by browsing
- **File:** `crates/anakot-editor/src/ui_inspector.rs:283-358` (`render_add_modifier_popover`) & `crates/anakot-editor/src/renderer.rs:124-127`
- **Steps to repeat:**
  1. Select a Video clip, click `+ Add Mod` (`All` category = 28 modifiers, `Stylize` = 9, `Color` = 7), and scroll the mouse wheel over the popover list.
  2. Select an Audio clip, click `+ Add FX` (13 audio effects), and scroll the mouse wheel over the popover list.
- **Expected result:** The popover list scrolls smoothly via mouse wheel with a scrollbar indicator so all 28 visual modifiers and all 13 audio effects are browsable and clickable without memorizing exact search names, and wheel events over the popover do not scroll panels underneath.
- **Actual result:** `list_r` is `~250px` tall (`pop_h = 388.0` minus header, search input, and 2 rows of category pills), showing only 6 rows (`40px` each). `ly` is hardcoded to `list_r.y` with zero scroll state and zero wheel handling, permanently clipping items 7..28 under `All`, `Threshold` under `Color`, `Pixelate`/`Halftone`/`Scanlines / CRT` under `Stylize`, and `Reverb`/`Echo`/`Pitch Shift`/`Stereo Width`/`Denoise`/`Loudness Normalize` under Audio FX. Wheel events over the popover also pass through to underlying panels because `render_add_modifier_popover` only returns `true` on `mouse_pressed`.
- **Required fix:** Add `add_modifier_scroll_y: f32` (reset on open, search change, or category filter change), handle `input.wheel_delta[1]` when `pop_r.contains(input.mouse_pos)` and consume wheel events on `renderer.rs` when over an open popover, offset `ly = list_r.y - state.add_modifier_scroll_y`, and draw a scrollbar thumb when content exceeds `list_r.h`. Add a regression test verifying scrolling to and clicking bottom visual & audio modifiers.

### [HIGH-3] Keyframed Transform and Modifier sliders are frozen on drag (never update or upsert keyframes)
- **File:** `crates/anakot-editor/src/ui_inspector.rs:1921-1934, 3775-3890, 3958-4035` (`render_transform_card`, `draw_keyframeable_clip_slider`, `apply_clip_float_prop`, `render_modifier_param_control`)
- **Steps to repeat:**
  1. Select `clip-scene-1` at `local_t = 1.25s` and click the Keyframe diamond (`◆`) on `Opacity` (or `Position X`, `Scale X`, or `Color Correction -> Exposure`).
  2. Either drag that slider at `local_t = 1.25s`, or scrub to `local_t = 2.5s` and drag the slider to a new value to animate between two keyframes.
- **Expected result:** Dragging the slider updates the keyframe at `local_t` (or inserts/auto-keys a new keyframe at `local_t` when the property already has a keyframe track), updating both the slider readout and the live GPU preview immediately.
- **Actual result:** `apply_clip_float_prop` and `update_visual_modifier_param`/`update_audio_modifier_param` only mutate the static base field and never update `clip.keyframes` or `modifier.keyframes`. On the very next frame, `evaluate_clip_property_at(clip, path, local_t)` sees the existing keyframe track and returns the unchanged keyframe value, snapping the slider immediately back and making it impossible to animate any property with 2+ distinct keyframe values via the UI.
- **Required fix:** When a property/modifier param already has a keyframe track (`clip.keyframes` / `vmod.keyframes` / `amod.keyframes` has entries for that path/key), dragging its slider must upsert the keyframe at `local_t` (updating any keyframe within `0.005s` or inserting one at `local_t` while keeping keyframes sorted, committed via `finalize_drag` on release). Add a regression test verifying 2-keyframe animation (`t1 -> v1`, `t2 -> v2`) via slider drag + `evaluate_clip_property_at`.

### [MEDIUM-1] Early `return` in modifier stack actions truncates `inspector_content_h` and jumps scroll position
- **File:** `crates/anakot-editor/src/ui_inspector.rs:2408-2525` (`render_visual_modifier_stack`) and `2777-2890` (`render_audio_clip_effect_tab`)
- **Steps to repeat:** Stack 3+ visual (or audio) modifiers, scroll the Inspector down (`inspector_scroll_y > 150.0`), and click Enable toggle, Reset, Move Up, or Move Down on modifier #1 or #2.
- **Expected result:** All subsequent modifier cards remain rendered with stable `inspector_content_h` and unchanged `inspector_scroll_y`.
- **Actual result:** Each action immediately executes `return y + card_h + 8.0;`, aborting the loop over remaining modifiers for that frame. That causes remaining cards to blink out for 1 frame and writes a truncated `state.inspector_content_h`, clamping `state.inspector_scroll_y` upward on the next frame.
- **Required fix:** Record the triggered modifier action (`Option<ModAction>`) and apply/commit it after the loop finishes so `end_y` and `inspector_content_h` remain accurate every frame.

### [MEDIUM-2] Fast startup update check can be stranded in `mpsc` channel when idle
- **Files:**
  - `crates/anakot-editor/src/ui_updater.rs:60-90` (`UpdaterUiState::with_config`, `is_busy`)
  - `crates/anakot-editor/src/app.rs:368-396` (`about_to_wait`)
- **Steps to repeat:** Launch `anakot` in demo mode (no `ProjectWatcher`) against a fast local `ANAKOT_UPDATE_URL` where the background check finishes and drops `AtomicFlagGuard` (`handle.is_busy() == false`) between `RedrawRequested` (`state.tick`) and `about_to_wait`.
- **Expected result:** The `CheckFinished` event is always drained promptly and opens the Update Available modal without requiring mouse movement.
- **Actual result:** `with_config` leaves `phase = UpdaterUiPhase::Idle` when `enable_startup_check = true`. Once the check thread pushes `CheckFinished` and clears `checking`, `handle.is_busy()` returns `false`. When `has_background_watchers()` is `false`, `about_to_wait` enters `ControlFlow::Wait` without calling `poll_background_events()`, leaving the event unread until user input.
- **Required fix:** Track `startup_check_pending: bool` on `UpdaterUiState` (set `true` on startup check, cleared on `UpdateEvent::CheckFinished`, included in `is_busy()`), and also drain `if self.state.poll_background_events() { request_redraw(); }` before entering `ControlFlow::Wait`.

### [LOW-1] Non-blocking polish notes
1. **Update modal `×` button during `Verifying`/`Installing` (`ui_updater.rs:514-530`):** Backdrop click and `Escape` properly prevent dismissal during `Verifying`/`Installing`, but clicking the top-right `×` button still closes the modal during atomic install. Guard `modal:update_close` with the same `!matches!(Verifying | Installing)` check.
2. **Clip-level `TextStripData` preview fidelity (`ui_preview.rs:437-450`):** `render_preview_stage_overlay` renders `clip.text` with hardcoded `TEXT_PRIMARY`, `bold: true`, and `TextAlign::Center` (and only when a `MotionScene` is also active), ignoring the Text tab's color, alignment, bold/font, outline, shadow, and background box settings.

---

## Verdict

**FAIL** — Please fix **HIGH-1**, **HIGH-2**, **HIGH-3**, **MEDIUM-1**, and **MEDIUM-2** (and optionally LOW-1) on `feat/shrimply-ui-and-updater` with targeted regression tests and request Phase 6 Review 2 Round 2.


---

## Phase 6 Review 2 — Round 2 (`aa5439c`)

- **Reviewer:** Near (`t27`)
- **Date:** 2026-12-28
- **Diff inspected:** `git diff 46951d2..aa5439c` in `/media/spiderweb/DATA/AiVideoEditor-misa-phase6` (7 files in `crates/anakot-editor/src/**`)
- **File ownership (`c4ee07b..aa5439c`):** Strictly 12 owned files across `crates/anakot-ui/**` and `crates/anakot-editor/**`; zero edits to Light's crates or `main`; zero secrets.
- **Verification commands:**
  - `cargo test --workspace`: **120 / 120 passed** (+4 new Round 2 regression tests in `anakot-editor`, bringing `anakot-editor` to 19 tests), 0 failed.
  - `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**, exit 0.
  - Built `anakot-editor` binary at `aa5439c`: `--snapshot /tmp/near-p6-r2-mods.png --width 1440 --height 900 --demo-modifiers` succeeded (temp PNG deleted immediately) and headless `env -u DISPLAY -u WAYLAND_DISPLAY ./target/debug/anakot --tts-cli --status` exited `0` with `{"ok":true,"configured":true,"source":"secrets_file"}`.

### Finding Resolution Matrix

- **[HIGH-1] Scrolled-off Inspector click mask — RESOLVED:** `render_inspector` (`crates/anakot-editor/src/ui_inspector.rs:1083-1174`) masks `mouse_pressed`, `right_pressed`, `double_clicked`, and `wheel_delta` when the pointer is outside `scroll_view` (while preserving `mouse_down`/`mouse_pos` for off-pane drags and syncing `focused_field`/`keys_pressed` back for keyboard typing). Covered by `tests::phase6_review2_high1_scrolled_off_inspector_buttons_never_leak_clicks`.
- **[HIGH-2] Scrollable `+ Add Modifier` / `+ Add FX` popover & wheel consumption — RESOLVED:** Added `EditorState::add_modifier_scroll_y` (`state.rs:197`), wheel scroll handling + scrollbar thumb + `row_r.intersect(list_r)` clipped hit rects in `render_add_modifier_popover` (`ui_inspector.rs:219-460`), scroll reset on open/search/category/select, and `input.wheel_delta = [0.0, 0.0]` consumption in `renderer.rs:136`. Covered by `tests::phase6_review2_high2_add_modifier_popover_scrolls_to_bottom_visual_and_audio_items` (reaches bottom `scanlines_crt` and `loudness_normalize` cleanly without scrolling underlying Inspector).
- **[HIGH-3] Keyframed Transform & Modifier sliders upsert keyframes on drag — RESOLVED:** Added `upsert_keyframe_in_vec` and wired `apply_clip_float_prop` + `apply_modifier_float_param` (`ui_inspector.rs:3818-4000, 4154-4176, 4368-4427`) to update existing keyframes within `0.005s` or auto-insert sorted keyframes at `local_t` whenever a property/modifier parameter has a keyframe track (with clean Undo/Redo commit on release via `finalize_drag`). Covered by `tests::phase6_review2_high3_keyframed_transform_and_modifier_sliders_upsert_keyframes_on_drag` (2-keyframe `transform.opacity` & `ColorCorrection.exposure` animation + midpoint interpolation).
- **[MEDIUM-1] Deferred modifier stack actions without truncating `inspector_content_h` — RESOLVED:** Replaced early `return`s in `render_visual_modifier_stack` and `render_audio_clip_effect_tab` (`ui_inspector.rs:2431-2633, 2877-3066`) with `DeferredModAction` applied after the full card layout loop completes, preserving `inspector_content_h` and `inspector_scroll_y`. Covered by `tests::phase6_review2_medium1_medium2_and_low1_fixes`.
- **[MEDIUM-2] `startup_check_pending` + pre-`Wait` poll drain — RESOLVED:** Added `UpdaterUiState::startup_check_pending` (`ui_updater.rs:56, 84, 91, 241`, kept in `is_busy()` until `UpdateEvent::CheckFinished`) and pre-`Wait` `poll_background_events()` drain in `AnakotApp::about_to_wait` (`app.rs:387-393`). Covered by `tests::phase6_review2_medium1_medium2_and_low1_fixes`.
- **[LOW-1] Update modal `×` guard & standalone styled `TextStripData` preview — RESOLVED:** Gated `modal:update_close` (`×`) behind `!matches!(Verifying | Installing)` (`ui_updater.rs:416-431`), and updated `render_preview_stage_overlay` (`ui_preview.rs:356-632`) to render standalone and overlaid `TextStripData` clips with hex color (`parse_hex_rgba`), align, bold/monospace, line height, background box, shadow, outline, and keyframed opacity/position. Covered by `tests::phase6_review2_medium1_medium2_and_low1_fixes`.

### Verdict

**PASS** — `feat/shrimply-ui-and-updater` (`aa5439c`) is ready for L to merge into `native-rust` and proceed to the Final Gate!


---

# Phase 5 + Phase 6 Final Gate — `native-rust` (`375bf46`)

- **Reviewer:** Near (`t27`)
- **Date:** 2026-12-28
- **Workspace:** `/media/spiderweb/DATA/AiVideoEditor-native` (`native-rust` @ `375bf46`)
- **Verdict:** **PASS**

## Final Gate Verification Matrix

| Gate Check | Result | Evidence |
| --- | --- | --- |
| `cargo test --workspace` | **PASS** | **120 / 120 unit tests passed** across all 11 crates (`anakot-agents`: 8, `anakot-core`: 25, `anakot-editor`: 19, `anakot-export`: 5, `anakot-gpu`: 7, `anakot-media`: 6, `anakot-project`: 8, `anakot-slang-build`: 4, `anakot-tts`: 10, `anakot-ui`: 5, `anakot-updater`: 23), 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | 0 warnings, exit 0 |
| End-to-end merged snapshot (`--demo-modifiers`, 1440×900) | **PASS** | Rendered `/tmp/near-fg-mods.png` (434 KB) and inspected directly: razor-sharp HiDPI nearest-neighbor text, live GPU Slang modifiers active on stage, Shrimply contextual inspector & scrollbar clean; temp PNG deleted |
| End-to-end merged snapshot (`--demo-update-modal`, 1440×900) | **PASS** | Rendered `/tmp/near-fg-upd.png` (345 KB) and inspected directly: crisp Update Available modal (`v0.1.0 → v0.2.0`), header `Update v0.2.0` pill, zero overlap; temp PNG deleted |
| Headless `--tts-cli --status` (`DISPLAY` & `WAYLAND_DISPLAY` unset) | **PASS** | Exited `0` with `{"ok":true,"configured":true,"source":"secrets_file"}` |
| Packaging scripts (`bash -n scripts/package-linux.sh scripts/install-linux.sh`) | **PASS** | Exit 0 (valid bash syntax) |
| Repo hygiene & secret scan | **PASS** | Zero secrets/API keys matched in tracked files; zero tracked `dist/` or `target/` artifacts; clean working tree (`Cargo.lock` untracked only) |

## Verdict

**PASS** — Merged `native-rust` (`375bf46`) passes the Phase 5 + Phase 6 Final Gate and is cleared for Linux release build & packaging (`v0.1.0`).


---

# Phase 7A Review 1 — Misa (`feat/phase7-ux-overhaul` @ `dc7183b`)

- **Reviewer:** Near (`t27`)
- **Date:** 2026-12-28
- **Worktree:** `/media/spiderweb/DATA/AiVideoEditor-misa-phase6` (`feat/phase7-ux-overhaul` @ `dc7183b`, base `native-rust` @ `75b8aee`)
- **Plan Reference:** `/media/spiderweb/DATA/AiVideoEditor-native/PLAN.md` (Section 7.1 Task 7A-2)
- **Verdict:** **PASS** (0 Critical / 0 High / 0 Medium; 2 minor non-blocking informational notes)

## Verification Summary

| Check | Result | Evidence |
| --- | --- | --- |
| File ownership & hygiene | **PASS** | Strictly 9 owned files across `crates/anakot-ui/**` (`icons.rs`, `layout.rs`, `text.rs`, `theme.rs`) and `crates/anakot-editor/**` (`app.rs`, `main.rs`, `state.rs`, `ui_inspector.rs`, `ui_timeline.rs`); zero edits to Light's crates or `main`; zero secrets; clean working tree (`Cargo.lock` untracked only) |
| `cargo test --workspace` | **PASS** | **124 / 124 passed** across all 11 crates (`anakot-ui`: 6 [+1], `anakot-editor`: 22 [+3]), 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | 0 warnings, exit 0 |
| Visual snapshot audit (`--demo-modifiers` & `--demo-media-folders` at `1440×900`, `960×600`, plus `720×480` min-size stress check) | **PASS** | All 5 PNGs visually inspected at high resolution and deleted from `/tmp`: crisp Apple `SF Pro Display` UI typography + `JetBrainsMono Nerd Font` tabular timecodes, sharp vector Stopwatch icons, clean Media Bin folders & move controls, all 7 Tool Rail icons visible with zero clipping even at `960×600` and `720×480`, non-overlapping Track Headers (`[Name] [Vis] [Lock] [+]`), clean Timeline Action Bar (`Split S`, `Duplicate`, `Delete`, `Block`, `- 100% + Fit`), and draggable Horizontal Scrollbar |
| Headless `--tts-cli --status` | **PASS** | Exited `0` with `{"ok":true,"configured":true,"source":"secrets_file"}` |

## Functional & Edge-Case Audit

1. **Apple Font (`SF Pro Display`) & Monospace Fallback (`crates/anakot-ui/src/text.rs`):**
   - Verified `fc-list` exposes `SF Pro Display` from `~/.local/share/fonts/SF-Pro-Display-Regular.otf` and `JetBrainsMono Nerd Font`; `TextRenderer::new` resolves `UI_FONT_FALLBACK_CHAIN` (`SF Pro Display → SF Pro Text → SF Pro → Helvetica → SansSerif`) and `MONO_FONT_FALLBACK_CHAIN` (`JetBrainsMono Nerd Font → JetBrainsMono Nerd Font Mono → JetBrains Mono → Monospace`) case-insensitively. Covered by `text::tests::sf_pro_display_font_resolution_and_fallback_chain`.
2. **After Effects / Shrimply Stopwatch (`⏱`) + `< ◆ >` Keyframe System (`icons.rs`, `ui_inspector.rs`):**
   - Crisp vector `Icon::Stopwatch`, `Icon::ChevronLeft`, `Icon::ChevronRight`.
   - OFF → ON inserts initial keyframe at `local_t`, lights stopwatch crimson, and exposes `< ◆ >`; dragging sliders at any timestamp auto-keys smoothly.
   - ON → OFF (`disable_property_animation`) clears all keyframes on both Transform/Audio clip properties AND Visual/Audio modifier parameters while preserving the current evaluated value as the static base (undoable via `HistoryStack`).
   - `<` and `>` jump playhead to previous/next keyframe cleanly; `◆` toggles keyframe at playhead. Covered by `tests::phase7a_stopwatch_on_autokey_off_and_prev_next_navigation` and `tests::phase6_review2_high3_keyframed_transform_and_modifier_sliders_upsert_keyframes_on_drag`.
3. **Media Bin Folders (`state.rs`, `ui_inspector.rs`):**
   - `+ Folder` inline create (`Enter`/Add/`Esc`), collapsible folder list with item counts, inline rename & delete (deleting a non-empty folder safely moves contained items back to `All Media` root and resets active/renaming folder state), clickable `All Media / <Folder>` breadcrumb, inline move-to-folder pill picker per media item, and file imports landing directly in `active_media_folder_id`. Covered by `tests::phase7a_media_bin_folder_crud_navigation_and_move`.
4. **Timeline Overlap & Interaction Overhaul (`layout.rs`, `theme.rs`, `state.rs`, `ui_timeline.rs`, `app.rs`):**
   - `CollisionMode::Block` is default; `clamp_move_delta_non_overlapping` & `clamp_trim_target_non_overlapping` slide dragged/trimmed clips smoothly flush against adjacent clips (and cleanly handle cross-track landing with same-track fallback).
   - Adaptive Tool Rail fits all 7 tools with hover tooltips on `overlay` at `1440×900`, `960×600`, and `720×480`.
   - Non-overlapping Track Headers (`[Name] [Vis/Mute] [Lock] [+]`), synchronized vertical wheel scrolling over both headers and track lanes, visual + functional track Lock enforcement across drag/trim/cut/cross-track drops (plus `anakot-core` lock checks on split/delete/ripple).
   - Topmost/selected clip wins reverse-order hit-testing; left/right trim-edge hover highlights; safe corner transition handles gated on `clip_r.w >= 44.0`; `Cut (C)` laser line + scissors icon; Timeline Action Bar (`Split S`, `Duplicate`, `Delete`, `Zoom - / + / Fit`); draggable Horizontal Scrollbar (`ActiveDrag::TimelineHScroll`). Covered by `tests::phase7a_timeline_smooth_block_drag_trim_cut_lock_toolrail_and_scrollbar`.

## Non-Blocking Informational Notes (LOW)

1. **Video Clip `Source` tab Volume display (`crates/anakot-editor/src/ui_inspector.rs:3602`):** `render_clip_source_tab` passes static `clip.volume as f32` into the keyframeable `Volume` slider instead of `evaluate_clip_property_at(clip, "volume", local_t)` (Audio Clip `Effect` tab already evaluates keyframes properly). Easy 2-line polish in Wave B.
2. **Pre-existing AI Co-Editor panel vertical clip at minimum `720×480` window (`ui_chat.rs`, untouched in Phase 7A):** At `720×480`, the chat message list overflows above the AI panel header; can be tightened in Wave B when touching `ui_chat.rs`.

## Verdict

**PASS** — `feat/phase7-ux-overhaul` (`dc7183b`) is ready for L to merge into `native-rust` once Light's Wave A branch is reviewed!


---

# Phase 7A Review 2 — Light (`feat/phase7-raytrace-and-core` @ `8bcf9ef`)

- **Reviewer:** Near (`t27`)
- **Date:** 2026-12-28
- **Worktree:** `/media/spiderweb/DATA/AiVideoEditor-light-modifiers` (`feat/phase7-raytrace-and-core` @ `8bcf9ef`, base `native-rust` @ `75b8aee`)
- **Plan Reference:** `/media/spiderweb/DATA/AiVideoEditor-native/PLAN.md` (Section 7.1 Task 7A-1)
- **Verdict:** **FAIL** (1 HIGH, 2 MEDIUM, 1 LOW — all empirically reproduced via adversarial harness; MediaFolders, smooth `CollisionMode::Block`, 13-effect 48 kHz DSP + FFmpeg export, Slang raytracer/denoiser physics, and `Bgra8Unorm`/`Rgba8Unorm` rendering are otherwise very solid)

## Verification Summary

| Check | Result | Evidence |
| --- | --- | --- |
| File ownership & hygiene | **PASS** | Strictly Light's crates (`anakot-{core,gpu,export,project}`) + 2 approved 1-line `StripType::Scene3D` exhaustive match arms in `anakot-agents/src/{context_builder,skill}.rs`; zero edits to `anakot-ui`, `anakot-editor`, `PLAN.md`, or `REVIEW.md`; clean working tree; zero secrets |
| `cargo test --workspace` | **PASS** | **157 / 157 passed** across all 11 crates (`anakot-core`: 52 [+27], `anakot-export`: 11 [+6], `anakot-gpu`: 11 [+4], etc.), 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | 0 warnings, exit 0 |
| MediaFolder/MediaAsset CRUD & smooth `CollisionMode::Block` | **PASS** | Create/rename/delete/move, parent promotion on delete, legacy JSON defaults, orphan/cycle/NaN sanitization, flush single- and multi-clip smooth clamping verified |
| Adversarial edge-case harness (BVH, Audio DSP, Expressions) | **FAIL** | Reproduced 1 HIGH (cyclic/OOB `ObjBvh` GPU hang/OOB read) + 2 MEDIUM (low `sample_rate` biquad panic + `z1` rail-lock; unary `+` depth-limit bypass) |

---

## Findings (Ranked by Severity)

### [HIGH-1] Malformed / cyclic / out-of-bounds `ObjBvh` survives `Scene3DData::sanitize()` and can hang the GPU or read out of bounds in `raytracer.slang`
- **Files:**
  - `crates/anakot-core/src/scene3d.rs:489-504` (`Object3DKind::sanitize`)
  - `crates/anakot-gpu/shaders/raytracer.slang:304-354` (`hit_local_obj`)
- **Steps to repeat:**
  1. Deserialize a `Scene3DData` JSON containing an `obj_mesh` with 1 triangle and a crafted `bvh`:
     - Case A (cycle): `nodes: [{ boundsMin: [-10,-10,-10], boundsMax: [10,10,10], left: 0, right: 0, start: 0, count: 0 }]`, `triangleOrder: [0]`.
     - Case B (out-of-bounds leaf): `nodes: [{ ..., left: 0, right: 0, start: 99999, count: 50000 }]`, `triangleOrder: [999]`.
  2. Call `scene.sanitize()` and inspect `bvh`.
- **Expected result:** `Object3DKind::sanitize` validates full BVH structural invariants (acyclic strictly-descending child indices `left < nodes.len()`, `right < nodes.len()`, `left > idx`, `right > idx` for internal nodes; `start + count <= triangle_order.len()` for leaf nodes; all `triangle_order[i] < triangles.len()`; finite bounds with `min <= max`), rebuilding via `ObjBvh::build` if any check fails. Additionally, `raytracer.slang` bounds the BVH `while` loop iteration count and checks `order_idx < tri_count` before indexing `geom[order_offset + order_idx]`.
- **Actual result (empirically reproduced):**
  - `PROBE1_CYCLIC_BVH: survived_sanitize=true left=0 right=0 count=0`
  - `PROBE1_OOB_BVH: survived_sanitize=true start=99999 count=50000 order0=999`
  Because `raytracer.slang:304` runs an unbounded `while (sp > 0u)` where popping node `0` pushes `0, 0` back onto `stack[64]` (`sp` oscillates `63 <-> 64` forever), submitting the sanitized cyclic BVH hangs the Vulkan compute queue (GPU TDR). In Case B, `geom[order_offset + order_idx]` reads out of bounds and loops 50,000 times per ray.
- **Required fix:** Add `ObjBvh::is_valid(tri_count: usize) -> bool` checking acyclic tree structure, leaf ranges, and `triangle_order` bounds in `scene3d.rs` (triggering rebuild in `sanitize()` when invalid), and add a defensive iteration cap (e.g. `max_steps = 512u`) plus `order_idx < tri_count` guard in `raytracer.slang::hit_local_obj`. Add a regression test verifying cyclic & OOB BVHs are rebuilt cleanly by `Scene3DData::sanitize()`.

### [MEDIUM-1] Audio DSP biquads panic on low `sample_rate` and leave `BiquadState::z1` unsanitized on overflow
- **File:** `crates/anakot-core/src/audio_dsp.rs:82-92, 102-177, 580-590` (`BiquadState::process`, `biquad_*`, `apply_audio_modifier_effect`)
- **Steps to repeat:**
  1. Call `process_effect_stereo(&AudioModifierEffect::ParametricEq { low_db: 3.0, mid_db: 0.0, high_db: 0.0, mid_freq_hz: 1000.0 }, &mut buf, 24)`.
  2. Call `process_effect_stereo(&AudioModifierEffect::Filter { kind: AudioFilterKind::LowPass, cutoff_hz: 500.0, resonance: 1.0 }, &mut buf, 16)`.
  3. Feed `buf[0] = [f32::MAX, f32::MAX]` followed by `[0.5, 0.5]` into `Filter::LowPass` at 48 kHz and inspect `buf[64]`.
- **Expected result:** `apply_audio_modifier_effect` clamps `sample_rate` to a safe audio range (e.g. `8_000.0..=384_000.0`, matching `apply_reverb`/`apply_pitch_shift` and also preventing OOM in `apply_echo` on huge bogus rates) so `biquad_*` can never panic with `min > max`. `BiquadState::process` sanitizes both `z1` and `z2` so an overflow spike cannot permanently latch filter state.
- **Actual result (empirically reproduced):**
  - `ParametricEq` at `sr = 24` panicked: `min > max, or either was NaN. min = 20.0, max = 10.799999`.
  - `Filter` at `sr = 16` panicked: `min > max, or either was NaN. min = 10.0, max = 7.2`.
  - After a single `f32::MAX` input sample, `BiquadState::z1` became non-finite/huge and left `buf[64]` permanently rail-locked at `[1.0, 1.0]` instead of recovering.
- **Required fix:** Clamp `sr` in `apply_audio_modifier_effect` to `8_000.0..=384_000.0`, clamp `self.z1[ch]` / `self.z2[ch]` via `sanitize_sample` (and finite bound) in `BiquadState::process`, and add regression tests for low/huge `sample_rate` and `f32::MAX` recovery.

### [MEDIUM-2] `expressions.rs` unary `+` bypasses `MAX_EXPRESSION_DEPTH`
- **File:** `crates/anakot-core/src/expressions.rs:413-427` (`Parser::parse_unary`)
- **Steps to repeat:** Call `CompiledExpression::compile(&format!("{}1", "+".repeat(200)))` vs `CompiledExpression::compile(&format!("{}1", "-".repeat(70)))`.
- **Expected result:** Both exceed `MAX_EXPRESSION_DEPTH (64)` and return `Err(ExpressionError::DepthExceeded)` (or unary `+` does not recurse unboundedly).
- **Actual result (empirically reproduced):** `PROBE3_UNARY_DEPTH: minus70_err=true plus200_ok=true` — `Token::Plus` calls `self.parse_unary()` recursively without `self.enter()?` / `self.leave()`, allowing up to `MAX_EXPRESSION_TOKENS` (1024) recursive stack frames.
- **Required fix:** Guard `Token::Plus` with `self.enter()?` / `self.leave()` (consistent with `Token::Minus`) and add a regression test for repeated unary `+`.

### [LOW-1] Glass (`transmission > 0`) `Object3DKind::Box` skips back/exit face intersection (non-blocking)
- **File:** `crates/anakot-gpu/shaders/raytracer.slang:181-183` (`hit_local_box`)
- Unlike `hit_local_sphere` (which uses `t0 > 1.0e-4 ? t0 : t1` so rays traveling inside a glass sphere hit the exit face), `hit_local_box` returns `false` whenever `t_enter < 1.0e-4`, so rays refracting inside a transmissive box skip the exit face.

---

## Verdict

**FAIL** — Please fix **HIGH-1**, **MEDIUM-1**, and **MEDIUM-2** (and optionally LOW-1) on `feat/phase7-raytrace-and-core` with targeted regression tests and request Phase 7A Review 2 Round 2.
