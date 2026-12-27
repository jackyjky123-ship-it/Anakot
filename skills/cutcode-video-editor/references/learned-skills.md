# Learned Skills & Reusable Templates — anakot

Anakot lets each project accumulate user-approved reusable editing workflows
and Canvas2D motion templates under `.ai-editor/skills/learned/`.

## 1. Directory separation (non-negotiable)

- **Bundled skill (read-only to agents):** `.ai-editor/skills/cutcode-video-editor/`
  is refreshed automatically by the studio before every run. Never store learned
  assets there.
- **Active learned skills (read-only to agents):**
  - `.ai-editor/skills/learned/INDEX.md` — human- and agent-readable index
  - `.ai-editor/skills/learned/registry.json` — structured active registry
  - `.ai-editor/skills/learned/<slug>.md` — active workflow/skill docs
  - `.ai-editor/skills/learned/templates/<slug>.template.json` — active template metadata
  - `.ai-editor/skills/learned/templates/<slug>.ts` — active Canvas2D motion source
- **Pending proposals (agent write target):**
  - `.ai-editor/skills/learned/pending/<runId>-<slug>.json`

**Hard rules:**
1. **NEVER** write directly to or overwrite active learned files (`INDEX.md`,
   `registry.json`, `<slug>.md`, `templates/**`).
2. **Pending proposals are NOT active** until the user explicitly accepts them
   in the studio UI. Do not treat pending files as approved project rules.
3. **Zero secrets:** never include API keys, credentials, tokens, or personal
   absolute file paths in proposals.

## 2. Reusing active learned skills first

Before inventing a new pacing workflow, visual style, or motion graphic:

1. Check `## Learned Skills & Templates` in `.ai-editor/CONTEXT.md`.
2. If relevant entries exist, read `.ai-editor/skills/learned/INDEX.md` and the
   matching `<slug>.md` (and `templates/<slug>.ts` / `.template.json` if it is a
   template).
3. Reuse the established workflow or copy the learned motion source into
   `motion/<id>.ts` and register it in `project.json.templates[]` when applying
   it to the timeline.

## 3. When to stage a new learned skill proposal

Stage a proposal after completing a reusable video editing workflow or custom
Canvas2D motion graphic that the user is likely to reuse (for example: a custom
brand lower-third, a vertical 9:16 hook-and-caption formula, a recurring intro
title reveal, or a reference-matched visual style).

Do **not** stage proposals for trivial one-off tweaks (e.g., nudging a single
clip by 0.2s or fixing a typo).

## 4. Proposal JSON schema

Write one JSON file atomically to:

```text
.ai-editor/skills/learned/pending/<runId>-<slug>.json
```

Use `$ANAKOT_RUN_ID` from your environment for `<runId>` (fall back to a short
unique id if unset) and a lowercase kebab-case `<slug>`.

```json
{
  "id": "prop-<runId>-<slug>",
  "runId": "<ANAKOT_RUN_ID>",
  "slug": "brand-hook-caption",
  "title": "Brand 9:16 Hook & Caption Pop",
  "summary": "Fast 3-second vertical hook with high-contrast kinetic captions and B-roll cadence.",
  "kind": "both",
  "category": "Hooks & Captions",
  "tags": ["9:16", "shorts", "hook", "captions"],
  "aspectRatios": ["9:16", "16:9"],
  "defaultDuration": 3.5,
  "workflowMarkdown": "## When to use\nUse on talking-head shorts...\n\n## Steps\n1. Cut to the strongest hook line in 0-3s.\n2. Place kinetic captions in title-safe center-lower zone.\n3. Swap B-roll every 3-4 seconds.",
  "templateMeta": {
    "id": "brand-hook-caption",
    "name": "Brand Hook Caption",
    "description": "High-contrast centered vertical caption pop",
    "category": "Captions",
    "defaultDuration": 3.5,
    "modulePath": "motion/brand-hook-caption.ts",
    "propSchema": [
      { "key": "text", "label": "Text", "type": "text", "defaultValue": "Watch this first" },
      { "key": "accentColor", "label": "Accent", "type": "color", "defaultValue": "#F59E0B" }
    ],
    "tags": ["caption", "hook"],
    "aspectRatios": ["9:16"]
  },
  "motionModuleSource": "export function render(ctx: CanvasRenderingContext2D, state: { width: number; height: number; time: number; duration: number; progress: number; props: Record<string, string | number | boolean>; }): void {\n  ctx.save();\n  ctx.restore();\n}\n",
  "createdAt": "2026-12-27T00:00:00Z"
}
```

### Field notes

- `id` (string): unique proposal id.
- `runId` (string): value of `$ANAKOT_RUN_ID` so the studio links the card to this run.
- `slug` (string, optional): kebab-case identifier for promoted filenames.
- `title` (string, required): concise human-readable name shown on the Save card.
- `summary` (string, required): 1–2 sentences explaining what the workflow/template does.
- `kind` (`"workflow" | "template" | "both"`):
  - `"workflow"` — reusable editorial steps (`workflowMarkdown`).
  - `"template"` — reusable motion graphic (`templateMeta` + `motionModuleSource`).
  - `"both"` — workflow + motion template together.
- `category`, `tags`, `aspectRatios`, `defaultDuration` (optional): discovery metadata.
- `workflowMarkdown` (optional): step-by-step reusable instructions.
- `templateMeta` (optional): valid `TemplateMeta` object matching `project.json`.
- `motionModuleSource` (optional): self-contained deterministic Canvas2D TypeScript exporting `render(ctx, state)`.

## 5. Reporting staged proposals in your final reply

After writing the pending proposal JSON, mention it concisely at the end of
your reply and ask the user whether they want to save it as a reusable skill or
template (the studio also displays a **Save / Discard** card automatically when
your turn completes).
