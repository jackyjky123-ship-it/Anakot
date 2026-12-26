# Anakot — Code Review & Live Verification (`REVIEW.md`)

---

## Branch 1: `feat/providers-and-skill` (Light)

- **Worktree:** `/media/spiderweb/DATA/AiVideoEditor-light`
- **Commit:** `1193892` (`feat(agents): harden providers, overhaul editing skill, add future hooks`)
- **Reviewer:** Near
- **Verdict:** **FAIL** (2 Blockers, 4 Majors, 3 Minors)

### Test & Live Verification Runs

| Check | Result | Notes |
| :--- | :--- | :--- |
| `cargo test` (`src-tauri`) | PASS | 168 passed, 0 failed |
| `cargo clippy --all-targets` | PASS (with 1 pre-existing warning) | 0 warnings in Light's files; 1 pre-existing `clippy::large_enum_variant` in `src/project/watcher.rs:26` |
| `npx tsc --noEmit` | PASS | 0 errors |
| `npx vitest run src/types` | PASS | 2 files, 11 passed |
| `npx vitest run` (full suite) | FAIL (1/432) | `src/components/chat/__tests__/AiChatPane.test.tsx:220` expects removed `"gpt-5-codex"` option (Misa-owned file; flag for Task 4 merge) |
| Live `agy 1.6.4` (`--version`, `login --status`, `models`, `stream-json` single + tool call, `--model`) | PARTIAL | Models (`3.55s`) and `write_file` tool run work; `--version` took `0.458s` (close to 600ms timeout); `ask_question`/`sed_file`/error-tool edge cases noted below |
| Live `opencode v2.6.7` (`--version`, `auth list`, `models`, `run --format json --auto` single + tool call + `#high` variant) | **FAIL** | Multi-step tool run emits `"step_finish"` with `"reason":"tool-calls"` before final prose — parser prematurely completes the run (Blocker #1) |
| Live `claude 2.1.332` (`--version`, `auth status`, `--help`) | PASS | Verified `"fable"` is a real CLI alias; piped `claude auth status` completes in `0.38s` |
| Secrets / exposed API keys scan | PASS | Zero exposed keys, tokens, or credentials in diff |

### Positive Highlights
- `SKILL.md` (220 lines) is crisp, accurate against `project.json` and FFmpeg capabilities, and well-synced with `skill.rs`, `templates-and-export.md`, and `src/templates/agentGuide.ts`.
- `TemplateMeta` additive optional fields (`aspectRatios`, `previewThumbnail`) and `CONTEXT.md` sections (`## Available Templates`, `## Reference Video Blueprint`) are 100% backward-compatible with legacy manifests.
- `detect_providers` parallelization via `std::thread::scope` preserves stable `PROVIDER_ORDER` and catches thread panics safely via `unavailable_provider`.
- `claude` (`sonnet`/`opus`/`fable`/`haiku`) and `codex` (`gpt-5.3-codex`, `gpt-5.4`, etc.) static catalogs and `opencode` `#variant` flag forwarding work cleanly.

---

### Findings

#### 1. [Blocker] OpenCode multi-step tool runs prematurely emit `Completed` on `"reason": "tool-calls"`
- **File:** `src-tauri/src/agents/dispatcher.rs:247-263` (and `1453-1464`, `1518-1522`)
- **Steps to repeat:**
  1. Run OpenCode live with any prompt that edits a file:
     `opencode run --format json --auto "Create a file named test.txt containing hello world, then say DONE."`
  2. Feed the real NDJSON stream into `NdjsonParser`:
     - Line 1: `{"type":"step_start",...}`
     - Line 2: `{"type":"tool_use",...,"part":{"type":"tool","tool":"write","state":{"status":"completed","input":{"content":"hello world\n","path":"/tmp/near-live-tool/test.txt"},...}}}`
     - Line 3: `{"type":"step_finish",...,"part":{"type":"step-finish","reason":"tool-calls",...}}`
     - Line 4: `{"type":"step_start",...}`
     - Line 5: `{"type":"text",...,"part":{"type":"text","text":"DONE",...}}`
     - Line 6: `{"type":"step_finish",...,"part":{"type":"step-finish","reason":"stop",...}}`
- **Expected:** `step_finish` with `"reason": "tool-calls"` is an intermediate step boundary, NOT run completion. Only a terminal finish reason (or process exit) should emit `AgentChatEventKind::Completed`, and internal machine reasons (`"tool-calls"`, `"stop"`) must never be emitted as user-visible assistant message text.
- **Actual:** `NdjsonParser::handle_value` unconditionally matches `"step_finish"` and emits `AgentChatEventKind::Completed` with `text: Some("tool-calls")` right after step 1:
  - Because `AiChatPane.tsx:788-797` fills empty assistant content with `event.text` on `completed` and calls `finish()`, the assistant bubble becomes `"tool-calls"`, the Stop button disappears while OpenCode is still running, and step 2's `"DONE"` delta appends into `"tool-callsDONE"` (corrupting user-visible output).
  - `dispatcher.rs:1460` sets `saw_terminal = true` after step 1, so if OpenCode later exits non-zero in step 2 without emitting an NDJSON error event, the crash is silently swallowed (`dispatcher.rs:1519`).
  - Even on single-step edit-only turns, `reason: "stop"` leaks `"stop"` as `Completed.text`.

#### 2. [Blocker] `list_models_with_cache` caches failed / static-fallback results for 5 minutes, and `clear_model_cache()` is never called on sign-in
- **Files:** `src-tauri/src/agents/providers.rs:407-455`, `src-tauri/src/agents/mod.rs:98-137`
- **Steps to repeat:**
  1. Call `list_ai_models("agy", null, null)` (or `"opencode"`) when logged out, offline, when the probe times out / exits non-zero, or when a custom binary path does not yet exist.
  2. Sign in via `agent_provider_login` (or restore network / create the binary), then call `list_ai_models("agy", null, null)` again within 5 minutes.
- **Expected:** Only successful, non-empty live CLI catalog results should be cached in `MODEL_CACHE`. Fallback `static_models(id)` results must never be cached. Additionally, `agent_provider_login` should clear the cache (via `providers::clear_model_cache()`) when login completes so freshly authenticated accounts immediately load live models.
- **Actual:** `fetch_models` returns `Vec<AiModelInfo>` without distinguishing live vs static fallback, and `list_models_with_cache` unconditionally inserts the result into `MODEL_CACHE` for 300 seconds. Failed/unauthenticated probes poison the cache with stale static models (e.g. `gemini-3-pro` instead of real `agy 1.6.4` models) for 5 minutes. `clear_model_cache()` has zero callers anywhere in the codebase.

#### 3. [Major] Synchronous `#[tauri::command]` on `detect_ai_providers` and `list_ai_models` blocks the Tauri main UI thread for up to 20s
- **File:** `src-tauri/src/agents/mod.rs:72-92`
- **Steps to repeat:** Invoke `list_ai_models("agy", null, true)` (took `3.55s` live on this machine, bounded by `MODEL_LIST_TIMEOUT = 20_000ms`) or `detect_ai_providers(null)` (up to `~2.1s`) from the desktop frontend.
- **Expected:** Blocking CLI subprocess probes run off the main UI thread using `pub async fn` + `tokio::task::spawn_blocking` (matching `export_video`, `import_media`, `extract_reference_video`, and `tts_synthesize`).
- **Actual:** Both commands are synchronous `pub fn`. In Tauri v2, synchronous commands execute on the main event-loop thread, freezing the entire studio UI window for the full duration of the CLI probe (up to 20 seconds now that `MODEL_LIST_TIMEOUT` was raised from 5s to 20s).

#### 4. [Major] `run_probe` does not kill child process groups — hanging wrapper scripts/binaries deadlock `detect_providers` and `list_models` past their timeout
- **File:** `src-tauri/src/agents/providers.rs:629-665`
- **Steps to repeat:**
  1. Point a provider's custom binary path to a hanging wrapper script (`#!/bin/sh\nsleep 30`).
  2. Call `detect_providers` (600ms version timeout / 1500ms auth timeout) or `list_models`.
- **Expected:** After the timeout expires, the process and all spawned child processes are terminated immediately and `run_probe` returns `None` within ~timeout.
- **Actual:** `run_probe` does not call `pty_manager::configure_new_process_group(&mut cmd)` before spawning, and on timeout only calls `child.kill()`. Killing `/bin/sh` leaves the grandchild `sleep 30` alive holding the inherited `stdout`/`stderr` pipe write ends open, causing `stdout_thread.join()` and `stderr_thread.join()` to block for the entire 30s (or indefinitely), completely bypassing the timeout.

#### 5. [Major] `read_pipe` 64 KB cap truncates mid-line/mid-UTF-8 into bogus model IDs, and `parse_opencode_models` accepts non-model lines
- **File:** `src-tauri/src/agents/providers.rs:294-329, 684-701`
- **Steps to repeat:**
  1. Feed >64 KB of `opencode models` output to `read_pipe` where byte 65536 splits `"openrouter/anthropic/claude-sonnet-4-5\n"` → `"openrouter/anthr"`.
  2. Pass single-token noise (`"Loading..."`), a leading-slash path (`"/home/user/.config/opencode/config.json"`), or a trailing `#` (`"opencode/model#"`) to `parse_opencode_models`.
- **Expected:**
  - When `read_pipe` hits `MAX_PIPE_BYTES`, discard any incomplete trailing line after the last `\n` so a truncated line (or split UTF-8 codepoint) is never parsed as a valid model ID.
  - `parse_opencode_models` should require `provider/model[#variant]` with non-empty `provider` and `base_name`, reject/strip empty variant after `#`, and ignore single-token log/status lines without `/`.
  - `parse_agy_models` should also deduplicate IDs.
- **Actual:**
  - Truncated tail at 64 KB is emitted as a bogus selectable model ID (`"openrouter/anthr"`).
  - Lines without `/` fall into `.unwrap_or(("opencode", trimmed))`, turning `"Loading..."` into model `"Loading..."`.
  - Leading-slash paths like `"/tmp/err"` pass with `provider = ""`, producing hint `" via OpenCode"`.
  - `"opencode/model#"` keeps the invalid trailing `#` in `id`.

#### 6. [Major] `dispatcher.rs` stdout/stderr streaming decodes raw `read()` chunks via `from_utf8_lossy`, corrupting multi-byte UTF-8 across buffer boundaries
- **File:** `src-tauri/src/agents/dispatcher.rs:1469-1505`
- **Steps to repeat:** Stream NDJSON containing multi-byte UTF-8 text (e.g., Thai titles/captions, em-dashes `—`, emojis) where a multi-byte sequence straddles the 4096-byte `stdout` buffer boundary (or 1024-byte `stderr` boundary).
- **Expected:** Decode UTF-8 on complete newline-delimited byte frames (e.g., `BufReader::read_until(b'\n', &mut bytes)`) so multi-byte UTF-8 characters are never split mid-codepoint.
- **Actual:** `String::from_utf8_lossy(&buffer[..n])` replaces split boundary bytes with `U+FFFD` (``), silently corrupting streamed assistant text, file paths, or JSON keys.

#### 7. [Minor] `VERSION_PROBE_TIMEOUT` (600ms) is too tight for `agy --version` (~458ms warm)
- **File:** `src-tauri/src/agents/providers.rs:20`
- **Steps to repeat:** Run `time agy --version` on this host (`real 0m0.458s` warm). Under cold start or 4-way concurrent probing at app launch, `agy --version` can exceed 600ms.
- **Expected:** Give `VERSION_PROBE_TIMEOUT` sufficient headroom (e.g., 1500–2000ms) so `agy` does not intermittently report `version: None`.
- **Actual:** Hardcoded at `600ms`.

#### 8. [Minor] `NdjsonParser` minor `agy 1.6.4` tool/question edge cases
- **File:** `src-tauri/src/agents/dispatcher.rs:341-418, 857-861, 1020-1026`
- **Details:**
  - Line 342: `first_string_in(update, &["tool_name", "tool_name", "tool"])` duplicates `"tool_name"` and does not fall back to `tool_info.name`.
  - Lines 341–411: `if step_type.contains("tool")` returns before checking `if state == "error"`, so a tool step in error state skips the error branch.
  - Line 857: `parse_question_list` checks `multiSelect`/`multi_select` but not `is_multi_select` (used by `agy 1.6.4`'s `ask_question` tool).
  - Line 1020: `is_modifying_tool` omits `sed_file` (present in `agy 1.6.4` `init.tools`).

#### 9. [Minor] Cross-branch / sync hygiene notes
- **Existing test break (`AiChatPane.test.tsx:220`):** Updating Codex fallback models from `"gpt-5-codex"` to `"gpt-5.3-codex"` in `src/lib/aiModels.ts` causes `src/components/chat/__tests__/AiChatPane.test.tsx:220` to fail on this branch (`Value "gpt-5-codex" not found in options`). Misa owns `src/components/chat/__tests__/**`; verify her branch updates/replaces this test before Task 4 merge.
- **Rust `AGENT_GUIDE_TEMPLATE` drift:** `src-tauri/src/project/workspace.rs:42` (outside Light's `PLAN.md` file list) was not updated alongside `src/templates/agentGuide.ts`, so newly created projects via `create_project` still write the pre-overhaul `.ai-editor/AGENT_GUIDE.md`. Sync during Task 4 integration (or authorize Light to update it).
- **Out-of-list file edit (benign):** `src-tauri/src/models/project.rs` was edited by Light (not listed in `PLAN.md` Task 1, zero overlap with Misa) — strictly needed for `TemplateMeta` Rust/TS parity and verified 100% backward-compatible.
- **Stale `agy` static fallback IDs:** `providers.rs:215-225` and `src/lib/aiModels.ts:43-47` still list older `gemini-3-pro` / `gemini-3-flash` / `claude-sonnet-4-5` instead of current `agy 1.6.4` IDs (`gemini-4-neon-high`, `gemini-helium-high`, `claude-sonnet-5-5-high`, etc.).

---

### Round 2 Re-Verification (Light — Commit `d6fa454`)

- **Commit:** `d6fa454` (`fix(agents): resolve round 1 review findings`)
- **Verdict:** **PASS** (All 2 Blockers, 4 Majors, and Minors #7, #8, #9b, #9d verified fixed; 0 regressions)

#### Verification Runs (Round 2)
| Check | Result | Notes |
| :--- | :--- | :--- |
| `cargo test` (`src-tauri`) | PASS | 176 passed, 0 failed (+8 new regression tests) |
| `cargo clippy --all-targets` | PASS | 0 warnings in Light's files (1 pre-existing `ProjectWatchEvent` warning in `src/project/watcher.rs:26`) |
| `npx tsc --noEmit` | PASS | 0 errors |
| `npx vitest run src/types src/templates` | PASS | 3 files, 24 passed, 0 failed |

#### Finding-by-Finding Status
1. **[FIXED] Blocker #1 (`dispatcher.rs:166-176, 287-305, 374-420`):** `handle_step_finish` ignores non-terminal `step_finish` reasons (`tool-calls`, `tool_calls`, `continue`, etc.), maps error/cancelled reasons to `Error`, and `completed_event` + `is_machine_finish_reason` ensure `"tool-calls"`/`"stop"`/`"end_turn"` never leak into assistant text. Verified by `opencode_multistep_tool_run_does_not_complete_on_tool_calls_step_finish`.
2. **[FIXED] Blocker #2 (`providers.rs:437-498`, `mod.rs:138`):** `FetchedModels { models, live }` prevents failed/empty probes and static fallbacks from ever entering `MODEL_CACHE`, and `agent_provider_login` calls `providers::clear_model_cache()` on PTY exit. Verified by `model_cache_never_caches_static_or_failed_fetches`.
3. **[FIXED] Major #3 (`mod.rs:72-100`):** `detect_ai_providers` and `list_ai_models` are now `pub async fn` running inside `tokio::task::spawn_blocking`, keeping Tauri's main UI thread responsive.
4. **[FIXED] Major #4 (`providers.rs:669-717`):** `run_probe` isolates children via `pty_manager::configure_new_process_group` and calls `pty_manager::terminate_process_group(pid)` before joining pipe threads on both timeout and leader exit. Verified by `run_probe_kills_process_group_and_never_hangs_on_grandchildren`.
5. **[FIXED] Major #5 (`providers.rs:276-340, 746-778`):** `read_pipe` drops incomplete trailing lines on 64 KB truncation (preventing mid-line/mid-UTF-8 model ID corruption), `parse_opencode_models` strictly requires `provider/model[#variant]` with valid non-empty segments and deduplication, and `parse_agy_models` deduplicates IDs. Verified by `read_pipe_drops_incomplete_trailing_line_when_capped` and `model_parsers_reject_noise_and_deduplicate_ids`.
6. **[FIXED] Major #6 (`dispatcher.rs:1418-1461`):** Both `stdout` and `stderr` streaming now use `BufReader::read_until(b'\n', &mut frame)` with char-safe stderr capping (4096 chars). Verified by `dispatch_preserves_multibyte_utf8_across_stream_frames` and `dispatch_preserves_multibyte_utf8_in_stderr_error`.
7. **[FIXED] Minor #7 (`providers.rs:22`):** `VERSION_PROBE_TIMEOUT` raised to `2000ms`.
8. **[FIXED] Minor #8 (`dispatcher.rs:438-454, 921-926, 1155`):** `state == "error"` checked before tool branch, duplicate `"tool_name"` fixed with `tool_info.name` fallback, `is_multi_select`/`isMultiSelect` supported, and `sed_file` added to `is_modifying_tool`. Verified by `agy_step_update_handles_tool_errors_tool_info_names_questions_and_sed`.
9. **[FIXED] Minor #9b & #9d (`workspace.rs`, `providers.rs:218-243`, `aiModels.ts:44-63`, `contracts.test.ts`):** Rust `AGENT_GUIDE_TEMPLATE` synced with `src/templates/agentGuide.ts`, and `agy` static fallbacks refreshed to `agy 1.6.4` IDs (`gemini-4-neon-high`, `gemini-helium-high`, `claude-sonnet-5-5-high`, `claude-opus-5-5-high`). Only remaining merge note: Misa-owned `AiChatPane.test.tsx` (`gpt-5-codex`) to be aligned during Task 4 integration.

---

## Branch 2: `feat/modern-editor-ui` (Misa)

- **Worktree:** `/media/spiderweb/DATA/AiVideoEditor-misa`
- **Commit:** `0ca2fa3` (`feat(ui): rebuild modern AI video editor UI with Catppuccin crimson glass & modular AI chat`)
- **Reviewer:** Near
- **Verdict:** **FAIL** (2 Blockers, 4 Majors, 3 Minors)

### Test & Live Verification Runs

| Check | Result | Notes |
| :--- | :--- | :--- |
| `npx tsc --noEmit` | PASS | 0 errors |
| `npx vitest run` | PASS | 34 test files, 413 passed, 0 failed |
| `npm run build` | PASS | Clean Vite production bundle |
| Headless Chrome live load (`1280×800`, `vite preview`) | PASS | Full 4-zone shell (`left-assets-rail`, `preview-panel`, `right-studio-panel`, `timeline-panel`, `ai-chat-pane`, demo clips) rendered with 0 JS/React console errors |
| File ownership vs `PLAN.md` | PASS | All 44 changed files strictly within Misa's ownership (zero overlap with Light) |
| Secrets / exposed API keys scan | PASS | Zero exposed keys or credentials in diff |

### Positive Highlights
- **Theme & Glassmorphism (`src/index.css`):** Nails the approved Catppuccin Mocha palette (`#11111B` / `#181825` / `#1E1E2E`), Red/Dark Red crimson accents (`#E11D48` / `#F43F5E` / `#9F1239` / `#881337` / `#F38BA8`), JetBrainsMono Nerd Font stack, translucent glass panels/buttons with specular borders, and high text contrast.
- **Modular AI Chat decomposition:** Clean split of the 1,675-line `AiChatPane.tsx` into `ChatHeader`, `ChatMessageList`, `ChatActionCard`, `ChatComposer`, `ChatQuestionCard`, and `RightStudioPanel` (with `LiveTerminal` + `MotionCodeViewer` tucked cleanly under `Advanced`).
- **Keyboard shortcut isolation (`src/hooks/useKeyboardShortcuts.ts`):** `isEditableTarget` cleanly blocks global shortcuts while typing in inputs, textareas, selects, contenteditable elements, and `xterm.js` helper textarea, and respects `event.defaultPrevented` from tablists/menus/sliders.
- **Timeline & TopBar ergonomics:** Inline project rename (Enter commits, Escape cancels, empty rejected), Aspect Ratio switcher (`16:9` / `9:16` / `1:1` updates manifest `width`/`height`), `MediaBinTab` → `TrackRow` drag-and-drop (`MEDIA_DRAG_MIME`), continuous `TimeRuler` scrub, clip context menu, and clean Inspector retirement of `ProxyCacheTab` / `ViewToolTabs`.

---

### Findings

#### 1. [Blocker] `addTextPreset` pushes 3 of 4 Text Presets (`caption`, `lower_third`, `callout`) completely OFF-SCREEN in Preview and Export
- **Files:** `src/store/useEditorStore.ts:1158-1231` (combined with `src/engine/compositor.ts:866-872` and `src-tauri/src/export/filter_graph.rs:400-404`)
- **Steps to repeat:**
  1. Open Left Assets Rail → **Text** tab.
  2. Click **Add** on `Caption / Subtitle`, `Lower Third`, or `Callout`.
  3. Inspect the Preview stage at the playhead (or export MP4).
- **Expected:** All 4 text presets render visibly inside title-safe margins of the canvas.
- **Actual:** `layoutText` (`compositor.ts:866-872`) and FFmpeg `drawtext` (`filter_graph.rs:400-404`) already position `valign: "bottom"` at `frameHeight - totalHeight` and `valign: "top"` at `0`, and `transform.y` is applied on top of that. `addTextPreset` sets:
  - `caption`: `valign: "bottom"` + `transform.y: 360` → drawn at `y ≈ 1387px` (off-screen below 1080p canvas).
  - `lower_third`: `valign: "bottom"` + `transform.y: 340` → drawn at `y ≈ 1374px` (off-screen below 1080p canvas).
  - `callout`: `valign: "top"` + `transform.y: -300` → drawn at `y = -300px` (off-screen above canvas).
  Only `heading` (`valign: "middle"`, `y: 0`) is visible. Use negative safe-margin `y` (e.g. `-90`) with `valign: "bottom"` and positive safe-margin `y` (e.g. `+90`) with `valign: "top"` (or `valign: "middle"` with centered offsets).

#### 2. [Blocker] Guided Provider Sign-In (`handleSignIn`) spawns a hidden PTY and drops it — `agy login --no-browser` and interactive logins cannot be completed
- **File:** `src/components/chat/AiChatPane.tsx:314-337` (paired with `src-tauri/src/agents/mod.rs:98-137` & `providers.rs:171`)
- **Steps to repeat:**
  1. In the desktop Tauri app, select a logged-out provider such as **Antigravity (`agy`)** or **OpenCode (`opencode`)** and click **Sign In** in `ChatHeader`.
- **Expected:** Subscribe to `onAgentPtyOutput` / `onAgentPtyExit` for the login `sessionId`, present a guided sign-in dialog showing the CLI's OAuth URL / instructions and an input wired to `ptyWrite` (plus `ptyKill` on cancel), and re-run `runDetection` + `fetchModels` once `agent:pty-exit` fires.
- **Actual:** `handleSignIn` invokes `startProviderLogin({ sessionId, ... })`, ignores the returned PTY lifecycle completely, never subscribes to `onAgentPtyOutput` / `onAgentPtyExit`, never exposes any URL or auth-code input, and calls `runDetection` immediately before login has started. Because `agy` runs `agy login --no-browser`, no browser ever opens and the hidden PTY sits orphaned waiting forever for stdin input the user cannot see or submit.

#### 3. [Major] `VideoStage` preview drag & scale handles spam Undo history every mousemove, ignore locked clips/tracks, pin handles to monitor corners, and cannot switch clips by clicking
- **File:** `src/components/preview/VideoStage.tsx:1388-1565, 1819-1848` (and `src/store/useEditorStore.ts:2006-2038`)
- **Steps to repeat:**
  1. Drag a clip 50px or drag a corner scale handle on the Preview canvas, then press `Ctrl+Z`.
  2. Move a clip to `X: 300, Y: 200` or scale to `50%` and check where `scale-handle-{nw,ne,sw,se}` buttons appear.
  3. Lock the clip (or track) and drag/scale it on the Preview canvas.
  4. Overlap two active visual clips, select clip A, then click clip B on the Preview canvas.
- **Expected:**
  - Preview locally during drag/scale and commit a single Undo entry on `pointerup` (matching `ClipBlock`).
  - Guard `startDrag` and `startScaleHandle` against `isClipLocked(manifest, targetClip)`.
  - Position scale handles at the clip's transformed corners (and clean up scale listeners on `pointercancel` and unmount).
  - Direct click-to-select hit-tests active visual clips in top-to-bottom channel order so clicking another clip selects it.
- **Actual:**
  - `applyDragMove` and `startScaleHandle` call `updateClipTransform` on every `mousemove` / `pointermove`, pushing dozens of Undo snapshots per drag and wiping out `MAX_HISTORY`.
  - Neither `startDrag` nor `startScaleHandle` checks `isClipLocked`, and `startScaleHandle` registers duplicate `pointermove`/`mousemove` listeners with no `pointercancel` or unmount cleanup.
  - Scale handle buttons are hardcoded to `top-1.5 left-1.5` / `bottom-1.5 right-1.5` of the outer monitor frame rather than the clip's transformed bounds.
  - `startDrag` never switches selection if `selectedActiveClip` is already set, and picks `activeVisualClips[length - 1]` (array order, not channel order) when unselected.

#### 4. [Major] Fenced `cutcode-question` / `anakot-question` blocks in assistant text are not parsed into `ChatQuestionCard`
- **Files:** `src/components/chat/ChatMessageList.tsx:287-332`, `src/components/chat/AiChatPane.tsx:557-565`
- **Steps to repeat:**
  1. Stream an assistant reply containing a fenced ```` ```cutcode-question\n{"questions":[...]}\n``` ```` (or ```` ```anakot-question ````) JSON block as specified by `SKILL.md:210-220`, `skill.rs:211-219`, and `PLAN.md` Task 2 item 5.
- **Expected:** Hide the raw fenced JSON block from the message prose and render the parsed options via `ChatQuestionCard`.
- **Actual:** `ChatMessageList` only renders `ChatQuestionCard` when `entry.questions` arrives via a structured `kind: "question"` IPC event. Replies using the documented `cutcode-question` / `anakot-question` fenced block render raw JSON prose with no choice buttons.

#### 5. [Major] Collapsing Right Studio Panel (`rightOpen === false`) silently breaks cross-panel actions and destroys active chat/PTY state
- **Files:** `src/components/layout/AppShell.tsx:321-355`, `src/components/media/TemplatesTab.tsx:154-158`, `src/components/media/TextPresetsTab.tsx:62-67`
- **Steps to repeat:**
  1. Collapse the Right Studio Panel (or open at `< 1024px` viewport width where `rightOpen` defaults to `false`).
  2. Click **Ask AI** on a template in `TemplatesTab` or **Add** on a text preset in `TextPresetsTab`.
  3. Alternatively, start an AI chat run or live PTY session and toggle the Right Studio Panel closed and back open.
- **Expected:** Cross-panel triggers (`requestAiPrompt`, `requestOpenCodeFile`, `setRightPanelTab("inspector")` from TextPresetsTab) auto-open the Right Studio Panel; collapsing hides it without destroying active chat history / streaming state / PTY sessions.
- **Actual:** `AppShell` conditionally unmounts `<RightStudioPanel />` when `!rightOpen` and never reopens it on `pendingAiPrompt` / `pendingOpenCodeFile` / tab requests — leaving cross-panel buttons visibly unresponsive and wiping chat transcript / PTY state on collapse.

#### 6. [Major] `TemplatesTab` inserts onto locked Motion GFX tracks, writes `"var(--track-motion)"` into `project.json` `clip.color`, and skips manifest normalization
- **File:** `src/components/media/TemplatesTab.tsx:97-151`
- **Steps to repeat:**
  1. Lock the `Motion GFX` track, then click **Add** on any template in Left Rail → **Templates**.
  2. Inspect `manifest.clips` for the newly inserted clip.
- **Expected:** Respect `track.locked` (skip locked tracks / create an unlocked channel or notify the user), store a valid hex color (`#89B4FA`) in `clip.color` for `project.json` / Rust / FFmpeg compatibility, and normalize tracks/channels when creating a new motion track.
- **Actual:** Inserts directly onto a locked `motion_gfx` track, writes CSS var string `"var(--track-motion)"` into `clip.color`, and creates a fallback `track-motion` with duplicate `order: 0` and no `channel` without normalizing.

#### 7. [Minor] `TopBar` advertises unwired `Ctrl+N` / `Ctrl+O` / `Ctrl+S` menu shortcuts and has a `Shift+Z` label typo in Shortcuts popover
- **Files:** `src/components/layout/TopBar.tsx:44-45, 183-204`, `src/hooks/useKeyboardShortcuts.ts:63-95`
- **Steps to repeat:** Press `Ctrl+S` (or `Ctrl+N` / `Ctrl+O`) anywhere in the studio, or open the `?` Keyboard Shortcuts popover.
- **Expected:** Advertised File shortcuts work (or aren't falsely advertised); Redo is labeled `Ctrl+Shift+Z` (distinct from Zoom Fit `Shift+Z`).
- **Actual:** `useKeyboardShortcuts.ts` does not handle `Ctrl+N`/`Ctrl+O`/`Ctrl+S`, and `TopBar.tsx:44` labels Undo/Redo as `"Ctrl+Z / Shift+Z"`.

#### 8. [Minor] `AiChatPane` model refresh & `MediaBinTab` / `ClipBlock` polish edge cases
- **Files:** `src/components/chat/AiChatPane.tsx:274-295, 836-845`, `src/components/media/MediaBinTab.tsx:128-145`, `src/store/useEditorStore.ts:1022-1041, 1086-1102`, `src/components/timeline/ClipBlock.tsx:547-557`
- **Details:**
  - `onSaveCustomPaths` re-runs `runDetection(normalized)` but does not call `fetchModels(selectedProviderId)` for the new binary.
  - `fetchModels` has a `loadingModels` race when rapidly switching providers (an older slower request completing can clear the spinner for the newly selected provider).
  - `importMediaToBin` catches and returns `null` on failure, so `MediaBinTab.handleImportFiles` silently shows no error toast when a file fails to import.
  - `addBinAssetToTimeline` passes `trackKind: "channel"` even for `sound` assets instead of preferring a `voice` track.
  - `ClipBlock.tsx:547-557` pushes 2 separate Undo entries (`moveClip` + `moveClipToChannel`) when dragging a clip horizontally and vertically across tracks in one gesture.

#### 9. [Minor — Cross-branch Integration Notes for Task 4 Merge]
- **Wire `forceRefresh: true` to Light's `listAiModels`:** Light added `forceRefresh?: boolean` as the 3rd arg to `listAiModels`. Update `AiChatPane.tsx:836` (`onRefreshModels`) during merge so clicking Refresh models bypasses the 5-minute backend TTL cache.
- **Update `AiChatPane.test.tsx:228,239`:** Still asserts `"gpt-5-codex"`, which Light replaced with `"gpt-5.3-codex"` in `src/lib/aiModels.ts`.
- **Legacy fallback hex colors:** `TemplateLibraryDrawer.tsx:124` (`#38BDF8`) and `LiveTerminal.tsx:197-204` CSS-var fallbacks (`#38BDF8`, `#F59E0B`) still reference old hex defaults (non-blocking).

---

### Round 2 Re-Verification (Misa — Commit `65de06d`)

- **Commit:** `65de06d` (`fix(ui): resolve all Round 1 review findings (#1-#8)`)
- **Verdict:** **PASS** (All 2 Blockers, 4 Majors, and Minors #7–#8 verified fixed; 0 regressions)

#### Verification Runs (Round 2)
| Check | Result | Notes |
| :--- | :--- | :--- |
| `npx tsc --noEmit` | PASS | 0 errors |
| `npx vitest run` | PASS | 34 files, 417 passed, 0 failed (+4 comprehensive regression tests) |
| `npm run build` | PASS | Clean production build (`8.65s`) |

#### Finding-by-Finding Status
1. **[FIXED] Blocker #1 (`useEditorStore.ts:1183-1274`):** `addTextPreset` now uses title-safe coordinates matching `layoutText` (`compositor.ts`) and FFmpeg `drawtext` (`filter_graph.rs`): `heading` (`middle`, `x: 0, y: 0`), `caption` (`bottom`, `x: 0, y: -90`), `lower_third` (`bottom`, `x: 96, y: -110`), `callout` (`top`, `x: 0, y: 90`). Verified by `LeftAssetsRail.test.tsx` asserting `[0, frameHeight]` bounds via real `layoutText`.
2. **[FIXED] Blocker #2 (`ChatSignInModal.tsx`, `AiChatPane.tsx:386-548`):** Full interactive PTY sign-in modal implemented — subscribes to `onPtyOutput` and `onPtyExit` before `startProviderLogin`, strips ANSI, extracts clickable OAuth URLs, submits auth codes / Enter via `ptyWrite`, calls `ptyKill` + listener cleanup on cancel/unmount, and refreshes `runDetection` + `fetchModels` on `pty-exit`. Verified by `AiChatPane.test.tsx`.
3. **[FIXED] Major #3 (`VideoStage.tsx:931-2097`):** Local `previewTransform` + `renderManifest` overlays provide smooth drag/scale feedback and commit exactly ONE Undo entry on `pointerup`/`mouseup`; `isClipLocked` guards both drag and scale (and hides handles + shows `not-allowed` cursor); corner handles track transformed bounds (`selectedClipDisplayTransform`); duplicate pointer/mouse listeners fixed with `pointercancel` + unmount cleanup; `activeVisualClipsTopDown` + `hitTestVisualClip` hit-test in top-to-bottom channel order with inverse rotation/scale math. Verified by `PreviewPanel.test.tsx`.
4. **[FIXED] Major #4 (`ChatMessageList.tsx:67-169, 329-445`):** `parseFencedQuestions` extracts both `cutcode-question` and `anakot-question` JSON blocks, leaves incomplete streaming JSON intact until valid, strips parsed blocks from display prose (and `ChatActionCard` `sourceText`), and renders `ChatQuestionCard`. Verified by `AiChatPane.test.tsx`.
5. **[FIXED] Major #5 (`AppShell.tsx:192-200, 360-396`, `useEditorStore.ts:1008-1035`, `TextPresetsTab.tsx:65`):** `RightStudioPanel` stays mounted via CSS `hidden` when collapsed (preserving chat drafts, streaming runs, and PTY sessions) and auto-reopens via `rightPanelOpenNonce` on Ask AI, View Code, and Text preset insertion. Verified by `AppIntegration.test.tsx`.
6. **[FIXED] Major #6 (`TemplatesTab.tsx:96-165`):** Respects locked `motion_gfx` tracks by allocating a new unlocked normalized channel via `addChannelToManifest` + `normalizeManifest`, and writes valid hex `color: "#89B4FA"`. Verified by `LeftAssetsRail.test.tsx`.
7. **[FIXED] Minor #7 (`TopBar.tsx:44-45`, `useKeyboardShortcuts.ts:68-82`, `AppShell.tsx:285-290`):** Redo label fixed to `Ctrl+Shift+Z`, and `Ctrl+N`/`Ctrl+O`/`Ctrl+S` shortcuts wired end-to-end (tested in `AppIntegration.test.tsx`).
8. **[FIXED] Minor #8 (`AiChatPane.tsx`, `MediaBinTab.tsx`, `useEditorStore.ts`, `ClipBlock.tsx`, `LiveTerminal.tsx`):** Sequence counter (`modelFetchSeqRef`) eliminates provider-switch spinner race; `onSaveCustomPaths` triggers `fetchModels`; `MediaBinTab` surfaces `lastImportError` inline + via `onNotify`; `addBinAssetToTimeline` routes audio to unlocked `voice` track; `moveClipAndChannel` merges simultaneous horizontal+vertical track drag into 1 Undo entry; `LiveTerminal` fallbacks updated to JetBrainsMono Nerd Font + Catppuccin Mocha/Crimson hex.

*Task 4 merge checklist (cross-branch items only):* wire `forceRefresh: true` on `AiChatPane.tsx:988` (`onRefreshModels`) to Light's 3-arg `listAiModels`, and update `AiChatPane.test.tsx:256,267` from `"gpt-5-codex"` to `"gpt-5.3-codex"`.

---

## Final Main-Branch Verification (HEAD `08853e5`)

- **Branch / Workspace:** `main` (`/media/spiderweb/DATA/AiVideoEditor`)
- **HEAD Commit:** `08853e5` (`chore(integration): wire forceRefresh model cache, sync Codex test, clean clippy`)
- **Merged Commits:** `9027f98` (`feat/providers-and-skill`), `368d332` (`feat/modern-editor-ui`), `08853e5` (integration)
- **Reviewer:** Near
- **Verdict:** **PASS**

### Checks Performed on Merged `main`

| Check | Result | Details |
| :--- | :--- | :--- |
| Commit `08853e5` audit | PASS | `fetchModels(targetProvider, forceRefresh = false)` cleanly forwards `forceRefresh` to `listAiModels`; `forceRefresh = true` wired on Refresh Models (`AiChatPane.tsx:989`), Save Custom Paths (`AiChatPane.tsx:997`), and Post-Sign-In `onPtyExit` (`AiChatPane.tsx:499`); `AiChatPane.test.tsx:256,267` synced to `gpt-5.3-codex`; `watcher.rs:25` `#[allow(clippy::large_enum_variant)]` clears clippy cleanly |
| Targeted Vitest suite (`AiChatPane.test.tsx`, `contracts.test.ts`, `AppIntegration.test.tsx`) | PASS | 3 files, 29 passed, 0 failed (covers provider/model selection, interactive PTY sign-in, fenced question cards, Split at Playhead, Ripple Delete, J/K/L shuttle, Undo/Redo, Templates → Inspector, TTS modal, Export modal, collapsed RightStudioPanel persistence, Ctrl+S save) |
| Built preview live headless Chrome (`1280×800` & `1920×1080`) | PASS | 0 JS/React console errors; all 13 key studio zones (`studio-shell`, `top-bar`, `left-assets-rail`, `preview-panel`, `video-stage`, `transport-bar`, `right-studio-panel`, `ai-chat-pane`, `chat-header`, `chat-composer`, `timeline-panel`, `timeline-toolbar`, `status-bar`) and Catppuccin/Crimson glass theme classes (`studio-backdrop`, `glass-panel`, `glass-header`, `glass-cta`) verified present |
| Compiled desktop binary (`src-tauri/target/debug/anakot`) | PASS | Fresh ELF 64-bit x86-64 PIE executable (`264M`, built `Dec 26 11:34`) |

All Task 1–4 requirements and review fixes are verified end-to-end on `main` with zero regressions.

---

## Phase 2 Review — `feat/ai-tts-skill-ui` (Misa)

- **Worktree:** `/media/spiderweb/DATA/AiVideoEditor-misa`
- **Commit:** `d5aa7c2` (`feat(voice-ui): add Gemini TTS status badge, AI voiceover CTA, and privacy copy`)
- **Reviewer:** Near
- **Verdict:** **PASS** (0 Blockers, 0 Majors, 1 Minor copy nit)

### Verification Runs

| Check | Result | Details |
| :--- | :--- | :--- |
| File ownership vs `PLAN.md` Task 6 | PASS | Exactly 5 owned files (`VoiceTab.tsx`, `LeftAssetsRail.test.tsx`, `SpeechModal.tsx`, `ChatMessageList.tsx`, `AiChatPane.test.tsx`) |
| `npx tsc --noEmit` | PASS | 0 errors |
| `npx vitest run` (`LeftAssetsRail`, `AiChatPane`, `SpeechModal`) | PASS | 3 files, 29 passed, 0 failed |
| `npm run build` | PASS | Clean production bundle (`9.76s`) |
| Zero-leak API key audit | PASS | Neither raw nor masked key exposed in `VoiceTab` React state/DOM, `anakot:tts-key-updated` CustomEvent (empty detail), starter prompts, logs, or `project.json` |

### Functional & Security Audit
- **`VoiceTab.tsx`:** Strips `maskedKey` before storing state (`{ configured, source }`), guards async status checks with `requestSeqRef` + `mountedRef`, handles loading spinner / error alert + Retry button, refreshes live on `window` `focus` and `anakot:tts-key-updated` without flashing back to loading state, cleans up listeners on unmount, and wires "Ask AI to Generate Voiceover" to `requestAiPrompt(AI_VOICEOVER_STARTER_PROMPT)` (switching to AI Chat + reopening Right Studio Panel).
- **`SpeechModal.tsx`:** Clears `apiKeyInput` on save, dispatches empty-payload `anakot:tts-key-updated`, and displays `data-testid="tts-api-key-security-note"`.
- **`ChatMessageList.tsx`:** Adds `"Generate voiceover with Charon & sync captions"` to `STARTER_PROMPTS` with zero credential exposure.

### Minor Note (Non-Blocking)
- **[Minor] Copy accuracy (`src/components/media/VoiceTab.tsx:182`):** The subtext reads `"Your API key stays encrypted/local and is never exposed to AI prompts."` Since `~/.config/anakot/secrets.json` is stored locally with `0600` permissions rather than encrypted at rest, `"stays local and private"` is slightly more accurate (non-blocking).

---

## Phase 2 Review — `feat/ai-tts-skill-backend` (Light)

- **Worktree:** `/media/spiderweb/DATA/AiVideoEditor-light`
- **Commit:** `4427a76` (`feat(tts): add zero-leak --tts-cli subcommand, agent env/context, and voiceover skill`)
- **Reviewer:** Near
- **Verdict:** **FAIL** (0 Blockers, 1 Major security bypass, 1 Minor edge-case false positive)

### Verification Runs

| Check | Result | Details |
| :--- | :--- | :--- |
| File ownership vs `PLAN.md` Task 5 | PASS | Strictly 11 owned files modified (`main.rs`, `tts/cli.rs`, `tts/mod.rs`, `tts/gemini_client.rs`, `agents/dispatcher.rs`, `agents/context_builder.rs`, `agents/skill.rs`, `project/workspace.rs`, `SKILL.md`, `references/voiceover-tts.md`, `agentGuide.ts`) |
| `CARGO_TARGET_DIR=/tmp/anakot-light-target cargo test` | PASS | 199 passed, 0 failed |
| `CARGO_TARGET_DIR=/tmp/anakot-light-target cargo clippy --all-targets -- -D warnings` | PASS | 0 warnings |
| `npx tsc --noEmit && npx vitest run src/templates` | PASS | 0 TS errors; 1 file, 13/13 tests passed |
| Live CLI `--status` (real env + isolated `secrets_file`/`env`/`none`) | PASS | Valid single-line 3-field JSON (`ok`, `configured`, `source`), empty stderr, zero raw or masked key characters |
| Live CLI forbidden `--api-key` family (12 variants) | PASS | All rejected (exit 1), empty stderr, zero secret echo |
| Live CLI `--text-file` direct / symlink / hardlink / copy of active `secrets.json` | PASS | All blocked (exit 1), zero key leakage |
| Live CLI secret in `--text`, `--style`, or nonexistent `--text-file` path | PASS | All blocked / `[REDACTED]`, zero key leakage |
| Live CLI cached Khmer UTF-8 (with BOM + `។`/`៕`) `--text-file` synthesis | PASS | Exit 0, single-line JSON (`cached: true`, `durationSec: 1.5`, `waveformPeaks` len 200, `relativePath: ".cache/tts/<hash>.wav"`), zero network call, relative `--project-root .` resolves against CWD, `quota.json` clean |
| Live CLI env-redirection attack (`ANAKOT_CONFIG_DIR` / `XDG_CONFIG_HOME` + `--text-file ~/.config/anakot/secrets.json`) | **FAIL** | Bypassed `--text-file` secrets block AND `reject_secret_in_inputs` (see Finding #1) |
| Live CLI legitimate `--text "-kinda cool narration"` | **FAIL** | False-positive rejected as forbidden `-k` flag (see Finding #2) |

### Findings

#### 1. [Major] Env-override (`ANAKOT_CONFIG_DIR` / `XDG_CONFIG_HOME` / `CUTCODE_CONFIG_DIR`) bypasses `--text-file` secrets-file block and secret scrubbing
- **Files:** `src-tauri/src/tts/cli.rs:285-288`, `src-tauri/src/tts/gemini_client.rs:593-605, 648-671`
- **Steps to reproduce:**
  1. Ensure `$HOME/.config/anakot/secrets.json` exists with `{"gemini_api_key":"AIzaSyREAL_HOME_SECRET_EXFIL_555666777"}` (tested in an isolated temp `$HOME`).
  2. Run with an overridden config env var:
     ```bash
     ANAKOT_CONFIG_DIR=/tmp/empty_cfg /tmp/anakot-light-target/debug/anakot --tts-cli --project-root /tmp/proj --text-file "$HOME/.config/anakot/secrets.json"
     ```
     (Same result with `XDG_CONFIG_HOME=/tmp/empty_cfg`.)
- **Expected:** Rejected before reading/synthesizing with `"Security error: --text-file cannot read the anakot secrets file."` (and any key stored in the default `~/.config/anakot/secrets.json` is still rejected in `reject_secret_in_inputs` and scrubbed in `scrub_secrets`).
- **Actual:** Both `read_text_source` (`is_same_path_as_secrets_file`) and `all_configured_secrets()` only consult the env-overridden `secrets_file_path()`, completely ignoring the real `~/.config/anakot/secrets.json`. `--tts-cli` read the real secrets file as narration text and entered `tts_synthesize`, returning:
  `{"ok":false,"error":"Gemini API key not configured. Set GEMINI_API_KEY or save a key in Speech settings."}`
  If an attacker/prompt-injected agent supplies an attacker key via `GEMINI_API_KEY` or `ANAKOT_CONFIG_DIR`, `--tts-cli` will transmit the contents of `~/.config/anakot/secrets.json` to Gemini and synthesize the user's real API key into spoken audio.
- **Suggested fix:** Add a helper (e.g. `known_secrets_file_paths()`) returning the deduplicated union of the active `secrets_file_path()` PLUS the default OS config path (`dirs::config_dir()/anakot/secrets.json`) and home fallback (`dirs::home_dir()/.config/anakot/secrets.json`). Check all of them in `read_text_source` (`is_same_path_as_secrets_file` incl. canonicalize) AND load any keys present in them inside `all_configured_secrets()` for `reject_secret_in_inputs` and `scrub_secrets`.

#### 2. [Minor] `is_forbidden_key_flag` false-positive rejects legitimate `--text` / `--style` values starting with `-k` or `-K`
- **File:** `src-tauri/src/tts/cli.rs:150-163, 198`
- **Steps to reproduce:**
  ```bash
  /tmp/anakot-light-target/debug/anakot --tts-cli --project-root /tmp/proj --text "-kinda cool narration"
  ```
- **Expected:** Treated as the narration string `"-kinda cool narration"` (value of `--text`, not a CLI flag).
- **Actual:** Exits `1` with `{"ok":false,"error":"Security error: API keys must never be passed on the command line (--api-key, --key, and -k are rejected)..."}` because `args.iter().any(|arg| is_forbidden_key_flag(arg))` applies `(arg.starts_with("-k") || arg.starts_with("-K")) && !arg.starts_with("--")` to value arguments as well as flags.
- **Suggested fix:** Keep exact forbidden flag names (`--api-key`, `--apikey`, `--api_key`, `--gemini-api-key`, `--gemini_api_key`, `--key`, `-k`) in the global pre-scan (or detect them in flag position), and only apply the attached `-k<val>` / `-K<val>` heuristic to tokens in flag position (not the value consumed by `--text`, `--style`, `--project-root`, or `--text-file`).

### Verified Clean Areas
- `main.rs` early `--tts-cli` intercept cleanly exits without starting Tauri GUI.
- `tts/gemini_client.rs` sends key exclusively via `x-goog-api-key` header (not URL query string) and applies `scrub_secret` / `scrub_gemini_error` across network send/read errors, 429 rate limits, non-2xx API errors, and invalid response errors; `tts/mod.rs` also scrubs WAV/cache errors and writes only scrubbed errors to `quota.json`.
- `agents/dispatcher.rs` sets `ANAKOT_CLI_BIN` to `current_exe()` and strips `GEMINI_API_KEY` when `saved_api_key_configured()` is true (matching `PLAN.md` Invariant #4).
- `agents/context_builder.rs` uses `is_api_key_configured()` (boolean only — never raw or masked key) and writes `Configured: yes/no` + CLI usage recipes into `.ai-editor/CONTEXT.md`.
- `skills/cutcode-video-editor/SKILL.md`, `references/voiceover-tts.md`, `agents/skill.rs` (8 bundled files + preamble), `src/templates/agentGuide.ts`, and `src-tauri/src/project/workspace.rs` are accurate and fully synced.

### Round 2 Re-verification (`313b632`)
- **Commit:** `313b632` (`fix(tts-cli): close env-override secrets bypass and flag-value -k false positive`)
- **Diff scope:** Strictly 2 owned files (`src-tauri/src/tts/cli.rs`, `src-tauri/src/tts/gemini_client.rs`).
- **Verdict:** **PASS** (0 Blockers, 0 Majors, 0 Minors)

| Check | Result | Details |
| :--- | :--- | :--- |
| `CARGO_TARGET_DIR=/tmp/anakot-light-target cargo test` | PASS | 202 passed, 0 failed (+3 new regression tests) |
| `CARGO_TARGET_DIR=/tmp/anakot-light-target cargo clippy --all-targets -- -D warnings` | PASS | 0 warnings |
| Finding #1 (`ANAKOT_CONFIG_DIR`, `XDG_CONFIG_HOME`, and combined + attacker `GEMINI_API_KEY` overrides vs direct/symlink/hardlink/copy of `$HOME/.config/anakot/secrets.json`) | PASS | All 12 attack permutations rejected with `Security error` and zero secret leakage; missing-path errors containing the home secret under override are scrubbed to `[REDACTED]` via `known_secrets_file_paths()` + Unix `(dev, ino)` matching |
| Finding #2 (`--text "-kinda cool narration" --style "-kinetic"` + flag-position forbidden key flags) | PASS | Legitimate `-k`/`-K` flag values succeed cleanly from cache (`cached: true`, exit 0); forbidden key flags in flag position (including after `--text "-kinda"`) remain blocked with `Security error` and zero secret echo |
