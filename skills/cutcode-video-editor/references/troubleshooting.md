# Troubleshooting & Validation — anakot

## 1. Validate `project.json` before saving

The studio validates on load/save and surfaces errors, so a bad manifest can
make the project fail to open or silently drop fields. Run these checks after
every JSON edit (mentally or with a tool):

- [ ] Valid JSON (no trailing commas, comments, `NaN`/`Infinity`, single quotes).
- [ ] All keys are **camelCase**: `rootDir`, `timelineStart`, `sourcePath`,
      `sourceIn`, `sourceDuration`, `motionModule`, `fadeIn`, `fadeOut`,
      `waveformPeaks`, `keyframes`, `stripType`, `blendMode`, `colorTag`,
      `flipX`, `flipY`, `wrapWidth`, `propSchema`, `defaultDuration`,
      `modulePath`, `defaultValue`, `previewRange`, `colorManagement`,
      `metaClips`, `connectedGroupId`, `reverseFrames`, `pan`, `showWaveform`,
      `soundOffset`, `holdStart`, `holdEnd`, `colorWidth`, `colorHeight`,
      `multiplyAlpha`, `strobe`, `viewTransform`, `createdAt`, `updatedAt`.
      Wrong-case keys (`timeline_start`, `motion_module`, `strip_type`,
      `blend_mode`, `preview_range`, `color_management`, ...) are silently
      ignored or cause deserialization/default issues.
- [ ] `id` and `name` non-empty; `rootDir` still points at the project folder;
      `width`, `height` > 0; `fps` > 0 (finite); `version` stays `"1.0.0"`.
- [ ] Track ids, clip ids, modifier ids, and marker ids are unique (including
      newly split clips, which need fresh ids like `clip-name-b` or a uuid
      suffix).
- [ ] Every `clip.trackId` exists in `tracks`; `track.kind`/`clip.kind` is one
      of `"a_cut"`, `"b_cut"`, `"voice"`, `"motion_gfx"`, `"channel"`;
      `track.channel` (when set) is a positive integer `>= 1`.
- [ ] `stripType`, `blendMode`, `effect.type`, `effect.transition`,
      `modifiers[].type`, `filter`, `colorTag`, `text.align`, `text.valign`,
      `colorManagement.viewTransform`, and `previewRange` use exact wire values
      from `references/sequencer-and-effects.md`. All 8 modifier types are valid:
      `brightness_contrast`, `blur`, `color_balance`, `curves`, `hue_correct`,
      `white_balance`, `tone_map`, `sound_eq`.
- [ ] Modifier fields are in valid ranges (`brightness -1..1`, `contrast
      -100..100`, `blur 0..100`, `maskInfluence 0..1`); `pan -2..2`, `strobe >= 1`,
      `holdStart`/`holdEnd >= 0`, `colorWidth`/`colorHeight >= 1`,
      `previewRange.start >= 0`, `previewRange.end >= start`,
      `colorManagement.exposure -10..10`, `colorManagement.gamma 0.1..5`.
- [ ] `stripType: "meta"` strips have `metaClips[]` with unique child ids and
      child `timelineStart` values relative to the meta strip start (meta
      strips flatten in preview and the extended export path; prefer unmeta
      when independent top-level editing is needed).
- [ ] Effect strips sit on a channel strictly above their lower-channel input
      strip(s) (1 input for `glow`/`gaussian_blur`/`speed`; 2 inputs for all
      other effect types).
- [ ] Locked clips (`locked: true`) and clips on locked tracks
      (`track.locked: true`) were not modified or deleted unintentionally.
- [ ] `timelineStart >= 0`, `duration > 0` (UI minimum 0.05s, practical),
      `sourceIn >= 0`; for media clips do not exceed real duration when
      `sourceDuration` is known; `markers[].time >= 0`.
- [ ] `motion_gfx` clips have `motionModule` pointing to a real `motion/*.ts`
      file (e.g. `"motion/my-title.ts"`); `props` values are string/number/
      boolean only.
