# Sequencer, Strips, Effects & Markers — anakot

Use this reference before editing `project.json` when creating or modifying
channels, non-footage strips (`text`, `color`, `image`, `adjustment`, `effect`,
`meta`), blend modes, modifiers (all 8 schema types), crops/flips/filters,
extended strip fields, scene settings (`previewRange`/`colorManagement`), or
timeline markers.

## 1. Model summary

### Channels (`tracks[]`)

- Every entry in `tracks[]` is a sequencer **channel**.
- `channel` is a 1-based positive integer (`1, 2, 3, ...`). **Higher channels
  composite on top of lower channels.**
- `kind` is presentation/styling only:
  `"motion_gfx" | "b_cut" | "a_cut" | "voice" | "channel"`.
  Add new generic tracks with `"kind": "channel"`.
- Legacy manifests may omit `channel`; the app derives it from `order`
  ascending so the top track gets the highest channel (default tracks:
  `motion_gfx` = 4, `b_cut` = 3, `a_cut` = 2, `voice` = 1).
- `hidden: true` excludes the channel from visual rendering and effect inputs.
- `muted: true` silences audio on the channel.
- `locked: true` locks every strip on the channel against edits.

### Strips (`clips[]`)

Every entry in `clips[]` is a sequencer **strip**. In addition to the base
fields (`id`, `trackId`, `kind`, `name`, `timelineStart`, `duration`,
`sourcePath`, `sourceIn`, `sourceDuration`, `motionModule`, `props`,
`transform`, `volume`, `fadeIn`, `fadeOut`, `keyframes`, `notes`), strips
support these optional camelCase fields:

| Field | Type / Wire Values | Default | Notes |
| :--- | :--- | :--- | :--- |
| `stripType` | `"movie" \| "image" \| "sound" \| "text" \| "color" \| "adjustment" \| "effect" \| "motion" \| "meta"` | Inferred from `kind`/`sourcePath` | Explicit strip behavior; `meta` containers group nested strips and flatten them in preview/export |
| `blendMode` | One of 14 `BLEND_MODES` (§4) | `"normal"` | Compositing blend against lower channels |
| `effect` | `{ type, power?, angle?, transition?, blur?, speed?, input1?, input2? }` | `undefined` | Required for `stripType: "effect"` |
| `text` | `{ text, size, color, align, valign?, wrapWidth?, outline?, shadow? }` | `undefined` | Required for `stripType: "text"` |
| `modifiers` | `StripModifier[]` (§5) | `undefined` | Applied in array order |
| `crop` | `{ left, right, top, bottom }` (`0..1` fractions of source) | `{0,0,0,0}` | Source-rect crop before transform |
| `flipX` / `flipY` | `boolean` | `false` | Horizontal / vertical mirror |
| `filter` | `"nearest" \| "bilinear" \| "bicubic"` | `"bilinear"` | Scale/rotation resampling filter |
| `saturation` | `number >= 0` | `1` | Color saturation (`0` = grayscale) |
| `multiply` | `number >= 0` | `1` | RGB color multiplier (`1` = unchanged) |
| `color` | Hex string (e.g. `"#1E293B"`) | `"#000000"` for `color` strips | Fill color for `color` strips; accent color for others. Do **not** add `backgroundColor` |
| `colorTag` | `"none" \| "red" \| "orange" \| "yellow" \| "green" \| "teal" \| "blue" \| "indigo" \| "purple" \| "pink"` | `"none"` | Timeline organization tag |
| `locked` | `boolean` | `false` | Locks the strip against edits/deletion |
| `muted` | `boolean` | `false` | Silences strip audio (`sound`/`movie`) |
| `metaClips` | `Clip[]` | `undefined` | Nested strips for `stripType: "meta"`; each child `timelineStart` is relative to the meta strip start. Preview and export flatten nested strips onto the container channel; a meta's opacity/mute/blend/reverse state is inherited by its children |
| `connectedGroupId` | `string` | `undefined` | Shared group id linking strips for connected selection/editing in the studio; no render/audio effect (a non-empty value selects the extended export path) |
| `reverseFrames` | `boolean` | `false` | Reverses clip-local playback/frame order in preview and export (`reverse` video filter / `areverse` audio), and reverses nested meta timing |
| `pan` | `number` (`-2..2`) | `0` | Stereo audio pan, clamped on normalize. Applied to exported audio (`pan` filter, clamped `-1..1` in the filter); preview audio ignores it |
| `showWaveform` | `boolean` | `undefined` | Per-strip timeline waveform visibility preference; `false` hides the strip's waveform. No render/export effect |
| `soundOffset` | `number` (seconds) | `undefined` | Audio offset, clamped `-10..10` on normalize. Applied to exported audio (positive delays placement, negative skips source head); preview audio ignores it |
| `holdStart` / `holdEnd` | `number` (`>= 0`, seconds) | `0` | Frozen lead-in / tail hold, clamped on normalize. Visual preview freezes first/last frame and export uses `tpad` clone; exported audio uses `adelay`/`apad` (hold sums are clamped/scaled to fit the strip). Preview audio ignores holds |
| `colorWidth` / `colorHeight` | `number` (`>= 1`, px) | `undefined` | Optional centered `color` strip dimensions in preview and export; omitted dimensions fill the frame |
| `multiplyAlpha` | `boolean` | `undefined` | When `true`, `multiply` also scales alpha (`0..1`) in preview and export; otherwise only RGB is multiplied |
| `strobe` | `number` (`>= 1`) | `1` | Holds visual frames for every N frames (`fps`-based buckets in preview; `select` every Nth frame in export). Values `<= 1` are identity; preview/export audio is not strobed |

