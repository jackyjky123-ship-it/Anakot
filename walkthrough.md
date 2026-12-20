# CutCode Studio — Final Walkthrough

CutCode Studio is a Tauri v2 desktop AI video editor built on the **Project-as-Code** model: a workspace is a `project.json` manifest plus a `motion/*.ts` Canvas2D sandbox directory and an `assets/` folder. A Rust `notify` watcher keeps the React UI in bidirectional sync with local desktop AI coding agents (Claude Code, Codex, Antigravity, OpenCode), so both agents and the timeline/properties/keyframe tools can edit the same project.

## Verification Gate

All six required commands pass (run from the repository root unless noted):

| # | Command | Result |
|---|---------|--------|
| 1 | `cd src-tauri && cargo test --offline` | **116 passed**, 0 failed |
| 2 | `cd src-tauri && cargo clippy --all-targets --offline` | **clean** (no warnings) |
| 3 | `npx tsc --noEmit` | **clean** (strict, no unused locals/params) |
| 4 | `npx vitest run` | **195 passed** across 14 test files |
| 5 | `npm run build` | **success** (code-split, no chunk warnings) |
| 6 | `npx tauri build --debug --no-bundle` | **success** (`src-tauri/target/debug/cutcode-studio`) |

## What Was Built (Tasks 1–13)

### Rust backend (`src-tauri/src/`)
- **Models** (`models/`): canonical camelCase contracts (`ProjectManifest`, `Track`, `Clip`, `Keyframe`, agent + TTS types, IPC/event constants).
- **Project workspace & watcher** (`project/`): atomic `project.json` create/open/save (tmp + rename), motion-file read/write with path-traversal and symlink guards, `notify` watcher with SHA-256 echo suppression and debounce.
- **Media & export** (`media/`, `export/`): FFprobe metadata, waveform peak extraction, reference-video storyboard frames, FFmpeg export with progress events.
- **Agent bridge** (`agents/`): provider detection (Claude Code, Codex, Antigravity, OpenCode), interactive PTY sessions via `portable-pty`, one-shot prompt execution with streamed events.
- **TTS** (`tts/`): Gemini 3.8 TTS (`gemini-3.8-flash-lite-tts` default / `gemini-3.8-flash-tts`), 8 voices, vocal tags, disk cache, quota tracking, OS-keychain-backed API key status.
- **Command registration** (`lib.rs`): all **19 Tauri commands** and both managed states (`ProjectWatcherState`, `AgentState`) are registered.

### Frontend engines & store (`src/`)
- Timeline math, razor split, trim, magnetic snapping, keyframes/easing evaluation, and an undo/redo Zustand store (`src/store/useEditorStore.ts`).
- Canvas2D motion sandbox using `sucrase` to compile `motion/*.ts` live, with six built-in templates (`src/templates/builtinTemplates.ts`).
- Single IPC surface (`src/lib/tauriBridge.ts`) with load-bearing browser-preview fallbacks used by Vitest and `npm run dev`.

### Studio UI (`src/components/`)
- **AppShell** (`layout/`): resizable 4-zone layout — TopBar (new/open/save, undo/redo, Template Library), left AI workbench, center preview, right chat + inspector, bottom timeline. Loads an instant in-memory demo project on first launch.
- **Left workbench** (`terminal/`): `xterm.js` PTY terminal for AI agents (launch/stop/clear, provider selector) and Motion Code Viewer (file picker, live compile status, save + hot reload).
- **Center preview** (`preview/`): aspect-locked VideoStage (rAF transport clock, synced video/audio layers, Canvas2D motion overlay, safe zones, drag positioning), TransportBar (timecode, frame stepping, loop, zoom, audio), ExportModal (output path, progress, motion-overlay PNG pass).
- **Right panel** (`chat/`, `properties/`, `tts/`): AiChatPane (provider detection, reference-video chip, context pills, streaming transcript, stop), RightStudioPanel wrapping it above the PropertiesInspector (transform, timing, audio, dynamic template props, ◆ keyframes, easing), and the SpeechModal for Gemini TTS generation onto the Voice track.
- **Timeline** (`timeline/`): four tracks (Motion GFX, B-Cut, A-Cut, Voice) with adaptive ruler, magnetic snapping, trim/drag/razor split, waveforms, and an inline draggable keyframe diamond lane.
- **Template Library Drawer** (`templates/`): searchable slide-over of the six built-in motion templates; inserts a Motion GFX clip at the playhead with default props and selects it.
- **Hooks** (`hooks/`): `useKeyboardShortcuts` (Space, V/C, Ctrl/Cmd+X/C/V, Delete, N, K, +/−/Shift+Z, Ctrl/Cmd+Z/Shift+Z/Y, arrows/Home/End) and `useProjectSync` (external update reconciliation with echo suppression, motion file hot reload, debounced atomic autosave).

