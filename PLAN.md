# Anakot — Phase 3 Plan: Native Studio Timeline & Zero-Lag Playback Rebuild

> **Lead:** L (`t20`) — planning, worktree orchestration, review/merge, final gate
> **Architect / Engine & Store:** Light (`feat/studio-timeline-engine` in `../AiVideoEditor-light-v3`)
> **Frontend / Timeline & Studio UI:** Misa (`feat/studio-timeline-ui` in `../AiVideoEditor-misa-v3`)
> **Tester & Reviewer:** Near (reviews Light branch → Misa branch → final `main` verification)
> **Date:** 2026-12-27
> **Status:** Complete — merged to `main` (`0eba80c` Light, `86aac78` Misa) and verified by Near (PASS: `tsc` 0 errors, `vitest` 504/504, `vite build`, `cargo test` 239/239).

---

## 1. Goal

Rebuild Anakot's manual editing timeline and playback update pipeline (Approach 1 — native desktop NLE studio, keeping Tauri v2, `ProjectManifest`, AI skills, and Rust FFmpeg export intact) with **Remotion Studio's visual layer design, colors, frame + audio display, and video-up / audio-down layout**, so manual editing feels like a responsive 60fps desktop NLE instead of a laggy web page:

1. **Remotion Studio timeline look & video-up / audio-down layout**:
   - **Video / visual layers UP (top group)** and **Audio / voice layers DOWN (bottom group)**, separated by a crisp horizontal Video/Audio divider so visual tracks never mix awkwardly with audio tracks.
   - **Remotion-style clip palette**: crisp Remotion Blue (`#0b84f3` / `#2563eb`) for primary video/movie clips, Sky/Indigo (`#38bdf8` / `#6366f1`) for Motion GFX / compositions, Teal/Amber accents for B-cut/overlays, and crisp Remotion Emerald (`#10b981`) for audio/voice clips on a clean dark studio surface.
   - **Clip frame + audio cues**: Remotion-style frame-accurate ruler & clip frame badges (e.g. start–end frames / duration in frames `0–90f`), crisp frame-tick strip feel on video clips, and clean high-contrast audio waveform rendering on audio clips (and audio strip indicator on movie clips).
2. **Desktop-grade selection (no browser feel)** — `user-select: none` on timeline/workspace chrome (preserving text selection in inputs, chat, and code), rubber-band marquee box-select on empty lane space, `Shift` + `Ctrl/Cmd` multi-select toggle, `Ctrl/Cmd+A` select all, `Escape` clear selection / cancel drag, and group-preserving drag when clicking an already-selected clip.
3. **Silky-smooth drag & predictable non-override placement** — pointer-captured, `requestAnimationFrame`-throttled GPU `translate3d(dx, dy, 0)` dragging that tracks both time (X) and tracks (Y) live, supports multi-clip group drag, shows live magnetic snap guides (`computeMagneticSnap` for move, `computeTrimSnap` for trim), and previews neighbor displacement in real time. Default overlap mode switches to **`shuffle` (Push)** so moving a clip onto another clip pushes neighbors cleanly instead of stacking/overriding them, with a compact toolbar toggle (`Push` / `Auto-Track` / `Overwrite`) and single-step Undo.
4. **Zero-lag 60fps playback & scrubbing** — decouple `currentTime` from `TimelinePanel`, `TrackRow`, `ClipBlock`, `TimeRuler` static ticks, `TimelineToolbar`, `TransportBar`, and `PreviewPanel` shells using a transient `playbackClock` subscription and direct DOM transforms, plus `React.memo` and lightweight single-path/canvas waveforms.
5. **Fluid NLE navigation** — `Ctrl/Cmd+Wheel` cursor-anchored timeline zoom, `Shift+Wheel` horizontal scroll, middle-mouse / `Alt+drag` pan, and automatic edge scrolling when dragging clips or marquee boxes near viewport edges.

---

## 2. Global Constraints

