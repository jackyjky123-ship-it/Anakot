# Anakot — Modern AI Video Editor Rebuild Plan

> **Lead:** L (Orchestration, `PLAN.md`, merges, final gate)
> **Architect:** Light (`t1d` — OpenCode `DeepSeek V4.1 Flash 1214 Free · max`)
> **Frontend:** Misa (`t1f` — Gemini Neon High)
> **Tester & Reviewer:** Near (`t1g` — Gemini Neon High — strict function-by-function & live runtime audit)

---

## 1. Goal & Product Direction

Transform **Anakot** from its current cluttered, Blender-VSE-style prototype into a **modern, effortless, professional AI desktop video editor** (CapCut Desktop / DaVinci Cut / Screen Studio ergonomics paired with a clean, Cursor-grade AI Co-Editor):

1. **Feels like a real, normal video editor:** Clear Media Bin (import + drag/drop onto timeline), interactive Preview stage (direct click-to-select, drag position, scale handles, crisp transport), fluid Multi-Track Timeline (1-click Split at Playhead, Razor, Trim, Ripple Delete, Duplicate, Magnet Snap, Waveforms, Zoom Slider, Undo/Redo, standard J/K/L/Space/S/V/C shortcuts), and a clean contextual Inspector showing only relevant controls for the selected clip (no dead buttons, no 14-icon Blender rail, no fake Proxy/Cache controls).
2. **First-class AI Chat panel:** Break up the 1,675-line `AiChatPane.tsx` monolith into a sleek, modular AI Co-Editor with live provider/model picker, instant auth/sign-in status, clean message bubbles, collapsible edit/tool summary cards with clickable timeline/file jump chips, interactive choice cards, and a polished composer with Reference Video attachment.
3. **Rock-solid AI Provider bridge:** Audit and fix all 4 local CLI providers (`agy`, `opencode`, `claude`, `codex`) — parallel detection, live model discovery (fixing the 5s timeout and 4 KB output buffer truncation), verified CLI flags & NDJSON streaming parsers, guided login, and clean cancellation/error recovery.
4. **Pro-grade Video Editing AI Skill:** Rewrite the bundled editing skill (`skills/cutcode-video-editor/`) so any connected AI edits like a professional editor (hooks, dead-air cuts, J/L audio overlaps, B-roll rhythm, safe-zone captions, audio balance, intentional pacing, safe atomic `project.json` writes) instead of dumping 438 lines of raw Blender-VSE schema jargon.
5. **Architecture Hooks for Next Phase (Designed Now, Built Later):**
   - **Motion Template Registry:** Standardized template catalog & metadata (`id`, `name`, `category`, `tags`, `aspectRatios`, `defaultDuration`, `propSchema`, `modulePath`) exposed in the UI Templates tab and `.ai-editor/CONTEXT.md` so future custom motion templates can be picked by the user or chosen automatically by AI ("use my intro template here").
   - **Reverse-Engineer-Anything-Video Hook:** Clean reference-video ingestion contract (`ReferenceVideoInfo` + `.ai-editor/reference_frames/` + structured style/pacing breakdown section in `CONTEXT.md` and the skill) ready for full reverse-engineering pipelines later.

### Approved Visual Theme & Design System (Locked by User)
- **Background Palette — Catppuccin Mocha:**
  - Crust (deepest canvas / backdrop): `#11111B`
  - Mantle (sunken / timeline track well / composer): `#181825`
  - Base (primary glass panels): `#1E1E2E` (translucent glass `rgba(30, 30, 46, 0.72)`)
  - Surface0 / Surface1 / Surface2: `#313244` / `#45475A` / `#585B70`
  - Text hierarchy: `#CDD6F4` primary, `#BAC2DE` secondary, `#A6ADC8` muted (all ≥ 4.5:1 contrast)