- **Blend opacity is `transform.opacity`** (`0..1`, default `1`, Blender's
  `blend_alpha`). Do not add a separate top-level `opacity` or `blendAlpha`
  field.
- When `stripType` is omitted on legacy clips, it is inferred as:
  `kind === "motion_gfx"` → `"motion"`, `kind === "voice"` → `"sound"`,
  image file extension on `sourcePath` → `"image"`, otherwise `"movie"`.

### Scene settings (`previewRange`, `colorManagement`)

Root-level optional settings on `project.json`:

```json
"previewRange": { "enabled": true, "start": 30, "end": 150 },
"colorManagement": {
  "viewTransform": "agx",
  "exposure": 0.5,
  "gamma": 1.1
}
```

- `previewRange`: `enabled` (boolean), `start >= 0`, `end >= start`.
  Normalization clamps `start`/`end`. The Scene / Output inspector edits frame
  numbers defaulting to `startFrame`/`endFrame`. When enabled, preview
  transport converts frames to seconds (`frame / fps`, clamped to timeline
  duration), seeks Start/End to the range edges, enters the range when playing
  from outside it, and loops or pauses within the range; export still renders
  the full timeline.
- `colorManagement`: `viewTransform` one of `"standard" \| "agx" \| "filmic"`
  (default `"standard"`), `exposure` `-10..10` (default `0`), `gamma` `0.1..5`
  (default `1`). Applied to the final composite in both preview and export:
  preview uses pixel exposure (`2^exposure`), approximate `filmic`/`agx` tone
  curves and output gamma (`out = in^(1/gamma)`, alpha preserved), with a CSS
  filter fallback for partial/fake canvases; export approximates the same pass
  with a final `curves=master`. `standard` + exposure `0` + gamma `1` is
  identity. Both are approximations, not a full linear color-managed pipeline.

### Markers (`markers[]`)

Root-level optional array on `project.json`:

```json
"markers": [
  { "id": "marker-1", "name": "Beat", "time": 3.2, "color": "#F59E0B" }
]
```

- `id` (unique string), `name` (string), `time` (seconds, `>= 0`), optional
  `color` (hex string). Manifest normalization clamps `time >= 0` and sorts
  markers ascending by `time`.

## 2. Strip types & required fields

| `stripType` | Required / Key Fields | Defaults & Behavior |
| :--- | :--- | :--- |
| `movie` | `sourcePath` (`assets/...`), `sourceIn`, `duration`, `sourceDuration?`, `transform`, `volume` | Video + optional audio (auto-muted in export if no audio stream). Supports `fadeIn`/`fadeOut`/`muted`. |
| `image` | `sourcePath` (`assets/...` image), `duration`, `transform` | Default duration `4`s when inserted. `sourceIn: 0`. No audio. |
| `sound` | `sourcePath` (`assets/...` audio), `sourceIn`, `duration`, `sourceDuration?`, `volume`, `fadeIn?`, `fadeOut?`, `muted?` | Audio-only; excluded from visual compositing. |
| `color` | `color` (hex string), `duration`, `transform` | Solid color fill (defaults to `"#000000"` if `color` omitted); full-frame unless `colorWidth`/`colorHeight` center a custom raster. |
| `text` | `text: { text, size, color, align, valign?, wrapWidth?, outline?, shadow? }`, `duration`, `transform` | `align`: `"left" \| "center" \| "right"` (default `"left"`); `valign`: `"top" \| "middle" \| "bottom"` (default `"top"`); `wrapWidth`: box width in px; `outline`: `{ width, color }`; `shadow`: `{ dx, dy, blur, color }`. |
| `adjustment` | `duration`, `modifiers?`, `saturation?`, `multiply?`, `blendMode?`, `transform.opacity` | Full-frame pass-through that applies its modifiers, color adjustments, blend mode, and opacity to all channels below it. Transform position/scale/rotation and crop are ignored. |
| `effect` | `effect: { type, ... }`, `duration`, plus lower-channel inputs | Consumes 1 or 2 strips on strictly lower channels (§3). |
| `motion` | `motionModule` (`motion/<name>.ts`), `props?`, `duration`, `transform` | Self-contained Canvas2D module (`references/motion-graphics.md`). |
| `meta` | `metaClips: Clip[]`, `duration`, `transform` | Container grouping nested strips (`metaClips` timings relative to the meta start). Preview flattens children into the channel stack; export recursively flattens children onto the meta container's channel with inherited opacity/mute/blend/reverse state. |