- [ ] `keyframes` values are numbers; `time` in clip-local seconds within
      `[0, duration]`; `easing` one of the five exact strings; frame ids unique.
- [ ] Avoid writing `project.json` in place if avoidable: write a temp sibling
      and rename it over `project.json` (the studio does atomic writes; if your
      tool supports atomic write or a shell `mv`, use that).
- [ ] Preserve unrelated existing edits, clips, templates, and ids.

Quick shell checks (if `jq`/node are available):

```bash
node -e "JSON.parse(require('fs').readFileSync('project.json','utf8')); console.log('JSON OK')"

node - <<'EOF'
const p = JSON.parse(require('fs').readFileSync('project.json','utf8'));
const trackIds = new Set(p.tracks.map(t => t.id));
const ids = new Set();
const errors = [];
for (const c of p.clips) {
  if (!trackIds.has(c.trackId)) errors.push(`${c.id}: unknown trackId ${c.trackId}`);
  if (ids.has(c.id)) errors.push(`duplicate clip id ${c.id}`);
  ids.add(c.id);
  if (!(c.timelineStart >= 0)) errors.push(`${c.id}: bad timelineStart`);
  if (!(c.duration > 0)) errors.push(`${c.id}: bad duration`);
  for (const [prop, frames] of Object.entries(c.keyframes || {})) {
    for (const k of frames) {
      if (!(k.time >= 0 && k.time <= c.duration)) errors.push(`${c.id}.${prop}: keyframe time ${k.time} outside 0..${c.duration}`);
      if (!['linear','easeIn','easeOut','easeInOut','spring'].includes(k.easing || 'linear')) errors.push(`${c.id}.${prop}: bad easing ${k.easing}`);
    }
  }
}
if (errors.length) { console.error(errors.join('\n')); process.exit(1); }
console.log('Manifest OK:', p.clips.length, 'clips');
EOF
```

(Keyframed properties with missing `easing` default to `"linear"` in serde/TS;
still write `easing` explicitly for clarity.)

## 2. Preview / runtime symptoms and fixes

