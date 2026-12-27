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


---

## Phase 2 — Task 1: `feat/export-chat-backend` (Light)

- **Worktree:** `/media/spiderweb/DATA/AiVideoEditor-light-v2`
- **Commit:** `d396dc3e71d2234bb5ea782bbc732695e5b77609` (`feat(backend): fix export video/audio, add shared AI services, context, and learned skills`)
- **Reviewer:** Near
- **Date:** 2026-12-27
- **Verdict:** **FAIL** (2 High, 2 Medium, 2 Low)

### 1. File Ownership & `ProjectManifest` Schema Check
- **Ownership:** **PASS** — all 18 changed files (`18 files changed, 4398 insertions(+), 338 deletions(-)`) are strictly within Task 1's owned files in `PLAN.md`.
- **`ProjectManifest` schema:** **PASS** — `src-tauri/src/models/project.rs` is untouched; `src/types/project.ts` only appends additive types (`VIDEO_FORMATS`, `VideoFormat`, `VOICEOVER_MODES`, `VoiceoverMode`, `ProjectPreferences`, `SelectedObjectRef`).
- **IPC & skill counts:** **PASS** — 7 new Tauri commands registered in `lib.rs`, `agents/mod.rs`, `ipc.ts`, `tauriBridge.ts` (with non-Tauri fallbacks), and pinned in `contracts.test.ts` (28 commands / 6 events); `clear_agent_history` properly deferred; `SKILL_FILES` updated 8 → 9 with `references/learned-skills.md`; `SKILL.md` is 203 lines; `AGENT_GUIDE` in `workspace.rs` and `src/templates/agentGuide.ts` are byte-for-byte in sync; Tauri `capabilities/default.json` already grants `fs:allow-mkdir`, `fs:allow-write-file`, `fs:allow-remove`, and `fs:scope` (`**`).

### 2. Gate & Live Verification Runs

