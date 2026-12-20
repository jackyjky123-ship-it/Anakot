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
  "tags": ["stat", "counter", "custom"]
}
```

Fields:

- `id`, `name`, `description`, `defaultDuration` (seconds) are required.
- `category`, `modulePath`, `source`, `tags` are optional; `propSchema` defaults
  to `[]`.
- `PropSchemaField`: `key`, `label`, `type` (`"text" | "color" | "number" |
  "boolean" | "select"`), `defaultValue` (string/number/boolean), optional
  `min`, `max`, `step`, `options` (for `select`), `keyframable` (boolean).
- Keep `propSchema` keys in sync with what the module reads from `state.props`.
  Provide a default for each key; `keyframable: true` advertises that a
  `prop.<key>` keyframe track is meaningful for numeric fields.
- `modulePath` must match `motion/<file>.ts`; module source should read props
  with fallbacks equal to `defaultValue`.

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
  `adjustment`, `effect`), `blendMode`, `effect`, `text`, `modifiers`, `crop`,
  `flipX`/`flipY`, non-`bilinear` `filter`, or `saturation`/`multiply !== 1`.
  Pipeline steps:
  1. **Base canvas:** black RGBA `width×height` at `fps`, duration =
     `max(clip.timelineStart + clip.duration)` (or `1`s if empty).
  2. **Per-strip chains (ascending `channel` order):** builds full-frame RGBA
     chains for `movie`, `image`, `color`, and `text` strips with `crop`,
     `flipX`/`flipY`, static `transform` (`x`, `y`, `scale`, `rotation`),
     resampling `filter`, `modifiers` (`brightness_contrast`, `blur`),
     `saturation`, `multiply`, and static `transform.opacity`.
  3. **Effect strips:** resolves 1-input (`glow`, `gaussian_blur`, `speed`) and
     2-input (`crossfade`, `gamma_cross`, `wipe`, `add`, `subtract`,
     `multiply`, `alpha_over`, `alpha_under`, `color_mix`) effects from lower
     channels; consumed inputs are not drawn twice.
  4. **Channel compositing (bottom → top):** composites strips using `overlay`
     (`normal`/`alpha_over`) or `blend` (the other 12 blend modes).
     `adjustment` strips filter and blend the accumulated frame below them.
     `motion` strips gate copies of the rendered PNG overlay sequence
     (`frame_%06d.png` in `<project>/.anakot_overlays/export_<timestamp>/`) to
     each strip's `[timelineStart, timelineStart + duration]` window at its
     channel position.
  5. **Audio:** mixes audio from every non-muted `sound` and `movie` strip on
     any channel (`atrim`, static `volume`, `fadeIn`, `fadeOut`, `adelay`,
     48kHz stereo; `speed` effects chain `atempo` filters in `0.5..=2.0`).
     Video clips without an audio stream are auto-muted automatically.
     `volume` keyframes are NOT applied in export.
  6. **Output:** H.264/AAC MP4 (`yuv420p`, `-movflags +faststart`), optional
     CRF (default `20`).

### What this means for your edits (preview vs export)

| Feature | Preview | Exported MP4 |
| :--- | :---: | :---: |
| Channel-ordered stacking (`channel` 1..N, hidden/muted tracks) | ✅ | ✅ |
| `movie`, `image`, `color`, `text`, `adjustment` strips | ✅ | ✅ (extended path) |
| All 12 `effect` strips (`crossfade`, `gamma_cross`, `wipe`, `add`, `subtract`, `multiply`, `alpha_over`, `alpha_under`, `color_mix`, `glow`, `gaussian_blur`, `speed`) | ✅ | ✅ (extended path; see approximations) |
| All 14 `blendMode`s & `modifiers` (`brightness_contrast`, `blur`) | ✅ | ✅ (extended path) |
| Static strip `transform` (`x/y/scale/rotation/opacity`), `crop`, `flipX`/`flipY`, `filter`, `saturation`, `multiply` | ✅ | ✅ (extended path; ignored on legacy path) |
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

Implications:

- Want an exported transition? Use a native `effect` strip (`crossfade`,
  `gamma_cross`, `wipe`) on a higher channel over the two overlapping inputs,
  or add a short `motion_gfx` graphic overlay. Do not rely on non-motion
  opacity keyframes alone.
- Want an animated camera move that survives export? Non-motion transform
  keyframes are preview-only; express animated graphics with `motion` clips
  and use static transforms/crops/modifiers on footage strips.
- Need exported audio changes? Use static `volume`, `fadeIn`/`fadeOut`, and
  `muted`; split clips for ducking instead of volume keyframes.
- Do not invent unsupported v1 features (Multicam, Meta/Scene/Mask strips,
  retiming keys, proxy/cache settings, compositor node modifiers, or audio
  modifiers).
- The agent should not attempt to invoke the Tauri export command manually;
  the studio's Export button is the normal path (the user decides when to
  render an MP4). Only mention export details when relevant, and warn about the
  preview-only limits and approximations above.

### Overlay frame budget

The export pass renders `ceil(timelineDuration * fps)` PNG frames (capped at
3600 by default → 120s at 30fps). Long timelines with motion clips will be
slow to export. Keep motion_overlay clips focused; if the project is very long,
ensure the export dialog's limit covers the timeline or split the edit.