## Files Added/Changed in Task 13

- `src-tauri/src/lib.rs` — registers all 19 commands + `AgentState`
- `src/App.tsx` — renders `AppShell`
- `src/components/layout/{TopBar,AppShell}.tsx`
- `src/components/chat/RightStudioPanel.tsx`
- `src/components/templates/TemplateLibraryDrawer.tsx`
- `src/hooks/{useKeyboardShortcuts,useProjectSync}.ts`
- `src/templates/demoProject.ts`
- `src/__tests__/AppIntegration.test.tsx` — 7 integration tests
- `vite.config.ts` — vendor chunk splitting (`xterm`, `sucrase`, `react-vendor`, `icons`)
- `walkthrough.md` — this document

## Integration Test Coverage (`src/__tests__/AppIntegration.test.tsx`)

1. 4-zone shell renders with the instant demo project and all four tracks.
2. Play/pause, razor split via timeline tool, and undo/redo via button + keyboard.
3. Gemini TTS Speech modal opens/closes from the timeline toolbar.
4. Template Library drawer inserts a Motion GFX clip at the playhead.
5. Properties keyframe diamond toggles and dynamic template props edit.
6. External `project.json` watcher update reconciles into the store/UI with no save echo.
7. Watcher motion-file change streams into the Motion Code viewer.

## Manual Verification

1. **Browser preview (fastest):**
   ```bash
   npm run dev            # http://localhost:1420
   ```
   The demo project loads immediately. Try play/pause, split tool (`C`) on a clip, undo (`Ctrl+Z`), Templates → insert, select a clip → edit props/toggle ◆ keyframes, and open Speech from the timeline toolbar.

2. **Desktop app:**
   ```bash
   npm run tauri dev
   ```
   Verify provider detection and terminal launch (requires a provider CLI on `PATH`), New/Open project folder via native dialogs (writes `project.json` and starts the watcher), Save, and Export with FFmpeg on `PATH`.

3. **External AI sync:** with a desktop project open, edit `project.json` or a `motion/*.ts` file in another editor; the timeline/preview/motion viewer update within ~1s and do not bounce saves back.

## Notes / Known Limitations

- The demo project is in-memory; use **New** or **Open** in the desktop app to persist to disk and enable watcher sync.
- `src-tauri/tauri.conf.json` CSP allows only the Gemini TTS origin in addition to local sources; add any new API origin there.
- Media playback relies on the asset protocol scope (`**`) and `convertFileSrc`; keep using the bridge helper.

---

## Addendum — Blender-Style Video Sequencer & Claude Code-Style AI Chat (Tasks 01–10)