| Symptom | Likely cause | Fix |
| :--- | :--- | :--- |
| Preview shows "No motion source found" / placeholder | `clip.motionModule` path missing or file not under `motion/`; template metadata `modulePath` mismatch; project not reloaded yet | Ensure file exists at exact relative path (`motion/name.ts`); fix `motionModule`; save/touch `project.json` or wait for watcher poll |
| Red **MOTION ERROR** badge in preview | TypeScript syntax error, runtime throw inside `render`, or missing `render` export | Read the error text in the badge; fix syntax/throw; export a named `render` function. Inspect via preview scrub at multiple times/progress |
| Error mentions `Imports are not supported` | `import`/`require` used in motion module | Remove imports; paste helpers inline; modules are self-contained Canvas2D only |
| Error mentions `exports is not defined` / `module is not defined` | Module uses CommonJS syntax | Use `export function render(...)` (ES module syntax); Sucrase converts it |
| Badge says `... must export a function named "render"` | Missing/renamed export or `render` is not a function | `export function render(ctx, state) { ... }` or `export const render = (ctx, state) => { ... }`; check named export isn't nested/typo |
| Preview frames blank | `alpha`/`globalAlpha` is 0, coordinates outside frame, module returned early on progress 0, or clip transform/opacity hides it; hidden track | Log/scrub `progress`; verify colors/alpha/coordinates; check clip `transform.opacity`, `timelineStart`/`duration` active window |
| Text clipped or overflowing | Long prop text not wrapped/fitted; font size fixed at 1080p design | Use `measureText` + wrap/fit; respect safe areas; test longest expected props |
| Preview works but exported PNG overlay missing/misaligned | Overlay pass skipped (Canvas unavailable / frame limit), or `includeMotionOverlays` false, or motion clip has no visible pixels at frame | Keep motion within timeline duration; reduce total duration < 3600/fps seconds or raise frame limit; ensure module draws deterministically from `state` |
| Media unavailable | `sourcePath` points to missing/renamed file, wrong relative folder, or unsupported path | Use relative path under `assets/a-cut/`, `assets/b-cut/`, `assets/voice/`; verify file exists; preserve case |
| Audio missing in preview | Track/clip muted, store volume 0, voice clip no `sourcePath`/missing file | Check `track.muted`, `clip.muted`, `volume`, `muted`, file existence |
| Exported MP4 missing audio for a clip | Clip muted, track muted, video has no audio stream (auto-muted), or `sourcePath` missing | Unmute; ensure source has audio; verify file exists |
| Exported MP4 does not show A/B transform or crossfade | Legacy manifests (no sequencer extensions) ignore static A/B transforms; animated non-motion keyframes (transform/opacity/volume) are preview-only in both paths | Use a native `effect` strip (`crossfade`/`wipe`) on a higher channel or a `motion_gfx` overlay for exported transitions; use extended sequencer fields (`blendMode`, `crop`, `modifiers`, `channel` track) for exported static transforms; use static `volume` + `fadeIn`/`fadeOut` for export audio |
| `blendMode` ignored or effect/modifier disappears on load | Misspelled or unsupported `blendMode`, `effect.type`, `stripType`, or `modifiers[].type` — tolerant deserialization drops invalid enum values (`blendMode` falls back to `"normal"`, invalid `effect` becomes `null`, invalid modifier items are dropped) | Check exact snake_case/lowercase wire values in `references/sequencer-and-effects.md` (`alpha_over`, `soft_light`, `gamma_cross`, `gaussian_blur`, `brightness_contrast`, `color_balance`, `hue_correct`, `white_balance`, `tone_map`, `sound_eq`, etc.) |
| Modifier saved but preview/export differs from expected | All 8 modifiers apply in export; preview applies the 7 visual types as CSS/Canvas approximations and ignores `sound_eq`. `color_balance`/`curves`/`white_balance`/`tone_map` are deterministic approximations, not pixel-identical to export, and `maskInfluence: 0` or `enabled: false` disables them | Verify exact wire values, `enabled: true`, non-empty `id`, and parameter ranges; set `maskInfluence` explicitly; expect approximate parity rather than pixel-identical color grading |
| Meta strip content missing from exported MP4 | A `stripType: "meta"` container must be on a channel with valid `metaClips[]` (unique child ids, relative child `timelineStart`); empty meta strips render nothing, and child clips are clipped to the container window | Populate `metaClips[]`, ensure the container duration/window covers the children, and check container muted/hidden/opacity state; meta strips flatten in the extended path, so unmeta to top-level clips if nested effect inputs or independent editing are needed |
| `reverseFrames` / `holdStart` / `holdEnd` / `strobe` only affect visuals, or preview audio ignores `pan` / `soundOffset` | Exported audio applies `pan`, `soundOffset`, holds, `reverseFrames`, and `sound_eq`; preview audio is basic `HTMLAudioElement` sync with volume/fades and ignores those extended audio fields. `showWaveform` only toggles timeline waveform visibility, and `connectedGroupId` only drives editor connected selection | Check the exported MP4 to hear extended audio; for preview parity keep static volume/fades. Use `pan`/`soundOffset`/holds/reverse/EQ when export-only audio processing is acceptable |
| `previewRange` does not trim export, does not affect a clip, or proxy-cache controls do nothing | `previewRange` frames are converted via `frame / fps` and restrict preview transport playback, Start/End seeking, and looping only; exported output always renders the full timeline. Proxy/cache controls are local UI state only and do not persist or generate proxy media. `colorManagement` does apply to the final composite in preview/export (approximate curves) | Adjust strip timing to trim exported output; use `previewRange` only for previewing a section; expect approximate color-management parity rather than a linear color-managed pipeline; treat proxy/cache controls as non-persistent UI settings |
| Effect strip does nothing / lower strips draw pass-through | Effect strip is missing required lower-channel input(s) (`channel < effectChannel`), references a hidden track, points `input1`/`input2` at a strip on the same or higher channel, or lacks 2 inputs for a two-input effect | Move the effect strip to a higher `channel` than its input(s); verify inputs are active/overlapping and not hidden; set explicit `input1` (and `input2` for two-input effects) to valid lower-channel clip IDs |
| Studio rejects edit or user expects locked strip preserved | Clip has `locked: true` or its track has `locked: true` | Do not modify, move, trim, or delete locked clips/tracks unless the user explicitly asks to unlock them first |
| Exported text, wipe, glow, blur, or color mix differs slightly from preview | Known FFmpeg export approximations: `drawtext` uses `font=Sans` + estimated wrapping (`0.55 * size`) and ignores `shadow.blur`; `gamma_cross` uses sRGB `fade`; `wipe` `single`/`double` angles snap to 90° quadrants; `color_mix` without `power` defaults to `0.5`; `gblur` sigma is `blur / 2` | Set `effect.power` explicitly on `color_mix`; use 0°/90°/180°/270° wipe angles for exact parity; keep text margins generous; inform the user of documented approximations (see `references/sequencer-and-effects.md` §9) |
| Project fails to open after manual edit | Invalid JSON or validation error (empty id/name/rootDir, zero width/height, bad fps, duplicate track/clip id, unknown trackId, negative start/duration) | Re-read file, fix reported issue; validate JSON; restore from backup/temp if needed |
| Watch/reload not picking up changes | File written non-atomically or watcher ignores path; motion edits only trigger `motion:file-changed`; `project.json` triggers reload | Save `project.json` atomically; keep motion files under `motion/` with `.ts`/`.tsx`; refresh/reopen if needed |