### Meta strip workflow

A meta strip groups one or more clips into a single timeline container:

1. Pick the strips to group. The meta strip's `timelineStart` is the earliest
   child start and its `duration` spans the children.
2. Copy each child into `metaClips[]` with `timelineStart` rebased relative to
   the meta start (`child.timelineStart - metaStart`), keeping unique ids,
   `trackId`, `kind`, transforms, keyframes, and other fields.
3. Replace the original top-level clips with the single `"stripType": "meta"`
   strip. Its children render in preview and in the extended export path;
   `reverseFrames` on the meta strip reverses child local time and toggles child
   reverse state, and child clips are clipped to the container window. Effect
   input references between nested children are remapped by the exporter.
4. You can also unmeta back into top-level clips
   (`timelineStart = meta.timelineStart + child.timelineStart`) when you want
   independent timeline editing.

## 3. Effects cookbook

Exact wire values for `effect.type` (`EFFECT_STRIP_TYPES`, 12 total):

### Two-input effects (require 2 strips on lower channels)

| `effect.type` | Purpose | Optional Parameters |
| :--- | :--- | :--- |
| `crossfade` | Linear dissolve from `input1` to `input2` over effect duration | `power` (preview raises progress as `progress^power`), `input1`, `input2` |
| `gamma_cross` | Gamma-style dissolve from `input1` to `input2` | `power`, `input1`, `input2` |
| `wipe` | Geometric wipe revealing `input2` over `input1` | `transition`: `"single" \| "double" \| "iris" \| "clock"` (default `"single"`); `angle`: degrees (default `0`); `input1`, `input2` |
| `add` | Additive composite (`input1 + input2`) | `input1`, `input2` |
| `subtract` | Subtractive composite (`max(0, input1 - input2)`) | `input1`, `input2` |
| `multiply` | Multiplicative composite (`input1 * input2`) | `input1`, `input2` |
| `alpha_over` | Composites `input2` over `input1` | `input1`, `input2` |
| `alpha_under` | Composites `input1` over `input2` | `input1`, `input2` |
| `color_mix` | Blends `input2` over `input1` by factor | `power`: `0..1` mix factor (set explicitly for preview/export parity; unset uses progress in preview and `0.5` in export), `input1`, `input2` |

### Single-input effects (require 1 strip on a lower channel)

| `effect.type` | Purpose | Optional Parameters |
| :--- | :--- | :--- |
| `glow` | Bright-pass bloom added back over `input1` | `power` (`> 1` sets luma threshold `1 - 1/power`, default threshold `0.5`), `blur` (px, default `8`), `input1` |
| `gaussian_blur` | Gaussian blur over `input1` | `blur` (px, default `8`, clamped `0..100`), `input1` |
| `speed` | Remaps `input1` playback speed | `speed` (`> 0`, default `1`; `2` = 2× faster, `0.5` = half speed), `input1` |

### Input resolution & channel placement rules

1. **Lower channels only:** Inputs must live on non-hidden channels strictly
   below the effect strip (`input.channel < effect.channel`).
2. **Explicit IDs win:** When `effect.input1` (and `effect.input2` for
   two-input effects) are set to valid lower-channel strip IDs, those strips
   are used directly.
3. **Auto-resolution:** Any omitted input slot picks the nearest (highest
   lower channel) active visual strip under the effect strip. (Sound crossfades
   on voice tracks can pair sound strips in preview.)
4. **Consumption & fallback:** Active input strips consumed by a satisfied
   effect are not drawn a second time on their own channels. If an effect is
   missing a required input, the effect is skipped with a diagnostic and the
   lower strips render pass-through.
5. **Channel stack layout:** Place two-input effects on a channel above both
   inputs, e.g.:
   ```text
   Channel 3: effect strip (crossfade, input1="clip-a", input2="clip-b")
   Channel 2: clip-b (incoming clip, overlapping the transition window)
   Channel 1: clip-a (outgoing clip, overlapping the transition window)
   ```
6. **Timing rules:**
   - The effect operates strictly during its own `[timelineStart, timelineStart + duration)` window.
   - `crossfade`, `gamma_cross`, and `wipe` compute normalized progress
     `clamp((t - timelineStart) / duration, 0, 1)` across that window.
   - `speed` remaps source-local time as
     `sourceLocalTime = (t - effect.timelineStart) * speed`.