| Check | Result | Notes |
| :--- | :--- | :--- |
| `cargo test` (`src-tauri`) | PASS | 225 passed, 0 failed |
| `cargo clippy --all-targets -- -D warnings` | PASS | 0 warnings |
| `npx tsc --noEmit` | PASS | 0 errors |
| `npx vitest run` | PASS | 34 files, 434 tests passed |
| `npm run build` | PASS | Vite production build succeeded |
| Live FFmpeg: motion-only (legacy) + Color/Image/Motion (extended) | PASS | Legacy motion-only `RGB=(0, 254, 136)`; extended `t=0.2s` blue `RGB=(0, 0, 254)`, `t=0.7s` red image `RGB=(252, 0, 0)`, `t=1.5s` 50%-alpha green motion `RGB=(0, 126, 0)` (all non-black) |
| Live FFmpeg: true 0 dBFS overlapping audio limiter (3× `-0.6 dBFS` tones @ `volume=1.5`, ~+13 dB summed) | PASS | `alimiter=limit=0.95` held output peak to `-0.30 dBFS` (`<= 0.0 dBFS`) |
| Live FFmpeg: time-coded speed-effect audio alignment (2× speed on `[1..2]` of 3s clip; source `[0..1]=300Hz, [1..2]=400Hz, [2..3]=800Hz`) | PASS | Duration `3.000s`; `[0.2..0.8]s = 300.0 Hz`, `[1.1..1.4]s = 400.0 Hz`, `[1.6..1.9]s = 800.0 Hz`, `[2.2..2.8]s = 799.2 Hz` |
| Live FFmpeg: silent movie handling (legacy + extended + Meta) | PASS | Exports cleanly with `has_video=true`, `has_audio=false`, non-black frames `RGB=(252, 0, 0)` |
| Live FFmpeg: relative `overlay_dir` with active motion clip | **FAIL** | `validate_export_overlays` returns `Ok(())`, then FFmpeg fails with `No such file or directory` (Finding #1) |
| Live security: API key / secret scrubbing in history & `CONVERSATION.md` | **FAIL** | Raw `AIzaSy...` key persisted verbatim to `.ai-editor/chat_history.json` and `.ai-editor/CONVERSATION.md` (Finding #2) |
| Live security: `validate_overlay_dir_path` symlink & confinement checks | **FAIL** | Allows arbitrary absolute dirs outside `project_root` and bypasses symlink-parent escape when `project_root` is relative (Finding #3) |
| Live edge cases: learned skill slug collision & read-only disk side effects | **FAIL** | `slug: "INDEX"` writes `index.md` colliding with `INDEX.md` on case-insensitive FS; read-only calls create `.ai-editor/` dirs (Findings #4, #5) |

### 3. Findings (Most Serious First)

#### 1. [High] Relative `overlay_dir` passes `validate_export_overlays` but crashes FFmpeg export (`No such file or directory`)
- **Files:**
  - `src-tauri/src/export/ffmpeg.rs:785-799` (`build_ffmpeg_export_args`)
  - `src-tauri/src/export/ffmpeg.rs:1066-1074` (`prepare_request`)
  - `src-tauri/src/export/filter_graph.rs:2210-2226` (`build_extended_export_args`)
- **Steps to repeat:**
  1. Create a project at `<root>` with an active `Motion` clip and valid `frame_000000.png`..`frame_000009.png` in `<root>/.ai-editor/export_overlays/motion-test/`.
  2. Call `export_video_blocking` from a CWD other than `<root>` with `include_motion_overlays: true` and relative `overlay_dir: Some(".ai-editor/export_overlays/motion-test")`.
- **Expected:** Since `validate_export_overlays` / `workspace::validate_overlay_dir_path` explicitly supports relative `overlay_dir` resolved against `request.project_root` (returning `Ok(())`), `prepare_request`, `build_ffmpeg_export_args`, and `build_extended_export_args` must resolve `overlay_dir` against `request.project_root` (matching `resolve_clip_path`) before calling `detect_overlay_sequence` / `inspect_overlay_sequence` and passing `-i <dir>/<pattern>` to FFmpeg.
- **Actual:** `validate_export_overlays` returns `Ok(())`, and then `export_video_blocking` fails with:
  `Err(Ffmpeg("[image2] Could find no file with path '.ai-editor/export_overlays/motion-test/frame_%06d.png' ... Error opening input: No such file or directory"))`
  (because `run_export_inner` spawns `ffmpeg` without `.current_dir(project_root)` and neither export builder resolves relative `overlay_dir`). Similarly, `prepare_request` checks `inspect_overlay_sequence(Path::new(dir))` against CWD instead of `project_root`.
- **Severity:** High

#### 2. [High] Configured secrets / API keys leak unredacted into `.ai-editor/chat_history.json`, `.ai-editor/CONVERSATION.md`, and agent error events; `proposal_contains_secret` ignores `all_configured_secrets()`
- **Files:**
  - `src-tauri/src/project/workspace.rs:716-749` (`append_agent_history`)
  - `src-tauri/src/project/workspace.rs:902-921` (`contains_secret_pattern` / `proposal_contains_secret`)
  - `src-tauri/src/agents/context_builder.rs:220-336` (`build_conversation_markdown` / `write_conversation_file`)
  - `src-tauri/src/agents/dispatcher.rs:1578-1600` (nonzero exit `stderr` / `stdout_plain` error event)
- **Steps to repeat:**
  1. Call `workspace::append_agent_history` with an entry whose `content` or `error` includes a configured Gemini API key (e.g. `AIzaSyTEST_SECRET_KEY_LEAK_CHECK_9999`), then call `context_builder::write_conversation_file`.
  2. Inspect `.ai-editor/chat_history.json` and `.ai-editor/CONVERSATION.md`.
  3. Stage a `LearnedSkillProposal` whose `tags`/`category`/`slug` or body contains a configured secret from `tts::gemini_client::all_configured_secrets()` that does not start with `AIzaSy`.
- **Expected:** Per `PLAN.md` Task 1B ("project-scoped files under `.ai-editor/` ... no secrets") and the studio's zero-leak invariant, configured secrets (`tts::gemini_client::all_configured_secrets()`) and `AIzaSy...` key patterns must be scrubbed via `scrub_secrets` before writing `.ai-editor/chat_history.json`, `.ai-editor/CONVERSATION.md`, or emitting agent stderr/stdout error text; `proposal_contains_secret` should check `all_configured_secrets()` across all string fields (including `id`, `slug`, `category`, `tags`), not only hardcoded `"AIzaSy"`.
- **Actual:** Verified live: `AIzaSyTEST_SECRET_KEY_LEAK_CHECK_9999` is written verbatim in plaintext into both `.ai-editor/chat_history.json` and `.ai-editor/CONVERSATION.md` (which child agents are explicitly instructed to read on every run), and `dispatcher.rs` emits raw `stderr`/`stdout_plain` without scrubbing configured secrets.
- **Severity:** High

#### 3. [Medium] `validate_overlay_dir_path` allows arbitrary absolute directories outside `project_root` and bypasses symlink-parent escape checks when `project_root` is relative
- **Files:** `src-tauri/src/project/workspace.rs:768-824` (`validate_overlay_dir_path`)
- **Steps to repeat:**
  1. Create a symlink `<proj>/escape_link -> /tmp/outside` containing a real subdirectory `/tmp/outside/real_subdir`.
  2. Call `workspace::validate_overlay_dir_path(Path::new("."), "<proj>/escape_link/real_subdir")`.
  3. Call `workspace::validate_overlay_dir_path(<proj>, "/tmp/outside")`.
- **Expected:** `validate_overlay_dir_path` should canonicalize `project_root` before containment checks, walk path components for symlinks on absolute paths (not only `symlink_metadata(&resolved)` on the leaf), and reject absolute paths that escape `project_root` (or require overlays to stay under `project_root`, matching `cleanup_export_overlay_dir`).
- **Actual:** Verified live:
  - `validate_overlay_dir_path(Path::new("."), "<proj>/escape_link/real_subdir")` returns `Ok(...)` because `resolved.starts_with(project_root)` compares an absolute path to `"."` (false) and `symlink_metadata` only inspects the leaf `real_subdir`.
  - `validate_overlay_dir_path(<proj>, "/tmp/outside")` returns `Ok("/tmp/outside")`, permitting export to read numbered PNGs from arbitrary directories outside the project.
- **Severity:** Medium

#### 4. [Medium] `resolve_learned_skill_proposal` permits reserved slug `"index"` (collides with `INDEX.md` on case-insensitive filesystems) and ignores existing `templates/<slug>.*` files during collision checks
- **Files:** `src-tauri/src/project/workspace.rs:1089-1127` (`resolve_learned_skill_proposal`)
- **Steps to repeat:**
  1. Stage a pending proposal with `"slug": "INDEX"` (or `"title": "Index"`), then call `workspace::resolve_learned_skill_proposal(root, "p-idx", true)`.
  2. Alternatively, place an existing `.ai-editor/skills/learned/templates/foo.ts` without `foo.md` and promote a proposal with `slug: "foo"` and `motion_module_source`.
- **Expected:** Reserved names (`index`, `registry`, `pending`, `templates`) should not be assigned as active skill slugs (preventing `skills/learned/index.md` from being overwritten by `skills/learned/INDEX.md` on macOS/Windows case-insensitive filesystems), and the uniqueness loop should also verify `skills/learned/templates/{slug}.template.json` and `skills/learned/templates/{slug}.ts` do not already exist.
- **Actual:** Verified live: `slug: "INDEX"` promotes to `slug = "index"` (`.ai-editor/skills/learned/index.md`), and the loop only checks `!candidate_md.exists() && !taken_in_registry`, allowing pre-existing template files in `templates/` to be overwritten.
- **Severity:** Medium

#### 5. [Low] Read-only workspace commands create `.ai-editor/` subdirectories on disk
- **Files:** `src-tauri/src/project/workspace.rs:660-715` (`resolve_ai_editor_path`), called by `read_agent_history`, `read_project_preferences`, `read_active_learned_skills`, `list_learned_skill_proposals`
- **Steps to repeat:**
  1. Create an empty temp directory `clean_dir`.
  2. Call `workspace::read_agent_history(clean_dir)` and `workspace::list_learned_skill_proposals(clean_dir)`.
- **Expected:** Read-only queries return empty/default values without mutating the filesystem when `.ai-editor/` or `.ai-editor/skills/learned/` does not exist.
- **Actual:** Verified live: both `.ai-editor/` and `.ai-editor/skills/learned/` are created on disk during read-only calls because `resolve_ai_editor_path` unconditionally invokes `ensure_ai_editor_dir` and `fs::create_dir_all(parent)`.
- **Severity:** Low

#### 6. [Low] Missing backend cap of 4 attached images per prompt, and live limiter unit test does not exceed 0 dBFS
- **Files:**
  - `src-tauri/src/agents/context_builder.rs:480-501` (`write_attached_images`), `src-tauri/src/agents/skill.rs:204-224` (`build_agent_prompt_for_request`)
  - `src-tauri/src/export/ffmpeg.rs:3755-3815` (`live_ffmpeg_motion_only_non_black_unclipped_audio_and_speed_alignment`)
- **Steps to repeat:**
  1. Pass 10 `ChatImageAttachment` entries in `AgentPromptRequest.images` to `build_context_markdown` / `build_agent_prompt_for_request` — all 10 are emitted instead of capping at `CHAT_IMAGE_MAX_COUNT` (4).
  2. In `ffmpeg.rs:3755`, FFmpeg's `sine` filter defaults to amplitude `0.125` (`-18 dBFS`), so two summed sines peak around `-12 dBFS` and never actually drive `alimiter=limit=0.95` into gain reduction.
- **Expected:** Cap `request.images` to 4 in Rust prompt/context builders for defense-in-depth, and amplify the unit test's sine inputs (e.g. `volume=7.5` or `volume=8.0` on two tracks) so the regression test genuinely verifies `alimiter` prevents >0 dBFS clipping (note: Near verified the production limiter independently at +13 dB summed -> `-0.30 dBFS`, so the production filter itself works).
- **Severity:** Low

### 4. Verified Clean Areas
- Terminal event guarantee in `agents/dispatcher.rs`: mutex-gated `terminal_emitted` flag ensures strictly one terminal event (`Completed` | `Error` | `Stopped`), drops late deltas/duplicates, captures `stderr` and non-JSON `stdout` on nonzero exit, emits `Completed` on empty exit-0 stdout, and cleans up `RunRegistry`.
- `save_chat_attachment` validates extension, magic bytes (PNG/JPEG/GIF/WEBP), base64 pre-decode size cap (14 MiB), decoded cap (10 MiB), strips directory components from `fileName`, and writes atomically under `.ai-editor/attachments/`.
- Corrupt JSON recovery works cleanly across `read_agent_history`, `read_project_preferences`, `read_active_learned_skills`, and `list_learned_skill_proposals` (plus symlink/size-cap filtering in `pending/`).
- `ensure_project_skill_files` strictly refreshes `.ai-editor/skills/cutcode-video-editor/` and never touches `.ai-editor/skills/learned/`.
- Core FFmpeg export fixes (master 48 kHz stereo `alimiter`, speed-effect `atempo` ordering & unconsumed 1x window preservation, cached `has_audio` probing including `Meta`, legacy `Image` routing to extended pipeline, non-empty motion overlay check) all verified live.

### Round 2 Re-verification (`8bb49e2`)
- **Commit:** `8bb49e2d5c4183453558fd66c2d695e62c7c1628` (`d396dc3..8bb49e2`)
- **Diff scope:** 7 owned Rust files (`context_builder.rs`, `dispatcher.rs`, `skill.rs`, `ffmpeg.rs`, `filter_graph.rs`, `models/agent.rs`, `workspace.rs`). Overall branch (`main...HEAD`) remains strictly within Task 1's 18 owned files; `ProjectManifest` schema unchanged.
- **Verdict:** **PASS** (0 High, 0 Medium, 0 Low)

| Check | Result | Details |
| :--- | :--- | :--- |
| `cargo test` (`src-tauri`) | PASS | 234 passed, 0 failed (+9 new regression tests covering all 6 Round 1 findings) |
| `cargo clippy --all-targets -- -D warnings` | PASS | 0 warnings |
| `npx tsc --noEmit` | PASS | 0 errors |
| `npx vitest run` | PASS | 34 files, 434 tests passed |
| `npm run build` | PASS | Vite production build succeeded |
| Finding #1 [High] — Relative `overlay_dir` resolution | **PASS** | `resolve_overlay_dir` wired into `prepare_request`, `build_ffmpeg_export_args`, and `build_extended_export_args`. Live check from a different CWD exported non-black `RGB=(0, 254, 136)` (plus new unit test covering both legacy and extended pipelines) |
| Finding #2 [High] — Secret scrubbing (`chat_history.json`, `CONVERSATION.md`, `dispatcher`, proposals) | **PASS** | `scrub_sensitive_text` scrubs both `all_configured_secrets()` and `AIzaSy...` tokens across `append_agent_history`, `build_conversation_markdown`, and `dispatcher.rs` error events (pre-truncation); `proposal_contains_secret_with` checks all fields against both `AIzaSy` and `all_configured_secrets()`. Live check verified zero raw key leakage and `[REDACTED]` replacement |
| Finding #3 [Medium] — `validate_overlay_dir_path` confinement & symlink walk | **PASS** | Canonicalizes `project_root`, strips prefix strictly inside `project_root`, walks every component with `ensure_no_symlink_components`, and rejects outside paths / `project_root` itself. Live check confirmed all outside, symlink-parent, and relative-`project_root` escape vectors return `Err(PathTraversal)` |
| Finding #4 [Medium] — Reserved slugs & `templates/<slug>.*` collision checks | **PASS** | Reserves `index`, `registry`, `pending`, `templates` (rewritten to `<slug>-skill`) and checks `skills/learned/{slug}.md`, `templates/{slug}.template.json`, `templates/{slug}.ts`, and case-insensitive registry collisions. Live check verified `"INDEX"` → `"index-skill"` and pre-existing `templates/preexist.ts` preserved while promoting to `"preexist-2"` |
| Finding #5 [Low] — Non-mutating read-only workspace helpers | **PASS** | `resolve_existing_ai_editor_path` avoids `create_dir_all` for `read_agent_history`, `read_project_preferences`, `read_active_learned_skills`, `list_learned_skill_proposals`, and `cleanup_export_overlay_dir`. Live check confirmed clean dir has no `.ai-editor/` created |
| Finding #6 [Low] — 4-image backend cap & hot limiter test | **PASS** | `CHAT_IMAGE_MAX_COUNT = 4` enforced via `.take(4)` in `context_builder.rs` and `skill.rs` (verified live with 6 images → capped at 4); `live_ffmpeg_motion_only_non_black_unclipped_audio_and_speed_alignment` now drives both overlapping tones at `volume = 8.0` (>+6 dBFS summed) and asserts peak in `-2.0..=0.0 dBFS` |


---

## Phase 2 — Task 2: `feat/chat-ux-select-ui` (Misa)

- **Worktree:** `/media/spiderweb/DATA/AiVideoEditor-misa-v2`
- **Commit:** `840407fb29d1eb44a3a634b259ecc129761ada90` (`feat(frontend): export overlay wiring, chat UX, select object, onboarding, and learned skill card`)
- **Reviewer:** Near
- **Date:** 2026-12-27
- **Verdict:** **FAIL** (2 High, 2 Medium, 1 Low)

### 1. File Ownership & Design Token Check
- **Ownership:** **PASS** — all 23 changed files (`23 files changed, 4554 insertions(+), 461 deletions(-)`) are strictly within Misa's approved Task 2 frontend scope; zero edits to `src-tauri/`, `src/types/*`, `src/lib/tauriBridge.ts`, or `skills/*`.
- **Design tokens:** **PASS** — zero hardcoded hex/rgb/rgba/hsl colors introduced in production files (also cleaned up pre-existing hardcoded `rgba(...)`/`#FFFFFF` values in touched chat components).
- **Baseline test fix (2H):** **PASS** — `AiChatPane.test.tsx` passes cleanly along with all new Task 2 tests.

### 2. Gate & Live Verification Runs

| Check | Result | Notes |
| :--- | :--- | :--- |
| `npx tsc --noEmit` | PASS | 0 errors |
| `npx vitest run` | PASS | 36 files, 449 tests passed |
| `npm run build` | PASS | Vite production build succeeded (`6.64s`) |
| Live headless Chrome (`vite preview` @ `1440×900`) | PARTIAL | 0 console errors, 0 page errors; `Select Object` button → `aria-pressed="true"`, crosshair cursor, marquee box rendered, selected demo clip → composer chip `"Object: Studio Wide · clip-demo-broll-1 (movie)"`; Export modal opened cleanly (`"Export MP4 Video"`). **Reproduced right-click marquee bug (`marqueeOnRightClick: true`, Finding #3).** |

### 3. Findings (Most Serious First)

#### 1. [High] `drawMotionFrame` ignores `channel`-track motion strips (`stripType: "motion"`) and motion strips inside `metaClips`, exporting blank/black PNG overlays for them
- **Files:**
  - `src/components/preview/VideoStage.tsx:470` (`drawMotionFrame`)
  - `src/components/preview/ExportModal.tsx:142-149, 319` (`collectVisibleMotionClips`, `generateMotionOverlayFrames`)
- **Steps to repeat:**
  1. Create a manifest containing a visible motion strip on an extended `channel` track (`kind: "channel"`, `stripType: "motion"`, `motionModule: "motion/title-reveal.ts"`) — explicitly documented in `SKILL.md` and supported by the Rust exporter — or a `motion` strip nested inside a visible `meta` strip (`stripType: "meta"`, `metaClips: [...]`).
  2. Export via `ExportModal` with `includeMotionOverlays: true`.
- **Expected:** `drawMotionFrame` should render every active visible motion strip matching `stripTypeOf(clip) === "motion" || clip.kind === "motion_gfx"` (including flattened visible `metaClips` motion children, sorted bottom-to-top by channel) so rendered overlay PNGs match `collectVisibleMotionClips` in `ExportModal.tsx` and `manifest_has_active_motion` in Rust `ffmpeg.rs`.
- **Actual:** `ExportModal.tsx`'s `collectVisibleMotionClips` detects the `channel`/`meta` motion clip and runs `generateMotionOverlayFrames`, but `VideoStage.tsx:470` filters strictly `activeClips.filter((clip) => clip.kind === "motion_gfx")`. Every frame is drawn as a completely blank transparent PNG, `generateMotionOverlayFrames` reports success (`frames.length > 0`), and FFmpeg exports a black/missing-motion video for those clips.
- **Severity:** High

#### 2. [High] Switching projects while an AI run or async chat request is in flight leaks Project A's events, history writes, image uploads, and skill proposals into Project B
- **Files:**
  - `src/components/chat/AiChatPane.tsx:973-1081` (project-change `useEffect`, `persistAssistantTurn`, `refreshLearnedSkillProposals`)
  - `src/components/chat/AiChatPane.tsx:766-843` (`handleAddImageFiles`)
  - `src/components/chat/AiChatPane.tsx:1360-1505` (`dispatchPrompt`)
- **Steps to repeat:**
  1. Open Project A (`/tmp/proj-a`) and start an AI run (`run-A`).
  2. Before `run-A` finishes, open/switch to Project B (`/tmp/proj-b`).
  3. Let `run-A` emit `delta` / `completed` / `error` (or let an in-flight `listLearnedSkillProposals("/tmp/proj-a")` or `saveChatAttachment("/tmp/proj-a", ...)` resolve after the switch).
- **Expected:** Each run and async call must bind its originating `projectRoot` (e.g. store `projectRoot` on `runMetaRef`):
  - `persistAssistantTurn` must persist to the run's originating `projectRoot`, never to `effectiveProjectRootRef.current` if the user switched projects.
  - Project switch must detach prior runs from the active UI (`activeRunId`/`sending`/`stopping`/`imagePreviewUrls`), and `handleChatEvent` must not render Project A's events into Project B's `entries`.
  - `refreshLearnedSkillProposals` and `handleAddImageFiles` must check `effectiveProjectRootRef.current.trim() === root` after awaiting before mutating Project B's UI state.
- **Actual:**
  - Project change (`AiChatPane.tsx:973-982`) leaves `allowedRunIdsRef`, `activeRunIdRef`, `activeRunId`, `sending`, `stopping`, and `imagePreviewUrls` intact.
  - When `run-A` emits events after switching to Project B, `handleChatEvent` appends Project A's assistant row to Project B's transcript and `persistAssistantTurn` writes Project A's assistant turn into **Project B's** `.ai-editor/chat_history.json` (via `effectiveProjectRootRef.current`).
  - Stale `listLearnedSkillProposals` and `saveChatAttachment` promises can populate Project B's `skillProposals` / `attachedImages` after switching.
- **Severity:** High

#### 3. [Medium] `VideoStage` Select Object marquee triggers on right-click/middle-click (`event.button !== 0`) and does not release pointer capture on Escape cancel
- **Files:** `src/components/preview/VideoStage.tsx:1769-1774, 1886-1896, 2072-2100`
- **Steps to repeat:**
  1. Activate the Select Object tool (`O` or toolbar button) in the running app.
  2. Right-click (`button: 2`) and drag on `[data-testid="preview-canvas"]` (verified live in headless Chrome: `marqueeOnRightClick: true`).
  3. Or press `Escape` while still holding the left mouse button down during a marquee drag.
- **Expected:** Ignore non-primary buttons (`event.button !== 0`) in `handlePointerDown` and `handleMouseDown` when `isBoxSelectMode` is active, and call `canvas.releasePointerCapture(pointerId)` inside `cancelMarquee` when canceling a captured pointer drag.
- **Actual:** Right-clicking starts and renders `preview-marquee-box`; `cancelMarquee` leaves pointer capture active until pointer release.
- **Severity:** Medium

#### 4. [Medium] `dispatchPrompt` can double-submit while `await loadProjectPreferences` is pending; `OnboardingPreferencesModal` lacks `role="radiogroup"` and initial focus placement
- **Files:**
  - `src/components/chat/AiChatPane.tsx:1318-1384` (`dispatchPrompt`)
  - `src/components/chat/OnboardingPreferencesModal.tsx:145-268`
- **Steps to repeat:**
  1. On a real project whose preferences have not finished loading (`projectPreferencesLoaded === false`), click Send / press Enter twice rapidly before `await loadProjectPreferences(...)` resolves.
  2. Open `OnboardingPreferencesModal` and navigate via keyboard (`Tab`).
- **Expected:** Guard `dispatchPrompt` with a synchronous ref lock (`dispatchingRef`) before the first `await` (released in `finally` or before early returns) so concurrent sends cannot duplicate turns; add `role="radiogroup"` + `aria-labelledby` to the two radio button groups and move focus into the dialog when opened.
- **Actual:** `isRunning` does not flip `true` until after `await loadProjectPreferences(...)`, permitting concurrent `dispatchPrompt` invocations; the radio buttons lack a `role="radiogroup"` container and focus stays outside the modal when it opens.
- **Severity:** Medium

#### 5. [Low] `PreviewPanel` does not forward optional `createOverlayDir`/`cleanupOverlayDir` props, and `selectObjectGeometry` ignores clip `crop`
- **Files:**
  - `src/components/preview/PreviewPanel.tsx:25-39, 466-480`
  - `src/components/preview/selectObjectGeometry.ts:177-238`
- **Details:** `ExportModal` already defaults `createOverlayDir` and `cleanupOverlayDir` to `tauriBridge` helpers so standalone `PreviewPanel` works out of the box, though mirroring those optional override props on `PreviewPanelProps` keeps parity with `AppShell`. In `selectObjectGeometry.ts`, transformed hit-testing uses uncropped `canvasWidth × canvasHeight` (or `colorWidth × colorHeight`), matching `VideoStage`'s selection box; cropped bounds are a minor future refinement.
- **Severity:** Low

### 4. Verified Clean Areas
- `ExportModal` overlay pipeline cleanly uses async `canvas.toBlob` (no synchronous `toDataURL`, no silent 3600-frame truncation), streams `Uint8Array` PNG bytes, surfaces missing motion-module and 0-frame failures visibly with Retry, sets `includeMotionOverlays: true` only when frames were written, and always cleans up the temporary overlay dir in `finally` (including mid-render cancel).
- Chat image attachment picker/paste/drop validates extension, empty file, 10 MB size cap, and 4-image count before calling `saveChatAttachment`, renders thumbnails in pending chips and user bubbles via preview URL / `convertFileSrc`, and every user/assistant message provides an accessible Copy button with clipboard API + `execCommand` fallback and `Copied` state.
- Shared history hydrates on project load, handles corrupt/missing arrays gracefully with unique IDs, awaits `appendAgentHistory` before `agentSendPrompt`, renders provider/model badges, and keeps transcript across provider switches.
- Terminal event guards in both `AiChatPane` (`finishedRunIdsRef`) and `useAgentActivityStore` (`finishedRunIds`) drop late deltas/completions after terminal states; empty completion, error + Retry, and `Stopped by user` states are all explicit.
- Onboarding triggers on first footage import/drop (`MediaBinTab` + `useEditorStore.importMediaToTimeline`) and intercepts first chat send, saves preferences + applies `1920×1080` / `1080×1920` canvas presets, resumes queued prompt automatically, and leaves onboarding incomplete when dismissed.
- Learned skill post-task cards fetch on `completed`, group by `runId` with trailing fallback, handle Save/Discard with confirmation and inline errors, and never block chat input.

### Round 2 Re-verification (`eb0fd94`)
- **Commit:** `eb0fd943b2d5d694e3d172dc39a5c0a209ad4ffc` (`840407f..eb0fd94`)
- **Diff scope:** 10 owned frontend files (`AiChatPane.tsx`, `OnboardingPreferencesModal.tsx`, `ExportModal.tsx`, `PreviewPanel.tsx`, `VideoStage.tsx`, `selectObjectGeometry.ts`, plus 4 test files). Overall branch (`main...HEAD`) remains strictly within Task 2's 23 owned files; zero edits to `src-tauri/`, `src/types/*`, `src/lib/tauriBridge.ts`, or `skills/*`.
- **Verdict:** **PASS** (0 High, 0 Medium, 0 Low)

| Check | Result | Details |
| :--- | :--- | :--- |
| `npx tsc --noEmit` | PASS | 0 errors |
| `npx vitest run` | PASS | 36 files, 454 tests passed (+5 new regression tests covering all 5 Round 1 findings) |
| `npm run build` | PASS | Vite production build succeeded (`5.72s`) |
| Live headless Chrome (`vite preview` @ `1440×900`) | PASS | 0 console errors, 0 page errors; primary marquee selected demo clip (`"Object: Studio Wide · clip-demo-broll-1 (movie)"`), Export modal opened cleanly, and right-click (`button: 2`) no longer triggers marquee (`marqueeOnRightClick: false`) |
| Finding #1 [High] — Channel-track & `metaClips` motion rendering | **PASS** | `collectActiveMotionClipsAtTime` in `VideoStage.tsx` renders `stripType === "motion"` and flattened `metaClips` motion children with cycle guard, channel ordering, and multiplied parent opacity; `ExportModal.tsx` also guards cycles. Covered by regression test |
| Finding #2 [High] — Cross-project isolation during in-flight runs/uploads/proposals | **PASS** | `runMetaRef` binds originating `projectRoot`/`isRealProject`; project switch detaches active UI state (`activeRunId`/`sending`/`stopping`/`uploadingImages`/`extracting`/`imagePreviewUrls`/`referenceVideo`); late events persist strictly to originating `projectRoot` and never render into the new project; stale `saveChatAttachment`, `extractReferenceVideo`, `readAgentHistory`, `listLearnedSkillProposals`, and `resolveLearnedSkillProposal` responses are discarded on root change. Covered by regression test |
| Finding #3 [Medium] — Marquee primary-button-only & Escape `releasePointerCapture` | **PASS** | `event.button !== 0` guard in `handlePointerDown`/`handleMouseDown` verified both in Vitest and live headless Chrome (`marqueeOnRightClick: false`); `releaseMarqueeCapture` called in both `cancelMarquee` and `finishMarquee` |
| Finding #4 [Medium] — `dispatchPrompt` sync lock & `OnboardingPreferencesModal` a11y | **PASS** | Synchronous `dispatchingRef` lock prevents double-submit before `await loadProjectPreferences`; `OnboardingPreferencesModal` adds `role="radiogroup"` + `aria-labelledby` to both groups and moves focus into the dialog on open. Covered by regression tests |
| Finding #5 [Low] — `PreviewPanel` overlay prop forwarding & crop-aware hit-test | **PASS** | `PreviewPanel` forwards optional `createOverlayDir`/`cleanupOverlayDir` to `ExportModal`; `selectObjectGeometry.ts` accounts for `clip.crop` (`left`/`right`/`top`/`bottom`, returning empty/miss when fully cropped). Covered by regression tests |


---

## Phase 2 — Final Integrated `main` Verification Gate

- **Repository:** `/media/spiderweb/DATA/AiVideoEditor`
- **Branch / Commit:** `main` @ `e84bee39c91921467e72dc4a9322207eb9cac19f` (integrating Light `b305b3f` + Misa `e84bee3`)
- **Reviewer:** Near
- **Date:** 2026-12-27
- **Final Verdict:** **PASS** (0 High, 0 Medium, 0 Low)

### Gate & Live Verification Summary

| Check | Result | Details |
| :--- | :--- | :--- |
| Merge & tree integrity | PASS | Zero merge conflict markers across `src/`, `src-tauri/src/`, `skills/`; clean merge commits `b305b3f` (Task 1) and `e84bee3` (Task 2) |
| `cd src-tauri && cargo test` | PASS | 234 passed, 0 failed (includes live FFmpeg motion-only, relative `overlay_dir`, hot overlapping audio limiter, speed-effect audio alignment, and silent movie/Meta tests) |
| `cd src-tauri && cargo clippy --all-targets -- -D warnings` | PASS | 0 warnings |
| `npx tsc --noEmit` | PASS | 0 errors |
| `npx vitest run` | PASS | 36 files, 454 tests passed |
| `npm run build` | PASS | Clean Vite production build (`dist/`) |
| Light + Misa IPC & overlay integration cross-check | PASS | All 28 Tauri commands registered in `src-tauri/src/lib.rs`, matched in `src/types/ipc.ts` & `src/types/__tests__/contracts.test.ts`; all 7 new commands + 3 overlay fs helpers (`createExportOverlayDir`, `writeOverlayFrameFile`, `cleanupExportOverlayDir`) cleanly wired across `AppShell.tsx`, `ExportModal.tsx`, `PreviewPanel.tsx`, `AiChatPane.tsx`, and `useEditorStore.ts` |
| Live headless Chrome (`vite preview` on `main` `dist/` @ `1440×900`) | PASS | 0 console errors, 0 page errors; Select Object marquee (`aria-pressed="true"`, `cursor: crosshair`, marquee box, composer chip `"Object: Studio Wide · clip-demo-broll-1 (movie)"`), right-click ignored (`marqueeOnRightClick: false`), Export modal opened cleanly (`"Export MP4 Video"`) |

---

## Phase 3 — Review 1: `feat/studio-timeline-engine` (Light)

- **Worktree:** `/media/spiderweb/DATA/AiVideoEditor-light-v3`
- **Commit:** `58fa5e2` (`feat(engine): add studio timeline drag, batch move, playbackClock, and shortcuts`)
- **Diff:** `10 files changed, 2328 insertions(+), 28 deletions(-)` against `main`
- **Reviewer:** Near
- **Date:** 2026-12-27
- **Verdict:** **PASS** (0 Blockers, 0 Majors, 1 Minor non-blocking note)

### 1. Verification Runs

| Check | Result | Details |
| :--- | :--- | :--- |
| File ownership vs `PLAN.md` Section 5 | PASS | Strictly the 10 owned files (`timelineDrag.ts`, `timelineDrag.test.ts`, `playbackClock.ts`, `playbackClock.test.ts`, `timelineOps.ts`, `timelineOps.test.ts`, `useEditorStore.ts`, `useEditorStore.test.ts`, `useKeyboardShortcuts.ts`, `useKeyboardShortcuts.test.tsx`); zero touches to `src-tauri/**`, `skills/**`, `src/templates/agentGuide.ts`, `src/types/ipc.ts`, `src/lib/tauriBridge.ts`, `src/types/__tests__/contracts.test.ts`, or `package.json` |
| `npx tsc --noEmit` | PASS | 0 errors (`noUnusedLocals` & `noUnusedParameters` clean) |
| `npx vitest run` | PASS | Full suite **38/38 files, 489/489 tests passed** (`--maxWorkers=2`; note: under default max-parallel workers on this host, 2 pre-existing heavy DOM tests `AppIntegration.test.tsx` and `StripSections.test.tsx` hit Vitest's 5s timeout once due to CPU contention and passed cleanly in isolation `17/17` and in the full `--maxWorkers=2` run) |
| Adversarial runtime stress tests (`vite` SSR load of actual branch modules) | PASS | Tested `NaN`/`Infinity`/duplicate/unknown clip IDs in `computeDragPreview` & `moveClipsBatch`; non-contiguous channel tracks; 8-clip multi-drag shuffle stress test with locked stationary clip (0 overlaps among all unlocked pairs, 1:1 preview-vs-commit parity, `blockedByLock === true`); `NaN`/zero-width `hitTestMarqueeClips`; zero/negative/`NaN` `computeCursorAnchoredZoom`; 1,001-tick + 50-clamped-tick `playbackClock` dedup & unrelated-mutation silence; `addVideoTrack` Video-up/Audio-down partitioning with sound-only `channel` track; no-op `moveClipAndChannel` onto locked track (0 undo entries); 2-clip `expand` channel allocation |
| Secrets / exposed API keys scan | PASS | Zero exposed keys, tokens, or credentials in diff |

### 2. `PLAN.md` Review Focus & Interface Audit

1. **Review Focus #1 (Mixed locked + unlocked group drag):** **PASS** — `moveClipsBatchDetailed` (`src/engine/timelineOps.ts:2522-2701`) and `computeDragPreview` (`src/engine/timelineDrag.ts:88-356`) keep locked clips stationary, clamp the unlocked subset's `minStart >= 0` without corrupting relative offsets, fall back vertical channel shifts cleanly when any destination track is locked/missing while preserving horizontal movement, flag `blockedByLock` when dragging locked clips or overlapping locked stationary clips, and commit atomically via `commitNormalizedManifest`.
2. **Review Focus #2 (Aborted drag isolation):** **PASS** — `computeDragPreview` is strictly pure (zero store mutation, zero undo stack entry), and `useKeyboardShortcuts.ts:55, 129-135` respects `event.defaultPrevented` so an active drag/trim or modal consuming `Escape` always wins before selection clear.
3. **Review Focus #3 (Zero 60fps timeline re-renders during playback):** **PASS** — `src/lib/playbackClock.ts` exports `getCurrentTime()` and transient `subscribeCurrentTime(listener)` using `Object.is` change detection with zero React hooks/subscriptions, firing strictly on `currentTime` changes and ignoring all unrelated store updates.
4. **Review Focus #4 (No silent clip override on drop):** **PASS** — `useEditorStore.ts:657` defaults `overlapMode` to `"shuffle"` (Push); `resolveBatchShuffle` (`timelineOps.ts:2216-2323`) cascades colliding unlocked clips right and routes pushed clips past locked stationary clips with zero overlap; `computeDragPreview` shares `moveClipsBatchDetailed` for exact preview-to-commit parity; `moveClipsBatch`, `moveClip`, and `moveClipAndChannel` commit moved clips + displaced neighbors in a single Undo entry.
5. **Review Focus #5 (Editable text isolation):** **PASS** — `src/hooks/useKeyboardShortcuts.ts:12-25, 99-103, 129-135` blocks `Ctrl/Cmd+A` and `Escape` inside `<input>`, `<textarea>`, `<select>`, and `contenteditable` (`"true"`, `""`, `"plaintext-only"`), and does not consume `Escape` when `selectedClipIds.length === 0`.
6. **Interfaces for Misa (Task 2):** **PASS** — All exported types and functions match `PLAN.md` Section 5 (`getCurrentTime`, `subscribeCurrentTime`, `BatchMoveClipOptions`, `moveClipsBatch`, `isAudioTrack`, `DragPreviewInput`, `ClipVisualPlacement`, `DragPreviewResult`, `computeDragPreview`, `MarqueeRect`, `hitTestMarqueeClips`, `computeCursorAnchoredZoom`, `toggleClipSelection`, `moveClip`/`moveClipAndChannel` `opts`, `moveClipsBatch`, and Video-up/Audio-down `addVideoTrack`/`addAudioTrack` keeping contiguous `order` and descending `channel`).

### 3. Minor Non-Blocking Note
- **[Minor] `moveClipToChannel` overlap helper consistency (`src/store/useEditorStore.ts:2633`):** `moveClip` and `moveClipAndChannel` delegate `opts?.applyOverlap` to `moveClipsBatchPure` (which routes pushed unlocked clips around locked stationary clips in `shuffle` mode and cleans up dangling effect inputs in `overwrite` mode), whereas `moveClipToChannel` still calls legacy `applyOverlapModePure`. Not a blocker for Task 1 (the Task 1 spec targets `moveClip`, `moveClipAndChannel`, and `moveClipsBatch`, and `moveClipToChannel` now forwards `opts.overlapMode`), just a small consistency cleanup candidate if touched later.

---

## Phase 3 — Review 2: `feat/studio-timeline-ui` (Misa)

- **Worktree:** `/media/spiderweb/DATA/AiVideoEditor-misa-v3`
- **Commit:** `877a90b` (`feat(ui): rebuild Remotion-style studio timeline and zero-lag 60fps playback isolation`)
- **Diff:** `15 files changed, 3423 insertions(+), 663 deletions(-)` against `main`
- **Reviewer:** Near
- **Date:** 2026-12-27
- **Verdict:** **FAIL** (0 Blockers, 2 Majors, 1 Minor)

### 1. Verification Runs

| Check | Result | Details |
| :--- | :--- | :--- |
| File ownership vs `PLAN.md` Section 6 | PASS | Strictly the 15 owned files (`src/index.css`, `PlayheadOverlay.tsx`, `TimelinePanel.tsx`, `TrackRow.tsx`, `ClipBlock.tsx`, `TimeRuler.tsx`, `TimelineToolbar.tsx`, `PreviewPanel.tsx`, `TransportBar.tsx`, `VideoStage.tsx`, plus 5 test files); zero backend/contract/dep/`node_modules` changes |
| Hardcoded hex color scan in components | PASS | 0 hardcoded hex colors in modified components; all colors use `src/index.css` CSS variables |
| `npx tsc --noEmit` | PASS | 0 errors |
| `npx vitest run --maxWorkers=2` | PASS | **38/38 files, 501/501 tests passed** (+12 new UI/perf/interaction tests) |
| `npm run build` | PASS | Clean Vite production build (`7.69s`) |
| Live headless Chrome (`vite preview` @ `1440×900`, screenshots + CDP interaction) | PARTIAL (Finding #1) | 0 console errors, 0 page exceptions. Verified visually & via DOM: Remotion palette (`#0b84f3` A-Cut, `#6366f1` Motion, `#f59e0b` B-Cut, `#10b981` Voice, `#22d3ee` Overlay), Video ↑ / Audio ↓ divider (`timeline-av-divider`), ruler frame ticks (`0f`, `30f`, `60f`, ...), clip frame badges (`15–135f`, `0–150f`, `12–342f`), single-path emerald waveform (`1 <path>`, `0 <rect>`), movie audio strips, `draggable="false"`, `user-select: none` on timeline vs `text`/`auto` in filter input & AI chat composer, live Push drag preview (`aState: dragged`, `bState: displaced`, `4.67s 140f` pill, `overlap: false` on drop, single-step `Ctrl+Z` undo), rubber-band marquee selecting 5 clips across B-Cut & A-Cut, `Ctrl+Wheel` zoom, `Shift+Wheel` scroll, `Alt+Left-drag` & middle-mouse pan, `Escape` abort, and live playback advancing playhead line/pill/timecodes cleanly. **Found -55px vertical drag preview offset on keyframed clips (Finding #1).** |
| Isolated `TransportBar variant="sequencer"` test | **FAIL** (Finding #2) | Focusing, typing `"abc"`, and blurring `Current frame` input leaves `"abc"` stuck in the input and toggles uncontrolled ↔ controlled mode |

### 2. Positive Highlights
- **Remotion Studio aesthetic & layout:** Crisp Video-up / Audio-down grouping with `timeline-av-divider`, Remotion Blue/Indigo/Amber/Emerald tokens in `src/index.css`, top frame-tick strip on visual clips, subtle emerald audio strip on movie clips, and single-path memoized SVG waveforms (`WaveformPath`).
- **Zero-lag 60fps playback isolation:** `TimelinePanel`, `TrackRow`, `ClipBlock`, `TimeRuler`, `TimelineToolbar`, `TransportBar`, and `PreviewPanel` do not subscribe to `currentTime`; `PlayheadOverlay`, `LiveTimecode`, `TransportTimecode`, `ActiveClipCountBadge`, and `FullscreenScrubber` update DOM directly via `playbackClock` with 0 React re-renders verified by React `<Profiler>` tests and live Chrome playback.
- **Non-override Push drag & desktop selection:** Live GPU `translate3d` drag + cascading neighbor push preview matches drop commit 1-to-1, reverts atomically in 1 Undo step, and respects `studio-no-select` without blocking editable inputs/chat/code.

### 3. Findings

#### 1. [Major] Stale `trackTopById` snapshot misaligns vertical drag preview by ~55px when dragging any keyframed clip
- **File:** `src/components/timeline/TimelinePanel.tsx:556-567, 588-602`
- **Steps to repeat:**
  1. Launch the app (`anakot Demo` default project) with no clip selected.
  2. Click and drag `Lower Third — anakot` (`clip-demo-lower-third` on `Motion GFX`, which has `opacity` and `x` keyframes) straight down onto the `B-Cut` lane.
- **Expected:** The dragged clip preview visually aligns directly inside the `B-Cut` lane (`clipRectTop ≈ bcutRectTop + 3`, `mismatchPx ≈ 0`).
- **Actual:** Clicking selects the clip and auto-expands its 2 keyframe lanes (+55px), pushing `B-Cut` down from `y = 702` to `y = 757`. Because `handleStartClipDrag` snapshots `trackTopById` synchronously before React renders the expanded keyframe lane, `buildVisuals` computes `dyPx = 45px` instead of `100px`, so the dragged clip floats **55px above** `B-Cut` (`clipRectTop: 705` vs `bcutRectTop: 757`, overlapping the keyframe lane) even though `resolveChannelAtClientY` targets `B-Cut`.
- **Suggested fix:** Measure `laneRefs.current.get(origClip.trackId)?.getBoundingClientRect().top` and `laneRefs.current.get(placement.trackId)?.getBoundingClientRect().top` live inside `buildVisuals` (keeping the channel-delta fallback when unmeasured in jsdom).

#### 2. [Major] `TransportFrameInput` switches uncontrolled ↔ controlled input mode and leaves invalid/clamped text stuck after commit
- **File:** `src/components/preview/TransportBar.tsx:134-184`
- **Steps to repeat:**
  1. Render `<TransportBar variant="sequencer" fps={30} />` at `currentTime = 0` (`duration = 10`).
  2. Focus the `Current frame` input, change value to `"abc"` (or `"99999"` when already at `endFrame`), and blur or press `Enter`.
- **Expected:** Input remains purely uncontrolled (no React `defaultValue` + `value` / uncontrolled-to-controlled warnings) and always resets its displayed value to the clamped numeric frame (`"0"` or `String(endFrame)`) on commit even when `currentTime` does not change.
- **Actual:** Passing both `defaultValue={String(initialFrame)}` and `value={frameDraft !== null ? frameDraft : undefined}` toggles uncontrolled ↔ controlled on every focus/blur. When `clamped / fps` equals the current `currentTime`, `subscribeCurrentTime` does not fire and `input.value` remains stuck displaying `"abc"`.
- **Suggested fix:** Remove `frameDraft` state and the `value` prop so the input is purely uncontrolled (`defaultValue={String(initialFrame)}`), track `editingRef.current` in `onFocus`/`onBlur`/`Escape`, read `inputRef.current?.value` inside `commitFrame`, and explicitly write `inputRef.current.value = String(clamped)` before calling `onCommitTime(clamped / fps)`. Add a unit test in `PreviewPanel.test.tsx` covering `variant="sequencer"` frame input valid/invalid/Escape commits and 0 re-renders on `currentTime` ticks.

#### 3. [Minor] Marquee edge auto-scroll missing & minor pan/trim listener cleanup hygiene
- **Files:** `src/components/timeline/TimelinePanel.tsx:419-490, 734-737, 850-1002`, `src/components/timeline/ClipBlock.tsx:762-927`
- **Details:**
  - `PLAN.md` Section 6 item 3 specifies *"edge auto-scroll when dragging clips/marquee near scroll edges"*: `handleStartClipDrag` implements edge auto-scroll, whereas `handleStartMarquee` currently does not auto-scroll near horizontal scroll edges.
  - In `tickEdgeScroll` (`TimelinePanel.tsx:734-737`), only reschedule `requestAnimationFrame(tickEdgeScroll)` when `scrollEl.scrollLeft !== prevLeft` so holding a clip at `scrollLeft === 0` or max scroll doesn't spin a 60fps no-op rAF loop.
  - Register `handleScrollAreaPanStart`'s `finish` on `activeCleanupRef` (plus guard `panPointerHandledRef`) and clean up active trim listeners on unmount in `ClipBlock.tsx` so window listeners can never leak if unmounted mid-gesture.

### 4. Round 2 Re-Verification (`e7332e4`)

- **Commit:** `e7332e4` (`fix(ui): resolve Review 2 live drag track Y alignment, TransportFrameInput reset, and marquee/pan/trim cleanup`)
- **Diff scope:** Strictly 5 owned files (`TimelinePanel.tsx`, `ClipBlock.tsx`, `TransportBar.tsx`, `TimelinePanel.test.tsx`, `PreviewPanel.test.tsx`). Overall branch (`main..HEAD`) remains strictly within Section 6's 15 owned files.
- **Verdict:** **PASS** (0 Blockers, 0 Majors, 0 Minors)

| Check | Result | Details |
| :--- | :--- | :--- |
| `npx tsc --noEmit` | PASS | 0 errors |
| `npx vitest run --maxWorkers=2` | PASS | **38/38 files, 504/504 tests passed** (+3 targeted regression tests) |
| `npm run build` | PASS | Clean production build (`7.71s`) |
| Finding #1 [Major] — Live `laneRefs` vertical drag alignment on keyframed clips | **PASS** | `buildVisuals` measures live `laneRefs.current.get(trackId)?.getBoundingClientRect().top`. Verified in live headless Chrome dragging `clip-demo-lower-third` onto `B-Cut`: `bcutAfterSelect = 757`, `clipTransform = translate3d(0px, 100px, 0px)`, `clipRectTop = 760`, **`mismatchPx = 0`** (0 console errors). Covered by regression test in `TimelinePanel.test.tsx` |
| Finding #2 [Major] — `TransportFrameInput` uncontrolled mode, value reset & sequencer test | **PASS** | Pure uncontrolled `<input defaultValue={...} />` using `editingRef` + explicit `inputRef.current.value = String(clamped)` reset on commit and `Escape` restore. Covered by new `PreviewPanel.test.tsx` test verifying valid, invalid (`"abc"` → `"0"`), out-of-range (`"99999"` → `"300"`), `Escape`, 0 re-renders on `currentTime` ticks, and 0 React controlled/uncontrolled warnings |
| Finding #3 [Minor] — Marquee edge auto-scroll, `tickEdgeScroll` boundary stop, pan/trim unmount cleanup | **PASS** | `handleStartMarquee` implements horizontal edge auto-scroll (verified in live Chrome: `scrollLeft: 0 → 208` with `marqueeVisible: true`), both `tickEdgeScroll` loops stop rescheduling when `scrollEl.scrollLeft === prevLeft`, `handleScrollAreaPanStart` guards `panPointerHandledRef` and registers `finish` on `activeCleanupRef`, and `ClipBlock` cleans up active drag/trim gestures via `activeGestureCleanupRef` on unmount. Covered by regression test in `TimelinePanel.test.tsx` |

---

## Phase 3 — Final Main-Branch Verification Gate (`86aac78`)

- **Repository:** `/media/spiderweb/DATA/AiVideoEditor`
- **Branch / Commit:** `main` @ `86aac78` (merging Light `0eba80c` / `58fa5e2` + Misa `86aac78` / `877a90b`..`e7332e4`)
- **Integrated Scope:** 25 owned frontend files (`6106 insertions(+), 691 deletions(-)` from `35f676c..86aac78`); pre-existing uncommitted edits under `skills/`, `src-tauri/`, and `src/templates/agentGuide.ts` preserved untouched.
- **Reviewer:** Near
- **Date:** 2026-12-27
- **Final Verdict:** **PASS** (0 Blockers, 0 Majors, 0 Minors)

| Check | Result | Details |
| :--- | :--- | :--- |
| Merge integrity | PASS | Clean merges (`0eba80c`, `86aac78`); zero conflict markers in `src/`; exact 10 Light + 15 Misa file ownership |
| `npx tsc --noEmit` | PASS | 0 errors |
| `npx vitest run --maxWorkers=2` | PASS | **38/38 test files, 504/504 tests passed** (0 failed) |
| `npm run build` | PASS | Clean Vite production build (`dist/`, `14.48s`) |
| `cd src-tauri && cargo test` | PASS | **239 passed, 0 failed** (0 ignored) |




