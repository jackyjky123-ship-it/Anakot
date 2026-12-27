# Templates, Clips & Export — anakot

## 1. How motion graphics connect to the timeline

A motion-graphics clip on `track-motion` (kind `motion_gfx`) contains:

```json
{
  "id": "clip-lt-1",
  "trackId": "track-motion",
  "kind": "motion_gfx",
  "name": "Kinetic Lower Third",
  "timelineStart": 1.5,
  "duration": 4,
  "motionModule": "motion/kinetic-lower-third.ts",
  "props": {
    "title": "Sara Chen",
    "subtitle": "Head of Product",
    "label": "INTERVIEW",
    "accentColor": "#38BDF8"
  },
  "transform": { "x": 0, "y": 0, "scale": 1, "rotation": 0, "opacity": 1 },
  "color": "#38BDF8",
  "notes": "Slides in at 1.5s, out at 5.5s"
}
```

Source resolution order (`resolveMotionSource` in `VideoStage.tsx`):

1. Files read from `motion/**/*.ts(x)` (`motionSources` keyed by relative path,
   e.g. `"motion/kinetic-lower-third.ts"`).
2. Manifest `templates[]` metadata matching `clip.motionModule` by
   `modulePath`/basename/id, using the optional `source` field (embedded TS
   source) if the module file is missing.
3. The built-in template catalog by id / module path / basename.

Prefer writing an actual `motion/<id>.ts` file. The `source` field in template
metadata is only a fallback/embedded copy and can become stale.

If no source is found, the preview shows a placeholder tile and reports
`"No motion source found for ..."`. A compile/runtime error shows the red
`MOTION ERROR` badge.

## 2. Built-in templates (6)

All built-ins are stored in `src/templates/builtinTemplates.ts` and are also
injected into the project manifest of new/demo projects as metadata. Their
source is written to `motion/<id>.ts` for `createDemoProject` and inserted by
the Template Library drawer; you can also copy their source into any new module.

| Template id | Name | Category | Default duration | Module path |
| :--- | :--- | :--- | :--- | :--- |
| `kinetic-lower-third` | Kinetic Lower Third | Lower Thirds | 4s | `motion/kinetic-lower-third.ts` |
| `caption-pop` | Caption Pop | Captions | 3s | `motion/caption-pop.ts` |
| `metric-counter` | Metric Counter | Data & KPIs | 4s | `motion/metric-counter.ts` |
| `title-reveal` | Title Reveal | Titles | 5s | `motion/title-reveal.ts` |
| `callout-badge` | Callout Badge | Callouts | 3.5s | `motion/callout-badge.ts` |
| `broll-frame` | B-Roll Frame | Frames | 5s | `motion/broll-frame.ts` |

Prop keys and defaults:

- **`kinetic-lower-third`** — `title` ("anakot"), `subtitle`
  ("AI-native motion graphics, rendered live"), `label` ("Motion GFX"),
  `accentColor` ("#38BDF8").
- **`caption-pop`** — `text` ("This changes everything"), `emphasis`
  ("everything"), `accentColor` ("#F59E0B"), `backgroundColor` ("#0B0D10"),
  `textColor` ("#FFFFFF").
- **`metric-counter`** — `label` ("Monthly Active Users"), `targetValue`
  (128400, number, keyframable), `prefix` (""), `suffix` ("+"), `trend` (12.5,
  keyframable), `trendLabel` ("vs last month"), `decimals` (0..3, default 0),
  `accentColor` ("#38BDF8").