### Sequencer Capabilities
- **Arbitrary stacked channels (`channel` 1-based, higher composites on top):** Tracks carry explicit `channel` numbers (derived deterministically from `order` for legacy manifests). Users can add/remove/rename channels (`+` Add Channel, double-click inline rename) and drag strips vertically across channels (`moveClipToChannel`).
- **Strip types:** `movie`, `image`, `sound`, `text`, `color`, `adjustment`, `effect`, and `motion` (`STRIP_TYPES`), all normalized canonically in both TS (`src/engine/normalizeManifest.ts`) and Rust (`src-tauri/src/models/project.rs`).
- **Effect strips (`EFFECT_STRIP_TYPES`):** Single-input (`glow`, `gaussian_blur`, `speed`) and two-input (`crossfade`, `gamma_cross`, `wipe`, `add`, `subtract`, `multiply`, `alpha_over`, `alpha_under`, `color_mix`) with explicit or lower-channel automatic input resolution (`resolveEffectInputs`).
- **Blend modes (`BLEND_MODES`):** 14 modes shared across TS, Canvas2D preview, and FFmpeg export (`normal`, `alpha_over`, `add`, `multiply`, `screen`, `overlay`, `darken`, `lighten`, `soft_light`, `hard_light`, `difference`, `exclusion`, `color_dodge`, `color_burn`).
- **Strip modifiers (`STRIP_MODIFIER_TYPES`):** Stackable `brightness_contrast` and `blur` modifiers on visual and adjustment strips, applied in order.
- **Timeline markers & snapping:** Ruler `MarkerFlag` pins (`Marker` menu + `M` shortcut to add/rename/delete/jump) and `SnapPopover` controls (`Snap to Markers`, `Snap to Current Frame`, `Ignore Muted Strips`).
- **Blender-style right sidebar:** `RightStudioPanel` category rail + `PropertiesInspector` sections (`Time`, `Transform`, `Compositing`, `Effect Strip`, `Text`, `Color`, `Video`, `Modifiers`, plus preserved `Template` and `Audio` sections, keyframe toggles, and clip/track lock enforcement).
- **First-launch demo (`src/templates/demoProject.ts`):** Uses explicit channel numbers (`4..1`), two ruler markers (`Hook` at 3.2s, `Beat` at 5.0s), a live two-input `crossfade` effect strip (`clip-demo-crossfade`), and an outro native `text` strip (`clip-demo-outro-text`).

### Claude Code-Style AI Assistant & Sequencer Skill
- **Left AI chat transcript (`src/components/chat/{AiChatPane,TranscriptRow,CodeTranscriptRow}.tsx`):** Monospace transcript with `>` left-ruled user rows, `⏺ <Provider> · working…/done/error/stopped` assistant rows, `✗` error rows, expandable `⏺ ToolName <summary>` rows, clickable green `⏺ Edit <path>` file chips wired via `WorkbenchOpenFileContext` to switch `LeftWorkbenchPanel` to the `Code` tab and open matching modules in `MotionCodeViewer`, sunken `>` composer, and 5 sequencer-aware starter prompts.
- **AI skill & context (`skills/cutcode-video-editor/`, `src-tauri/src/agents/`):** Added `references/sequencer-and-effects.md` (7 embedded skill files), updated `context_builder.rs` with `Channel N` layout, strip details, markers, and available capabilities, and kept both `AGENT_GUIDE_TEMPLATE` copies in lockstep.

### Documented Export Approximations & Deliberate Omissions
- **Preview vs FFmpeg export approximations (`src-tauri/src/export/filter_graph.rs`):**
  - Legacy manifests without extended features stay byte-for-byte on the original `ffmpeg.rs` pipeline.
  - `drawtext` pre-wraps text using a `font_size * 0.55` glyph-width estimate with `font=Sans` (fontconfig) and exports shadow offset/color without shadow blur.
  - `gamma_cross` uses sRGB `xfade=transition=fade` matching the preview's sRGB lerp.
  - `wipe` maps `single`/`double` angles to the nearest 90° quadrant (`wipeleft/up/right/down`, `slideleft/up/right/down`), `iris` → `circleopen`, `clock` → `radial`.
  - `gblur` maps preview blur radius to `sigma = radius / 2`; `glow` approximates luma bright-pass via per-channel `lutrgb`.
  - `color_mix` uses static `effect.power` (default `0.5`) in export vs progress-varying factor in preview when `power` is unset.
  - Non-normal blend modes blend RGB planes in `gbrap` while preserving top-strip alpha (`c3_expr=B`) and compositing with `overlay`, preventing alpha saturation or padding bleed; effect strips consume inputs only during their `[start, end]` window with `split=N` for shared pads.
- **Deliberate v1 omissions (recorded in `tasks/README.md`):** Multicam/Meta/Scene/Mask/Movie-clip strips, retiming keys, sound/compositor-node modifiers, `Add → Fade`, `Strip → Ripple Delete`, `Snap to All Channels`, and unmodeled inspector sub-fields (`Sound Offset`, color-strip `Width/Height`, `Multiply Alpha`, `Reverse frames`).