## 4. Blend modes

Exact wire values for `clip.blendMode` (`BLEND_MODES`, 14 total). All 14 are
supported in both Canvas2D preview and the extended FFmpeg export:

`normal`, `alpha_over`, `add`, `multiply`, `screen`, `overlay`, `darken`,
`lighten`, `soft_light`, `hard_light`, `difference`, `exclusion`,
`color_dodge`, `color_burn`.

- Default is `"normal"`.
- `"normal"` and `"alpha_over"` composite with alpha-aware `source-over` /
  FFmpeg `overlay`; the other 12 apply their matching blend operator.
- Any unknown or misspelled `blendMode` is normalized back to `"normal"`.

## 5. Modifiers

Modifiers live in `clip.modifiers[]` and are applied **in array order** before
strip `saturation`, `multiply`, and `transform.opacity`. Disabled modifiers
(`"enabled": false`) are skipped, and visual modifiers with `maskInfluence` `0`
are no-ops. Every modifier object has:

- `id` (unique non-empty string), `type` (one of the 8 exact wire values below),
  `enabled` (boolean; set `true` explicitly — omitted deserializes as `false`;
  frontend normalization defaults missing `enabled` to `true`). Modifiers
  without a non-empty string `id` are dropped on frontend normalization.
- Optional `name` (display label) and `maskInfluence` (`0..1`, normalized;
  default `1` when set/inserted). `maskInfluence` scales all visual modifier
  effects and exported `sound_eq` gains.
- Type-specific fields below. Normalization clamps `brightness` to `-1..1`,
  `contrast` to `-100..100`, `blur` to `0..100`, RGB tuples to `0..2` per
  component, `hueShift` to `-180..180`, `satShift`/`valShift` to `-1..2`,
  `toneKey` to `0.01..1`, `eqBands` to `-12..12` dB (minimum 3 bands), and
  `maskInfluence` to `0..1`; invalid `whiteColor` falls back to `"#FFFFFF"`;
  unknown modifier types are dropped on load.

Exact wire values for `modifier.type` (`STRIP_MODIFIER_TYPES`, 8 total):

| `type` | Fields, Ranges & Defaults | Preview behavior | Export behavior |
| :--- | :--- | :--- | :--- |
| `brightness_contrast` | `brightness` (`-1..1`, default `0`), `contrast` (`-100..100`, default `0`) | CSS/Canvas `brightness(1 + b) contrast(1 + c/100)` (clamped `>= 0`, scaled by `maskInfluence`) | FFmpeg `eq=brightness=b:contrast=1+c/100` (scaled by `maskInfluence`) |
| `blur` | `blur` (`0..100` px, default `0`; UI insertion default `5`) | CSS/Canvas `blur(Npx)` scaled by `maskInfluence` | FFmpeg `gblur=sigma=N/2` scaled by `maskInfluence` |
| `color_balance` | `lift`, `gamma`, `gain` RGB tuples `[r, g, b]` (each component `0..2`, defaults `[1, 1, 1]`) | Approximate visual filter: tuple averages drive `brightness()`/`contrast()` | FFmpeg `colorbalance` per-channel shadow/midtone/highlight (`rs/gs/bs/rm/gm/bm/rh/gh/bh`) from `(tuple - 1) * maskInfluence` |
| `curves` | `lift`, `gamma`, `gain` RGB tuples `[r, g, b]` (each component `0..2`, defaults `[1, 1, 1]`) | Approximate visual filter: tuple averages drive `brightness()`/`contrast()` | FFmpeg `curves` with deterministic 5-point RGB curves around `(0,0) (0.25,"lift"), (0.5,"gamma"), (0.75,"gain"), (1,1)` |
| `hue_correct` | `hueShift` (`-180..180` degrees, default `0`), `satShift` (`-1..2`, default `0`), `valShift` (`-1..2`, default `0`) | CSS/Canvas `hue-rotate(hue) saturate(max(0, 1 + sat)) brightness(max(0, 1 + val))` scaled by `maskInfluence` | FFmpeg `hue=h=...:s=...` plus `eq=brightness=...` for value shift |
| `white_balance` | `whiteColor` (hex `#RGB`/`#RGBA`/`#RRGGBB`/`#RRGGBBAA`, default `"#FFFFFF"`) | Hex color drives `brightness()`, `saturate()` and warm `sepia()` terms | FFmpeg `colorchannelmixer=rr/gg/bb` from RGB normalized to the brightest channel, scaled by `maskInfluence` |
| `tone_map` | `toneKey` (`0.01..1`, default `0.18`) | Deterministic heuristic around `0.18`: `brightness(1 + 2*(key-0.18))`, `contrast(1 + (key-0.18))` | FFmpeg `eq=brightness=...:contrast=...` heuristic from `(0.18 / toneKey)` exposure around `0.18` |
| `sound_eq` | `eqBands` (`number[]`, default `[0, 0, 0, 0, 0]`; UI shows Low/Mid/High bands clamped `-12..12` dB) | No visual effect (audio-only; preview audio ignores it) | Chained FFmpeg peaking `equalizer` filters on exported audio (band frequencies depend on band count; gains scaled by `maskInfluence`) |