## 3. Motion module debugging checklist

1. Does it compile? Look at the badge text; check balanced braces/parens,
   stray TypeScript-only syntax that Sucrase can't strip, and accidental JSX
   (JSX is not supported in `.ts` modules).
2. Does `render` exist as a top-level named export? (`export function render`)
3. Are `ctx.save()` / `ctx.restore()` balanced? Add `try/finally` or save before
   early returns.
4. Are all values finite? `Number(state.width) || 1920` guards; `clamp()`
   guards `progress`; avoid dividing by zero (`duration`, `totalW`, etc.).
5. Does it use only `state` and `props` as inputs? Remove `Math.random`,
   `Date.now()`, timers, network, DOM.
6. Does it handle missing/empty props? Use safe string/number/color getters
   and fallbacks.
7. Does it draw within `0..width`, `0..height` at safe margins, scaling with
   `u`? Test by passing a different `state.width/height` (e.g. 1280×720) if
   unsure.
8. Does it behave at `progress = 0`, `0.5`, `1` and intermediate values? No
   NaN transforms, no stuck half shape, no text `"undefined"`.

You can execute a module in isolation in Node using the same Sucrase transform
logic as the app (if `sucrase` is available in the repo's `node_modules`):

```js
const { transform } = require("sucrase");
const fs = require("fs");
const source = fs.readFileSync("motion/my-title.ts", "utf8");
const code = transform(source, { transforms: ["typescript", "imports"] }).code;
const mod = { exports: {} };
new Function("exports", "module", "require", code)(
  mod.exports,
  mod,
  (name) => { throw new Error(`No imports: ${name}`); }
);
const render = mod.exports.render;
if (typeof render !== "function") throw new Error("Missing render export");
// Smoke-test with a recording fake context (methods on ctx, measureText returns width).
```

(Real Canvas2D methods like `roundRect`, gradients, and `measureText` need mocks
in a fake context; in the app the real canvas handles them.)

## 4. Recovery / safety

- Keep a copy of the original `project.json` content before a large edit if
  unsure; since the studio may save over it, avoid broad reformatting that
  obscures your change.
- Never delete unrelated clips or assets; never reference external/absolute
  paths unless the user provided them and they exist.
- After edits, state exactly which files changed, which clip ids/times were
  touched, and any approximate preview/export behavior the user should expect
  in the exported MP4 (non-motion keyframes are preview-only; modifier and
  color-management filters are approximations; preview audio ignores extended
  audio fields; `previewRange` only restricts preview transport playback,
  `showWaveform` only toggles timeline waveform display, and proxy-cache
  controls don't affect export).
