import type { TemplateMeta } from "../types/project";
import { BUILTIN_TEMPLATES } from "./builtinTemplates";

export interface AgentGuideOptions {
  /** Templates to list in the catalog; defaults to the six built-ins. */
  templates?: ReadonlyArray<TemplateMeta>;
}

const TEMPLATES_START = "<!-- TEMPLATES:START -->";
const TEMPLATES_END = "<!-- TEMPLATES:END -->";

/**
 * Render a markdown catalog of templates (id, name, category, duration,
 * module path and prop keys).
 */
export function formatTemplateCatalog(
  templates: ReadonlyArray<TemplateMeta> = BUILTIN_TEMPLATES,
): string {
  if (templates.length === 0) return "No templates are registered yet.";
  const lines = [
    "| Template id | Name | Category | Duration | Module path | Props |",
    "| :--- | :--- | :--- | :--- | :--- | :--- |",
  ];
  for (const template of templates) {
    const modulePath = template.modulePath ?? `motion/${template.id}.ts`;
    const category = template.category ?? "General";
    const props =
      template.propSchema
        .map((field) => `\`${field.key}\` (${field.type})`)
        .join(", ") || "—";
    lines.push(
      `| \`${template.id}\` | ${template.name} | ${category} | ${template.defaultDuration}s | \`${modulePath}\` | ${props} |`,
    );
  }
  return lines.join("\n");
}

const DEFAULT_TEMPLATE_CATALOG = formatTemplateCatalog(BUILTIN_TEMPLATES);

/**
 * Markdown template for `.ai-editor/AGENT_GUIDE.md` inside a anakot
 * project folder. Replace `{{project_name}}` (or call
 * {@link generateAgentGuide}) to produce the final guide.
 */
