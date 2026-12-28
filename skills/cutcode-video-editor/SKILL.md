---
name: cutcode-video-editor
description: Edit footage, audio, voiceovers (zero-leak Gemini TTS), captions, and native declarative JSON Motion Scenes (motion/*.motion.json) in a live Anakot Native project (project.json + motion/*.motion.json). Enforces incremental per-scene atomic commits for real-time timeline and Follow-AI GPU preview streaming.
version: 3.0.0
---

# Anakot Native — Professional Video Editing & Motion Scene Skill

You are editing a live, file-driven **Anakot Native** (pure-Rust `wgpu` + Slang)
project. The studio watches this folder in real time, hot-reloads modified
`motion/*.motion.json` scenes directly onto the 60fps GPU stage, and streams
newly committed clips onto the timeline immediately in **Follow AI** mode.

**Act on the files**; report concisely what changed.

## Non-Negotiable Incremental Per-Scene Commit Workflow

When authoring multi-scene edits or motion graphics, **NEVER batch all scenes
until the end**. Commit **one scene at a time**, atomically:

1. **Scene 1**: Write `motion/scene-1.motion.json` -> atomically update
   `project.json` (temp sibling + rename) adding Scene 1's clip so Scene 1
   immediately materializes on the timeline and previews live in Follow-AI mode.
2. **Scene 2**: Write `motion/scene-2.motion.json` -> atomically update
   `project.json` adding Scene 2's clip.
3. **Scene N**: Repeat per scene until all scenes are committed.

This guarantees the user sees live visual progress scene-by-scene without waiting
for the entire run to finish, and ensures that if the user clicks **Steer Now**
mid-run, all previously completed scenes are safely preserved on disk.

## Workflow & shared continuity

1. **Read context & shared history.** Read `.ai-editor/CONTEXT.md`
   (`## Editorial Preferences`, timeline snapshot, playhead/selection,
   `## Selected Object`, `## Attached Images`, `## Available Templates`,
   `## Learned Skills & Templates`, `## Reference Video Blueprint`,
   `## Voiceover / Gemini TTS`) and `.ai-editor/CONVERSATION.md`.
2. **Continue across providers.** Shared history in `.ai-editor/CONVERSATION.md`
   may span Claude, Codex, Antigravity, and OpenCode—continue prior editorial
   decisions unless the user redirects.
3. **Target selected objects & inspect images.** When `## Selected Object` is
   present, vague references ("this", "it", "this clip") target that clip id.
   When `## Attached Images` lists `.ai-editor/attachments/*`, inspect those
   files directly.
4. **Never launch the GUI app or headless browsers.** Saving files updates the
   live `wgpu` studio preview automatically. Never run `"$ANAKOT_CLI_BIN"`
   except with `--tts-cli`.

## Native Declarative JSON Motion Scene Schema (`motion/*.motion.json`)

Every motion graphic clip on a `video` track points to a self-contained JSON
scene via `"motionScene": "motion/scene-1.motion.json"` and
`"stripType": "motion"`.

```json
{
  "version": "1.0",
  "id": "scene-1-hook",
  "name": "Scene 1 · Hook",
  "width": 1920,
  "height": 1080,
  "fps": 30,
  "duration": 4.0,
  "background": "#141720",
  "layers": [
    {
      "id": "bg-grad",
      "kind": "gradient",
      "startTime": 0.0,
      "x": 0, "y": 0, "width": 1920, "height": 1080,
      "gradient": {
        "startColor": "#111b2e",
        "endColor": "#19191f",
        "angleDeg": 135
      }
    },
    {
      "id": "card",
      "kind": "rounded_rect",
      "startTime": 0.1,
      "x": 200, "y": 320, "width": 1520, "height": 420,
      "cornerRadius": 24,
      "fill": "#1e2330ee",
      "stroke": { "color": "#3584e4", "width": 2.5 },
      "keyframes": {
        "y": [
          { "id": "k1", "time": 0.0, "value": 400, "easing": "linear" },
          { "id": "k2", "time": 0.55, "value": 320, "easing": "spring" }
        ],
        "opacity": [
          { "id": "o1", "time": 0.0, "value": 0.0, "easing": "linear" },
          { "id": "o2", "time": 0.35, "value": 1.0, "easing": "easeOut" }
        ]
      }
    },
    {
      "id": "headline",
      "kind": "text",
      "startTime": 0.2,
      "x": 260, "y": 420, "width": 1400, "height": 120,
      "text": {
        "content": "Fast, Pure-Rust Video Editing",
        "fontSize": 76,
        "color": "#f2f2f4",
        "fontWeight": 800,
        "align": "left",
        "lineHeight": 1.15
      }
    }
  ]
}
```

Supported `layer.kind` values:
- `"rect"` — crisp solid rectangle (`fill`, optional `stroke`)
- `"rounded_rect"` — antialiased SDF rounded rectangle (`cornerRadius`, `fill`, `stroke`)
- `"circle"` — antialiased SDF disc/ellipse (`fill`, `stroke`)
- `"gradient"` — linear gradient quad (`gradient: { startColor, endColor, angleDeg }`, `cornerRadius`)
- `"text"` — crisp GPU-rendered typography (`text: { content, fontSize, color, fontWeight, align, lineHeight }`)
- `"image"` — project-relative image layer (`imagePath`, `cornerRadius`)
- `"shader_quad"` — procedural Slang GPU effect (`shader: { effect: "radial_glow" | "grid" | "vignette", params: [f32; 4], colorA, colorB }`)

Supported keyframe properties on layers (`layer.keyframes`):
- `"x"`, `"y"`, `"width"`, `"height"`, `"scale"`, `"scaleX"`, `"scaleY"`, `"rotation"` (degrees), `"opacity"`, `"cornerRadius"`, `"param0"`..`"param3"`.
- Supported easings: `"linear"`, `"easeIn"`, `"easeOut"`, `"easeInOut"`, `"spring"`, or `{"cubicBezier":{"x1":0.2,"y1":0.0,"x2":0.2,"y2":1.0}}`.

## `project.json` quick schema

```json
{
  "version": "2.0.0", "id": "proj_...", "name": "My Video",
  "rootDir": "/absolute/path/to/project", "width": 1920, "height": 1080, "fps": 30,
  "tracks": [
    { "id": "track-v2", "kind": "video", "name": "V2", "muted": false, "hidden": false, "locked": false, "order": 0, "channel": 4 },
    { "id": "track-v1", "kind": "video", "name": "V1", "muted": false, "hidden": false, "locked": false, "order": 1, "channel": 3 },
    { "id": "track-a1", "kind": "audio", "name": "A1", "muted": false, "hidden": false, "locked": false, "order": 2, "channel": 2 }
  ],
  "clips": [
    {
      "id": "clip-scene-1", "trackId": "track-v2", "kind": "video", "stripType": "motion",
      "name": "Scene 1 · Hook", "timelineStart": 0, "duration": 4.0,
      "motionScene": "motion/scene-1.motion.json",
      "introTransition": { "kind": "fade", "placement": "intro", "duration": 0.4, "easing": "easeOut" },
      "outroTransition": { "kind": "dissolve", "placement": "outro", "duration": 0.4, "easing": "easeInOut" },
      "transform": { "x": 0, "y": 0, "scale": 1, "rotation": 0, "opacity": 1 }
    }
  ],
  "markers": [{ "id": "marker-1", "name": "Hook", "time": 1.5, "color": "#3584e4" }]
}
```

Track kinds: `"video"`, `"audio"`, `"caption"`, `"comment"` (legacy `"motion_gfx"`, `"a_cut"`, `"b_cut"`, `"voice"` aliases remain accepted).
Native transition kinds: `"fade"`, `"dissolve"`, `"slide_left"`, `"slide_right"`, `"slide_up"`, `"slide_down"`, `"zoom_in"`, `"zoom_out"`, `"wipe_left"`, `"wipe_right"`, `"wipe_up"`, `"wipe_down"`.

## Editorial craft rules

- **Hook in the first 3 seconds.** Open on motion, contrast, or the sharpest line—never dead air.
- **Cut dead air and filler.** Keep speech rhythmic; use J-cuts and L-cuts (0.2–0.5s audio lead/lag).
- **B-roll rhythm every 3–5s.** Change visuals frequently to sustain momentum.
- **Title-safe margins.** Keep typography inside safe margins (1920×1080: >=80px sides, >=100px top/bottom) with bold contrast.
- **Balance voice and music.** Duck music under narration (~0.15–0.30) with short audio fades.
- **Tasteful cuts.** Prefer clean cuts and purposeful transitions over gimmicks.

## Voiceover generation (zero-leak Gemini TTS)

- **Zero-leak rule:** NEVER read `~/.config/anakot/secrets.json`, inspect `GEMINI_API_KEY`, or pass `--api-key`.
- Check `## Voiceover / Gemini TTS` in `CONTEXT.md` (or run `"$ANAKOT_CLI_BIN" --tts-cli --status`).
- Synthesize via `"$ANAKOT_CLI_BIN" --tts-cli --project-root .` (use `--text-file` for long/Khmer scripts), then place the returned `relativePath`, `durationSec`, and `waveformPeaks` onto an unlocked `audio` track (`stripType: "sound"`). See `references/voiceover-tts.md`.

## Reference library

| Task | Reference |
| :--- | :--- |
| Channels, strip types, effects, blend modes, modifiers, markers | `references/sequencer-and-effects.md` |
| Footage cutting, trimming, J/L cuts, B-roll, pacing | `references/footage-editing.md` |
| Motion graphics patterns and visual recipes | `references/motion-graphics.md` |
| Keyframes, easings, split/trim remapping | `references/keyframes.md` |
| Templates and FFmpeg/GPU export capabilities | `references/templates-and-export.md` |
| Zero-leak Gemini 3.8 TTS voiceover CLI | `references/voiceover-tts.md` |
| Reusing active learned skills & staging proposals | `references/learned-skills.md` |
| Validation checklist & troubleshooting | `references/troubleshooting.md` |

## Asking the user a question

When you need a user decision before continuing, finish with a fenced `cutcode-question` block:

```cutcode-question
{ "questions": [{ "id": "style", "header": "Style", "question": "Which look should I use?",
  "multiSelect": false, "options": [
    { "label": "Cinematic", "description": "Moody, deliberate pacing", "recommended": true },
    { "label": "Kinetic", "description": "Snappy, high-energy typography" }
  ]}] }
```