- **Zero backend / contract breakage:** Do NOT modify `src-tauri/**`, `skills/**`, `src/templates/agentGuide.ts`, `src/types/ipc.ts`, `src/lib/tauriBridge.ts`, or `src/types/__tests__/contracts.test.ts`.
- **Preserve uncommitted working-tree edits on `main`:** Do NOT commit, revert, or touch the existing uncommitted changes under `skills/`, `src-tauri/`, and `src/templates/agentGuide.ts`. Worktrees branch cleanly from `HEAD` after committing only `PLAN.md`.
- **Strict TypeScript:** `npx tsc --noEmit` must pass with `noUnusedLocals` and `noUnusedParameters`.
- **Design tokens only:** Use CSS variables from `src/index.css` (`var(--accent-crimson)`, `var(--bg-sunken)`, `var(--track-*)`, etc.); no hardcoded hex colors in components.
- **No new heavy dependencies:** Zero new npm packages required (pure TypeScript + React 19 + existing Lucide/Zustand/Tailwind stack).
- **Backward compatibility:** All existing Vitest test suites must keep passing alongside new tests.

---

## 3. Review Focus (Critical Failure Modes Pinned by Tests)

1. **Mixed locked + unlocked group drag:** Dragging a multi-selection containing both locked and unlocked clips (or dropping onto a locked track) keeps locked clips stationary, moves unlocked clips cleanly without crashing or corrupting relative offsets, and commits atomically.
2. **Aborted drag (`Escape` / `pointercancel` / blur):** Cancelling mid-drag or mid-trim restores original clip positions immediately with zero store mutation and zero undo stack entry.
3. **Zero 60fps timeline re-renders during playback:** Ticking `currentTime` rapidly in `useEditorStore` triggers **0** React re-renders of `TimelinePanel`, `TrackRow`, and `ClipBlock`, while the playhead line, ruler pill, and timecode readouts stay accurately synced.
4. **No silent clip override on drop:** Dragging a clip onto an occupied range on the same track (or across tracks) in default `shuffle` (Push) mode never stacks two unlocked clips on top of each other, previews the push live before drop, and `Ctrl/Cmd+Z` reverts both the moved clip and pushed neighbors in a single undo step.
5. **Editable text isolation:** Typing, selecting text, pressing `Ctrl/Cmd+A`, or pressing `Escape` inside track/clip rename inputs, search filter, AI chat composer, or code editor behaves normally and is never blocked by studio `user-select: none` or global NLE shortcuts.

---

## 4. Git & Team Execution Sequence

- Commit only `PLAN.md` on `main` after user approval (leaving unrelated uncommitted edits untouched).
- **Stage 1 — Light (`feat/studio-timeline-engine`, worktree `../AiVideoEditor-light-v3`):** Engine, store batch/overlap/selection APIs, `playbackClock`, keyboard shortcuts, and unit tests.
- **Stage 2 — Near review of Light's branch** → report in `REVIEW.md` → Light fixes any valid findings (max 2 rounds) → L verifies diff & tests and merges into `main`.
- **Stage 3 — Misa (`feat/studio-timeline-ui`, worktree `../AiVideoEditor-misa-v3` created from updated `main`):** Rebuilt zero-lag timeline, marquee selection, smooth X/Y group drag + live collision preview, magnetic trim, cursor-anchored wheel zoom, and preview/transport render isolation.
- **Stage 4 — Near review of Misa's branch** → automated tests + live app/browser interactive verification of drag, selection, overlap, and playback smoothness → report in `REVIEW.md` → Misa fixes any valid findings (max 2 rounds) → L verifies diff & tests and merges into `main`.
- **Stage 5 — Final gate on `main`:** Near runs `npx tsc --noEmit`, `npx vitest run`, `npm run build`, and `cd src-tauri && cargo test` → L reports done, not done, next step.

---

## 5. Task 1 — Light (Architect / Engine & Store)

**Branch / worktree:** `feat/studio-timeline-engine` (`../AiVideoEditor-light-v3`)