export const AGENT_GUIDE_TEMPLATE = `# anakot — AI Agent Guide

Project: **{{project_name}}**

This folder is a **anakot** project. The desktop studio watches it live:
edits you make to \`project.json\` or \`motion/*.ts\` are streamed straight back into
the running app, and timeline edits made in the app are written back to disk.

## Folder layout

\`\`\`
project.json          Canonical project manifest (camelCase JSON)
motion/               TypeScript motion-graphics modules (one per template)
templates/            Reusable template definitions / assets
assets/a-cut/         Primary camera footage (A-Cut track)
assets/b-cut/         B-roll footage (B-Cut track)
assets/voice/         Voice-over / TTS audio (Voice track)
assets/refs/          Reference videos for AI inspiration
.ai-editor/           Agent metadata (this guide, CONTEXT.md, CONVERSATION.md,
                      preferences.json, attachments/, caches, skills)
.ai-editor/skills/cutcode-video-editor/
                      Bundled AI video-editing skill (SKILL.md + references/)
.ai-editor/skills/learned/
                      User-approved project learned skills & templates (INDEX.md,
                      <slug>.md, templates/, pending/)
\`\`\`

This guide is written to \`.ai-editor/AGENT_GUIDE.md\` when the project is created.

## AI editing skill

Before editing a project, read \`.ai-editor/skills/cutcode-video-editor/SKILL.md\`
and load the relevant reference in
\`.ai-editor/skills/cutcode-video-editor/references/\`:

- \`sequencer-and-effects.md\` — Blender-style channels, strip types, effect
  strips, blend modes, all 8 modifier types, meta strips, extended strip fields,
  crops/flips/filters, scene settings, and timeline markers.
- \`footage-editing.md\` — cut/trim/split/layer footage, audio, captions, and
  matching a reference storyboard.
- \`long-video-rough-cut.md\` — fast keyframe-only rough cut for long footage
  (>2 min): 2–4 contact sheets, silence map, no OpenCV loops or OCR, batched TTS.
- \`motion-graphics.md\` — Canvas2D motion-graphics contract, helpers, and recipes.
- \`keyframes.md\` — keyframe schema, easings, timing patterns, and split/trim
  remapping.
- \`templates-and-export.md\` — built-in/custom templates and what the MP4 export
  actually renders.
- \`voiceover-tts.md\` — zero-leak Gemini 3.8 TTS voiceover CLI
  (\`"$ANAKOT_CLI_BIN" --tts-cli\`), script cleanup, Khmer/vocal tags, and
  placing generated speech onto the voice track.
- \`learned-skills.md\` — reusing active learned skills under
  \`.ai-editor/skills/learned/\` and staging pending workflow/template proposals.
- \`troubleshooting.md\` — validation checklist and common error fixes.

## Shared conversation, preferences, selected object & attachments

- **Shared cross-provider history:** read \`.ai-editor/CONVERSATION.md\` alongside
  \`.ai-editor/CONTEXT.md\`. Conversation turns can span Claude, Codex,
  Antigravity, and OpenCode — continue prior plans and decisions unless the user
  redirects (no provider-native resume flags required).
- **Editorial preferences & onboarding:** obey \`## Editorial Preferences\` in
  \`CONTEXT.md\` (16:9 → 1920×1080, 9:16 → 1080×1920; \`tts\` → generate narration
  via zero-leak \`"$ANAKOT_CLI_BIN" --tts-cli\`; \`user\` → do not generate TTS,
  leave narration to user recordings). When preferences are incomplete on first
  footage drop or first prompt, ask for format and voiceover mode via a
  \`cutcode-question\` block unless already specified.
- **Selected object:** when \`## Selected Object\` appears in \`CONTEXT.md\`, treat
  vague references ("this", "it", "this object") as targeting that clip id.
- **Attached images:** inspect files listed under \`## Attached Images\`
  (\`.ai-editor/attachments/*\`) directly with file/image tools.
- **Learned skills:** consult active entries in \`## Learned Skills & Templates\`
  (\`.ai-editor/skills/learned/INDEX.md\`) before inventing workflows. Stage new
  reusable workflows/templates ONLY as pending JSON under
  \`.ai-editor/skills/learned/pending/<runId>-<slug>.json\` (using
  \`$ANAKOT_RUN_ID\`), never overwrite active learned files, remember pending
  items are not active until accepted, and ask the user whether to save them.

## Editorial craft

- **Hook in the first 3 seconds** and cut dead air, filler, false starts, and
  repeated takes. Keep speech rhythmic and intentional.
- Use **J-cuts and L-cuts** (audio 0.2–0.5s ahead/behind the video cut) and
  change the visual every 3–5s with B-roll, punch-ins, or graphics.
- Keep titles, captions, and lower thirds inside **title-safe margins**
  (1920×1080: ≥80px sides, ≥100px top/bottom) with high contrast and bold type.
- Balance **voice and music**: dialogue is primary; duck/lower music under
  speech (~0.15–0.30) with short audio fades.
- Prefer clean hard cuts and a few motivated transitions over gimmicks; cut on
  action and beats with varied pacing (fast hook, breathing room, clean ending).

## Choosing a template

1. Check \`## Available Templates\` in \`.ai-editor/CONTEXT.md\` for \`id\`,
   \`category\`, \`tags\`, \`aspectRatios\`, \`defaultDuration\`, \`modulePath\`,
   \`propSchema\`, and \`previewThumbnail\`.
2. Pick the template matching the edit's **category/purpose**, **aspect ratio**,
   and **duration**; insert a \`motion_gfx\` clip with \`motionModule\` and
   \`props\` populated from \`propSchema\` defaults.
3. If none fits, create \`motion/<id>.ts\` exporting \`render\` and register a
   \`TemplateMeta\` entry in \`project.json.templates[]\`.

## Reference video blueprint

When \`.ai-editor/CONTEXT.md\` includes \`## Reference Video Blueprint\`, it lists
the reference duration, fps, dimensions, storyboard frames under
\`.ai-editor/reference_frames/\`, and an analysis checklist. Inspect the actual
frames—never guess from the filename—and analyze shot timing/cut rhythm,
pacing/energy, layout/framing, palette/lighting, typography/graphics, and audio
vibe. Rebuild the style as editable timeline clips and \`motion/*.ts\` modules
without copying watermarks, faces, logos, or brand assets.

## Voiceover generation (zero-leak Gemini TTS)

- **Zero-leak rule:** NEVER read \`~/.config/anakot/secrets.json\`, inspect
  \`GEMINI_API_KEY\`, or pass \`--api-key\`. Keys stay isolated inside the
  desktop binary.
- Check \`## Voiceover / Gemini TTS\` in \`.ai-editor/CONTEXT.md\`
  (\`Configured: yes/no\`) or run \`"$ANAKOT_CLI_BIN" --tts-cli --status\`. When
  unconfigured, guide the user to open Voice → Speech settings and save their
  Gemini API key.
- Generate narration via \`"$ANAKOT_CLI_BIN" --tts-cli --project-root .\`
  (\`--text\` for short lines or UTF-8 \`--text-file\` for long/Khmer scripts),
  then place the returned \`relativePath\`, \`durationSec\`, and
  \`waveformPeaks\` onto an unlocked \`voice\` track (\`stripType: "sound"\`,
  subtle \`fadeIn\`/\`fadeOut\`) and sync captions/B-roll to actual spoken
  duration. See \`references/voiceover-tts.md\`.

## project.json rules

- JSON is **camelCase** (\`rootDir\`, \`timelineStart\`, \`sourceIn\`, \`stripType\`,
  \`blendMode\`, \`colorTag\`, \`flipX\`, \`flipY\`, \`wrapWidth\`, ...).
- Tracks are 1-based sequencer **channels** (\`track.channel >= 1\`; **higher
  channel composites on top**). \`track.kind\` is presentation only:
  \`"motion_gfx"\`, \`"b_cut"\`, \`"a_cut"\`, \`"voice"\`, or \`"channel"\`. Legacy
  manifests without \`channel\` derive it from \`order\`.
- Clips are **strips**. \`clip.trackId\` must reference an existing track.
  Optional \`stripType\` is one of \`"movie"\`, \`"image"\`, \`"sound"\`, \`"text"\`,
  \`"color"\`, \`"adjustment"\`, \`"effect"\`, \`"motion"\`, \`"meta"\` (inferred from
  \`kind\` / \`sourcePath\` when absent).
- Optional sequencer fields on clips: \`blendMode\` (14 modes, default
  \`"normal"\`), \`effect\` (12 effect types: \`crossfade\`, \`gamma_cross\`, \`wipe\`,
  \`add\`, \`subtract\`, \`multiply\`, \`alpha_over\`, \`alpha_under\`, \`color_mix\`,
  \`glow\`, \`gaussian_blur\`, \`speed\`), \`text\`, \`modifiers[]\` (all 8 types:
  \`brightness_contrast\`, \`blur\`, \`color_balance\`, \`curves\`, \`hue_correct\`,
  \`white_balance\`, \`tone_map\`, \`sound_eq\`), \`crop\`, \`flipX\`/\`flipY\`,
  \`filter\` (\`nearest\`/\`bilinear\`/\`bicubic\`), \`saturation\`, \`multiply\`,
  \`color\` (fill color for \`color\` strips), \`colorTag\`, \`locked\`, \`muted\`.
  Extended fields: \`metaClips\` (nested strips for \`"meta"\` containers),
  \`connectedGroupId\`, \`reverseFrames\`, \`pan\`, \`showWaveform\`, \`soundOffset\`,
  \`holdStart\`/\`holdEnd\`, \`colorWidth\`/\`colorHeight\`, \`multiplyAlpha\`, \`strobe\`.
  See \`references/sequencer-and-effects.md\` for exact wire values, ranges,
  defaults, and examples.
- Root-level \`markers[]\` stores timeline markers:
  \`{ "id", "name", "time", "color?" }\`. Optional scene settings:
  \`previewRange\` (\`{ "enabled", "start", "end" }\`) and \`colorManagement\`
  (\`{ "viewTransform": "standard"|"agx"|"filmic", "exposure": -10..10,
  "gamma": 0.1..5 }\`).
- Capability limits: preview applies all 7 visual modifiers
  (\`brightness_contrast\`, \`blur\`, \`color_balance\`, \`curves\`, \`hue_correct\`,
  \`white_balance\`, \`tone_map\`) as approximate CSS/Canvas filters and ignores
  \`sound_eq\`; export applies all 8 modifiers approximately (visual filters plus
  \`sound_eq\` peaking equalizers on exported audio), with \`maskInfluence\`
  scaling effects in both paths. Meta strips (\`stripType: "meta"\` +
  \`metaClips\`), \`reverseFrames\`, \`holdStart\`/\`holdEnd\`, \`strobe\`,
  \`colorWidth\`/\`colorHeight\`, and \`multiplyAlpha\` render/export with
  documented approximations. Exported audio also applies \`pan\`,
  \`soundOffset\`, audio holds, \`reverseFrames\`, and \`sound_eq\`; preview audio
  is basic sync and ignores those. \`colorManagement\` applies approximate
  final-composite curves in preview and export; \`previewRange\` restricts
  preview transport playback to the frame range (frames map to seconds via
  \`frame / fps\`; Start/End seek to range edges; export still renders the full
  timeline); \`showWaveform\` toggles that strip's timeline waveform visibility
  (no render/export effect); \`connectedGroupId\` drives editor connected
  selection. Proxy/cache controls are local UI state only — not persisted, no
  proxy media is generated or consumed by preview/export.
- Keep \`rootDir\` pointing at this folder, keep existing ids stable, and do not
  edit or delete locked clips (\`clip.locked: true\`) or tracks
  (\`track.locked: true\`) unless asked.
- Times are seconds (\`f64\`); \`fps\` is a float (23.976 / 29.97 / 59.94 are valid).
- Clip transforms: \`{ "x", "y", "scale", "rotation", "opacity" }\` (\`opacity\` is
  the strip's blend opacity, \`0..1\`).
- Motion-graphics clips live on a \`motion_gfx\` (or \`channel\`) track with
  \`clip.motionModule\` (e.g. \`"motion/my-module.ts"\`) and store
  template values in \`clip.props\`.
- Template metadata lives in \`project.json\`'s \`templates\` array using
  \`TemplateMeta\`: \`id\`, \`name\`, \`description\`, \`defaultDuration\`,
  \`modulePath\`, \`propSchema\`, and optional \`category\`, \`tags\`,
  \`aspectRatios\`, and \`previewThumbnail\`.

## Keyframes

- Keyframes live under \`clip.keyframes\`, keyed by property:
  \`"x" | "y" | "scale" | "rotation" | "opacity" | "volume" | "prop.<key>"\`.
- Each property maps to an array of \`{ "id", "time", "value", "easing" }\`.
- \`time\` is in seconds relative to the clip start; \`value\` is a number.
- \`easing\` is one of \`"linear"\`, \`"easeIn"\`, \`"easeOut"\`, \`"easeInOut"\`,
  \`"spring"\`.
- \`prop.<key>\` keyframes animate a template prop declared in \`propSchema\`;
  resolved values are exposed to the module through \`state.props\`.

## Motion module contract

\`\`\`ts
export interface MotionRenderState {
  width: number;     // project width, e.g. 1920
  height: number;    // project height, e.g. 1080
  time: number;      // seconds since the clip started
  duration: number;  // clip duration in seconds
  progress: number;  // 0..1 across the clip
  props: Record<string, string | number | boolean>;
}

export function render(ctx: CanvasRenderingContext2D, state: MotionRenderState): void {
  // Draw in the project coordinate space. The runner handles DPR + scaling.
}
\`\`\`

- Export **\`render\`** as a named export (\`export function render(ctx, state)\` or
  \`export const render = (ctx, state) => ...\`); a missing export or a thrown
  error is shown as an inline diagnostic badge in the preview instead of
  crashing.
- Modules are transpiled from TypeScript at runtime (types are stripped,
  exports become CommonJS); no external imports are required.
- Use \`state.progress\` (or \`state.time\`) for deterministic animation so exports
  match the live preview. Never use \`Math.random()\` for persistent layout.
- Read prop overrides from \`state.props\` with sensible fallbacks matching the
  template's \`propSchema\` defaults.
- Use standard Canvas2D drawing calls; keep each module self-contained.

## Built-in templates

${TEMPLATES_START}
${DEFAULT_TEMPLATE_CATALOG}
${TEMPLATES_END}

Each template id maps to \`motion/<id>.ts\` and can be inserted on the
\`motion_gfx\` track via \`clip.motionModule\`. Copy a template's source into a new
\`motion/*.ts\` file and adjust \`clip.props\` to customise it.

## Workflow tips

- Read \`.ai-editor/CONTEXT.md\` first (timeline snapshot, playhead/selection,
  \`## Available Templates\`, and any \`## Reference Video Blueprint\`).
- Prefer small, targeted edits and keep the JSON valid after every save.
- The studio writes atomically; if you write \`project.json\` yourself, write a
  temporary file and rename it over the original to avoid partial reads.
- After editing a motion module, touch \`project.json\` (or wait for the app's
  hot-reload poll) to refresh the preview.
- Validate a module quickly by rendering it at \`progress = 0, 0.5, 1.0\`; a
  compile or runtime error will appear as a red "MOTION ERROR" diagnostic badge.
- Report files changed, clip ids/timestamp ranges touched, template(s) selected,
  and preview/export approximations.
- Export limits: the extended sequencer pipeline exports channels, strip types
  (\`movie\`/\`image\`/\`color\`/\`text\`/\`adjustment\`/\`effect\`/\`motion\`/\`meta\`),
  blend modes, all 8 modifiers (approximate visual filters plus audio
  \`sound_eq\`), static transforms/crop/flip, \`reverseFrames\`,
  \`holdStart\`/\`holdEnd\`, \`strobe\`, \`colorWidth\`/\`colorHeight\`,
  \`multiplyAlpha\`, recursive meta flattening, and approximate \`colorManagement\`
  curves; audio applies static \`volume\`/\`fadeIn\`/\`fadeOut\`, \`pan\`,
  \`soundOffset\`, holds, \`reverseFrames\`, \`sound_eq\`, and \`speed\`
  \`atempo\`. Animated non-motion keyframes (transform/opacity/volume) are
  preview-only (\`motion\` keyframes export via the overlay PNG pass).
  \`previewRange\` restricts preview transport playback only (export always
  renders the full timeline), proxy/cache controls are local UI state only and
  do not alter export, and preview audio ignores extended audio fields and
  \`sound_eq\`. Use
  native \`effect\` strips (\`crossfade\`/\`gamma_cross\`/\`wipe\`) or a short
  \`motion_gfx\` overlay for exported transitions.
`;

function escapeRegExp(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/**
 * Build the `.ai-editor/AGENT_GUIDE.md` content for a project. Mirrors the
 * Rust workspace guide and appends the built-in template catalog.
 */
export function generateAgentGuide(
  projectName: string,
  options: AgentGuideOptions = {},
): string {
  const name =
    typeof projectName === "string" && projectName.trim().length > 0
      ? projectName.trim()
      : "Untitled Project";
  let guide = AGENT_GUIDE_TEMPLATE.replaceAll("{{project_name}}", name);

  if (options.templates) {
    const catalog = `${TEMPLATES_START}\n${formatTemplateCatalog(options.templates)}\n${TEMPLATES_END}`;
    const pattern = new RegExp(
      `${escapeRegExp(TEMPLATES_START)}[\\s\\S]*?${escapeRegExp(TEMPLATES_END)}`,
    );
    guide = guide.replace(pattern, catalog);
  }

  return guide;
}