- **Brand & Interactive Accents — Red & Dark Red:**
  - Primary Red: `#E11D48` (hover `#F43F5E`, Catppuccin Red soft highlight `#F38BA8`)
  - Dark Red / Deep Crimson: `#9F1239` / `#881337` (deep gradient stops, pressed states, subtle crimson ambient glow)
  - Playhead, primary CTA (`Export`, `Send`), active tabs, selected clip borders, and active glass pills use the Red / Dark Red accent system.
- **Typography — JetBrainsMono Nerd Font:**
  - Global UI & mono font stack: `"JetBrainsMono Nerd Font", "JetBrainsMono NFM", "JetBrains Mono Variable", "JetBrains Mono", ui-monospace, monospace` (with `.tabular-nums` for timecodes, frame counters, durations, and scrub inputs).
- **Premium Glassmorphism:**
  - Translucent frosted panels (`backdrop-filter: blur(14px) saturate(130%)`, subtle dark-red/Catppuccin ambient radial backdrop glow behind the 4-zone shell so glass translucency reads clearly, crisp `1px solid rgba(205, 214, 244, 0.10)` top/edge highlights, and soft glass elevation shadows).
  - Glassmorphic buttons & pills (frosted surface fill, subtle top specular hairline, smooth crimson border/glow on hover & active states, zero muddiness or unreadable contrast).

---