- **`title-reveal`** — `title` ("ANAKOT"), `subtitle` ("EDIT AT THE
  SPEED OF THOUGHT"), `accentColor` ("#38BDF8").
- **`callout-badge`** — `label` ("FEATURED"), `value` ("4K HDR"),
  `accentColor` ("#F59E0B"), `corner` ("top-right" | "top-left" |
  "bottom-right" | "bottom-left").
- **`broll-frame`** — `label` ("B-ROLL"), `accentColor` ("#38BDF8"),
  `position` ("right" | "left" | "center").

To use a built-in template in a project:

1. Ensure `motion/<id>.ts` exists (or copy the catalog source into it because
   a newly created project may not have module files yet).
2. Add the metadata to `project.json.templates[]` if you want it listed in
   `CONTEXT.md`, the Template Library, and the Properties inspector.
3. Insert a `motion_gfx` clip with `motionModule` and `props` overrides.

## 3. Template metadata (`TemplateMeta`)

```json
{
  "id": "custom-stat-card",
  "name": "Custom Stat Card",
  "description": "Accent card with a keyframable number and label",
  "category": "Data & KPIs",
  "defaultDuration": 4,
  "modulePath": "motion/custom-stat-card.ts",
  "propSchema": [
    {
      "key": "label",
      "label": "Label",
      "type": "text",
      "defaultValue": "Subscribers"
    },
    {
      "key": "value",
      "label": "Value",
      "type": "number",
      "defaultValue": 25000,
      "min": 0,
      "step": 100,
      "keyframable": true
    },
    {
      "key": "accentColor",
      "label": "Accent",
      "type": "color",
      "defaultValue": "#38BDF8"
    },
    {
      "key": "align",
      "label": "Alignment",
      "type": "select",
      "defaultValue": "center",
      "options": ["left", "center", "right"]
    }
  ],
  "tags": ["stat", "counter", "custom"],
  "aspectRatios": ["16:9", "9:16", "1:1"],
  "previewThumbnail": "templates/custom-stat-card.png"
}
```

Fields:

- `id`, `name`, `description`, `defaultDuration` (seconds) are required.
- `category`, `modulePath`, `source`, `tags`, `aspectRatios` (e.g.
  `["16:9", "9:16"]`), and `previewThumbnail` (project-relative path or data
  URL) are optional; `propSchema` defaults to `[]`. All new metadata fields are
  additive and legacy templates without them stay valid.
- Each template in `project.json.templates[]` is listed in
  `.ai-editor/CONTEXT.md` under `## Available Templates` with its category,
  tags, aspect ratios, preview thumbnail, module path, and prop schema.
- `PropSchemaField`: `key`, `label`, `type` (`"text" | "color" | "number" |
  "boolean" | "select"`), `defaultValue` (string/number/boolean), optional
  `min`, `max`, `step`, `options` (for `select`), `keyframable` (boolean).
- Keep `propSchema` keys in sync with what the module reads from `state.props`.
  Provide a default for each key; `keyframable: true` advertises that a
  `prop.<key>` keyframe track is meaningful for numeric fields.
- `modulePath` must match `motion/<file>.ts`; module source should read props
  with fallbacks equal to `defaultValue`.

## 3b. Scene settings, extended strip fields & proxy/cache settings

- Root `previewRange`: `{ "enabled": boolean, "start": frame >= 0, "end":
  frame >= start }`. The Scene / Output inspector edits frame numbers
  defaulting to `startFrame`/`endFrame`. When enabled, preview transport maps
  frames to seconds (`frame / fps`), seeks Start/End to the range edges, and
  loops/pauses inside the range; the FFmpeg exporter still renders the full
  timeline, not just this range.
- Root `colorManagement`: `{ "viewTransform": "standard" | "agx" | "filmic",
  "exposure": -10..10, "gamma": 0.1..5 }`. Applied to the final composite in
  both preview and export as approximate exposure/view-transform/gamma curves
  (`standard` + exposure `0` + gamma `1` is identity).
- Extended clip fields: `metaClips` (nested strips for `stripType: "meta"`,
  flattened in preview and export), `connectedGroupId` (editor connected
  selection; triggers extended export path but has no render effect),
  `reverseFrames` (reverses visual playback/frame order in preview and export,
  and exported audio), `pan` (`-2..2`, exported audio only; filter clamps to
  `-1..1`), `showWaveform` (timeline waveform visibility; no render/export
  effect), `soundOffset` (`-10..10`s,
  exported audio only), `holdStart`/`holdEnd` (`>= 0`, visual preview/export
  and exported audio), `colorWidth`/`colorHeight` (`>= 1` px, centered `color`
  strips in preview/export), `multiplyAlpha` (scales alpha by `multiply`),
  `strobe` (`>= 1`, visual preview/export). Preview audio ignores
  `pan`/`soundOffset`/holds/reverse/EQ. See
  `references/sequencer-and-effects.md` §1 for defaults and examples.
- Proxy/cache controls in the inspector are local UI state only today: proxy
  storage (`per_strip`/`project`), resolution checkboxes (25/50/75/100%),
  quality, timecode index, and disk-cache layer toggles are not persisted to
  `project.json`, do not generate proxy media, and do not affect preview/export.

### Adding a custom template — checklist

1. Write `motion/custom-stat-card.ts` exporting `render(ctx, state)`.
2. Optionally add the metadata object to `project.json.templates` (unique id).
3. Insert the clip on `track-motion`, with `"kind": "motion_gfx"`,
   `"trackId": "track-motion"`, `motionModule: "motion/custom-stat-card.ts"`,
   and `props` values.
4. Keep existing template ids and clip ids unchanged unless asked.

## 4. Export behavior (FFmpeg backend)

`export_video` (Rust) builds one deterministic FFmpeg command and selects
between two pipelines automatically:

- **Legacy path** (`has_extended_sequences == false`): used for legacy
  A-cut/B-cut/Voice/Motion manifests with no sequencer extensions. Preserves
  the original behavior: A-cut/B-cut footage is trimmed and scaled/padded
  full-frame (no A/B transforms), followed by the `motion_gfx` PNG overlay
  sequence and mixed audio.
- **Extended channel-ordered path** (`has_extended_sequences == true`):
  triggered automatically whenever the manifest uses `channel` tracks, custom
  channel numbers, non-inferred `stripType` (`image`, `text`, `color`,
  `adjustment`, `effect`, `meta`), `blendMode`, `effect`, `text`, `modifiers`,
  `crop`, `flipX`/`flipY`, non-`bilinear` `filter`,
  `saturation`/`multiply !== 1`, `meta`/`metaClips`, non-empty
  `connectedGroupId`, `reverseFrames`, non-zero `pan`/`soundOffset`,
  `holdStart`/`holdEnd`, `colorWidth`/`colorHeight`, `multiplyAlpha`,
  `strobe > 1`, or `colorManagement` (`previewRange` and `showWaveform` alone
  do not trigger it).
  Pipeline steps:
  1. **Base canvas:** black RGBA `width×height` at `fps`, duration =
     `max(clip.timelineStart + clip.duration)` (or `1`s if empty).
  2. **Per-strip chains (ascending `channel` order):** builds full-frame RGBA
     chains for `movie`, `image`, `color`, and `text` strips with `crop`,
     `flipX`/`flipY`, static `transform` (`x`, `y`, `scale`, `rotation`),
     resampling `filter`, all applied `modifiers` (7 visual filters plus audio
     `sound_eq` on the audio chain), `saturation`, `multiply`,
     `multiplyAlpha`, `reverseFrames`, `holdStart`/`holdEnd`, `strobe`,
     `colorWidth`/`colorHeight`, and static `transform.opacity`. Meta strips
     recursively flatten `metaClips` onto the container channel with inherited
     opacity/mute/blend/reverse state and remapped nested effect inputs.
  3. **Effect strips:** resolves 1-input (`glow`, `gaussian_blur`, `speed`) and
     2-input (`crossfade`, `gamma_cross`, `wipe`, `add`, `subtract`,
     `multiply`, `alpha_over`, `alpha_under`, `color_mix`) effects from lower
     channels; consumed inputs are not drawn twice.
  4. **Channel compositing (bottom → top):** composites strips using `overlay`
     (`normal`/`alpha_over`) or `blend` (the other 12 blend modes).
     `adjustment` strips filter and blend the accumulated frame below them.
     `motion` strips gate copies of the rendered PNG overlay sequence
     (`frame_%06d.png` in `<project>/.ai-editor/export_overlays/<runId>/`) to
     each strip's `[timelineStart, timelineStart + duration]` window at its
     channel position. When active `motion` strips are present and motion
     overlays are enabled, Rust export validates that a non-empty PNG sequence
     exists and fails with a clear error instead of silently rendering black. A
     final `colorManagement` `curves=master` pass is applied to the composite
     when non-identity.
  5. **Audio:** mixes audio from every non-muted `sound` and `movie` strip on
     any channel (`atrim`, static `volume`, `fadeIn`, `fadeOut`, `adelay`,
     `soundOffset`, `holdStart`/`holdEnd`, `reverseFrames`/`areverse`,
     `pan`, `sound_eq` peaking bands, 48kHz stereo float). For `speed` effects,
     audio mirrors the consumed video window (`atrim` source scaled by speed,
     `atempo` factors in `0.5..=2.0`, exact effect-duration `atrim`, then
     volume/fades/holds/timeline `adelay`), while original-speed audio plays
     only for unconsumed windows. Both legacy and extended outputs pass through
     a master 48 kHz stereo float resample + lookahead `alimiter` (`limit=0.95`,
     preventing clipping on summed tracks). Video/sound clips without an audio
     stream are probed (cached per file) and skipped automatically. `volume`
     keyframes are NOT applied in export.
  6. **Output:** H.264/AAC MP4 (`yuv420p`, `-movflags +faststart`), optional
     CRF (default `20`).

### What this means for your edits (preview vs export)

| Feature | Preview | Exported MP4 |
| :--- | :---: | :---: |
| Channel-ordered stacking (`channel` 1..N, hidden/muted tracks) | ✅ | ✅ |
| `movie`, `image`, `color`, `text`, `adjustment` strips | ✅ | ✅ (extended path) |
| All 12 `effect` strips (`crossfade`, `gamma_cross`, `wipe`, `add`, `subtract`, `multiply`, `alpha_over`, `alpha_under`, `color_mix`, `glow`, `gaussian_blur`, `speed`) | ✅ | ✅ (extended path; see approximations) |
| All 14 `blendMode`s & all 8 `modifiers` (visual approximations; `sound_eq` export audio only) | ✅ (7 visual modifiers; `sound_eq` ignored) | ✅ (extended path; see approximations) |
| All 7 visual modifier types (`brightness_contrast`, `blur`, `color_balance`, `curves`, `hue_correct`, `white_balance`, `tone_map`) | ✅ (approximate CSS/Canvas filters) | ✅ (approximate FFmpeg filters) |
| `sound_eq` modifier | ❌ (audio-only; preview audio ignores it) | ✅ (exported audio peaking bands) |
| Static strip `transform` (`x/y/scale/rotation/opacity`), `crop`, `flipX`/`flipY`, `filter`, `saturation`, `multiply` | ✅ | ✅ (extended path; ignored on legacy path) |
| Meta strip container (`stripType: "meta"` + `metaClips`) | ✅ (flattened nested strips) | ✅ (recursively flattened in extended path) |
| `reverseFrames` | ✅ (visual) | ✅ (visual `reverse`; audio `areverse`) |
| `holdStart`/`holdEnd`, `strobe` | ✅ (visual) | ✅ (visual `tpad`/`select`; audio `adelay`/`apad`) |
| `colorWidth`/`colorHeight` | ✅ (centered color raster) | ✅ (centered color source) |
| `multiplyAlpha` | ✅ | ✅ |
| `pan`, `soundOffset` | ❌ (preview audio is basic sync) | ✅ (exported audio) |
| `showWaveform` | Timeline waveform visibility (also respects global Show Waveforms overlay) | ❌ (no render effect) |
| `connectedGroupId` | Editor connected selection/grouping only | ❌ (no render effect; triggers extended path) |
| `previewRange` scene setting | ✅ restricts transport playback and loops/pauses within range; Start/End seek to edges | ❌ (full timeline exported) |
| `colorManagement` scene setting | ✅ (final composite approximate pass) | ✅ (final `curves=master` pass) |
| Proxy/cache controls | UI/settings only (local state; no proxy generation) | ❌ (no proxy/cache execution) |
| Animated `transform`/`opacity` keyframes on non-motion strips | ✅ | ❌ preview-only (static values exported) |
| Static `volume`, `fadeIn`, `fadeOut`, `muted` + `speed` audio `atempo` | ✅ | ✅ |
| `volume` keyframes | ✅ | ❌ preview-only |
| `motion` / `motion_gfx` clip drawing, timing, props, transforms/keyframes | ✅ | ✅ (overlay PNG pass) |
| Custom Canvas2D wipe/flash overlay transitioning shots | ✅ | ✅ (short motion clip) |

### Known export approximations (extended path)

See `references/sequencer-and-effects.md` §9 for full details:

- **Text:** pre-wrapped in Rust using `chars * size * 0.55` over
  `min(frameWidth, wrapWidth)` and rendered via FFmpeg `drawtext` with
  `font=Sans` (fontconfig); `shadow.blur` is not exported (only `dx`, `dy`,
  `color`).
- **Gamma crossfade (`gamma_cross`):** approximated with `xfade=transition=fade`
  in sRGB space (matches preview).
- **Wipe:** `single`/`double` angles snap to nearest 90° quadrant
  (`wipeleft`/`wipeup`/`wiperight`/`wipedown`,
  `slideleft`/`slideup`/`slideright`/`slidedown`), `iris` → `circleopen`,
  `clock` → `radial`.
- **Color mix (`color_mix`):** export uses static `effect.power` (default `0.5`
  if omitted), whereas preview varies with progress when `power` is omitted.
- **Blur & Glow:** blur radius `r` px maps to `gblur` sigma `r / 2` for blur
  modifiers and `gaussian_blur`; `glow` uses a `lutrgb` bright-pass + `gblur`
  sigma `effect.blur` (default `8`) + additive blend.
- **Speed:** video `setpts=PTS/speed`; audio chained `atempo` steps in
  `0.5..=2.0`.
- **Modifiers:** all 8 types apply in export (`eq`, `gblur`, `colorbalance`,
  `curves`, `hue`, `colorchannelmixer`, and audio `equalizer` bands). Preview
  applies the 7 visual types as CSS/Canvas filter approximations and ignores
  `sound_eq`; `maskInfluence` scales effects in both paths. `color_balance`/
  `curves` preview filters summarize RGB tuples and `tone_map`/`white_balance`
  are heuristics, so preview and export are not pixel-identical.
- **Meta strips, reverse, hold/strobe:** export recursively flattens meta
  children, clips them to the container window, and inherits container
  opacity/mute/blend/reverse; `reverse`/`areverse`, `tpad` video holds,
  `adelay`/`apad` audio holds, and `select` every Nth frame for `strobe` are
  approximate temporal mappings.
- **Audio extended fields:** exported audio applies `pan` (clamped `-1..1`),
  `soundOffset`, holds, `reverseFrames`, and `sound_eq`; preview audio is
  basic `HTMLAudioElement` sync and ignores them.
- **Color management:** preview applies approximate exposure/`filmic`/`agx`/
  gamma curves to the final composite (CSS filter fallback), and export uses
  a deterministic 5-point `curves=master` approximation.

Implications:

- Want an exported transition? Use a native `effect` strip (`crossfade`,
  `gamma_cross`, `wipe`) on a higher channel over the two overlapping inputs,
  or add a short `motion_gfx` graphic overlay. Do not rely on non-motion
  opacity keyframes alone.
- Want an animated camera move that survives export? Non-motion transform
  keyframes are preview-only; express animated graphics with `motion` clips
  and use static transforms/crops/modifiers on footage strips.
- Need exported audio changes? Use static `volume`, `fadeIn`/`fadeOut`,
  `muted`, `pan`, `soundOffset`, `reverseFrames`, holds, or `sound_eq`
  modifiers; split clips for ducking instead of volume keyframes. Preview
  audio is basic sync and ignores those extended audio fields.
- Meta strips (`metaClips`), `reverseFrames`, holds, strobe, custom color
  sizes, `multiplyAlpha`, and `colorManagement` export through the extended
  path with the approximations above. `previewRange` restricts preview
  transport playback only and does not trim export. Proxy/cache inspector
  controls are local UI state only — no proxy media is generated or consumed
  by preview or export.
- Do not invent unsupported features (Multicam, Scene/Mask/MovieClip strips,
  retiming keys, compositor node modifiers, or audio effects beyond the
  `sound_eq` modifier).
- The agent should not attempt to invoke the Tauri export command manually;
  the studio's Export button is the normal path (the user decides when to
  render an MP4). Only mention export details when relevant, and warn about the
  preview-only limits and approximations above.

### Overlay frame budget

The export pass renders `ceil(timelineDuration * fps)` PNG frames into a
project-scoped temporary folder under `.ai-editor/export_overlays/<runId>/` and
cleans it up after export. Long timelines with motion clips take longer to
render; keep motion overlay clips focused on the moments where graphics appear.
