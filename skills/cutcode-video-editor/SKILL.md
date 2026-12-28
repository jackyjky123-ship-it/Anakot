---
name: cutcode-video-editor
description: Edit footage, audio, voiceovers (zero-leak Gemini TTS), captions, and Canvas2D motion graphics in a live anakot project (project.json + motion/*.ts). Use for cutting, trimming, pacing, AI voiceovers, captions, titles, B-roll, lower thirds, keyframes, template selection, reference-video matching, learned skills, or other timeline edits.
version: 2.2.0
---

# anakot — Professional Video Editing & Motion Skill

You are editing a live, file-driven **anakot** project: the studio watches the
folder and updates the preview as you work. Source of truth is `project.json`
(timeline manifest) + `motion/*.ts` (Canvas2D modules). **Act on the files**;
report exactly what changed.

## Workflow & shared continuity

1. **Read context & shared history.** Read `.ai-editor/CONTEXT.md`
   (`## Editorial Preferences`, timeline snapshot, playhead/selection,
   `## Selected Object`, `## Attached Images`, `## Available Templates`,
   `## Learned Skills & Templates`, `## Reference Video Blueprint`,
   `## Voiceover / Gemini TTS`) and `.ai-editor/CONVERSATION.md`.
2. **Continue across providers.** Shared history in `.ai-editor/CONVERSATION.md`
   may span Claude, Codex, Antigravity, and OpenCode—continue the prior plan
   and decisions unless the user redirects (no provider-native resume flags
   required).
3. **Target selected objects & inspect images.** When `## Selected Object` is
   present, treat vague references ("this", "it", "this object") as targeting
   that exact clip id. When `## Attached Images` lists `.ai-editor/attachments/*`,
   inspect those files directly via file/image tools—never guess from filenames.
4. **Edit atomically & fast.** Read only the target `project.json` / `motion/*.ts`
   files; preserve ids and unrelated edits. Batch edits in parallel; write
   `project.json` atomically (temp sibling + rename) and `motion/*.ts` directly.
5. **Never launch the app or headless browsers.** Saving files updates the live
   studio preview automatically. Never run `"$ANAKOT_CLI_BIN"` except with
   `--tts-cli`, never spin up Chrome/Playwright screenshot scripts, and stay
   inside the project folder.
6. **Quick validate & report.** Check JSON/syntax (`references/troubleshooting.md`),
   then concisely report files changed, clip ids/timestamps, templates used,
   any staged learned-skill proposal, and preview/export approximations.

## Editorial preferences & first-time onboarding

- Check `## Editorial Preferences` in `CONTEXT.md`. Obey `videoFormat` (`16:9` →
  1920×1080, `9:16` → 1080×1920) for canvas sizing, pacing, safe margins, and
  template `aspectRatios`.
- Obey `voiceoverMode`: `tts` → generate narration via zero-leak
  `"$ANAKOT_CLI_BIN" --tts-cli`; `user` → do **not** generate AI TTS, leave
  voiceover tracks and spacing to the user's own recordings.
- On first footage drop or first editing prompt when preferences are incomplete,
  ask for video format (`16:9` vs `9:16`) and voiceover choice (generated TTS vs
  user voiceover) via a `cutcode-question` block unless already specified.

## Editorial craft rules

- **Hook in the first 3 seconds.** Open on motion, a strong visual, or the sharpest line—never a slow fade, countdown, or dead air.
- **Cut dead air and filler.** Remove pauses, false starts, "um/uh", repeated takes, and setup that delays the point; keep speech rhythmic.
- **Use J-cuts and L-cuts.** Offset audio 0.2–0.5s ahead (J-cut) or behind (L-cut) video cuts so scenes flow instead of stopping at each splice.
- **B-roll rhythm every 3–5s.** Change the visual during narration with cutaways, punch-ins, graphics, or reactions; cover jump cuts with B-roll.
- **Clean, readable typography.** Keep titles, captions, and lower thirds in title-safe margins (1920×1080: ≥80px sides, ≥100px top/bottom); use high contrast, bold weights, short lines, legible sizes; never clip text.
- **Balance voice and music.** Dialogue/VO is primary; duck or lower music under speech (roughly 0.15–0.30 clip volume or split around lines), with short audio fades to avoid clicks.
- **Tasteful cuts over gimmicks.** Prefer clean hard cuts and a few motivated dissolves/wipes; never stack transitions or flashy motion on every clip.
- **Fast long-footage rough cuts (>2 min):** Follow `references/long-video-rough-cut.md` — run ONE keyframe-only scan (`ffmpeg -skip_frame nokey` into 2–4 small contact sheets) + `silencedetect`, read at most 8 images total, and NEVER run full-video `cv2.VideoCapture` loops or OCR/pip installs.
- **Cut on action and beats.** Match cuts to movement, gestures, or beats; vary pacing (fast hook, breathing room, clean ending).

## Voiceover generation (zero-leak Gemini TTS)

- **Zero-leak rule:** NEVER read `~/.config/anakot/secrets.json`, inspect `GEMINI_API_KEY`, or pass `--api-key`. Keys stay isolated inside the binary.
- Check `Configured: yes/no` in `CONTEXT.md` (or run `"$ANAKOT_CLI_BIN" --tts-cli --status`). If unconfigured, ask the user to save their Gemini API key in Voice → Speech settings and retry.
- When `voiceoverMode` allows TTS, clean narration text, use UTF-8 `--text-file` for long or Khmer scripts, run `"$ANAKOT_CLI_BIN" --tts-cli --project-root .`, then place `relativePath`, `durationSec`, and `waveformPeaks` on an unlocked `voice` track (`stripType: "sound"`, subtle `fadeIn`/`fadeOut`). Synthesize first so captions/B-roll align to real `durationSec` (`references/voiceover-tts.md`).

## Motion template selection

1. Check `## Available Templates` in `.ai-editor/CONTEXT.md` for `id`, `category`,
   `tags`, `aspectRatios`, `defaultDuration`, `modulePath`, `propSchema`, and
   `previewThumbnail`.
2. Pick the template matching **category/purpose**, **aspect ratio** (16:9,
   9:16, 1:1, …), and **duration**; insert a `motion_gfx` clip with
   `motionModule: "motion/<id>.ts"` and `props` from `propSchema` defaults.
3. If none fits, create `motion/<unique-id>.ts` exporting `render` and register
   a `TemplateMeta` in `project.json.templates[]` (`references/templates-and-export.md`).

## Learned skills & reusable templates

- Consult `## Learned Skills & Templates` in `CONTEXT.md` and
  `.ai-editor/skills/learned/INDEX.md` before inventing new workflows or styles.
- After completing a reusable video or motion task, stage a proposal JSON ONLY
  under `.ai-editor/skills/learned/pending/<runId>-<slug>.json` (using
  `$ANAKOT_RUN_ID`). Never overwrite active files under
  `.ai-editor/skills/learned/`; pending items are not active until accepted.
- Ask the user in your final reply whether to save the staged workflow/template
  as a reusable skill (`references/learned-skills.md`).

## Reference video reverse-engineering

When `.ai-editor/CONTEXT.md` includes `## Reference Video Blueprint`, inspect
the actual `.ai-editor/reference_frames/` JPEGs (never guess from filenames) and
analyze: **shot timing & rhythm** (3s hook, hard cuts vs dissolves), **pacing &
energy** (B-roll rhythm, beat sync), **layout & framing** (title-safe text,
captions), **palette & lighting**, **typography & graphics**, and **audio vibe**.
Rebuild the style as editable timeline clips and `motion/*.ts` modules—never
copy watermarks, faces, logos, or brand assets.

## `project.json` quick schema

```json
{
  "version": "1.0.0", "id": "proj_...", "name": "My Video",
  "rootDir": "/absolute/path/to/project", "width": 1920, "height": 1080, "fps": 30,
  "tracks": [
    { "id": "track-motion", "kind": "motion_gfx", "name": "Motion GFX", "muted": false, "hidden": false, "locked": false, "order": 0, "channel": 4 },
    { "id": "track-bcut", "kind": "b_cut", "name": "B-Cut", "muted": false, "hidden": false, "locked": false, "order": 1, "channel": 3 },
    { "id": "track-acut", "kind": "a_cut", "name": "A-Cut", "muted": false, "hidden": false, "locked": false, "order": 2, "channel": 2 },
    { "id": "track-voice", "kind": "voice", "name": "Voice", "muted": false, "hidden": false, "locked": false, "order": 3, "channel": 1 }
  ],
  "clips": [
    { "id": "clip-intro", "trackId": "track-acut", "kind": "a_cut", "stripType": "movie", "name": "Intro A-Roll",
      "timelineStart": 0, "duration": 5, "sourcePath": "assets/a-cut/intro.mp4", "sourceIn": 1.5,
      "sourceDuration": 12, "volume": 1,
      "transform": { "x": 0, "y": 0, "scale": 1, "rotation": 0, "opacity": 1 } }
  ],
  "markers": [{ "id": "marker-1", "name": "Beat", "time": 3.2, "color": "#F59E0B" }],
  "templates": [], "createdAt": "...", "updatedAt": "..."
}
```

Hard schema rules:
- Use exact **camelCase** keys (`rootDir`, `timelineStart`, `sourcePath`, `sourceIn`, `sourceDuration`, `motionModule`, `fadeIn`, `fadeOut`, `keyframes`, `stripType`, `blendMode`, `colorTag`, `flipX`, `flipY`, `propSchema`, `defaultDuration`, `modulePath`, `defaultValue`).
- Tracks are 1-based sequencer channels (`channel >= 1`; higher `channel` composites on top). `track.kind` is presentation only: `motion_gfx`, `b_cut`, `a_cut`, `voice`, or `channel`.
- Every `clip.trackId` references an existing track; all ids are unique (including nested `metaClips`). Keep `rootDir` on the project folder; never edit locked clips/tracks unless asked.
- `timelineStart >= 0`, `duration > 0` (min 0.05s), `fps > 0`. Times are seconds; keyframe `time` and motion `state.time` are clip-local (0 = clip start).
- Clip fields: `sourcePath`/`sourceIn`/`sourceDuration`, `motionModule`/`props`, `volume`/`muted`/`fadeIn`/`fadeOut`, `transform`, `keyframes`, optional `stripType`, `blendMode`, `effect`, `text`, `modifiers`, `crop`, `flipX`/`flipY`, `filter`, `saturation`, `multiply`, `color`, `colorTag`, `locked`, `notes`, plus extended `metaClips`, `connectedGroupId`, `reverseFrames`, `pan`, `showWaveform`, `soundOffset`, `holdStart`/`holdEnd`, `colorWidth`/`colorHeight`, `multiplyAlpha`, `strobe`.
- Root supports `markers[]`, `previewRange` (`{ enabled, start, end }`), and `colorManagement` (`{ viewTransform, exposure, gamma }`). Details: `references/sequencer-and-effects.md`.

## Motion graphics & keyframes essentials

```ts
export function render(ctx: CanvasRenderingContext2D, state: {
  width: number; height: number; time: number; duration: number;
  progress: number; props: Record<string, string | number | boolean>;
}): void {
  ctx.save(); // deterministic Canvas2D from state.progress/time/props
  ctx.restore();
}
```

- Export a **named `render`** function; a missing export or thrown error shows
  a red `MOTION ERROR` badge. No imports, `require`, React, DOM, network,
  `Math.random()`, or `Date.now`; draw in full project coordinates (`0..width`,
  `0..height`), restore `ctx`, and read props with safe defaults.
- Keyframes live under `clip.keyframes` (`x`, `y`, `scale`, `rotation`,
  `opacity`, `volume`, `prop.<key>`), sorted by clip-local `time`, easings
  `linear`, `easeIn`, `easeOut`, `easeInOut`, `spring` (`references/keyframes.md`).

## Reference library

| Task | Reference |
| :--- | :--- |
| Channels, strip types, effects/transitions, blend modes, all 8 modifiers, meta strips, extended fields, scene settings, markers | `references/sequencer-and-effects.md` |
| Long-video rough cuts (>2 min): fast keyframe-only scan, 2–4 contact sheets, no-OCR/no-OpenCV-loop speed budget, story-arc assembly | `references/long-video-rough-cut.md` |
| Cut/trim/split/ripple/layer footage, J/L cuts, B-roll, audio, captions, transitions, reference matching | `references/footage-editing.md` |
| Canvas2D motion modules, helpers, lower thirds, counters, callouts | `references/motion-graphics.md` |
| Transform/prop/volume keyframes, easings, timing patterns, split/trim remapping | `references/keyframes.md` |
| Built-in/custom templates, `TemplateMeta`, export behavior and approximations | `references/templates-and-export.md` |
| Zero-leak Gemini 3.8 TTS voiceover CLI, script cleanup, Khmer/vocal tags, voice track placement | `references/voiceover-tts.md` |
| Reusing active learned skills & staging pending workflow/template proposals | `references/learned-skills.md` |
| Validation checklist, errors, limits, pitfalls | `references/troubleshooting.md` |

## Capabilities & limits (be accurate)

- **Preview:** applies the 7 visual modifiers (`brightness_contrast`, `blur`,
  `color_balance`, `curves`, `hue_correct`, `white_balance`, `tone_map`) as
  approximate CSS/Canvas filters, plus transforms, crops/flips, `metaClips`,
  `reverseFrames`, holds, `strobe`, `colorWidth`/`colorHeight`, `multiplyAlpha`,
  and approximate `colorManagement`. Preview audio ignores `sound_eq` and
  extended audio fields.
- **Export (FFmpeg):** composites channels, strip types (`movie`/`image`/`color`/
  `text`/`adjustment`/`effect`/`motion`/`meta`), 14 blend modes, 12 effect types,
  all 8 modifiers (visual + audio `sound_eq`), static transforms/crop/flip,
  `reverseFrames`, `holdStart`/`holdEnd`, `strobe`, `colorWidth`/`colorHeight`,
  `multiplyAlpha`, meta flattening, `motion` PNG overlays (validated non-empty),
  and `colorManagement` curves. Exported audio applies `volume`/`fadeIn`/`fadeOut`,
  `pan`, `soundOffset`, holds, `reverseFrames`, `sound_eq`, aligned `speed`
  `atempo`, and master limiting (`alimiter`).
- **Preview-only gaps:** animated non-motion keyframes (transform/`opacity`/
  `volume`) are preview-only (`motion` keyframes export via overlays);
  `previewRange` restricts preview playback only; `showWaveform` toggles
  waveform display; `connectedGroupId` selects groups; **Proxy/cache** controls
  are local UI state only.
- Prefer `effect` strips (`crossfade`, `gamma_cross`, `wipe`) or short
  `motion_gfx` overlays for exported transitions. Do not invent unsupported
  fields or run export unless asked.

## Asking the user a question

When you need a decision before continuing, finish that reply with a fenced
`cutcode-question` block:

```cutcode-question
{ "questions": [{ "id": "style", "header": "Style", "multiSelect": false,
  "question": "Which look should I use?", "options": [
    { "label": "Cinematic", "description": "Moody pacing", "recommended": true },
    { "label": "Playful", "description": "Bright pacing" } ] }] }
```

The studio renders choices as buttons, highlights the recommended option, and
sends the answer back next turn.
