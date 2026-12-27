# Anakot — Phase 2 Plan: Export Fix, Shared AI Chat, Select Object, Onboarding & Learned Skills

> **Lead:** L (OpenCode, `t1p`) — planning, review/merge, final gate
> **Architect/Backend:** Light (OpenCode, `t1r`)
> **Frontend:** Misa (to start after Light's contracts land)
> **Tester/Reviewer:** Near (to start after implementation branches)
> **Date:** 2026-12-27
> **Status:** Complete — merged to `main` (`b305b3f`, `e84bee3`) and verified by Near (PASS).

---

## 1. Goal

Deliver seven user-requested improvements to Anakot without breaking the existing editor, IPC contracts, or live project sync:

1. **Fix export** — exported MP4 must show all scenes (including motion/text/color/image and overlay frames) and play clean, in-sync audio with no black screen, clipping, or glitch.
2. **AI chat images + copy** — users can attach images to a chat prompt and copy any chat message.
3. **Shared AI history** — conversation history/context is shared across agents/providers (OpenCode, agy, Claude, Codex) so switching providers continues the same plan and work.
4. **Select Object tool** — an Adobe-style marquee tool selects an object/motion in the preview and displays its name/id in the AI chat composer.
5. **Explicit AI feedback** — every AI run ends with a clear completion message or a clear error message with retry; never silent.
6. **First-time onboarding** — on first footage drop or first chat prompt in a project, the AI/skill asks for video format (16:9 or 9:16) and voiceover choice (generated TTS or user voiceover).
7. **Learned reusable skills** — the agent can learn reusable workflows/templates, save them as staged proposals under the skill folder, and asks the user after a video/motion task whether to save the skill.

---

## 2. Confirmed Root Causes (from Light's read-only review)

### Export black screen
- `AppShell.tsx` renders `<ExportModal>` without `overlayDir`, `writeOverlayFrame`, or `overlayFrameLimit`, while `PreviewPanel.tsx` forwards them. In the desktop app the motion overlay PNG pass is skipped silently.
- Both Rust export pipelines render `StripType::Motion` only via the optional overlay PNG input; missing overlay frames therefore drop motion-only/driven scenes and can produce black output.
- `generateMotionOverlayFrames` caps at 3600 frames, uses synchronous `toDataURL` on the main thread, and can continue to FFmpeg after a skipped/failed overlay pass without failing visibly.

### Export glitch audio
- Audio is mixed with `amix=...:duration=longest:dropout_transition=0:normalize=0` and no limiter/headroom; summed sources clip past 0 dBFS.
- Extended speed audio appends `atempo` after volume/fades/holds/timeline delay/resample, and mixes the original movie's full-window audio with a globally sped factor, causing overlapped, shortened, misaligned audio.
- Extended input gathering adds audio streams for movie/sound strips without probing whether the source has audio.

### Chat / skill / preview gaps
- `AiChatPane.tsx` keeps entries in local `useState` only; providers are stateless fresh runs.
- Composer has no image attachment; messages have no copy action; completion/error states are not explicit in all paths.
- `TOOL_MODES` already has unused `box_select`; `VideoStage.tsx` has no marquee logic and store has no selected-object state.
- No project preferences/onboarding trigger exists yet.
- `ensure_project_skill_files` overwrites `.ai-editor/skills/cutcode-video-editor/`, so learned skills must live in a separate directory.

---

## 3. Lead Decisions (answers to Light's open questions)

1. **Ownership:** Approved as proposed. Light owns Rust/contracts/bridge/skills/types; Misa owns components/store/hooks/CSS/component tests. Light may adjust `src-tauri/src/models/project.rs` only as needed for export request/response types; keep `ProjectManifest` schema unchanged. Project preferences live in a separate JSON file.
2. **IPC:** Approved: add the 7 new Tauri commands listed in Task 1 and update `lib.rs`, `ipc.ts`, `tauriBridge.ts`, `contracts.test.ts`. Do **not** add `clear_agent_history` now (defer). Overlay filesystem work uses existing `@tauri-apps/plugin-fs` behind `tauriBridge.ts` helpers, no new Rust command.
3. **Onboarding:** Choosing 16:9/9:16 on Save updates the project canvas preset (16:9 → 1920×1080, 9:16 → 1080×1920). Trigger the modal once for a project on first footage import/drop (after media import) and intercept the first chat send (show modal, then dispatch the queued prompt after Save). Closing/dismissing does not mark onboarding complete, so it asks again on the next trigger. Default selections in UI: 16:9 + generated TTS, but save only on explicit Save.
4. **Learned templates v1:** Agent-readable assets under `.ai-editor/skills/learned/` only (index + skill/template files, exposed via `CONTEXT.md`). Do **not** auto-add them to `manifest.templates` or the Templates tab in this phase.
5. **Image upload caps:** Approved: up to 4 images per prompt, ≤10 MB each, formats `png/jpg/jpeg/webp/gif` validated by extension and magic bytes.
6. **Transcript model:** One shared transcript per project (`.ai-editor/chat_history.json`); New Chat/multiple threads deferred.
7. **Skill file count:** Approved: add `references/learned-skills.md`, update `SKILL_FILES` 8 → 9 and all sync/count tests.

---

## 4. Git & Workspace Strategy

- `main` is currently clean at `6e042dd`.
- Commit this `PLAN.md` on `main` after user approval.
- Create fresh worktrees (do not disturb old phase-1 worktrees):
  - Light: `../AiVideoEditor-light-v2` on branch `feat/export-chat-backend`
  - Misa: `../AiVideoEditor-misa-v2` on branch `feat/chat-ux-select-ui` (created from updated `main` after Light's contracts/backend land)
- Strict zero-overlap file ownership. Only L merges into `main`.
- Sequence: **Light backend/contracts + export fix → Near review of Light branch → L merge → Misa frontend → Near review of Misa branch → L merge → Near full gate + live FFmpeg/runtime check → report.**

---

## 5. Task 1 — Light (Architect/Backend): Contracts, Export Fix, Shared AI Services

**Branch / worktree:** `feat/export-chat-backend` (`../AiVideoEditor-light-v2`)

**Owned files (ONLY Light edits these):**
- `src-tauri/src/export/mod.rs`
- `src-tauri/src/export/ffmpeg.rs`
- `src-tauri/src/export/filter_graph.rs`
- `src-tauri/src/lib.rs`
- `src-tauri/src/models/project.rs` (only export-related types if needed; no breaking manifest changes)
- `src-tauri/src/models/agent.rs`
- `src-tauri/src/agents/dispatcher.rs`
- `src-tauri/src/agents/context_builder.rs`
- `src-tauri/src/agents/skill.rs`
- `src-tauri/src/agents/mod.rs`
- `src-tauri/src/project/workspace.rs`
- `skills/cutcode-video-editor/SKILL.md`
- `skills/cutcode-video-editor/references/*.md` (new `learned-skills.md`; keep SKILL.md ~180–220 lines)
- `src/templates/agentGuide.ts`
- `src/types/agent.ts`
- `src/types/project.ts`
- `src/types/ipc.ts`
- `src/types/__tests__/contracts.test.ts`
- `src/lib/tauriBridge.ts`
- Backend/Rust tests colocated in the Rust modules above

### Scope

#### 1A. Export video/audio fix
- `workspace.rs` / export: add path-safe overlay directory validation and cleanup-friendly helpers; Rust export validates that when the manifest has active `Motion` strips and `include_motion_overlays` is requested, an existing non-empty overlay sequence is present; otherwise return a clear `ExportError` instead of silently rendering black/omitting motion.
- `ffmpeg.rs` + `filter_graph.rs`:
  - Ensure legacy and extended pipelines render all strip types (`movie`/`image`/`color`/`text`/`adjustment`/`effect`/`motion`/`meta`) and motion overlays; cover motion-only, text/color/image-only, zero-clip, and multi-track scenes.
  - Apply a consistent master audio chain: `aresample=48000,aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo` and add `alimiter=limit=0.95:level=false:attack=5:release=50` after single/mix output to prevent clipping/harsh distortion.
  - Rebuild speed-effect audio planning to mirror consumed video windows: trim source window using speed, apply `atempo` factors immediately after trim/setpts, trim to effect duration, then apply volume/fades/holds/timeline `adelay`/`apad`, pan, resample, limiter. Do not append `atempo` after delay/holds/fades. Keep original-speed audio only for unconsumed movie windows.
  - Probe/cache `has_audio` before adding `[idx:a]` in the extended path; skip audio chains for silent movie sources.
- Add bridge helpers in `tauriBridge.ts` for overlay directory create/write/cleanup via the existing Tauri fs plugin with non-Tauri fallbacks.
- Rust tests: graph-string/order assertions for limiter, speed audio alignment, silent-source handling, motion overlay validation; FFmpeg integration tests where available (motion-only non-black frame, audio peak below clipping, speed-audio duration/alignment).

#### 1B. Shared AI data services / contracts
Add project-scoped files under `.ai-editor/` (atomic, path/symlink-safe, bounded sizes, no secrets):
- `chat_history.json` (shared transcript, ~200-entry cap)
- `preferences.json`
- `attachments/<uuid>.<ext>`
- `skills/learned/{INDEX.md,<slug>.md,templates/**,pending/**}`
- `export_overlays/<runId>/` (temp, cleanup)

New Tauri commands (all serde camelCase, `#[serde(default)]` backward-compatible, register in `lib.rs`, `ipc.ts`, `tauriBridge.ts` mock fallbacks, `contracts.test.ts`):
1. `read_agent_history(root_dir) -> AgentHistoryEntry[]`
2. `append_agent_history(root_dir, entry) -> AgentHistoryEntry`
3. `save_chat_attachment(root_dir, file_name, data_base64) -> ChatImageAttachment` (magic-byte/extension validation, ≤10 MB, png/jpg/jpeg/webp/gif)
4. `read_project_preferences(root_dir) -> ProjectPreferences`
5. `write_project_preferences(root_dir, preferences) -> ProjectPreferences`
6. `list_learned_skill_proposals(root_dir) -> LearnedSkillProposal[]`
7. `resolve_learned_skill_proposal(root_dir, proposal_id, accept) -> LearnedSkillEntry | null` (accept promotes pending → active + rebuild index; reject removes pending)

Type additions in `src/types/project.ts`, `src/types/agent.ts` and mirror in Rust models:
- `ProjectPreferences { videoFormat: "16:9" | "9:16" | null; voiceoverMode: "tts" | "user" | null; onboardingCompleted: boolean; updatedAt?: string }`
- `SelectedObjectRef`, `ChatImageAttachment`
- `AgentPromptRequest` optional `images` and `selectedObject`
- `AgentHistoryEntry`, `LearnedSkillProposal`, `LearnedSkillEntry`

#### 1C. Shared conversation history + prompt context
- Before every run, dispatcher reads shared history and writes/refreshes `.ai-editor/CONVERSATION.md` (last ~20 turns, per-turn cap, labels with provider/model, attachment refs, selected object) and references it in the prompt preamble.
- Preamble/SKILL/agentGuide explicitly state: shared conversation can span different providers/agents; continue prior plan/decisions unless the user redirects; no provider-native resume flags required.
- Update `AgentPromptRequest` handling for image attachments: dispatcher adds saved attachment file paths to prompt context; skill docs explain inspecting attached images via file tools.
- Audit dispatcher so every run emits exactly one terminal event (`Completed` or `Error`), never both/late; nonzero exit + stderr yields a descriptive Error; fatal parser errors produce Error. Add unit tests for terminal ordering and empty output.

#### 1D. Select object + onboarding + learned skills context/skill
- `SelectedObjectRef` in request: `context_builder.rs` validates against manifest and writes `## Selected Object` (id, name, stripType, track, time window, transform, motion module) plus a prompt line; skill docs say vague references target the selected object.
- `ProjectPreferences`: `context_builder.rs` writes `## Editorial Preferences` (format + resolution, voiceover mode). Skill instructions: obey format for canvas/pacing/templates; `tts` → generate narration via zero-leak `anakot --tts-cli`; `user` → do not generate TTS, leave voiceover to user.
- First-time onboarding in skill: on first footage drop/first prompt in a project with incomplete preferences, ask for 16:9 vs 9:16 and generated TTS vs user voiceover; use the `cutcode-question` block or follow prefs.
- Learned skills:
  - Add `references/learned-skills.md`. Agent saves reusable workflows/templates as pending proposal JSON under `.ai-editor/skills/learned/pending/<runId>-<slug>.json` (schema: id, runId, title, summary, kind workflow|template|both, category, tags, aspectRatios, defaultDuration, workflowMarkdown, template metadata, motionModuleSource). Never overwrite active learned files. Report staged proposal in final reply.
  - Expose `ANAKOT_RUN_ID` env var to child agent runs in dispatcher.
  - `context_builder.rs` adds `## Learned Skills & Templates` from active learned assets; preamble/skill tells agent to consult active learned skills before inventing new workflows and that pending items are not active until accepted.
  - Bundled `ensure_project_skill_files` must keep only refreshing `.ai-editor/skills/cutcode-video-editor/`, never learned files.

### Definition of Done (Task 1)
- `cargo test` and `cargo clippy --all-targets -- -D warnings` pass.
- `npx tsc --noEmit`, `npx vitest run` (relevant tests; coordinate baseline failing test), `npm run build` pass where applicable.
- Live FFmpeg export verified with motion overlay + overlapping audio (sampled frames non-black, audio unclipped/aligned).
- All 7 commands registered and covered by `contracts.test.ts`; no secrets in project files/context.
- Committed cleanly on `feat/export-chat-backend`; report to L via `hc send t1p`.

---

## 6. Task 2 — Misa (Frontend): Export Wiring, Chat UX, Select Object, Onboarding, Learned Skill Card

**Branch / worktree:** `feat/chat-ux-select-ui` (`../AiVideoEditor-misa-v2`, created from `main` after Light's branch merges)

**Owned files (ONLY Misa edits these):**
- `src/components/layout/AppShell.tsx`
- `src/components/preview/ExportModal.tsx`
- `src/components/preview/PreviewPanel.tsx` (only if needed)
- `src/components/preview/VideoStage.tsx`
- `src/components/chat/**` (including new components/modals and tests)
- `src/store/useEditorStore.ts`
- `src/store/useAgentActivityStore.ts` and its tests (if needed)
- `src/hooks/**`
- `src/index.css`
- `src/__tests__/**` and component tests

### Scope

#### 2A. Export wiring + failure UX
- Pass `overlayDir`, `writeOverlayFrame`, `overlayFrameLimit` from `AppShell` to `<ExportModal>` using new bridge helpers with unique project `.ai-editor/export_overlays/<runId>` dir; always clean up in `finally` on success/error/cancel.
- If visible motion clips exist and overlays are enabled, run overlay pass; if skipped/failed/0 frames, show clear visible error + Retry instead of silently exporting black; pass `includeMotionOverlays: true` only when frames were written. Surface missing motion-module errors.
- Remove production silent 3600-frame truncation; render full `ceil(duration * fps)` frames; use async `canvas.toBlob`/per-frame yield (no blocking `toDataURL`), stream frames to disk without base64 accumulation, keep cancel responsive.
- Tests: overlay dir passed when motion exists, cleanup, failure blocks export with visible error/Retry, cancel cleans up.

#### 2B. AI chat images + copy
- `ChatComposer.tsx`: image picker button + hidden `<input type="file" multiple accept="image/*">`; paste/drop image support in `AiChatPane` drag zone; pending attachment chips with thumbnail/filename/remove; uploading/limit states (≤4 images, ≤10 MB each); validate before upload via bridge.
- User bubble shows attachment thumbnails using `convertFileSrc`/bridge helper path.
- `ChatMessageList.tsx`: copy button on every user/assistant message (hover/focus, aria-label), clipboard API with fallback, "Copied" feedback.
- Persist attachments with history entries. Tests mock clipboard/FileReader/bridge.

#### 2C. Shared history UI
- Hydrate chat entries from `readAgentHistory` on project open/projectRoot change.
- On send: append user entry (await append before dispatch so Rust context sees it); on terminal event: append assistant entry (text/error/status, providerId, attachments, selectedObject).
- Show provider/model badge per assistant turn; handle corrupt/missing history gracefully; avoid duplicate keys. Optional New Chat deferred.
- Tests: hydrate, persist user+assistant, provider switch shows same transcript/context call.

#### 2D. Select Object marquee tool
- Enable existing `"box_select"` tool mode as "Select Object" in `TimelineToolbar.tsx` (icon, shortcut `O`, label) with preview crosshair cursor.
- `VideoStage.tsx`: when `toolMode === "box_select"`, pointerdown starts marquee (pointer capture), draw accent translucent bordered rect; convert stage CSS coords → manifest canvas coords (account letterbox/aspect/scale via pure helpers for tests); on pointerup intersect rect with active visual clips at `currentTime` using transformed bounds (include motion strips; exclude hidden/audio/adjustment/effect/meta), pick topmost by channel then order; tiny drag = point hit-test. On hit call `selectClip(id)` and set `selectedObject: SelectedObjectRef`; on miss clear both. Escape cancels; tool stays active until switched.
- Store: `selectedObject` state + actions; clears on explicit deselect, clip deletion, project switch; updates/clears on selection via other tools.
- `ChatComposer.tsx`: show chip `Object: <name> · <id> (<stripType>)` with remove X; include in send payload/history entry.
- Tests: geometry/hit-test pure helpers, store, chip + payload.

#### 2E. Completion/error feedback
- Guard terminal state in `AiChatPane.tsx` (ignore late deltas/completed after error/stopped); capture prompt reliably at assistant entry creation; launch-catch creates clear error entry with retryPrompt and message.
- `ChatMessageList.tsx`: explicit completion footer/status (including "Completed — no response text returned." when empty), clear red error card with title/detail/provider + Retry, clear "Stopped by user"; empty streaming shows indicator then terminal state.
- Tests for completed-empty, error, retry, stop event sequences.

#### 2F. First-time onboarding
- New `OnboardingPreferencesModal` component (design tokens): two explicit choices (16:9 vs 9:16; generated TTS vs user-recorded voiceover), Save. Load prefs after project open; trigger once when prefs incomplete on first footage import/drop (after media import) and intercept first chat send (show modal, then send queued prompt after Save). Save persists prefs via bridge, applies canvas preset via `updateSceneSettings` (16:9 → 1920×1080, 9:16 → 1080×1920), marks complete. Dismiss does not mark complete.
- Tests for both triggers, persistence, canvas update.

#### 2G. Learned skill post-task card
- On assistant `completed`, call `listLearnedSkillProposals(projectRoot)`; if proposals match current run (or pending), render post-task card in chat: "Save this workflow as a reusable skill/template?" title/summary + Save / Discard. Save/Discard call `resolveLearnedSkillProposal`; show confirmation; handle errors; do not block chat input.
- Tests for card + accept/discard calls.

#### 2H. Baseline test fix
- Fix pre-existing failing `src/components/chat/__tests__/AiChatPane.test.tsx:220` referencing removed `"gpt-5-codex"` as part of Task 2.

### Definition of Done (Task 2)
- `npx tsc --noEmit`, `npx vitest run`, `npm run build` pass.
- Keyboard usable and responsive; design tokens used; no hardcoded palette colors.
- Committed cleanly on `feat/chat-ux-select-ui`; report to L via `hc send t1p` with how to see each feature.

---

## 7. Task 3 — Near (Tester/Reviewer): Cross-Branch Audit & Live Gate

- Review each branch diff against its owned-files list (zero overlap).
- Run all gates on each branch: `cargo test`, `cargo clippy --all-targets -- -D warnings`, `npx tsc --noEmit`, `npx vitest run`, `npm run build`.
- Live checks: real FFmpeg export with motion/text/color/image + overlapping audio (sample frames non-black, audio peak ≤ 0 dBFS, duration/sync correct, speed effect alignment), chat image upload/copy, provider switch history continuation, select-object hit/miss/marquee + chip payload, completion/error/retry UX, onboarding triggers + canvas update, learned skill proposal accept/discard.
- Security/robustness: no API keys leaked, path traversal/symlink safety, size caps, corrupt JSON handling.
- Write findings in `REVIEW.md` and report PASS/FAIL to L with file/steps/expected/actual/severity.

---

## 8. Final Acceptance Criteria

- Exported MP4 renders every scene and clean synchronized audio; no black-screen or glitch/clipping output; overlay failures are visible and retryable.
- AI chat supports image upload (validated/capped) and copy-message.
- Shared transcript persists per project and is used by all providers on switch; both user and assistant turns recorded.
- Select Object tool works with draggable marquee, selects topmost active visual clip, and shows object id/name chip in composer + payload/context.
- Every AI run ends with visible completion or error + Retry; no silent hangs.
- First-time footage drop/first prompt triggers format + voiceover onboarding; preferences persist and apply canvas preset; agent follows preferences.
- Learned skill proposals are staged, user is asked after motion/video tasks, accept promotes to `.ai-editor/skills/learned/`, reject discards; active learned skills appear in context; bundled skill dir is never polluted.
- All Rust/TS gates and live checks pass; Near verdict PASS.