Important: all 8 modifier types round-trip through `project.json`, are editable
in the inspector, and are applied by the extended export pipeline. Preview
applies the 7 visual modifier types as CSS/Canvas filters and ignores `sound_eq`;
export applies all 8 (7 visual filters plus audio equalization). Both preview
and export are deterministic approximations, not pixel-identical Blender
implementations. Visual modifiers on a clip also require the extended export
path (any non-empty `modifiers` array triggers it).

## 6. Markers

Markers live at the top level of `project.json` in `markers[]`:

- **Add:** append `{ "id": "marker-<unique>", "name": "Beat", "time": 3.2, "color": "#F59E0B" }`.
- **Rename:** update `name` while keeping `id` stable.
- **Move:** update `time` (must be finite and `>= 0`).
- **Delete:** remove the matching marker object by `id`.

## 7. Safe editing rules

1. **Atomic writes:** write `project.json` to a temporary sibling file and
   rename it over `project.json`.
2. **Unique IDs:** every track, clip, modifier, keyframe, and marker must have
   a unique `id`.
3. **Valid timing:** `timelineStart` and `duration` must be finite with
   `timelineStart >= 0` and `duration > 0` (practical minimum `0.05`s).
4. **Source bounds:** for `movie` and `sound` strips, keep `sourceIn >= 0` and
   `duration <= sourceDuration - sourceIn` whenever `sourceDuration` is known.
5. **Respect locks:** never edit, move, trim, or delete a clip with
   `locked: true` or any clip on a track with `locked: true` unless the user
   explicitly asks to unlock it.
6. **Never edit `.ai-editor/`:** `.ai-editor/skills/`, `.ai-editor/CONTEXT.md`,
   and `.ai-editor/AGENT_GUIDE.md` are generated by the studio.
7. **Re-read after studio edits:** always inspect the latest `project.json`
   before patching so user changes in the UI are preserved.

## 8. Worked JSON examples

### A. Add a title text strip at the playhead on a new channel

Track in `tracks[]`:
```json
{
  "id": "track-ch5",
  "kind": "channel",
  "name": "Titles",
  "muted": false,
  "hidden": false,
  "locked": false,
  "order": 4,
  "channel": 5
}
```

Strip in `clips[]`:
```json
{
  "id": "clip-title-1",
  "trackId": "track-ch5",
  "kind": "channel",
  "stripType": "text",
  "name": "Chapter Title",
  "timelineStart": 2.5,
  "duration": 4.0,
  "sourceIn": 0,
  "volume": 1,
  "transform": { "x": 0, "y": 0, "scale": 1, "rotation": 0, "opacity": 1 },
  "text": {
    "text": "Chapter One: Getting Started",
    "size": 72,
    "color": "#FFFFFF",
    "align": "center",
    "valign": "middle",
    "wrapWidth": 1400,
    "outline": { "width": 3, "color": "#0B0D10" },
    "shadow": { "dx": 0, "dy": 4, "blur": 8, "color": "#00000080" }
  }
}
```

### B. Crossfade two clips on channels 1 and 2 with an effect on channel 3

```json
[
  {
    "id": "clip-a",
    "trackId": "track-ch1",
    "kind": "channel",
    "stripType": "movie",
    "name": "Shot A",
    "timelineStart": 0,
    "duration": 5.0,
    "sourcePath": "assets/a-cut/shot-a.mp4",
    "sourceIn": 0,
    "sourceDuration": 10.0,
    "volume": 1,
    "transform": { "x": 0, "y": 0, "scale": 1, "rotation": 0, "opacity": 1 }
  },
  {
    "id": "clip-b",
    "trackId": "track-ch2",
    "kind": "channel",
    "stripType": "movie",
    "name": "Shot B",
    "timelineStart": 4.0,
    "duration": 5.0,
    "sourcePath": "assets/b-cut/shot-b.mp4",
    "sourceIn": 0,
    "sourceDuration": 10.0,
    "volume": 1,
    "transform": { "x": 0, "y": 0, "scale": 1, "rotation": 0, "opacity": 1 }
  },
  {
    "id": "clip-xfade-1",
    "trackId": "track-ch3",
    "kind": "channel",
    "stripType": "effect",
    "name": "Crossfade",
    "timelineStart": 4.0,
    "duration": 1.0,
    "sourceIn": 0,
    "volume": 1,
    "transform": { "x": 0, "y": 0, "scale": 1, "rotation": 0, "opacity": 1 },
    "effect": {
      "type": "crossfade",
      "input1": "clip-a",
      "input2": "clip-b"
    }
  }
]
```

