# Sequencer, Strips, Effects & Markers — anakot

Use this reference before editing `project.json` when creating or modifying
channels, non-footage strips (`text`, `color`, `image`, `adjustment`, `effect`),
blend modes, modifiers, crops/flips/filters, or timeline markers.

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
| `stripType` | `"movie" \| "image" \| "sound" \| "text" \| "color" \| "adjustment" \| "effect" \| "motion"` | Inferred from `kind`/`sourcePath` | Explicit strip behavior |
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
| `colorTag` | `"none" \| "red" \| "orange" \| "yellow" \| "green" \| "blue" \| "purple"` | `"none"` | Timeline organization tag |
| `locked` | `boolean` | `false` | Locks the strip against edits/deletion |
| `muted` | `boolean` | `false` | Silences strip audio (`sound`/`movie`) |

- **Blend opacity is `transform.opacity`** (`0..1`, default `1`, Blender's
  `blend_alpha`). Do not add a separate top-level `opacity` or `blendAlpha`
  field.
- When `stripType` is omitted on legacy clips, it is inferred as:
  `kind === "motion_gfx"` → `"motion"`, `kind === "voice"` → `"sound"`,
  image file extension on `sourcePath` → `"image"`, otherwise `"movie"`.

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
| `color` | `color` (hex string), `duration`, `transform` | Full-frame solid color fill (defaults to `"#000000"` if `color` omitted). |
| `text` | `text: { text, size, color, align, valign?, wrapWidth?, outline?, shadow? }`, `duration`, `transform` | `align`: `"left" \| "center" \| "right"` (default `"left"`); `valign`: `"top" \| "middle" \| "bottom"` (default `"top"`); `wrapWidth`: box width in px; `outline`: `{ width, color }`; `shadow`: `{ dx, dy, blur, color }`. |
| `adjustment` | `duration`, `modifiers?`, `saturation?`, `multiply?`, `blendMode?`, `transform.opacity` | Full-frame pass-through that applies its modifiers, color adjustments, blend mode, and opacity to all channels below it. Transform position/scale/rotation and crop are ignored. |
| `effect` | `effect: { type, ... }`, `duration`, plus lower-channel inputs | Consumes 1 or 2 strips on strictly lower channels (§3). |
| `motion` | `motionModule` (`motion/<name>.ts`), `props?`, `duration`, `transform` | Self-contained Canvas2D module (`references/motion-graphics.md`). |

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
(`"enabled": false`) are skipped.

Exact wire values for `modifier.type` (`STRIP_MODIFIER_TYPES`, 2 total):

| `type` | Fields & Ranges | Effect |
| :--- | :--- | :--- |
| `brightness_contrast` | `id`, `enabled`, `brightness` (`-1..1`, default `0`), `contrast` (`-100..100`, default `0`) | Preview: `brightness(1 + b) contrast(1 + c/100)`; Export: FFmpeg `eq=brightness=b:contrast=1+c/100` |
| `blur` | `id`, `enabled`, `blur` (`0..100` px, default `0`) | Preview: `blur(Npx)`; Export: FFmpeg `gblur=sigma=N/2` |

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
    "brightness": 0.12,
    "contrast": 18
  }
]
```

## 9. Capabilities & approximations (preview vs export)

When a manifest uses any sequencer extension (`channel` tracks, custom channel
order, explicit non-inferred `stripType`, `blendMode`, `effect`, `text`,
`modifiers`, `crop`, `flipX`/`flipY`, non-`bilinear` `filter`, or
`saturation`/`multiply !== 1`), the FFmpeg exporter automatically runs the
channel-ordered extended pipeline. Legacy manifests without those fields keep
the original legacy export graph unchanged.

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
- **Keyframes on non-motion strips:** static strip transforms, opacity, blend
  modes, modifiers, crop, flip, and effects export faithfully in the extended
  pipeline, while animated `transform`/`opacity`/`volume` keyframes on
  non-motion strips remain **preview-only**. `motion` strip keyframes export
  via the Canvas2D PNG overlay pass.
- **Out of scope in v1 (do not invent fields):** Multicam selector, Meta
  strips, Scene/Mask/MovieClip strips, retiming keys, proxy/cache settings,
  compositor node modifiers, and sound modifiers (EQ/pitch/echo).