**Owned files (ONLY Light edits these):**
- Create: `src/engine/timelineDrag.ts`
- Create: `src/engine/__tests__/timelineDrag.test.ts`
- Create: `src/lib/playbackClock.ts`
- Create: `src/lib/__tests__/playbackClock.test.ts`
- Modify: `src/engine/timelineOps.ts`
- Modify: `src/engine/__tests__/timelineOps.test.ts`
- Modify: `src/store/useEditorStore.ts`
- Modify: `src/store/__tests__/useEditorStore.test.ts`
- Modify: `src/hooks/useKeyboardShortcuts.ts`
- Modify: `src/hooks/__tests__/useKeyboardShortcuts.test.tsx`

### Interfaces Produced for Misa (Task 2)

1. **`src/lib/playbackClock.ts`**:
   - `getCurrentTime(): number` — returns current `useEditorStore.getState().currentTime`.
   - `subscribeCurrentTime(listener: (time: number, prevTime: number) => void): () => void` — subscribes to `useEditorStore` and invokes `listener` **only** when `currentTime` changes (no React re-render required by callers).

2. **`src/engine/timelineOps.ts`**:
   - `export interface BatchMoveClipOptions { clipIds: readonly string[]; deltaSeconds: number; channelDelta?: number; overlapMode?: OverlapMode; }`
   - `export function moveClipsBatch(manifest: ProjectManifest, options: BatchMoveClipOptions): ProjectManifest`
     - Moves all unlocked clips in `clipIds` by `deltaSeconds` (clamping the group's earliest moved clip to `>= 0` so relative offsets stay intact!) and shifts their channels by `channelDelta` (clamped `>= 1`, skipping/falling back cleanly if destination track is locked; creates tracks only when `overlapMode === "expand"` needs a free channel).
     - Resolves collisions against non-dragged unlocked clips using `overlapMode` (`"shuffle"` pushes colliding clips right; `"expand"` places on nearest free channel; `"overwrite"` trims/splits/removes overlapped ranges).
     - Never allows two moved/non-moved unlocked clips to silently stack on the same channel when `overlapMode` is `"shuffle"` or `"expand"`.

3. **`src/engine/timelineDrag.ts`**:
   - `export interface DragPreviewInput`:
     `{ manifest: ProjectManifest; draggedClipIds: readonly string[]; anchorClipId: string; rawDeltaSeconds: number; channelDelta: number; overlapMode: OverlapMode; magnetEnabled: boolean; playheadTime: number; snapThresholdSeconds: number; snapSettings: SnapSettings; }`
   - `export interface ClipVisualPlacement`:
     `{ clipId: string; start: number; duration: number; channel: number; trackId: string; kind: "dragged" | "displaced" | "trimmed"; }`
   - `export interface DragPreviewResult`:
     `{ effectiveDeltaSeconds: number; effectiveChannelDelta: number; snapGuideTime: number | null; placements: Record<string, ClipVisualPlacement>; overwrittenIds: string[]; hasConflict: boolean; blockedByLock: boolean; }`
   - `export function computeDragPreview(input: DragPreviewInput): DragPreviewResult`
     - Computes snapped `effectiveDeltaSeconds` (evaluating dragged group leading/trailing + anchor edges against non-dragged clips, playhead, markers, and `0.0s` via `computeMagneticSnap`).
     - Simulates `moveClipsBatch` against `manifest` to produce live `placements` for **both** dragged clips and any displaced/trimmed neighbors, so Misa can render smooth real-time push/expand/overwrite previews before drop.
   - `export interface MarqueeRect { startTime: number; endTime: number; channelMin: number; channelMax: number; }`
   - `export function hitTestMarqueeClips(manifest: ProjectManifest, rect: MarqueeRect): string[]` — returns IDs of all clips whose `[timelineStart, timelineStart + duration]` intersects `[startTime, endTime]` and whose resolved channel is within `[channelMin, channelMax]`, ignoring hidden tracks.
   - `export function computeCursorAnchoredZoom(params: { currentZoom: number; nextZoom: number; scrollLeft: number; cursorOffsetPx: number; }): { zoom: number; scrollLeft: number }` — pure math keeping the timeline timestamp under the mouse cursor pinned when zooming with `Ctrl/Cmd+Wheel`.

4. **`src/store/useEditorStore.ts`**:
   - Default `overlapMode`: change initial default from `"expand"` to `"shuffle"` (Push — never overrides clips on drop).
   - **Video-up / Audio-down track ordering**: ensure `addVideoTrack` inserts new video tracks in the upper visual group (above audio tracks) and `addAudioTrack` appends audio tracks in the lower audio group (below all visual tracks), keeping `order` contiguous and `channel` values consistent. Also export a tiny pure helper `isAudioTrack(track: Track, clips?: readonly Clip[]): boolean` (in `src/engine/timelineDrag.ts`) so both engine and UI partition Video (top) vs Audio (bottom) identically!
   - `toggleClipSelection(clipId: string): void` — toggles a single clip in/out of `selectedClipIds` (for `Ctrl/Cmd+Click`), updating `activeClipId` cleanly.
   - `moveClip(clipId, newStart, opts?)` and `moveClipAndChannel(clipId, newStart, channel, opts?)` — accept `opts?: { applyOverlap?: boolean; overlapMode?: OverlapMode }`, and resolve overlap cleanly when `applyOverlap: true`.
   - `moveClipsBatch(clipIds: readonly string[], deltaSeconds: number, channelDelta?: number, opts?: { applyOverlap?: boolean; overlapMode?: OverlapMode }): void` — commits the entire multi-clip move + overlap resolution as **one** Undo history entry via `commitNormalizedManifest`.

5. **`src/hooks/useKeyboardShortcuts.ts`**:
   - Add `Ctrl/Cmd+A` → `store.selectAllClips()` (only when `!isEditableTarget(event.target)`).
   - Add `Escape` → `store.clearSelection()` when `selectedClipIds.length > 0` (only when `!isEditableTarget(event.target)` and `!event.defaultPrevented`, so an active drag or modal that handles `Escape` first wins!).

### Light Definition of Done
- TDD unit tests written and passing for every new/modified function and all relevant Review Focus items (`timelineDrag.test.ts`, `playbackClock.test.ts`, `timelineOps.test.ts`, `useEditorStore.test.ts`, `useKeyboardShortcuts.test.tsx`).
- `npx tsc --noEmit` and `npx vitest run` pass with 0 errors and 0 regressions.
- Committed cleanly on `feat/studio-timeline-engine` and reported to L.

---

## 6. Task 2 — Misa (Frontend / Timeline & Studio UI + Performance)

**Branch / worktree:** `feat/studio-timeline-ui` (`../AiVideoEditor-misa-v3`, branched from `main` after Light's branch merges)

**Owned files (ONLY Misa edits these):**
- Modify: `src/index.css`
- Create: `src/components/timeline/PlayheadOverlay.tsx`
- Modify: `src/components/timeline/TimelinePanel.tsx`
- Modify: `src/components/timeline/TrackRow.tsx`
- Modify: `src/components/timeline/ClipBlock.tsx`
- Modify: `src/components/timeline/TimeRuler.tsx`
- Modify: `src/components/timeline/TimelineToolbar.tsx`
- Modify: `src/components/preview/PreviewPanel.tsx`
- Modify: `src/components/preview/TransportBar.tsx`
- Modify: `src/components/preview/VideoStage.tsx`
- Modify / expand tests:
  - `src/components/timeline/__tests__/ClipBlock.test.tsx`
  - `src/components/timeline/__tests__/TimelinePanel.test.tsx`
  - `src/components/timeline/__tests__/TimelineToolbar.test.tsx`
  - `src/components/timeline/__tests__/TimeRuler.test.tsx`
  - `src/components/preview/__tests__/PreviewPanel.test.tsx`

### Deliverables

1. **Remotion Studio Look, Video-Up / Audio-Down Layers, Clip Frame & Audio Visuals (`src/index.css`, `TimelinePanel.tsx`, `TrackRow.tsx`, `ClipBlock.tsx`, `TimeRuler.tsx`)**:
   - **Remotion Studio color tokens in `src/index.css`**: update `--track-motion`, `--track-acut`, `--track-bcut`, `--track-voice` and their `-fill` tokens to Remotion Studio's crisp dark-studio palette (Remotion Blue `#0b84f3` for primary video/A-cut, Sky/Indigo `#38bdf8`/`#6366f1` for Motion GFX, Cyan/Amber `#22d3ee`/`#f59e0b` for B-cut/overlays, and Remotion Emerald `#10b981` for Audio/Voice tracks) with high-contrast white/crisp labels (`>= 4.5:1`) and refined rounded Remotion-style clip styling.
   - **Video UP / Audio DOWN**: partition rendered tracks in `TimelinePanel.tsx` using Light's `isAudioTrack` helper so all video/visual tracks sit cleanly in the **top section** and all audio/voice tracks sit in the **bottom section**, separated by a slim, crisp **Video / Audio section divider** bar (`data-testid="timeline-av-divider"`).
   - **Clip frame & audio presentation**:
     - Show frame numbers on `TimeRuler` alongside time labels (e.g. Remotion-style crisp frame ticks + timecode/frame pill).
     - Show crisp **frame span / duration readout** on clips (e.g. `0–90f` or `90f · 3.0s`) and subtle frame-strip/filmstrip visual framing on video clips (`movie`/`motion`/`image`), while audio clips (`sound`/`voice`) display clean Remotion-style high-contrast emerald waveforms (single memoized SVG `<path>` or cached Canvas) and movie clips with audio show a subtle bottom audio-strip cue.
   - **Zero Browser Feel**: add `.studio-no-select` (`user-select: none; -webkit-user-select: none;`) on the timeline workspace and drag surfaces, while ensuring `<input>`, `<textarea>`, `[contenteditable]`, and chat/code areas remain freely selectable. Disable accidental native HTML ghost-drag on clips (`draggable={false}` / `onDragStart` prevented on clip chrome) while preserving Media Bin HTML5 drop onto track lanes.

2. **Zero-Lag 60fps Playback & Render Isolation (`PlayheadOverlay.tsx`, `TimelinePanel.tsx`, `TimeRuler.tsx`, `TimelineToolbar.tsx`, `TransportBar.tsx`, `PreviewPanel.tsx`, `VideoStage.tsx`)**:
   - Remove `useEditorStore((s) => s.currentTime)` from `TimelinePanel`, `TrackRow`, `ClipBlock`, `TimelineToolbar` root, `TransportBar` root, and `PreviewPanel` root.
   - `PlayheadOverlay.tsx` subscribes via `subscribeCurrentTime` and moves both the 1px vertical playhead line and the ruler timecode pill via direct DOM `style.transform = translate3d(...)` and `textContent` updates (0 React re-renders per frame; also stays accurate on initial render & zoom changes).
   - `TimeRuler.tsx` renders static ticks in a memoized layer (Canvas 2D or memoized tick strip that ONLY recomputes on `zoom`/`duration` changes) and handles pointer-captured smooth rAF scrubbing.
   - Extract tiny leaf components `<LiveTimecode />` (in `TimelineToolbar.tsx`), `<TransportTimecode />` & `<TransportFrameInput />` (in `TransportBar.tsx`), and `<ActiveClipCountBadge />` & `<FullscreenScrubber />` (in `PreviewPanel.tsx`) so playback ticks never re-render toolbars, modals, or buttons.
   - Wrap `TrackRow` and `ClipBlock` in `React.memo` with stable callbacks; replace 48+ `<rect>` waveform SVG nodes in `ClipBlock` with a single memoized `<path>` (or cached Canvas).
   - Audit `VideoStage.tsx` to minimize per-frame allocations / unnecessary re-renders while preserving all existing rendering, compositor, and Select Object marquee features.

3. **Smooth Marquee Selection, Multi-Clip X/Y Drag & Live Non-Override Preview (`TimelinePanel.tsx`, `TrackRow.tsx`, `ClipBlock.tsx`, `TimelineToolbar.tsx`)**:
   - **Marquee box-select**: Pointer-down and drag on empty lane space (in `select` mode) draws a crisp translucent crimson selection rectangle (`data-testid="timeline-marquee"`), live-selects intersecting clips via `hitTestMarqueeClips`, supports `Shift`/`Ctrl`/`Cmd` additive selection, and clears selection on a simple empty click.
   - **Smart click & multi-select**:
     - Plain click on an unselected clip selects only that clip.
     - Plain click on an **already-selected** clip in a multi-selection keeps the group selected so you can immediately drag the whole group; if you release without dragging, it collapses selection to that clip.
     - `Ctrl/Cmd + Click` calls `toggleClipSelection(clip.id)`.
     - `Shift + Click` adds to selection.
   - **Silky pointer-captured X/Y drag**:
     - Uses Pointer Events (`onPointerDown` + `setPointerCapture` where available, with safe mouse/jsdom fallback so existing tests & all browsers work!) throttled via `requestAnimationFrame`.
     - Calls `computeDragPreview(...)` on every animation frame, rendering:
       - Dragged clip(s) moving smoothly in **both X and Y** via `transform: translate3d(dx, dy, 0)` with elevated shadow and live start-time pill.
       - Displaced neighbor clips smoothly sliding via GPU `translate3d(...)` with a short CSS transition (`transform 120ms ease-out`) so the user sees Push / Auto-Track / Overwrite **before** releasing.
       - Active snap guide line and target track highlight.
     - Pressing `Escape` (or `pointercancel`) aborts drag cleanly with zero store commit.
     - On drop, commits via `moveClipsBatch(..., { applyOverlap: true })` in a **single Undo entry**.
   - **Magnetic trim handles**: Wider 8px edge grab zone with crisp 3px visual highlight on hover/select, wired to `computeTrimSnap` with live snap guide + duration pill, and `Escape` cancel.
   - **Toolbar Overlap Mode control**: Compact segmented toggle in `TimelineToolbar.tsx` (`Push` = `shuffle` default, `Auto` = `expand`, `Overwrite` = `overwrite`) so the user always sees and controls overlap behavior.
   - **Wheel & Pan Navigation**: `Ctrl/Cmd + Wheel` zooms anchored to cursor using `computeCursorAnchoredZoom`; `Shift + Wheel` scrolls horizontally; middle-mouse drag or `Alt + Drag` pans timeline smoothly; edge auto-scroll when dragging clips/marquee near scroll edges.

### Misa Definition of Done
- All updated & new component tests pass — including a dedicated render-count test proving `TimelinePanel`, `TrackRow`, and `ClipBlock` do **0** re-renders during `currentTime` playback ticks, plus tests for marquee selection, multi-clip X/Y drag, Push non-override drop + single Undo, `Escape` drag cancel, Ctrl/Cmd toggle, trim snapping, and cursor-anchored zoom.
- `npx tsc --noEmit`, `npx vitest run`, and `npm run build` pass cleanly.
- Visually tested in running dev app (`npm run dev`).
- Committed cleanly on `feat/studio-timeline-ui` and reported to L.

---

## 7. Task 3 — Near (Tester & Reviewer)

- **Review 1:** Review Light's branch `feat/studio-timeline-engine`, run tests, verify all Review Focus invariants, write findings in `REVIEW.md`, report PASS/FAIL to L.
- **Review 2:** Review Misa's branch `feat/studio-timeline-ui`, run tests, launch/inspect the live studio UI (testing drag smoothness, marquee selection, non-override Push drop, multi-clip move, playback smoothness, and text selection inside inputs/chat), write findings in `REVIEW.md`, report PASS/FAIL to L.
- **Final Verification (on merged `main`):** Run full verification gate (`npx tsc --noEmit`, `npx vitest run`, `npm run build`, `cd src-tauri && cargo test`) and report final PASS/FAIL to L.