### C. Blend B-roll over A-roll with `screen` at 60% opacity

```json
{
  "id": "clip-broll-screen",
  "trackId": "track-bcut",
  "kind": "b_cut",
  "stripType": "movie",
  "name": "Light Leak Overlay",
  "timelineStart": 1.0,
  "duration": 4.0,
  "sourcePath": "assets/b-cut/light-leak.mp4",
  "sourceIn": 0,
  "sourceDuration": 6.0,
  "volume": 0,
  "muted": true,
  "blendMode": "screen",
  "transform": { "x": 0, "y": 0, "scale": 1, "rotation": 0, "opacity": 0.6 }
}
```

### D. Add a marker at 3.2s

```json
"markers": [
  { "id": "marker-beat-1", "name": "Beat", "time": 3.2, "color": "#F59E0B" }
]
```

### E. Add a Bright/Contrast modifier to a strip

```json
"modifiers": [
  {
    "id": "mod-bc-1",
    "type": "brightness_contrast",
    "enabled": true,
    "name": "Lift exposure",
    "maskInfluence": 1,
    "brightness": 0.12,
    "contrast": 18
  }
]
```

### F. New modifier types (color balance, curves, hue correct, white balance, tone map, sound EQ)

All six remaining wire values are valid `modifiers[]` entries. Preview applies
the five visual types here (`color_balance`, `curves`, `hue_correct`,
`white_balance`, `tone_map`) as approximate filters; export applies all of them
and applies `sound_eq` to exported audio (approximate peaking equalizers):

```json
"modifiers": [
  {
    "id": "mod-cb-1",
    "type": "color_balance",
    "enabled": true,
    "lift": [1.0, 1.0, 1.0],
    "gamma": [1.0, 1.0, 1.0],
    "gain": [1.1, 1.0, 0.9]
  },
  {
    "id": "mod-curves-1",
    "type": "curves",
    "enabled": true,
    "lift": [0.98, 1.0, 1.02],
    "gamma": [1.05, 1.0, 0.95],
    "gain": [1.0, 1.0, 1.0]
  },
  {
    "id": "mod-hue-1",
    "type": "hue_correct",
    "enabled": true,
    "hueShift": 12,
    "satShift": 0.1,
    "valShift": 0.05
  },
  {
    "id": "mod-wb-1",
    "type": "white_balance",
    "enabled": true,
    "whiteColor": "#FFF4E6"
  },
  {
    "id": "mod-tone-1",
    "type": "tone_map",
    "enabled": true,
    "toneKey": 0.18
  },
  {
    "id": "mod-eq-1",
    "type": "sound_eq",
    "enabled": true,
    "eqBands": [2.0, 0.0, -1.5]
  }
]
```

### G. Meta strip grouping two child clips

```json
{
  "id": "meta-1",
  "trackId": "track-ch2",
  "kind": "channel",
  "stripType": "meta",
  "name": "Intro Group",
  "timelineStart": 2.0,
  "duration": 5.0,
  "sourceIn": 0,
  "volume": 1,
  "transform": { "x": 0, "y": 0, "scale": 1, "rotation": 0, "opacity": 1 },
  "metaClips": [
    {
      "id": "inner-title",
      "trackId": "track-ch2",
      "kind": "channel",
      "stripType": "text",
      "name": "Inner Title",
      "timelineStart": 0.0,
      "duration": 2.0,
      "sourceIn": 0,
      "volume": 1,
      "transform": { "x": 0, "y": 0, "scale": 1, "rotation": 0, "opacity": 1 },
      "text": {
        "text": "Chapter One",
        "size": 64,
        "color": "#FFFFFF",
        "align": "center"
      }
    },
    {
      "id": "inner-logo",
      "trackId": "track-ch2",
      "kind": "channel",
      "stripType": "image",
      "name": "Inner Logo",
      "timelineStart": 2.5,
      "duration": 2.5,
      "sourcePath": "assets/refs/logo.png",
      "sourceIn": 0,
      "volume": 1,
      "transform": { "x": 0, "y": 0, "scale": 0.35, "rotation": 0, "opacity": 1 }
    }
  ]
}
```

Meta strips flatten in both preview and the extended export path. Child
`timelineStart` values are relative to the meta strip start; the container's
`transform.opacity`, `muted`, `blendMode`, and `reverseFrames` state are
inherited by children. Prefer top-level strips when you need independent
editing or effect inputs outside the meta container.

### H. Reverse, hold, strobe, and other extended clip fields