## 2. New 4-Zone Studio Layout & Workflow

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ TopBar (40px): [Logo + Project Name]  [New/Open/Save] [Import]  [Undo/Redo]  │
│                [16:9 / 9:16 / 1:1]                                 [Export]  │
├───────────────┬──────────────────────────────────┬───────────────────────────┤
│ Left Rail     │ Center Stage                     │ Right Studio Panel        │
│ (Resizable)   │                                  │ (Resizable, Tabbed)       │
│               │  ┌────────────────────────────┐  │ [AI Chat] [Inspector]     │
│ [Media]       │  │   Interactive Preview      │  │ [Advanced: Term / Code]   │
│ [Text]        │  │   (Direct select/drag/     │  │                           │
│ [Templates]   │  │    scale + safe zones)     │  │ • Provider + Live Model   │
│ [Voice/TTS]   │  └────────────────────────────┘  │ • Clean chat + action     │
│               │  [|< < ▶ > >|  00:12:04  🔊 🔁]  │   cards + choice cards    │
│ Drag to track │                                  │ • Ref Video + Composer    │
│ or + at head  │                                  │                           │
├───────────────┴──────────────────────────────────┴───────────────────────────┤
│ Timeline Toolbar: [V Select][C Razor][S Split][Duplicate][Ripple Del][Snap]  │
│                   [+ Marker]                            [- ━━●━━ +] [Fit]    │
│ Time Ruler (click/drag scrub + markers + playhead cap)                       │
│ ┌──────────┬───────────────────────────────────────────────────────────────┐ │
│ │ V2 Motion│     [Lower Third]             [Kinetic Title]                 │ │
│ │ V1 Video │ [Intro Clip        ][B-Roll Cutaway  ][Outro Clip          ]  │ │
│ │ A1 Voice │ [▁▃▅▇▅▃▁ Voiceover Waveform ▁▄▆█▆▄▂                        ]  │ │
│ └──────────┴───────────────────────────────────────────────────────────────┘ │
│ [+ Add Video Track] [+ Add Audio Track]       Status: shortcuts · 1920×1080  │
└──────────────────────────────────────────────────────────────────────────────┘
```

---

## 3. Git & Workspace Strategy

- **Before creating worktrees:** Preserve the existing 67 modified + 8 untracked files currently in the working tree as a clean checkpoint commit on `main` (nothing deleted or discarded), then commit `PLAN.md` on `main`.
- **Isolated worktrees:**
  - Light worktree: `../AiVideoEditor-light` on branch `feat/providers-and-skill`
  - Misa worktree: `../AiVideoEditor-misa` on branch `feat/modern-editor-ui`
- **Strict zero-overlap file ownership:** Light and Misa never edit the same file.
- **IPC Contract Discipline:** Keep all existing Tauri IPC commands & events backward-compatible (update `src/types/__tests__/contracts.test.ts` cleanly if any contract metadata changes).

---

## 4. Tasks & Ownership

### Task 1 — Light (Architect): AI Provider Audit & Hardening, Pro Video Editing Skill & Future Hooks

**Branch / Worktree:** `feat/providers-and-skill` (`../AiVideoEditor-light`)

**Owned Files (ONLY Light edits these):**
- `src-tauri/src/agents/providers.rs`
- `src-tauri/src/agents/dispatcher.rs`
- `src-tauri/src/agents/context_builder.rs`
- `src-tauri/src/agents/skill.rs`
- `src-tauri/src/agents/mod.rs`
- `src-tauri/src/models/agent.rs`
- `skills/cutcode-video-editor/SKILL.md`
- `skills/cutcode-video-editor/references/**`
- `src/templates/agentGuide.ts`
- `src/lib/aiModels.ts`
- `src/lib/tauriBridge.ts`
- `src/types/agent.ts`
- `src/types/project.ts`
- `src/types/__tests__/contracts.test.ts`

**Scope:**
1. **AI Provider Detection & Live Model Discovery (`providers.rs`, `mod.rs`, `aiModels.ts`, `tauriBridge.ts`):**
   - Parallelize `detect_providers` across the 4 CLIs so startup detection is fast (bounded by the slowest single probe, not the sum).
   - Fix `list_models`:
     - Raise `MODEL_LIST_TIMEOUT` from 5s to 20s (so `opencode models` never times out).
     - Fix `read_pipe` 4 KB truncation bug (allow up to 64 KB for model catalog probes).
     - Add an in-memory TTL cache (5 min) with optional `force_refresh` support so the UI stays snappy.
     - Parse live models accurately for `agy models` (`id\tlabel`) and `opencode models` (including optional `#variant` support like `#max`/`#high`), and refresh stale static fallbacks for `claude` & `codex`.
   - Audit & verify exact CLI invocation flags and `NdjsonParser` event handling for all 4 providers:
     - **Antigravity (`agy`):** Verify live against installed `agy 1.6.4` (`--output-format stream-json --mode accept-edits [--model <m>] --print=<prompt>`).
     - **OpenCode (`opencode`):** Verify live against installed `opencode v2.6.7` (`run --format json --auto [--model <provider/model#variant>] <prompt>`).
     - **Claude Code (`claude`):** Verify flags, `auth status`, `auth login`, and NDJSON parsing with unit tests.
     - **Codex (`codex`):** Verify flags, `login status`, missing-binary install hint, and NDJSON parsing with unit tests.
   - Ensure `listAiModels` and `agentProviderLogin` work reliably through `tauriBridge.ts` (with clean jsdom fallbacks for Vitest).
2. **Pro Video Editing Skill Overhaul (`skills/cutcode-video-editor/`, `skill.rs`, `agentGuide.ts`):**
   - Rewrite `SKILL.md` into a crisp, professional editing manual (~180–220 lines):
     - Editorial craft rules: 3-second hook, cutting dead air/filler, J-cuts & L-cuts (0.2–0.5s audio lead/trail), B-roll rhythm every 3–5s, clean readable typography inside title-safe margins, voice/music balance, tasteful cuts over gimmicky effects.
     - Step-by-step workflow: Read `.ai-editor/CONTEXT.md` → plan the cut → atomic `project.json` write / deterministic `motion/*.ts` → validate IDs/durations/overlaps → report concise timestamped edit summary.
     - Clear **Motion Template Selection** workflow (check available templates in `CONTEXT.md`, pick matching category/aspect ratio, populate `props`, or create reusable template metadata).
     - Clear **Reference Video / Reverse-Engineering** workflow (analyze storyboard frames in `.ai-editor/reference_frames/` for shot timing, layout, palette, typography, and pacing, then rebuild as editable clips/motion modules).
   - Keep deep schema & FFmpeg parity notes cleanly organized in `references/` and sync `SKILL_PROMPT_PREAMBLE` in `skill.rs` and `src/templates/agentGuide.ts`.
3. **Architecture Hooks for Motion Templates & Reverse-Engineer-Video (`project.ts`, `context_builder.rs`):**
   - Enrich `TemplateMeta` (additive optional fields: `category`, `tags`, `aspectRatios`, `previewThumbnail`) in a 100% backward-compatible way.
   - Enrich `.ai-editor/CONTEXT.md` generation in `context_builder.rs` with a structured **Available Templates** section and a **Reference Video Blueprint** section (storyboard frame paths, duration, fps, dimensions, analysis checklist) ready for the upcoming reverse-engineer-video pipeline.

**Definition of Done (Task 1):**
- `cd src-tauri && cargo test` passes 100% (including new unit tests for `providers.rs`, `dispatcher.rs`, `context_builder.rs`, `skill.rs`).
- `cd src-tauri && cargo clippy --all-targets` is clean (0 warnings).
- Live CLI smoke verification documented for `agy` and `opencode` (model listing + NDJSON prompt run + clean stop).
- `npx tsc --noEmit` and `npx vitest run src/types` pass cleanly.
- All changes committed cleanly on `feat/providers-and-skill`.

---

### Task 2 — Misa (Frontend Developer): Modern AI Video Editor UI & Redesigned AI Chat Panel

**Branch / Worktree:** `feat/modern-editor-ui` (`../AiVideoEditor-misa`)

**Owned Files (ONLY Misa edits these):**
- `src/index.css`
- `src/store/useEditorStore.ts`
- `src/hooks/useKeyboardShortcuts.ts`
- `src/components/layout/**`
- `src/components/media/**` (new Media Bin + Text + Templates + Voice left rail)
- `src/components/preview/**`
- `src/components/timeline/**`
- `src/components/chat/**`
- `src/components/properties/**`
- `src/components/terminal/**`
- `src/components/**/__tests__/**`
- `src/__tests__/AppIntegration.test.tsx`

**Scope:**
1. **Modern Catppuccin + Crimson Glass Design System (`src/index.css`, `layout/`):**
   - Implement the approved **Catppuccin Mocha** dark backdrop (`#11111B` crust, `#181825` mantle, `#1E1E2E` base, `#313244` surface0, `#CDD6F4` text) paired with **Red / Dark Red** accents (`#E11D48` primary crimson, `#F43F5E` hover, `#9F1239` / `#881337` deep dark red, `#F38BA8` soft Catppuccin red highlights).
   - Set **JetBrainsMono Nerd Font** (`"JetBrainsMono Nerd Font", "JetBrainsMono NFM", "JetBrains Mono Variable", "JetBrains Mono", ui-monospace, monospace`) as the primary app typography across UI and timecodes.
   - Apply **premium glassmorphism** (`backdrop-filter: blur(...)`, translucent Catppuccin panel surfaces, crisp 1px specular borders, subtle crimson ambient radial depth behind the floating 4-zone workspace, frosted glass buttons & pills with red-dark hover/active glow) while preserving ≥ 4.5:1 text readability everywhere.
   - Slim, focused `TopBar` (40px): Brand + editable Project Name, New/Open/Save dropdown, prominent `+ Import` button, Undo/Redo, Aspect Ratio switcher (`16:9` / `9:16` / `1:1`), and primary Crimson `Export` button.
   - Clean 4-zone resizable `AppShell` with collapsible Left Rail and Right Studio Panel.
2. **Left Assets Rail — Making it Work Like a Normal Video Editor (`src/components/media/`):**
   - **Media tab:** Import video/image/audio files (file dialog + OS drag-and-drop), grid/list of project assets with type badge & duration, **click `+` to insert at playhead OR drag directly onto any timeline track**.
   - **Text tab:** 1-click presets (`Heading`, `Caption / Subtitle`, `Lower Third`, `Callout`) that add a real `text` or `motion` clip at the playhead and immediately focus the Inspector.
   - **Templates tab:** Clean template gallery showing built-in + project templates with category/tags, 1-click "Add to Timeline" and "Ask AI to customize" hook (ready for future template library expansion).
   - **Voice tab:** Direct launcher / panel for Gemini TTS voiceover synthesis that drops generated clips onto the Voice track.
3. **Interactive Preview Stage & Clean Transport (`src/components/preview/`):**
   - Crisp video canvas with aspect ratio frame, safe-zone overlay toggle, zoom (`Fit` / `50%` / `100%`).
   - **Direct canvas manipulation:** Click visual clips/text on the preview to select them; drag to move X/Y; drag corner handles to scale; live position/scale readout.
   - Clean, centered `TransportBar` directly under the preview: Jump Start, Step Back, Play/Pause, Step Forward, Jump End, monospace `MM:SS:FF` timecode + duration, Volume/Mute, Loop Preview Range.
4. **Fluid, Normal Multi-Track Timeline (`src/components/timeline/`, `useEditorStore.ts`, `useKeyboardShortcuts.ts`):**
   - Clean `TimelineToolbar`: Select (`V`), Razor (`C`), **Split at Playhead (`S`)**, Duplicate (`Ctrl+D`), Delete (`Del`), **Ripple Delete (`Shift+Del`)**, Magnet Snap (`N`), Add Marker (`M`), Zoom Slider + Fit (`Shift+Z`), `+ Add Track`.
   - Smooth continuous ruler scrubbing (click & drag across ruler), full-height draggable playhead line, visual audio waveforms, drag clips horizontally (with magnetic snap lines) & vertically across tracks, smooth left/right edge trimming, drag-drop from Media Bin onto tracks, and right-click clip context menu (`Split at Playhead`, `Duplicate`, `Mute`, `Ripple Delete`, `Delete`).
   - Standard NLE keyboard shortcuts (`Space`, `J/K/L`, `V`, `C`, `S`, `N`, `M`, `Delete`, `Shift+Delete`, `Ctrl+D`, `Ctrl+Z`, `Ctrl+Shift+Z`, `←/→`, `Home/End`).
5. **Complete AI Chat Panel Redesign (`src/components/chat/`):**
   - Replace the 1,675-line `AiChatPane.tsx` monolith with clean, focused components:
     - `ChatHeader.tsx`: Compact Provider selector (with live green/amber/gray status dot + guided Sign-In button if logged out), live **Model selector** populated via `listAiModels` (with Refresh + Custom Model support + Settings popover).
     - `ChatMessageList.tsx` & `ChatActionCard.tsx`: Polished conversation stream — crisp user prompts, clean formatted assistant replies, compact collapsible edit/tool action cards showing exact files/clips touched with clickable chips (jump playhead to timestamp or inspect file), streaming thinking/working indicator, and clean retryable error cards.
     - `ChatQuestionCard.tsx`: Clean interactive choice cards for agent questions (`anakot-question` / `cutcode-question`).
     - `ChatComposer.tsx`: Auto-growing prompt box, starter prompt chips for empty chats ("Tighten pacing & cut pauses", "Add captions & hook title", "Match reference video style"), **Reference Video** attachment chip with thumbnail/duration + drag-drop, context toggles (`Playhead`, `Selected Clip`, `Templates`), and Send/Stop button.
   - Move `Live Terminal` (`xterm.js`) and `Motion Code Viewer` into a clean opt-in **Advanced** tab in the Right Studio Panel so power users still have full terminal/code access without cluttering the AI Chat.
6. **Clean Contextual Inspector (`src/components/properties/`, `RightStudioPanel.tsx`):**
   - Retire the 14-icon Blender vertical rail and dead `ProxyCacheTab` / `ViewToolTabs` clutter.
   - Show only clean, relevant sections for the selected clip:
     - Video/Image: Transform (X/Y/Scale/Rotation/Opacity + keyframe diamonds), Crop, Color/Adjustments, Speed, Fade In/Out.
     - Text: Content, Font/Size/Weight/Color, Box/Shadow, Transform.
     - Audio/Voice: Volume, Mute, Fade In/Out, Pan.
     - Motion/Template: Dynamic template props + Transform + "View Code" shortcut.
     - No selection: Clean Project Settings (Resolution, Aspect Ratio, FPS).

**Definition of Done (Task 2):**
- `npx tsc --noEmit` passes with 0 errors.
- `npx vitest run` passes 100% (all updated & new component/store/integration tests).
- `npm run build` succeeds cleanly.
- Verified visually and interactively in live dev server (`npm run dev`): every button/menu/shortcut works, zero dead controls, zero console errors, clean layout at both `1280×800` and `1920×1080`.
- All changes committed cleanly on `feat/modern-editor-ui`.

---

### Task 3 — Near (Tester & Reviewer): Deep Function-by-Function Review & Live Verification

**Review Targets:**
1. Light's branch (`feat/providers-and-skill`) — every provider function, timeout/cache/pipe-buffer edge case, NDJSON parser event, live `agy` & `opencode` execution, skill accuracy & sync.
2. Misa's branch (`feat/modern-editor-ui`) — every UI control, timeline action (import, drag-drop, split, trim, ripple delete, undo/redo, snap, markers), preview manipulation, AI chat provider/model switching, streaming/stop/error handling, Inspector controls, empty/bad inputs, and keyboard shortcuts.

**Output:**
- Structured findings in `REVIEW.md` (file, exact reproduction steps, expected vs actual, severity: Blocker / Major / Minor).
- Explicit verdict: **PASS** or **FAIL** per branch (up to 2 fix/review rounds per branch).

---

### Task 4 — L (Lead): Integration, Merge & Final Gate

1. Merge approved `feat/providers-and-skill` and `feat/modern-editor-ui` into `main` and resolve any boundary wiring (e.g., connecting Misa's `ChatHeader` live model selector to Light's enhanced `listAiModels` response if signatures differ).
2. Run the full verification gate on `main`:
   - `cd src-tauri && cargo test`
   - `cd src-tauri && cargo clippy --all-targets`
   - `npx tsc --noEmit`
   - `npx vitest run`
   - `npm run build`
   - `npx tauri build --debug --no-bundle`
3. Have **Near** run a final end-to-end verification pass on merged `main` (including live app launch & provider test).
4. Report final summary to user: Done, Not Done, and Next Step (Motion Template Library + Reverse-Engineer-Anything-Video).

---

## 5. Phase 2 — Zero-Leak AI Voiceover Generation Skill (Gemini 3.8 TTS)

### Goal
Allow Anakot's embedded AI Assistant (`agy`, `opencode`, `claude`, `codex`) to generate professional voiceovers using the user's already-configured Gemini API key (`~/.config/anakot/secrets.json` or `GEMINI_API_KEY`) with **strict zero-leak credential isolation** — the AI agent can synthesize speech and place clips onto the timeline, while NEVER seeing, printing, logging, or writing the API key anywhere.

### Security Invariants (Non-Negotiable)
1. **No raw key in argv, env dumps, prompts, `CONTEXT.md`, `SKILL.md`, `project.json`, or logs.**
2. `anakot --tts-cli` resolves the key internally in Rust memory (`GEMINI_API_KEY` or `~/.config/anakot/secrets.json` `0600`), **rejects any `--api-key` flag**, and **scrubs any resolved key substring from all stdout/stderr/error messages** before output.
3. `--status` and `CONTEXT.md` expose **only** boolean configured status (`configured: true/false`, `source: "secrets_file" | "env" | "none"`) — **not even the masked key**.
4. When a key is saved in `secrets.json`, `dispatcher.rs` removes `GEMINI_API_KEY` from the child AI agent process environment so the agent cannot inspect it via `env`.
5. `SKILL.md` and `references/voiceover-tts.md` explicitly forbid reading `~/.config/anakot/secrets.json` or inspecting `GEMINI_API_KEY`.

### Task 5 — Light (Architect): Zero-Leak `anakot --tts-cli` + Context + Voiceover Skill

**Branch / Worktree:** `feat/ai-tts-skill-backend` (`../AiVideoEditor-light`)

**Owned Files (ONLY Light edits these):**
- `src-tauri/src/main.rs`
- `src-tauri/src/tts/cli.rs` (NEW)
- `src-tauri/src/tts/mod.rs`
- `src-tauri/src/tts/gemini_client.rs`
- `src-tauri/src/agents/dispatcher.rs`
- `src-tauri/src/agents/context_builder.rs`
- `src-tauri/src/agents/skill.rs`
- `src-tauri/src/project/workspace.rs`
- `skills/cutcode-video-editor/SKILL.md`
- `skills/cutcode-video-editor/references/voiceover-tts.md` (NEW)
- `src/templates/agentGuide.ts`

**Scope:**
1. **Zero-Leak CLI Subcommand (`src-tauri/src/tts/cli.rs`, `main.rs`, `tts/mod.rs`, `gemini_client.rs`):**
   - Early CLI intercept in `main.rs`: if `args[1] == "--tts-cli"`, run `anakot_lib::tts::cli::run_from_args(&args[2..])` and exit without launching the Tauri GUI.
   - Supported flags:
     - `--status` → prints `{"configured":bool,"source":"secrets_file"|"env"|"none"}` (ZERO key characters, not even masked!).
     - `--project-root <dir>` (defaults to `.`)
     - `--text <string>` OR `--text-file <path>` (UTF-8 file input for long multi-line / Khmer scripts)
     - `--voice <Kore|Puck|Charon|Fenrir|Aoede|Leda|Orus|Zephyr>` (default `Kore`, case-insensitive)
     - `--model <gemini-3.8-flash-lite-tts|gemini-3.8-flash-tts>` (default `gemini-3.8-flash-lite-tts`)
     - `--style <string>` (optional `speech_metadata.style`)
     - Explicitly reject `--api-key` / `-k` with a clear security error.
   - Reuses the exact existing `tts::tts_synthesize` pipeline (SHA-256 cache, sentence chunking incl. Khmer `។`/`៕`, v1beta `response_format: { "type": "audio" }`, WAV stitching, 200 waveform peaks, shared daily quota tracking).
   - Add a `scrub_secret(text, secret)` helper applied to all CLI error outputs and `gemini_client.rs` network/API error paths so an API key can never leak even in HTTP/reqwest diagnostics.
   - Output clean single-line JSON on stdout: `{"ok":true,"audioPath":...,"relativePath":...,"durationSec":...,"waveformPeaks":[...],"cached":...,"chunksCount":...,"model":...,"voice":...}` or `{"ok":false,"error":...}` with non-zero exit code on failure.
2. **Dispatcher & Context Integration (`dispatcher.rs`, `context_builder.rs`):**
   - Pass `ANAKOT_CLI_BIN=<std::env::current_exe()>` into child agent runs in `dispatcher.rs`.
   - When `secrets.json` holds a configured key, remove `GEMINI_API_KEY` from the child agent environment (`command.env_remove("GEMINI_API_KEY")`).
   - Add a `## Voiceover / Gemini TTS` section to `.ai-editor/CONTEXT.md` reporting `Configured: yes/no` (never the key or masked key) and the exact `"$ANAKOT_CLI_BIN" --tts-cli` usage recipe.
3. **Bundled Editing Skill (`skills/cutcode-video-editor/`, `skill.rs`, `agentGuide.ts`, `workspace.rs`):**
   - Create `skills/cutcode-video-editor/references/voiceover-tts.md` covering: zero-leak rule (never read `secrets.json` or `GEMINI_API_KEY`), cleaning narration text (strip Markdown `#` headings, code fences, stage directions), Khmer & multilingual guidance, inline vocal tags, `--style`, `--text-file` for long scripts, placing the returned `.wav` onto an unlocked `voice` track (`stripType: "sound"`, `kind: "voice"`, `sourcePath: relativePath`, `duration: durationSec`, `waveformPeaks`, subtle `fadeIn`/`fadeOut`), syncing captions/B-roll to actual spoken duration, and guiding the user to Speech settings when unconfigured.
   - Link `references/voiceover-tts.md` in `SKILL.md`, bundle it in `skill.rs` (`SKILL_FILES` now 8 files + `SKILL_PROMPT_PREAMBLE` + tests), and sync `agentGuide.ts` + `workspace.rs`.

**Definition of Done (Task 5):**
- `cargo test` passes 100% (including new unit tests in `tts::cli`, `gemini_client` secret scrubbing, `context_builder`, `skill`).
- `cargo clippy --all-targets -- -D warnings` clean.
- Live CLI test of `target/debug/anakot --tts-cli --status` and `--api-key` rejection verified.
- Zero raw or masked key material in stdout/stderr/CONTEXT.md/SKILL.md.
- Committed cleanly on `feat/ai-tts-skill-backend`.

---

### Task 6 — Misa (Frontend Developer): AI Voiceover UX & Prompt Hooks

**Branch / Worktree:** `feat/ai-tts-skill-ui` (`../AiVideoEditor-misa`)

**Owned Files (ONLY Misa edits these):**
- `src/components/media/VoiceTab.tsx`
- `src/components/media/__tests__/LeftAssetsRail.test.tsx`
- `src/components/tts/SpeechModal.tsx`
- `src/components/chat/ChatMessageList.tsx`
- `src/components/chat/__tests__/AiChatPane.test.tsx`

**Scope:**
1. **`VoiceTab.tsx`:**
   - Show live Gemini TTS key status (`ttsGetApiKeyStatus()`) — display a clean status badge ("Gemini TTS Ready — shared with AI Assistant · key stays private" when configured, or "Add Gemini API Key to enable Speech & AI Voiceover" when not). Never display the raw key.
   - Add an **"Ask AI to Generate Voiceover"** button that prefills & focuses AI Chat (`requestAiPrompt`) with a clean prompt (e.g., *"Generate a natural voiceover using Charon for my script and place it on the Voice track"*).
2. **`SpeechModal.tsx`:**
   - Add a crisp one-line security note under the API key section noting that the saved key works for both manual Speech generation and the AI Assistant without ever being exposed to AI prompts or project files.
3. **`ChatMessageList.tsx`:**
   - Include a Voiceover starter prompt chip in the empty-state starter suggestions so users immediately discover AI voiceover generation.
4. Update/add Vitest coverage in `LeftAssetsRail.test.tsx` and `AiChatPane.test.tsx`.

**Definition of Done (Task 6):**
- `npx tsc --noEmit`, `npx vitest run`, and `npm run build` all pass cleanly.
- Committed cleanly on `feat/ai-tts-skill-ui`.

---

### Task 7 — Near (Tester & Reviewer): Zero-Leak Security & End-to-End Audit

Audit both `feat/ai-tts-skill-backend` and `feat/ai-tts-skill-ui` specifically for **API key leakage** (argv, stdout, stderr, error messages, `CONTEXT.md`, `SKILL.md`, `project.json`, child env, frontend DOM) plus end-to-end functional correctness of `anakot --tts-cli` (status, cache hit, `--text-file` with Khmer UTF-8, error paths, key scrubbing). Write verdict to `REVIEW.md`.