```json
{
  "id": "clip-reverse",
  "trackId": "track-acut",
  "kind": "a_cut",
  "stripType": "movie",
  "name": "Reverse Shot",
  "timelineStart": 0.0,
  "duration": 3.0,
  "sourcePath": "assets/a-cut/intro.mp4",
  "sourceIn": 0.0,
  "sourceDuration": 8.0,
  "volume": 0.8,
  "pan": -0.25,
  "showWaveform": true,
  "soundOffset": 0.02,
  "connectedGroupId": "group-intro",
  "reverseFrames": true,
  "holdStart": 0.5,
  "holdEnd": 0.25,
  "strobe": 2,
  "multiplyAlpha": false,
  "transform": { "x": 0, "y": 0, "scale": 1, "rotation": 0, "opacity": 1 }
}
```

For a `color` strip, `colorWidth` / `colorHeight` (px, `>= 1`) center a custom
solid-color raster in preview and export. `reverseFrames` reverses visual
playback/frame order in preview and export and exported audio (`areverse`);
`holdStart`/`holdEnd` freeze the first/last visual frame in preview and use
`tpad` clone in export; `strobe` holds visual frames in N-frame buckets in
preview and uses `select` every Nth frame in export; `multiplyAlpha` scales
alpha by `multiply` when true in preview/export. Exported audio additionally
applies `pan` (clamped `-1..1` in the audio filter), `soundOffset`, and audio
holds (`adelay`/`apad`); preview audio is basic sync and ignores those fields.
`showWaveform` toggles that strip's timeline waveform visibility (hidden when
`false` or the global Show Waveforms overlay is off) with no render/export
effect, and `connectedGroupId` drives connected selection in the editor (and
selects the extended export path) with no render effect.

### I. Scene preview range and color management

```json
"previewRange": { "enabled": true, "start": 30, "end": 150 },
"colorManagement": {
  "viewTransform": "agx",
  "exposure": 0.5,
  "gamma": 1.1
}
```

`previewRange` stores `enabled`, `start >= 0`, and `end >= start`; the Scene /
Output inspector edits frame numbers (defaulting to `startFrame`/`endFrame`).
When enabled, the preview transport maps frames to seconds via `frame / fps`
(clamped to the timeline duration), restarts inside the range when the
playhead is outside it, seeks Start/End to the range edges, and loops or
pauses at the range bounds. The exporter always renders the full timeline — it
does not trim to `previewRange`. `colorManagement`
`viewTransform` is `"standard"`, `"agx"`, or `"filmic"`; `exposure` is `-10..10`;
`gamma` is `0.1..5`. Both preview (final-composite pixel pass, with CSS filter
fallback) and export (final `curves=master`) apply approximate exposure/view
transform/gamma curves; identity is `standard` + exposure `0` + gamma `1`.

## 9. Capabilities & approximations (preview vs export)

When a manifest uses any sequencer extension (`channel` tracks, custom channel
order, explicit non-inferred `stripType`, `blendMode`, `effect`, `text`,
`modifiers`, `crop`, `flipX`/`flipY`, non-`bilinear` `filter`,
`saturation`/`multiply !== 1`, `meta`/`metaClips`, non-empty `connectedGroupId`,
`reverseFrames`, non-zero `pan`/`soundOffset`, `holdStart`/`holdEnd`,
`colorWidth`/`colorHeight`, `multiplyAlpha`, `strobe > 1`, or
`colorManagement`), the FFmpeg exporter automatically runs the channel-ordered
extended pipeline. Legacy manifests without those fields keep the original
legacy export graph unchanged (`previewRange` and `showWaveform` alone do not
trigger the extended path).

Known preview vs export approximations:

- **Text:** FFmpeg `drawtext` has no native word-wrap, so text is pre-wrapped
  using `chars * size * 0.55` over `min(frameWidth, wrapWidth)` and rendered
  with `font=Sans` (fontconfig). `shadow.blur` is ignored in export (only
  `shadow.dx`, `shadow.dy`, and `shadow.color` are exported).
- **Gamma crossfade (`gamma_cross`):** approximated as sRGB linear fade
  (`xfade=transition=fade`) in both preview and export.
- **Wipe transitions:** mapped to FFmpeg `xfade` transition names; `single` and
  `double` angles snap to the nearest 90° quadrant:
  - `single`: `0°` → `wipeleft`, `90°` → `wipeup`, `180°` → `wiperight`, `270°` → `wipedown`
  - `double`: `0°` → `slideleft`, `90°` → `slideup`, `180°` → `slideright`, `270°` → `slidedown`
  - `iris` → `circleopen`, `clock` → `radial`
- **Color mix (`color_mix`):** export uses static `all_opacity` from
  `effect.power` (default `0.5` when unset), while preview varies with effect
  progress when `power` is unset. Always set `effect.power` for exact parity.
- **Blur & Glow:** blur radius `r` px maps to `gblur` sigma `r / 2` for blur
  modifiers and `gaussian_blur`; `glow` uses `lutrgb` bright-pass + `gblur`
  sigma `effect.blur` (default `8`) + additive blend.
- **Speed (`speed`):** video uses `setpts=PTS/speed`; audio chains `atempo`
  filters clamped in `0.5..=2.0` steps.
- **Modifiers:** all 8 modifier types apply in export. Preview applies the 7
  visual types as CSS/Canvas filter approximations (`brightness_contrast`,
  `blur`, `color_balance`, `curves`, `hue_correct`, `white_balance`,
  `tone_map`) and ignores `sound_eq`; export applies the visual types via
  `eq`/`gblur`/`colorbalance`/`curves`/`hue`/`colorchannelmixer` filters and
  `sound_eq` via peaking `equalizer` bands on exported audio. `maskInfluence`
  scales both preview and export effects; `color_balance`/`curves` preview
  filters summarize RGB tuples and are not pixel-identical to export; `tone_map`
  and `white_balance` are deterministic heuristics; preview audio ignores
  `sound_eq`.
- **Meta strips & reverse playback:** preview flattens `stripType: "meta"`
  children from `metaClips` into the channel stack. Export recursively flattens
  meta children onto the container's channel, clips them to the container
  window, remaps nested effect input IDs, and inherits the container's
  opacity/muted/blend/reverse state. `reverseFrames` reverses visual local time
  in preview and uses `reverse` video / `areverse` audio in export; on meta
  containers it reverses child timing and toggles child reverse state.
- **Hold & strobe:** preview freezes `holdStart`/`holdEnd` at the first/last
  source frame and quantizes visual source time in `strobe`-frame buckets
  (`Math.floor(strobe)`); export trims the source by the hold durations, uses
  `tpad` clone for video holds, `adelay`/`apad` for exported audio holds, and
  `select='not(mod(n,N))'` for visual strobe. Hold sums exceeding the clip
  duration are scaled/clamped to fit; strobe/audio timing is approximate.
- **Audio extended fields:** exported audio applies `pan` (filter clamps the
  normalized `-2..2` value to `-1..1`), `soundOffset` (positive delays
  placement, negative skips the source head), `holdStart`/`holdEnd`,
  `reverseFrames`, `sound_eq`, and `speed` `atempo`; preview audio is basic
  `HTMLAudioElement` sync with volume/fades and ignores `pan`, `soundOffset`,
  audio holds, `reverseFrames`, and `sound_eq`.
- **Color management:** preview applies pixel exposure `2^exposure`,
  approximate `filmic` (ACES-fit) / `agx` soft-shoulder curves, and output
  `gamma^(1/gamma)` to the final composite, preserving alpha (CSS filter
  fallback if pixel access is unavailable). Export approximates the same pass
  with deterministic 5-point `curves=master`. These are approximations, not a
  linear color-managed pipeline.
- **Extended render fields:** `colorWidth`/`colorHeight` center a custom color
  raster (preview) / color source (export); `multiplyAlpha` scales layer alpha
  by `multiply` in both. `showWaveform` hides/shows that strip's timeline
  waveform when `false`/`true` (also hidden when the global Show Waveforms
  overlay is off) with no render/export effect; `connectedGroupId` drives
  connected selection in the editor (and forces the extended export path) with
  no render/audio effect.
- **Preview range & transport:** when enabled, `previewRange` restricts the
  preview playback clock to `start / fps .. end / fps` seconds (clamped to the
  timeline duration), entering the range if the playhead starts outside it,
  looping inside it when Loop is on, and pausing at its edge otherwise.
  Transport Start/End seek to the range edges. The Playback Reverse transport
  toggle runs the preview clock backward (HTML media elements pause while
  reversing; use per-strip `reverseFrames` for reversed source playback in
  preview/export). `previewRange` never trims exported output. The inspector's
  proxy/cache controls (per-strip/project storage, 25/50/75/100% resolutions,
  quality, timecode index, disk-cache layers) are local UI state only — they
  are not persisted to `project.json`, generate proxy media, or affect
  preview/export.
- **Keyframes on non-motion strips:** static strip transforms, opacity, blend
  modes, crop, flip, modifiers, and effects export in the extended pipeline,
  while animated `transform`/`opacity`/`volume` keyframes on non-motion strips
  remain **preview-only**. `motion` strip keyframes export via the Canvas2D PNG
  overlay pass.
- **Not implemented in preview/export yet (do not invent fields):** Multicam
  selector, Scene/Mask/MovieClip strips, retiming keys, compositor node
  modifiers, and audio effects beyond the `sound_eq` equalizer modifier.
