//! Project workspace persistence.
//!
//! A anakot project is a plain folder on disk:
//!
//! ```text
//! project.json            canonical manifest (camelCase JSON)
//! motion/*.ts             Canvas2D motion-graphics modules
//! templates/              reusable template definitions
//! assets/{a-cut,b-cut,voice,refs}/
//! .ai-editor/AGENT_GUIDE.md
//! .ai-editor/skills/cutcode-video-editor/  (bundled AI editing skill)
//! ```
//!
//! All writes go through [`atomic_write`] (`.tmp` + rename) so the live file
//! watcher never observes a half-written manifest.

use crate::models::agent::{
    AgentHistoryEntry, ChatImageAttachment, LearnedSkillEntry, LearnedSkillKind,
    LearnedSkillProposal, ProjectPreferences,
};
use crate::models::project::{
    normalize_manifest, normalized_manifest, MotionFileEntry, ProjectManifest, Track, TrackKind,
};
use base64::Engine as _;
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use thiserror::Error;

/// Canonical manifest file name inside a project root.
pub const PROJECT_FILE_NAME: &str = "project.json";
/// Folder that holds AI-authored motion-graphics modules.
pub const MOTION_DIR_NAME: &str = "motion";
/// Hidden studio metadata folder inside a project root.
pub const AI_EDITOR_DIR_NAME: &str = ".ai-editor";
/// Shared cross-provider chat transcript JSON file under `.ai-editor/`.
pub const CHAT_HISTORY_FILE_NAME: &str = "chat_history.json";
/// Rendered markdown conversation context refreshed before each agent run.
pub const CONVERSATION_FILE_NAME: &str = "CONVERSATION.md";
/// Per-project editorial/onboarding preferences file under `.ai-editor/`.
pub const PREFERENCES_FILE_NAME: &str = "preferences.json";
/// Chat image attachments folder under `.ai-editor/`.
pub const ATTACHMENTS_DIR_NAME: &str = "attachments";
/// Temporary motion overlay PNG sequences folder under `.ai-editor/`.
pub const EXPORT_OVERLAYS_DIR_NAME: &str = "export_overlays";
/// Active learned skills root directory relative to project root.
pub const LEARNED_SKILLS_REL_DIR: &str = ".ai-editor/skills/learned";
/// Pending learned skill proposals directory relative to project root.
pub const LEARNED_SKILLS_PENDING_REL_DIR: &str = ".ai-editor/skills/learned/pending";
/// Active learned template files directory relative to project root.
pub const LEARNED_SKILLS_TEMPLATES_REL_DIR: &str = ".ai-editor/skills/learned/templates";
/// Human/agent-readable index of active learned skills.
pub const LEARNED_SKILLS_INDEX_FILE_NAME: &str = "INDEX.md";
/// Structured registry of active learned skills.
pub const LEARNED_SKILLS_REGISTRY_FILE_NAME: &str = "registry.json";
/// Maximum entries retained in `.ai-editor/chat_history.json`.
pub const MAX_CHAT_HISTORY_ENTRIES: usize = 200;
/// Maximum decoded size of a chat image attachment (10 MiB).
pub const MAX_ATTACHMENT_BYTES: usize = 10 * 1024 * 1024;
/// Maximum base64 text length accepted before decoding (prevents OOM).
const MAX_ATTACHMENT_BASE64_LEN: usize = 14 * 1024 * 1024;
/// Maximum size of a pending learned-skill proposal JSON file (512 KiB).
pub const MAX_PROPOSAL_FILE_BYTES: u64 = 512 * 1024;
const MAX_HISTORY_CONTENT_CHARS: usize = 32_000;
const MAX_HISTORY_ERROR_CHARS: usize = 4_000;
const RESERVED_LEARNED_SLUGS: [&str; 4] = ["index", "registry", "pending", "templates"];
const REDACTED_SECRET_PLACEHOLDER: &str = "[REDACTED]";

/// Redact any Google/Gemini `AIzaSy...` key token in `text`.
fn scrub_aizasy_tokens(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(idx) = rest.find("AIzaSy") {
        out.push_str(&rest[..idx]);
        let after = &rest[idx..];
        let token_len = after
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
            .count();
        if token_len >= 10 {
            out.push_str(REDACTED_SECRET_PLACEHOLDER);
            rest = &after[token_len..];
        } else {
            out.push_str(&after[..token_len.max(6)]);
            rest = &after[token_len.max(6)..];
        }
    }
    out.push_str(rest);
    out
}

/// Scrub all provided configured secrets AND any `AIzaSy...` API key tokens
/// from `text`.
pub fn scrub_sensitive_text_with(text: &str, secrets: &[String]) -> String {
    let scrubbed = crate::tts::gemini_client::scrub_secrets(text, secrets);
    scrub_aizasy_tokens(&scrubbed)
}

/// Scrub all configured Gemini secrets (`all_configured_secrets()`) and any
/// `AIzaSy...` key tokens from `text`.
pub fn scrub_sensitive_text(text: &str) -> String {
    let secrets = crate::tts::gemini_client::all_configured_secrets();
    scrub_sensitive_text_with(text, &secrets)
}
/// Folders scaffolded by [`create_project`].
pub const SCAFFOLD_DIRS: [&str; 7] = [
    "assets/a-cut",
    "assets/b-cut",
    "assets/voice",
    "assets/refs",
    "motion",
    "templates",
    ".ai-editor",
];

const AGENT_GUIDE_TEMPLATE: &str = r#"# anakot — AI Agent Guide

Project: **{{project_name}}**

This folder is a **anakot** project. The desktop studio watches it live:
edits you make to `project.json` or `motion/*.ts` are streamed straight back into
the running app, and timeline edits made in the app are written back to disk.

## Folder layout

```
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
```

This guide is written to `.ai-editor/AGENT_GUIDE.md` when the project is created.

## AI editing skill

Before editing a project, read `.ai-editor/skills/cutcode-video-editor/SKILL.md`
and load the relevant reference in
`.ai-editor/skills/cutcode-video-editor/references/`:

- `sequencer-and-effects.md` — Blender-style channels, strip types, effect
  strips, blend modes, all 8 modifier types, meta strips, extended strip fields,
  crops/flips/filters, scene settings, and timeline markers.
- `footage-editing.md` — cut/trim/split/layer footage, audio, captions, and
  matching a reference storyboard.
- `long-video-rough-cut.md` — fast keyframe-only rough cut for long footage
  (>2 min): 2–4 contact sheets, silence map, no OpenCV loops or OCR, batched TTS.
- `motion-graphics.md` — Canvas2D motion-graphics contract, helpers, and recipes.
- `keyframes.md` — keyframe schema, easings, timing patterns, and split/trim
  remapping.
- `templates-and-export.md` — built-in/custom templates and what the MP4 export
  actually renders.
- `voiceover-tts.md` — zero-leak Gemini 3.8 TTS voiceover CLI
  (`"$ANAKOT_CLI_BIN" --tts-cli`), script cleanup, Khmer/vocal tags, and
  placing generated speech onto the voice track.
- `learned-skills.md` — reusing active learned skills under
  `.ai-editor/skills/learned/` and staging pending workflow/template proposals.
- `troubleshooting.md` — validation checklist and common error fixes.

## Shared conversation, preferences, selected object & attachments

- **Shared cross-provider history:** read `.ai-editor/CONVERSATION.md` alongside
  `.ai-editor/CONTEXT.md`. Conversation turns can span Claude, Codex,
  Antigravity, and OpenCode — continue prior plans and decisions unless the user
  redirects (no provider-native resume flags required).
- **Editorial preferences & onboarding:** obey `## Editorial Preferences` in
  `CONTEXT.md` (16:9 → 1920×1080, 9:16 → 1080×1920; `tts` → generate narration
  via zero-leak `"$ANAKOT_CLI_BIN" --tts-cli`; `user` → do not generate TTS,
  leave narration to user recordings). When preferences are incomplete on first
  footage drop or first prompt, ask for format and voiceover mode via a
  `cutcode-question` block unless already specified.
- **Selected object:** when `## Selected Object` appears in `CONTEXT.md`, treat
  vague references ("this", "it", "this object") as targeting that clip id.
- **Attached images:** inspect files listed under `## Attached Images`
  (`.ai-editor/attachments/*`) directly with file/image tools.
- **Learned skills:** consult active entries in `## Learned Skills & Templates`
  (`.ai-editor/skills/learned/INDEX.md`) before inventing workflows. Stage new
  reusable workflows/templates ONLY as pending JSON under
  `.ai-editor/skills/learned/pending/<runId>-<slug>.json` (using
  `$ANAKOT_RUN_ID`), never overwrite active learned files, remember pending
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

1. Check `## Available Templates` in `.ai-editor/CONTEXT.md` for `id`,
   `category`, `tags`, `aspectRatios`, `defaultDuration`, `modulePath`,
   `propSchema`, and `previewThumbnail`.
2. Pick the template matching the edit's **category/purpose**, **aspect ratio**,
   and **duration**; insert a `motion_gfx` clip with `motionModule` and
   `props` populated from `propSchema` defaults.
3. If none fits, create `motion/<id>.ts` exporting `render` and register a
   `TemplateMeta` entry in `project.json.templates[]`.

## Reference video blueprint

When `.ai-editor/CONTEXT.md` includes `## Reference Video Blueprint`, it lists
the reference duration, fps, dimensions, storyboard frames under
`.ai-editor/reference_frames/`, and an analysis checklist. Inspect the actual
frames—never guess from the filename—and analyze shot timing/cut rhythm,
pacing/energy, layout/framing, palette/lighting, typography/graphics, and audio
vibe. Rebuild the style as editable timeline clips and `motion/*.ts` modules
without copying watermarks, faces, logos, or brand assets.

## Voiceover generation (zero-leak Gemini TTS)

- **Zero-leak rule:** NEVER read `~/.config/anakot/secrets.json`, inspect
  `GEMINI_API_KEY`, or pass `--api-key`. Keys stay isolated inside the
  desktop binary.
- Check `## Voiceover / Gemini TTS` in `.ai-editor/CONTEXT.md`
  (`Configured: yes/no`) or run `"$ANAKOT_CLI_BIN" --tts-cli --status`. When
  unconfigured, guide the user to open Voice → Speech settings and save their
  Gemini API key.
- Generate narration via `"$ANAKOT_CLI_BIN" --tts-cli --project-root .`
  (`--text` for short lines or UTF-8 `--text-file` for long/Khmer scripts),
  then place the returned `relativePath`, `durationSec`, and
  `waveformPeaks` onto an unlocked `voice` track (`stripType: "sound"`,
  subtle `fadeIn`/`fadeOut`) and sync captions/B-roll to actual spoken
  duration. See `references/voiceover-tts.md`.

## project.json rules

- JSON is **camelCase** (`rootDir`, `timelineStart`, `sourceIn`, `stripType`,
  `blendMode`, `colorTag`, `flipX`, `flipY`, `wrapWidth`, ...).
- Tracks are 1-based sequencer **channels** (`track.channel >= 1`; **higher
  channel composites on top**). `track.kind` is presentation only:
  `"motion_gfx"`, `"b_cut"`, `"a_cut"`, `"voice"`, or `"channel"`. Legacy
  manifests without `channel` derive it from `order`.
- Clips are **strips**. `clip.trackId` must reference an existing track.
  Optional `stripType` is one of `"movie"`, `"image"`, `"sound"`, `"text"`,
  `"color"`, `"adjustment"`, `"effect"`, `"motion"`, `"meta"` (inferred from
  `kind` / `sourcePath` when absent).
- Optional sequencer fields on clips: `blendMode` (14 modes, default
  `"normal"`), `effect` (12 effect types: `crossfade`, `gamma_cross`, `wipe`,
  `add`, `subtract`, `multiply`, `alpha_over`, `alpha_under`, `color_mix`,
  `glow`, `gaussian_blur`, `speed`), `text`, `modifiers[]` (all 8 types:
  `brightness_contrast`, `blur`, `color_balance`, `curves`, `hue_correct`,
  `white_balance`, `tone_map`, `sound_eq`), `crop`, `flipX`/`flipY`,
  `filter` (`nearest`/`bilinear`/`bicubic`), `saturation`, `multiply`,
  `color` (fill color for `color` strips), `colorTag`, `locked`, `muted`.
  Extended fields: `metaClips` (nested strips for `"meta"` containers),
  `connectedGroupId`, `reverseFrames`, `pan`, `showWaveform`, `soundOffset`,
  `holdStart`/`holdEnd`, `colorWidth`/`colorHeight`, `multiplyAlpha`, `strobe`.
  See `references/sequencer-and-effects.md` for exact wire values, ranges,
  defaults, and examples.
- Root-level `markers[]` stores timeline markers:
  `{ "id", "name", "time", "color?" }`. Optional scene settings:
  `previewRange` (`{ "enabled", "start", "end" }`) and `colorManagement`
  (`{ "viewTransform": "standard"|"agx"|"filmic", "exposure": -10..10,
  "gamma": 0.1..5 }`).
- Capability limits: preview applies all 7 visual modifiers
  (`brightness_contrast`, `blur`, `color_balance`, `curves`, `hue_correct`,
  `white_balance`, `tone_map`) as approximate CSS/Canvas filters and ignores
  `sound_eq`; export applies all 8 modifiers approximately (visual filters plus
  `sound_eq` peaking equalizers on exported audio), with `maskInfluence`
  scaling effects in both paths. Meta strips (`stripType: "meta"` +
  `metaClips`), `reverseFrames`, `holdStart`/`holdEnd`, `strobe`,
  `colorWidth`/`colorHeight`, and `multiplyAlpha` render/export with
  documented approximations. Exported audio also applies `pan`,
  `soundOffset`, audio holds, `reverseFrames`, and `sound_eq`; preview audio
  is basic sync and ignores those. `colorManagement` applies approximate
  final-composite curves in preview and export; `previewRange` restricts
  preview transport playback to the frame range (frames map to seconds via
  `frame / fps`; Start/End seek to range edges; export still renders the full
  timeline); `showWaveform` toggles that strip's timeline waveform visibility
  (no render/export effect); `connectedGroupId` drives editor connected
  selection. Proxy/cache controls are local UI state only — not persisted, no
  proxy media is generated or consumed by preview/export.
- Keep `rootDir` pointing at this folder, keep existing ids stable, and do not
  edit or delete locked clips (`clip.locked: true`) or tracks
  (`track.locked: true`) unless asked.
- Times are seconds (`f64`); `fps` is a float (23.976 / 29.97 / 59.94 are valid).
- Clip transforms: `{ "x", "y", "scale", "rotation", "opacity" }` (`opacity` is
  the strip's blend opacity, `0..1`).
- Motion-graphics clips live on a `motion_gfx` (or `channel`) track with
  `clip.motionModule` (e.g. `"motion/my-module.ts"`) and store
  template values in `clip.props`.
- Template metadata lives in `project.json`'s `templates` array using
  `TemplateMeta`: `id`, `name`, `description`, `defaultDuration`,
  `modulePath`, `propSchema`, and optional `category`, `tags`,
  `aspectRatios`, and `previewThumbnail`.

## Keyframes

- Keyframes live under `clip.keyframes`, keyed by property:
  `"x" | "y" | "scale" | "rotation" | "opacity" | "volume" | "prop.<key>"`.
- Each property maps to an array of `{ "id", "time", "value", "easing" }`.
- `time` is in seconds relative to the clip start; `value` is a number.
- `easing` is one of `"linear"`, `"easeIn"`, `"easeOut"`, `"easeInOut"`,
  `"spring"`.
- `prop.<key>` keyframes animate a template prop declared in `propSchema`;
  resolved values are exposed to the module through `state.props`.

## Motion module contract

```ts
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
```

- Export **`render`** as a named export (`export function render(ctx, state)` or
  `export const render = (ctx, state) => ...`); a missing export or a thrown
  error is shown as an inline diagnostic badge in the preview instead of
  crashing.
- Modules are transpiled from TypeScript at runtime (types are stripped,
  exports become CommonJS); no external imports are required.
- Use `state.progress` (or `state.time`) for deterministic animation so exports
  match the live preview. Never use `Math.random()` for persistent layout.
- Read prop overrides from `state.props` with sensible fallbacks matching the
  template's `propSchema` defaults.
- Use standard Canvas2D drawing calls; keep each module self-contained.

## Built-in templates

<!-- TEMPLATES:START -->
| Template id | Name | Category | Duration | Module path | Props |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `kinetic-lower-third` | Kinetic Lower Third | Lower Thirds | 4s | `motion/kinetic-lower-third.ts` | `title` (text), `subtitle` (text), `label` (text), `accentColor` (color) |
| `caption-pop` | Caption Pop | Captions | 3s | `motion/caption-pop.ts` | `text` (text), `emphasis` (text), `accentColor` (color), `backgroundColor` (color), `textColor` (color) |
| `metric-counter` | Metric Counter | Data & KPIs | 4s | `motion/metric-counter.ts` | `label` (text), `targetValue` (number), `prefix` (text), `suffix` (text), `trend` (number), `trendLabel` (text), `decimals` (number), `accentColor` (color) |
| `title-reveal` | Title Reveal | Titles | 5s | `motion/title-reveal.ts` | `title` (text), `subtitle` (text), `accentColor` (color) |
| `callout-badge` | Callout Badge | Callouts | 3.5s | `motion/callout-badge.ts` | `label` (text), `value` (text), `accentColor` (color), `corner` (select) |
| `broll-frame` | B-Roll Frame | Frames | 5s | `motion/broll-frame.ts` | `label` (text), `accentColor` (color), `position` (select) |
<!-- TEMPLATES:END -->

Each template id maps to `motion/<id>.ts` and can be inserted on the
`motion_gfx` track via `clip.motionModule`. Copy a template's source into a new
`motion/*.ts` file and adjust `clip.props` to customise it.

## Workflow tips

- Read `.ai-editor/CONTEXT.md` first (timeline snapshot, playhead/selection,
  `## Available Templates`, and any `## Reference Video Blueprint`).
- Prefer small, targeted edits and keep the JSON valid after every save.
- The studio writes atomically; if you write `project.json` yourself, write a
  temporary file and rename it over the original to avoid partial reads.
- After editing a motion module, touch `project.json` (or wait for the app's
  hot-reload poll) to refresh the preview.
- Validate a module quickly by rendering it at `progress = 0, 0.5, 1.0`; a
  compile or runtime error will appear as a red "MOTION ERROR" diagnostic badge.
- Report files changed, clip ids/timestamp ranges touched, template(s) selected,
  and preview/export approximations.
- Export limits: the extended sequencer pipeline exports channels, strip types
  (`movie`/`image`/`color`/`text`/`adjustment`/`effect`/`motion`/`meta`),
  blend modes, all 8 modifiers (approximate visual filters plus audio
  `sound_eq`), static transforms/crop/flip, `reverseFrames`,
  `holdStart`/`holdEnd`, `strobe`, `colorWidth`/`colorHeight`,
  `multiplyAlpha`, recursive meta flattening, and approximate `colorManagement`
  curves; audio applies static `volume`/`fadeIn`/`fadeOut`, `pan`,
  `soundOffset`, holds, `reverseFrames`, `sound_eq`, and `speed`
  `atempo`. Animated non-motion keyframes (transform/opacity/volume) are
  preview-only (`motion` keyframes export via the overlay PNG pass).
  `previewRange` restricts preview transport playback only (export always
  renders the full timeline), proxy/cache controls are local UI state only and
  do not alter export, and preview audio ignores extended audio fields and
  `sound_eq`. Use
  native `effect` strips (`crossfade`/`gamma_cross`/`wipe`) or a short
  `motion_gfx` overlay for exported transitions.

"#;

#[derive(Debug, Error)]
pub enum WorkspaceError {
    #[error("project already exists at {0}")]
    ProjectExists(String),
    #[error("project.json not found in {0}")]
    ProjectNotFound(String),
    #[error("invalid project: {0}")]
    InvalidProject(String),
    #[error("invalid project name: {0}")]
    InvalidName(String),
    #[error("path escapes the project motion directory: {0}")]
    PathTraversal(String),
    #[error("invalid path: {0}")]
    InvalidPath(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

/// Path of the manifest inside a project root.
pub fn project_file(root_dir: &Path) -> PathBuf {
    root_dir.join(PROJECT_FILE_NAME)
}

/// The four canonical NLE tracks, in top-to-bottom order.
pub fn default_tracks() -> Vec<Track> {
    [
        ("track-motion", TrackKind::MotionGfx, "Motion GFX"),
        ("track-bcut", TrackKind::BCut, "B-Cut"),
        ("track-acut", TrackKind::ACut, "A-Cut"),
        ("track-voice", TrackKind::Voice, "Voice"),
    ]
    .into_iter()
    .enumerate()
    .map(|(order, (id, kind, name))| Track {
        id: id.to_string(),
        kind,
        name: name.to_string(),
        muted: false,
        hidden: false,
        locked: false,
        order: order as i32,
        channel: Some(4 - order as i32),
    })
    .collect()
}

/// Create a new project folder, scaffolding assets, motion and the agent guide.
pub fn create_project(
    root_dir: impl AsRef<Path>,
    name: &str,
) -> Result<ProjectManifest, WorkspaceError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(WorkspaceError::InvalidName(
            "project name cannot be empty".to_string(),
        ));
    }

    let root = prepare_root(root_dir.as_ref())?;
    let manifest_path = project_file(&root);
    if manifest_path.exists() {
        return Err(WorkspaceError::ProjectExists(root.display().to_string()));
    }

    for dir in SCAFFOLD_DIRS {
        fs::create_dir_all(root.join(dir))?;
    }

    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
    let manifest = ProjectManifest {
        version: "1.0.0".to_string(),
        id: format!("proj_{}", uuid::Uuid::new_v4().simple()),
        name: name.to_string(),
        root_dir: root.to_string_lossy().into_owned(),
        width: 1920,
        height: 1080,
        fps: 30.0,
        tracks: default_tracks(),
        clips: Vec::new(),
        templates: Vec::new(),
        markers: None,
        start_frame: None,
        end_frame: None,
        preview_range: None,
        color_management: None,
        created_at: now.clone(),
        updated_at: now,
    };

    let mut manifest = manifest;
    normalize_manifest(&mut manifest);

    let content = serialize_manifest(&manifest)?;
    atomic_write(&manifest_path, &content)?;
    atomic_write(
        &root.join(".ai-editor").join("AGENT_GUIDE.md"),
        &agent_guide(name),
    )?;
    crate::agents::skill::ensure_project_skill_files(&root)?;

    Ok(manifest)
}

/// Open an existing project, rebasing `rootDir` onto the folder it was found in.
pub fn open_project(root_dir: impl AsRef<Path>) -> Result<ProjectManifest, WorkspaceError> {
    let root = prepare_root(root_dir.as_ref())?;
    let manifest_path = project_file(&root);
    if !manifest_path.exists() {
        return Err(WorkspaceError::ProjectNotFound(root.display().to_string()));
    }

    let content = fs::read_to_string(&manifest_path)?;
    let mut manifest: ProjectManifest = serde_json::from_str(&content)?;
    normalize_manifest(&mut manifest);
    validate_manifest(&manifest)?;
    manifest.root_dir = root.to_string_lossy().into_owned();
    Ok(manifest)
}

/// Serialize a manifest in the exact on-disk format (pretty JSON + newline).
pub fn serialize_manifest(manifest: &ProjectManifest) -> Result<String, WorkspaceError> {
    let normalized = normalized_manifest(manifest.clone());
    validate_manifest(&normalized)?;
    let mut json = serde_json::to_string_pretty(&normalized)?;
    json.push('\n');
    Ok(json)
}

/// Persist a manifest without suppression bookkeeping (used by tests/tools).
pub fn save_project(manifest: &ProjectManifest) -> Result<String, WorkspaceError> {
    let content = serialize_manifest(manifest)?;
    let root = PathBuf::from(manifest.root_dir.trim());
    write_project_file(&root, &content)?;
    Ok(project_file(&root).to_string_lossy().into_owned())
}

/// Atomically write raw manifest JSON to `<root>/project.json`.
pub fn write_project_file(root_dir: &Path, content: &str) -> Result<(), WorkspaceError> {
    let root = prepare_root(root_dir)?;
    atomic_write(&project_file(&root), content)
}

/// Read every `motion/**/*.ts(x)` module, sorted by relative path.
pub fn read_motion_files(
    root_dir: impl AsRef<Path>,
) -> Result<Vec<MotionFileEntry>, WorkspaceError> {
    let root = root_dir.as_ref();
    let motion_dir = root.join(MOTION_DIR_NAME);
    let mut entries = Vec::new();
    if motion_dir.is_dir() {
        collect_motion_files(root, &motion_dir, &mut entries)?;
    }
    entries.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(entries)
}

/// Write a motion module, rejecting any path that escapes `<root>/motion/`.
pub fn write_motion_file(
    root_dir: &Path,
    relative_path: &str,
    content: &str,
) -> Result<MotionFileEntry, WorkspaceError> {
    let target = resolve_motion_path(root_dir, relative_path)?;
    atomic_write(&target, content)?;

    let relative = target
        .strip_prefix(root_dir)
        .map(to_slash)
        .unwrap_or_else(|_| to_slash(&target));
    let updated_at = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);

    Ok(MotionFileEntry {
        relative_path: relative,
        content: content.to_string(),
        updated_at: Some(updated_at),
    })
}

/// Resolve a caller-supplied motion path inside `<root>/motion/`.
///
/// Accepts both `motion/foo.ts` and `foo.ts`, rejects absolute paths, `..`
/// traversal and symlinks that resolve outside the motion folder.
pub fn resolve_motion_path(
    root_dir: &Path,
    relative_path: &str,
) -> Result<PathBuf, WorkspaceError> {
    let trimmed = relative_path.trim();
    if trimmed.is_empty() {
        return Err(WorkspaceError::PathTraversal(relative_path.to_string()));
    }

    let relative = Path::new(trimmed);
    if relative.is_absolute() {
        return Err(WorkspaceError::PathTraversal(relative_path.to_string()));
    }

    let mut parts: Vec<std::ffi::OsString> = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_os_string()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(WorkspaceError::PathTraversal(relative_path.to_string()));
            }
        }
    }

    if parts
        .first()
        .map(|part| part.to_string_lossy() == MOTION_DIR_NAME)
        .unwrap_or(false)
    {
        parts.remove(0);
    }
    if parts.is_empty() {
        return Err(WorkspaceError::PathTraversal(relative_path.to_string()));
    }

    let motion_dir = root_dir.join(MOTION_DIR_NAME);
    fs::create_dir_all(&motion_dir)?;

    let target = parts
        .iter()
        .fold(motion_dir.clone(), |acc, part| acc.join(part));
    let parent = target
        .parent()
        .ok_or_else(|| WorkspaceError::InvalidPath(target.display().to_string()))?;
    fs::create_dir_all(parent)?;

    let canonical_motion = fs::canonicalize(&motion_dir)?;
    let canonical_parent = fs::canonicalize(parent)?;
    if !canonical_parent.starts_with(&canonical_motion) {
        return Err(WorkspaceError::PathTraversal(relative_path.to_string()));
    }
    if target.exists() {
        let canonical_target = fs::canonicalize(&target)?;
        if !canonical_target.starts_with(&canonical_motion) {
            return Err(WorkspaceError::PathTraversal(relative_path.to_string()));
        }
    }

    Ok(target)
}

/// Write `bytes` to `path` via a unique sibling `.tmp` file + rename.
pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> Result<(), WorkspaceError> {
    let parent = path
        .parent()
        .ok_or_else(|| WorkspaceError::InvalidPath(path.display().to_string()))?;
    let file_name = path
        .file_name()
        .ok_or_else(|| WorkspaceError::InvalidPath(path.display().to_string()))?;
    fs::create_dir_all(parent)?;

    let tmp_path = parent.join(format!(
        "{}.{}.tmp",
        file_name.to_string_lossy(),
        uuid::Uuid::new_v4().simple()
    ));
    {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }

    if let Err(first_err) = fs::rename(&tmp_path, path) {
        if path.exists() && fs::remove_file(path).is_ok() {
            if let Err(second_err) = fs::rename(&tmp_path, path) {
                let _ = fs::remove_file(&tmp_path);
                return Err(second_err.into());
            }
        } else {
            let _ = fs::remove_file(&tmp_path);
            return Err(first_err.into());
        }
    }
    Ok(())
}

/// Write `content` to `path` via sibling `.tmp` + rename.
pub fn atomic_write(path: &Path, content: &str) -> Result<(), WorkspaceError> {
    atomic_write_bytes(path, content.as_bytes())
}

fn ensure_no_symlink_components(base: &Path, relative_parts: &[std::ffi::OsString]) -> Result<(), WorkspaceError> {
    let mut cursor = base.to_path_buf();
    for part in relative_parts {
        cursor.push(part);
        if let Ok(meta) = fs::symlink_metadata(&cursor) {
            if meta.file_type().is_symlink() {
                return Err(WorkspaceError::PathTraversal(cursor.display().to_string()));
            }
        }
    }
    Ok(())
}

fn ensure_ai_editor_dir(root_dir: &Path) -> Result<PathBuf, WorkspaceError> {
    let root = prepare_root(root_dir)?;
    let ai_dir = root.join(AI_EDITOR_DIR_NAME);
    if let Ok(meta) = fs::symlink_metadata(&ai_dir) {
        if meta.file_type().is_symlink() {
            return Err(WorkspaceError::PathTraversal(ai_dir.display().to_string()));
        }
    }
    fs::create_dir_all(&ai_dir)?;
    let canonical_root = fs::canonicalize(&root)?;
    let canonical_ai = fs::canonicalize(&ai_dir)?;
    if !canonical_ai.starts_with(&canonical_root) {
        return Err(WorkspaceError::PathTraversal(ai_dir.display().to_string()));
    }
    Ok(canonical_ai)
}

fn parse_safe_relative_parts(
    relative: &str,
) -> Result<Vec<std::ffi::OsString>, WorkspaceError> {
    let trimmed = relative.trim();
    if trimmed.is_empty() {
        return Err(WorkspaceError::PathTraversal(relative.to_string()));
    }
    let rel = Path::new(trimmed);
    if rel.is_absolute() {
        return Err(WorkspaceError::PathTraversal(relative.to_string()));
    }
    let mut parts: Vec<std::ffi::OsString> = Vec::new();
    for component in rel.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_os_string()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(WorkspaceError::PathTraversal(relative.to_string()));
            }
        }
    }
    if parts.is_empty() {
        return Err(WorkspaceError::PathTraversal(relative.to_string()));
    }
    Ok(parts)
}

/// Resolve an existing path strictly inside `<root>/.ai-editor/` without
/// creating any directories on disk. Returns `Ok(None)` when `root_dir`,
/// `.ai-editor`, or any subpath segment does not exist yet.
fn resolve_existing_ai_editor_path(
    root_dir: &Path,
    relative_under_ai_editor: &str,
) -> Result<Option<PathBuf>, WorkspaceError> {
    let parts = parse_safe_relative_parts(relative_under_ai_editor)?;
    if root_dir.as_os_str().is_empty() {
        return Err(WorkspaceError::InvalidPath(
            "project root cannot be empty".to_string(),
        ));
    }
    let abs_root = if root_dir.is_absolute() {
        root_dir.to_path_buf()
    } else {
        std::env::current_dir()?.join(root_dir)
    };
    if !abs_root.is_dir() {
        return Ok(None);
    }
    let canonical_root = fs::canonicalize(&abs_root)?;
    let ai_dir = canonical_root.join(AI_EDITOR_DIR_NAME);
    match fs::symlink_metadata(&ai_dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(WorkspaceError::PathTraversal(ai_dir.display().to_string()));
            }
            if !meta.is_dir() {
                return Ok(None);
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err.into()),
    }
    let canonical_ai = fs::canonicalize(&ai_dir)?;
    if !canonical_ai.starts_with(&canonical_root) {
        return Err(WorkspaceError::PathTraversal(ai_dir.display().to_string()));
    }

    let mut cursor = canonical_ai.clone();
    for part in &parts {
        cursor.push(part);
        match fs::symlink_metadata(&cursor) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(WorkspaceError::PathTraversal(cursor.display().to_string()));
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err.into()),
        }
    }
    let canonical_target = fs::canonicalize(&cursor)?;
    if !canonical_target.starts_with(&canonical_ai) {
        return Err(WorkspaceError::PathTraversal(
            relative_under_ai_editor.to_string(),
        ));
    }
    Ok(Some(canonical_target))
}

/// Resolve a relative path strictly inside `<root>/.ai-editor/`, rejecting
/// absolute paths, `..` traversal, and symlinks anywhere beneath `.ai-editor/`.
pub fn resolve_ai_editor_path(
    root_dir: &Path,
    relative_under_ai_editor: &str,
) -> Result<PathBuf, WorkspaceError> {
    let parts = parse_safe_relative_parts(relative_under_ai_editor)?;

    let canonical_ai = ensure_ai_editor_dir(root_dir)?;
    ensure_no_symlink_components(&canonical_ai, &parts)?;

    let target = parts
        .iter()
        .fold(canonical_ai.clone(), |acc, part| acc.join(part));
    let parent = target
        .parent()
        .ok_or_else(|| WorkspaceError::InvalidPath(target.display().to_string()))?;
    fs::create_dir_all(parent)?;

    let canonical_parent = fs::canonicalize(parent)?;
    if !canonical_parent.starts_with(&canonical_ai) {
        return Err(WorkspaceError::PathTraversal(
            relative_under_ai_editor.to_string(),
        ));
    }
    if target.exists() {
        let canonical_target = fs::canonicalize(&target)?;
        if !canonical_target.starts_with(&canonical_ai) {
            return Err(WorkspaceError::PathTraversal(
                relative_under_ai_editor.to_string(),
            ));
        }
    }
    Ok(target)
}

fn sanitize_id_segment(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut prev_sep = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
            prev_sep = false;
        } else if !prev_sep && !out.is_empty() {
            out.push('_');
            prev_sep = true;
        }
    }
    let trimmed = out.trim_matches(['_', '-']);
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.chars().take(64).collect()
    }
}

/// Validate a caller-supplied export `overlay_dir` for path traversal, symlink
/// escape (across every component, not just the leaf), and strict containment
/// strictly inside `project_root`. Does not create directories on disk.
pub fn validate_overlay_dir_path(
    project_root: &Path,
    overlay_dir: &str,
) -> Result<PathBuf, WorkspaceError> {
    if project_root.as_os_str().is_empty() {
        return Err(WorkspaceError::InvalidPath(
            "project root cannot be empty".to_string(),
        ));
    }
    let trimmed = overlay_dir.trim();
    if trimmed.is_empty() {
        return Err(WorkspaceError::InvalidPath(
            "overlay directory cannot be empty".to_string(),
        ));
    }
    let candidate = Path::new(trimmed);
    for component in candidate.components() {
        if matches!(component, Component::ParentDir) {
            return Err(WorkspaceError::PathTraversal(overlay_dir.to_string()));
        }
    }

    let abs_root = if project_root.is_absolute() {
        project_root.to_path_buf()
    } else {
        std::env::current_dir()?.join(project_root)
    };
    if !abs_root.is_dir() {
        return Err(WorkspaceError::InvalidPath(format!(
            "project root does not exist: {}",
            abs_root.display()
        )));
    }
    let canonical_root = fs::canonicalize(&abs_root)?;

    let relative_parts: Vec<std::ffi::OsString> = if candidate.is_absolute() {
        let stripped = candidate
            .strip_prefix(&canonical_root)
            .or_else(|_| candidate.strip_prefix(&abs_root))
            .map_err(|_| WorkspaceError::PathTraversal(overlay_dir.to_string()))?;
        let mut parts = Vec::new();
        for component in stripped.components() {
            match component {
                Component::Normal(p) => parts.push(p.to_os_string()),
                Component::CurDir => {}
                _ => return Err(WorkspaceError::PathTraversal(overlay_dir.to_string())),
            }
        }
        parts
    } else {
        let mut parts = Vec::new();
        for component in candidate.components() {
            match component {
                Component::Normal(p) => parts.push(p.to_os_string()),
                Component::CurDir => {}
                _ => return Err(WorkspaceError::PathTraversal(overlay_dir.to_string())),
            }
        }
        parts
    };

    if relative_parts.is_empty() {
        return Err(WorkspaceError::PathTraversal(overlay_dir.to_string()));
    }

    // Walk every intermediate and leaf component beneath `canonical_root` so
    // symlinks anywhere in the path cannot escape `project_root`.
    ensure_no_symlink_components(&canonical_root, &relative_parts)?;

    let resolved = relative_parts
        .iter()
        .fold(canonical_root.clone(), |acc, part| acc.join(part));

    if resolved.exists() {
        let canonical_resolved = fs::canonicalize(&resolved)?;
        if canonical_resolved == canonical_root || !canonical_resolved.starts_with(&canonical_root)
        {
            return Err(WorkspaceError::PathTraversal(overlay_dir.to_string()));
        }
        return Ok(canonical_resolved);
    }

    Ok(resolved)
}

/// Create a path-safe overlay directory at `<root>/.ai-editor/export_overlays/<runId>`.
pub fn create_export_overlay_dir(
    root_dir: &Path,
    run_id: &str,
) -> Result<PathBuf, WorkspaceError> {
    let safe_id = sanitize_id_segment(
        run_id,
        &format!("run_{}", uuid::Uuid::new_v4().simple()),
    );
    let rel = format!("{EXPORT_OVERLAYS_DIR_NAME}/{safe_id}");
    let dir = resolve_ai_editor_path(root_dir, &rel)?;
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Safely delete a temporary export overlay run folder strictly inside
/// `<root>/.ai-editor/export_overlays/`.
pub fn cleanup_export_overlay_dir(
    root_dir: &Path,
    overlay_dir: &Path,
) -> Result<(), WorkspaceError> {
    if !overlay_dir.exists() {
        return Ok(());
    }
    if fs::symlink_metadata(overlay_dir)?.file_type().is_symlink() {
        return Err(WorkspaceError::PathTraversal(
            overlay_dir.display().to_string(),
        ));
    }
    let Some(canonical_overlays) =
        resolve_existing_ai_editor_path(root_dir, EXPORT_OVERLAYS_DIR_NAME)?
    else {
        return Err(WorkspaceError::PathTraversal(
            overlay_dir.display().to_string(),
        ));
    };
    if !canonical_overlays.is_dir() {
        return Err(WorkspaceError::PathTraversal(
            overlay_dir.display().to_string(),
        ));
    }
    let canonical_target = fs::canonicalize(overlay_dir)?;
    if canonical_target == canonical_overlays
        || !canonical_target.starts_with(&canonical_overlays)
    {
        return Err(WorkspaceError::PathTraversal(
            overlay_dir.display().to_string(),
        ));
    }
    fs::remove_dir_all(&canonical_target)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChatHistoryFile {
    #[serde(default = "default_schema_version")]
    version: u32,
    #[serde(default)]
    entries: Vec<AgentHistoryEntry>,
}

fn default_schema_version() -> u32 {
    1
}

fn now_rfc3339_millis() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn clip_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max_chars).collect();
        out.push('…');
        out
    }
}

/// Read the shared cross-provider conversation history from
/// `<root>/.ai-editor/chat_history.json`. Missing or corrupt JSON recovers
/// cleanly as an empty list without creating directories on disk.
pub fn read_agent_history(root_dir: &Path) -> Result<Vec<AgentHistoryEntry>, WorkspaceError> {
    let Some(path) = resolve_existing_ai_editor_path(root_dir, CHAT_HISTORY_FILE_NAME)? else {
        return Ok(Vec::new());
    };
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let raw = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(_) => return Ok(Vec::new()),
    };
    if let Ok(envelope) = serde_json::from_str::<ChatHistoryFile>(&raw) {
        return Ok(envelope.entries);
    }
    if let Ok(entries) = serde_json::from_str::<Vec<AgentHistoryEntry>>(&raw) {
        return Ok(entries);
    }
    Ok(Vec::new())
}

fn scrub_history_entry_with(entry: &mut AgentHistoryEntry, secrets: &[String]) {
    entry.content = scrub_sensitive_text_with(&entry.content, secrets);
    if let Some(error) = entry.error.as_deref() {
        entry.error = Some(scrub_sensitive_text_with(error, secrets));
    }
    if let Some(model) = entry.model.as_deref() {
        entry.model = Some(scrub_sensitive_text_with(model, secrets));
    }
    if let Some(ref_name) = entry.reference_video_name.as_deref() {
        entry.reference_video_name = Some(scrub_sensitive_text_with(ref_name, secrets));
    }
    if let Some(sel) = entry.selected_object.as_mut() {
        sel.name = scrub_sensitive_text_with(&sel.name, secrets);
    }
    if let Some(images) = entry.images.as_mut() {
        for img in images.iter_mut() {
            img.file_name = scrub_sensitive_text_with(&img.file_name, secrets);
        }
    }
}

/// Append (or update by `id`) one entry in `<root>/.ai-editor/chat_history.json`,
/// scrubbing any configured secrets / `AIzaSy...` keys and enforcing the
/// 200-entry cap and atomic writes.
pub fn append_agent_history(
    root_dir: &Path,
    entry: AgentHistoryEntry,
) -> Result<AgentHistoryEntry, WorkspaceError> {
    let secrets = crate::tts::gemini_client::all_configured_secrets();
    append_agent_history_with_secrets(root_dir, entry, &secrets)
}

pub(crate) fn append_agent_history_with_secrets(
    root_dir: &Path,
    mut entry: AgentHistoryEntry,
    secrets: &[String],
) -> Result<AgentHistoryEntry, WorkspaceError> {
    if entry.id.trim().is_empty() {
        entry.id = format!("msg_{}", uuid::Uuid::new_v4().simple());
    }
    if entry.timestamp.trim().is_empty() {
        entry.timestamp = now_rfc3339_millis();
    }
    scrub_history_entry_with(&mut entry, secrets);
    entry.content = clip_chars(&entry.content, MAX_HISTORY_CONTENT_CHARS);
    if let Some(error) = entry.error.as_deref() {
        entry.error = Some(clip_chars(error, MAX_HISTORY_ERROR_CHARS));
    }

    let mut entries = read_agent_history(root_dir)?;
    if let Some(existing) = entries.iter_mut().find(|item| item.id == entry.id) {
        *existing = entry.clone();
    } else {
        entries.push(entry.clone());
    }
    if entries.len() > MAX_CHAT_HISTORY_ENTRIES {
        let drop_count = entries.len() - MAX_CHAT_HISTORY_ENTRIES;
        entries.drain(..drop_count);
    }

    let path = resolve_ai_editor_path(root_dir, CHAT_HISTORY_FILE_NAME)?;
    let envelope = ChatHistoryFile {
        version: 1,
        entries,
    };
    let mut json = serde_json::to_string_pretty(&envelope)?;
    json.push('\n');
    atomic_write(&path, &json)?;
    Ok(entry)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImageKind {
    Png,
    Jpeg,
    Webp,
    Gif,
}

impl ImageKind {
    fn from_extension(ext: &str) -> Option<Self> {
        match ext {
            "png" => Some(Self::Png),
            "jpg" | "jpeg" => Some(Self::Jpeg),
            "webp" => Some(Self::Webp),
            "gif" => Some(Self::Gif),
            _ => None,
        }
    }

    fn from_magic_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() >= 8 && bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A])
        {
            return Some(Self::Png);
        }
        if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
            return Some(Self::Jpeg);
        }
        if bytes.len() >= 6 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
            return Some(Self::Gif);
        }
        if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            return Some(Self::Webp);
        }
        None
    }

    fn mime_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
            Self::Gif => "image/gif",
        }
    }
}

/// Validate and persist a chat image attachment under
/// `<root>/.ai-editor/attachments/<uuid>.<ext>`.
/// Enforces allowed extensions (`png`/`jpg`/`jpeg`/`webp`/`gif`), matching
/// magic bytes, and the 10 MiB size cap.
pub fn save_chat_attachment(
    root_dir: &Path,
    file_name: &str,
    data_base64: &str,
) -> Result<ChatImageAttachment, WorkspaceError> {
    let display_name = file_name
        .rsplit(['/', '\\'])
        .next()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| WorkspaceError::InvalidName("attachment file name cannot be empty".to_string()))?;

    let ext = Path::new(display_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    let expected_kind = ImageKind::from_extension(&ext).ok_or_else(|| {
        WorkspaceError::InvalidProject(format!(
            "unsupported image extension '.{ext}' (allowed: png, jpg, jpeg, webp, gif)"
        ))
    })?;

    let trimmed = data_base64.trim();
    let payload = if let Some(rest) = trimmed.strip_prefix("data:") {
        match rest.split_once(',') {
            Some((_, b64)) => b64,
            None => {
                return Err(WorkspaceError::InvalidProject(
                    "malformed data URL for image attachment".to_string(),
                ));
            }
        }
    } else {
        trimmed
    };

    if payload.len() > MAX_ATTACHMENT_BASE64_LEN {
        return Err(WorkspaceError::InvalidProject(
            "image attachment exceeds the 10 MB size limit".to_string(),
        ));
    }

    let cleaned: String = payload.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    if cleaned.is_empty() {
        return Err(WorkspaceError::InvalidProject(
            "image attachment payload is empty".to_string(),
        ));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(cleaned.as_bytes())
        .map_err(|err| {
            WorkspaceError::InvalidProject(format!("invalid base64 image payload: {err}"))
        })?;

    if bytes.is_empty() {
        return Err(WorkspaceError::InvalidProject(
            "image attachment payload is empty".to_string(),
        ));
    }
    if bytes.len() > MAX_ATTACHMENT_BYTES {
        return Err(WorkspaceError::InvalidProject(format!(
            "image attachment is {} bytes, exceeding the 10 MB limit",
            bytes.len()
        )));
    }

    let detected_kind = ImageKind::from_magic_bytes(&bytes).ok_or_else(|| {
        WorkspaceError::InvalidProject(
            "file contents do not match a supported image format (png, jpg, jpeg, webp, gif)"
                .to_string(),
        )
    })?;
    if detected_kind != expected_kind {
        return Err(WorkspaceError::InvalidProject(format!(
            "image file extension '.{ext}' does not match detected image format ({})",
            detected_kind.mime_type()
        )));
    }

    let id = format!("att_{}", uuid::Uuid::new_v4().simple());
    let file_rel_under_ai = format!("{ATTACHMENTS_DIR_NAME}/{id}.{ext}");
    let target = resolve_ai_editor_path(root_dir, &file_rel_under_ai)?;
    atomic_write_bytes(&target, &bytes)?;

    let relative_path = format!("{AI_EDITOR_DIR_NAME}/{file_rel_under_ai}");
    let created_at = now_rfc3339_millis();

    Ok(ChatImageAttachment {
        id,
        file_name: display_name.to_string(),
        relative_path,
        absolute_path: target.to_string_lossy().into_owned(),
        mime_type: detected_kind.mime_type().to_string(),
        size_bytes: bytes.len() as u64,
        created_at,
    })
}

/// Read `<root>/.ai-editor/preferences.json`. Missing or corrupt JSON returns
/// default incomplete preferences without creating directories on disk.
pub fn read_project_preferences(root_dir: &Path) -> Result<ProjectPreferences, WorkspaceError> {
    let Some(path) = resolve_existing_ai_editor_path(root_dir, PREFERENCES_FILE_NAME)? else {
        return Ok(ProjectPreferences::default());
    };
    if !path.is_file() {
        return Ok(ProjectPreferences::default());
    }
    let raw = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(_) => return Ok(ProjectPreferences::default()),
    };
    Ok(serde_json::from_str::<ProjectPreferences>(&raw).unwrap_or_default())
}

/// Atomically persist `<root>/.ai-editor/preferences.json`.
pub fn write_project_preferences(
    root_dir: &Path,
    mut preferences: ProjectPreferences,
) -> Result<ProjectPreferences, WorkspaceError> {
    preferences.updated_at = Some(now_rfc3339_millis());
    let path = resolve_ai_editor_path(root_dir, PREFERENCES_FILE_NAME)?;
    let mut json = serde_json::to_string_pretty(&preferences)?;
    json.push('\n');
    atomic_write(&path, &json)?;
    Ok(preferences)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LearnedRegistryFile {
    #[serde(default = "default_schema_version")]
    version: u32,
    #[serde(default)]
    entries: Vec<LearnedSkillEntry>,
}

fn text_contains_secret(text: &str, secrets: &[String]) -> bool {
    if text.contains("AIzaSy") {
        return true;
    }
    secrets.iter().any(|secret| {
        let trimmed = secret.trim();
        !trimmed.is_empty() && text.contains(trimmed)
    })
}

fn proposal_contains_secret_with(proposal: &LearnedSkillProposal, secrets: &[String]) -> bool {
    let check = |value: &str| text_contains_secret(value, secrets);
    let check_opt = |value: Option<&str>| value.is_some_and(check);
    let check_vec =
        |values: Option<&[String]>| values.is_some_and(|list| list.iter().any(|s| check(s)));

    check(&proposal.id)
        || check_opt(proposal.run_id.as_deref())
        || check_opt(proposal.slug.as_deref())
        || check(&proposal.title)
        || check(&proposal.summary)
        || check_opt(proposal.category.as_deref())
        || check_vec(proposal.tags.as_deref())
        || check_vec(proposal.aspect_ratios.as_deref())
        || check_opt(proposal.workflow_markdown.as_deref())
        || check_opt(proposal.motion_module_source.as_deref())
        || check_opt(proposal.created_at.as_deref())
        || check_opt(proposal.proposal_path.as_deref())
        || proposal
            .template_meta
            .as_ref()
            .and_then(|meta| serde_json::to_string(meta).ok())
            .is_some_and(|serialized| check(&serialized))
}

fn proposal_contains_secret(proposal: &LearnedSkillProposal) -> bool {
    let secrets = crate::tts::gemini_client::all_configured_secrets();
    proposal_contains_secret_with(proposal, &secrets)
}

fn slugify_skill_name(raw: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-');
    if trimmed.is_empty() {
        "learned-skill".to_string()
    } else {
        trimmed.chars().take(64).collect()
    }
}

fn learned_kind_label(kind: LearnedSkillKind) -> &'static str {
    match kind {
        LearnedSkillKind::Workflow => "workflow",
        LearnedSkillKind::Template => "template",
        LearnedSkillKind::Both => "both",
    }
}

fn render_learned_skill_markdown(
    proposal: &LearnedSkillProposal,
    entry: &LearnedSkillEntry,
) -> String {
    let mut out = String::new();
    writeln!(out, "# {}", entry.title).unwrap();
    writeln!(out).unwrap();
    writeln!(out, "- **ID:** `{}`", entry.id).unwrap();
    writeln!(out, "- **Slug:** `{}`", entry.slug).unwrap();
    writeln!(out, "- **Kind:** `{}`", learned_kind_label(entry.kind)).unwrap();
    if let Some(category) = entry.category.as_deref().filter(|v| !v.trim().is_empty()) {
        writeln!(out, "- **Category:** {category}").unwrap();
    }
    if let Some(tags) = entry.tags.as_ref().filter(|v| !v.is_empty()) {
        writeln!(out, "- **Tags:** {}", tags.join(", ")).unwrap();
    }
    if let Some(ratios) = entry.aspect_ratios.as_ref().filter(|v| !v.is_empty()) {
        writeln!(out, "- **Aspect Ratios:** {}", ratios.join(", ")).unwrap();
    }
    if let Some(duration) = entry.default_duration.filter(|v| v.is_finite() && *v > 0.0) {
        writeln!(out, "- **Default Duration:** {:.2}s", duration).unwrap();
    }
    if let Some(meta_path) = entry.template_meta_path.as_deref() {
        writeln!(out, "- **Template Metadata:** `{meta_path}`").unwrap();
    }
    if let Some(module_path) = entry.motion_module_path.as_deref() {
        writeln!(out, "- **Motion Module Source:** `{module_path}`").unwrap();
    }
    writeln!(out, "- **Saved At:** {}", entry.created_at).unwrap();
    writeln!(out).unwrap();
    if !entry.summary.trim().is_empty() {
        writeln!(out, "## Summary").unwrap();
        writeln!(out).unwrap();
        writeln!(out, "{}", entry.summary.trim()).unwrap();
        writeln!(out).unwrap();
    }
    if let Some(workflow) = proposal
        .workflow_markdown
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        writeln!(out, "## Reusable Workflow").unwrap();
        writeln!(out).unwrap();
        writeln!(out, "{workflow}").unwrap();
        writeln!(out).unwrap();
    }
    out
}

fn render_learned_skills_index(entries: &[LearnedSkillEntry]) -> String {
    let mut out = String::new();
    writeln!(out, "# Learned Skills & Templates Index").unwrap();
    writeln!(out).unwrap();
    writeln!(
        out,
        "Active project-learned workflows and motion templates approved by the user. \
Consult these before inventing new workflows from scratch. Pending proposals under \
`.ai-editor/skills/learned/pending/` are NOT active until accepted."
    )
    .unwrap();
    writeln!(out).unwrap();
    if entries.is_empty() {
        writeln!(out, "- (no active learned skills yet)").unwrap();
        return out;
    }
    for entry in entries {
        write!(
            out,
            "- **{}** (`{}`, kind: `{}`)",
            entry.title, entry.slug, learned_kind_label(entry.kind)
        )
        .unwrap();
        if let Some(category) = entry.category.as_deref().filter(|v| !v.trim().is_empty()) {
            write!(out, " [{category}]").unwrap();
        }
        writeln!(out, ": {}", entry.summary.trim()).unwrap();
        writeln!(out, "  - Skill Doc: `{}`", entry.skill_path).unwrap();
        if let Some(ratios) = entry.aspect_ratios.as_ref().filter(|v| !v.is_empty()) {
            writeln!(out, "  - Aspect Ratios: {}", ratios.join(", ")).unwrap();
        }
        if let Some(tags) = entry.tags.as_ref().filter(|v| !v.is_empty()) {
            writeln!(out, "  - Tags: {}", tags.join(", ")).unwrap();
        }
        if let Some(meta_path) = entry.template_meta_path.as_deref() {
            writeln!(out, "  - Template Metadata: `{meta_path}`").unwrap();
        }
        if let Some(module_path) = entry.motion_module_path.as_deref() {
            writeln!(out, "  - Motion Module: `{module_path}`").unwrap();
        }
    }
    out
}

/// Read all active learned skill entries from `<root>/.ai-editor/skills/learned/`
/// without creating directories on disk.
pub fn read_active_learned_skills(root_dir: &Path) -> Result<Vec<LearnedSkillEntry>, WorkspaceError> {
    let Some(registry_path) = resolve_existing_ai_editor_path(
        root_dir,
        &format!("skills/learned/{LEARNED_SKILLS_REGISTRY_FILE_NAME}"),
    )?
    else {
        return Ok(Vec::new());
    };
    if !registry_path.is_file() {
        return Ok(Vec::new());
    }
    let raw = match fs::read_to_string(&registry_path) {
        Ok(content) => content,
        Err(_) => return Ok(Vec::new()),
    };
    let entries = serde_json::from_str::<LearnedRegistryFile>(&raw)
        .map(|reg| reg.entries)
        .or_else(|_| serde_json::from_str::<Vec<LearnedSkillEntry>>(&raw))
        .unwrap_or_default();
    Ok(entries)
}

fn read_pending_proposals_with_paths(
    root_dir: &Path,
) -> Result<Vec<(PathBuf, String, LearnedSkillProposal)>, WorkspaceError> {
    let Some(pending_dir) = resolve_existing_ai_editor_path(root_dir, "skills/learned/pending")?
    else {
        return Ok(Vec::new());
    };
    if !pending_dir.is_dir() {
        return Ok(Vec::new());
    }
    let canonical_pending = fs::canonicalize(&pending_dir)?;
    let secrets = crate::tts::gemini_client::all_configured_secrets();
    let mut items = Vec::new();
    let entries = match fs::read_dir(&pending_dir) {
        Ok(entries) => entries,
        Err(_) => return Ok(Vec::new()),
    };

    for dir_entry in entries.flatten() {
        let path = dir_entry.path();
        let Ok(sym_meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if sym_meta.file_type().is_symlink() || !sym_meta.is_file() {
            continue;
        }
        if sym_meta.len() > MAX_PROPOSAL_FILE_BYTES {
            continue;
        }
        let is_json = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("json"));
        if !is_json {
            continue;
        }
        let Ok(canonical_file) = fs::canonicalize(&path) else {
            continue;
        };
        if !canonical_file.starts_with(&canonical_pending) {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&canonical_file) else {
            continue;
        };
        let Ok(mut proposal) = serde_json::from_str::<LearnedSkillProposal>(&raw) else {
            continue;
        };
        if proposal.title.trim().is_empty() || proposal_contains_secret_with(&proposal, &secrets) {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("proposal")
            .to_string();
        if proposal.id.trim().is_empty() {
            proposal.id = stem.clone();
        }
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("proposal.json");
        proposal.proposal_path = Some(format!("{LEARNED_SKILLS_PENDING_REL_DIR}/{file_name}"));
        items.push((canonical_file, stem, proposal));
    }

    items.sort_by(|(_, _, a), (_, _, b)| {
        a.created_at
            .as_deref()
            .unwrap_or("")
            .cmp(b.created_at.as_deref().unwrap_or(""))
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(items)
}

/// List staged learned-skill proposals in `<root>/.ai-editor/skills/learned/pending/`.
pub fn list_learned_skill_proposals(
    root_dir: &Path,
) -> Result<Vec<LearnedSkillProposal>, WorkspaceError> {
    Ok(read_pending_proposals_with_paths(root_dir)?
        .into_iter()
        .map(|(_, _, proposal)| proposal)
        .collect())
}

/// Accept or reject a pending learned-skill proposal.
///
/// - `accept == true`: promotes the proposal into active assets under
///   `.ai-editor/skills/learned/` (without overwriting existing active files),
///   rebuilds `INDEX.md` and `registry.json`, deletes the pending file, and
///   returns `Ok(Some(entry))`.
/// - `accept == false`: deletes the pending proposal and returns `Ok(None)`.
pub fn resolve_learned_skill_proposal(
    root_dir: &Path,
    proposal_id: &str,
    accept: bool,
) -> Result<Option<LearnedSkillEntry>, WorkspaceError> {
    let trimmed_id = proposal_id.trim();
    if trimmed_id.is_empty()
        || trimmed_id.contains('/')
        || trimmed_id.contains('\\')
        || trimmed_id.contains("..")
        || trimmed_id.contains('\0')
    {
        return Err(WorkspaceError::PathTraversal(proposal_id.to_string()));
    }

    let pending = read_pending_proposals_with_paths(root_dir)?;
    let Some((pending_path, _stem, proposal)) = pending
        .into_iter()
        .find(|(_, stem, item)| item.id == trimmed_id || stem == trimmed_id)
    else {
        return Err(WorkspaceError::InvalidPath(format!(
            "learned skill proposal not found: {trimmed_id}"
        )));
    };

    if !accept {
        fs::remove_file(&pending_path)?;
        return Ok(None);
    }

    if proposal_contains_secret(&proposal) {
        return Err(WorkspaceError::InvalidProject(
            "learned skill proposal must not contain secrets".to_string(),
        ));
    }

    let mut active_entries = read_active_learned_skills(root_dir)?;
    let raw_slug = slugify_skill_name(
        proposal
            .slug
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&proposal.title),
    );
    let base_slug = if RESERVED_LEARNED_SLUGS
        .iter()
        .any(|reserved| raw_slug.eq_ignore_ascii_case(reserved))
    {
        format!("{raw_slug}-skill")
    } else {
        raw_slug
    };
    let mut slug = base_slug.clone();
    let mut suffix = 2_usize;
    loop {
        let is_reserved = RESERVED_LEARNED_SLUGS
            .iter()
            .any(|reserved| slug.eq_ignore_ascii_case(reserved));
        let candidate_md = resolve_existing_ai_editor_path(
            root_dir,
            &format!("skills/learned/{slug}.md"),
        )?;
        let candidate_template_json = resolve_existing_ai_editor_path(
            root_dir,
            &format!("skills/learned/templates/{slug}.template.json"),
        )?;
        let candidate_template_ts = resolve_existing_ai_editor_path(
            root_dir,
            &format!("skills/learned/templates/{slug}.ts"),
        )?;
        let taken_in_registry = active_entries
            .iter()
            .any(|item| item.slug.eq_ignore_ascii_case(&slug));
        if !is_reserved
            && candidate_md.is_none()
            && candidate_template_json.is_none()
            && candidate_template_ts.is_none()
            && !taken_in_registry
        {
            break;
        }
        slug = format!("{base_slug}-{suffix}");
        suffix += 1;
    }

    let template_meta_path = if let Some(template_meta) = &proposal.template_meta {
        let rel_under_ai = format!("skills/learned/templates/{slug}.template.json");
        let abs = resolve_ai_editor_path(root_dir, &rel_under_ai)?;
        let mut json = serde_json::to_string_pretty(template_meta)?;
        json.push('\n');
        atomic_write(&abs, &json)?;
        Some(format!("{AI_EDITOR_DIR_NAME}/{rel_under_ai}"))
    } else {
        None
    };

    let motion_module_path = if let Some(source) = proposal
        .motion_module_source
        .as_deref()
        .filter(|src| !src.trim().is_empty())
    {
        let rel_under_ai = format!("skills/learned/templates/{slug}.ts");
        let abs = resolve_ai_editor_path(root_dir, &rel_under_ai)?;
        atomic_write(&abs, source)?;
        Some(format!("{AI_EDITOR_DIR_NAME}/{rel_under_ai}"))
    } else {
        None
    };

    let skill_rel_under_ai = format!("skills/learned/{slug}.md");
    let skill_abs = resolve_ai_editor_path(root_dir, &skill_rel_under_ai)?;
    let entry = LearnedSkillEntry {
        id: proposal.id.clone(),
        slug: slug.clone(),
        title: proposal.title.trim().to_string(),
        summary: proposal.summary.trim().to_string(),
        kind: proposal.kind,
        category: proposal.category.clone(),
        tags: proposal.tags.clone(),
        aspect_ratios: proposal.aspect_ratios.clone(),
        default_duration: proposal.default_duration,
        skill_path: format!("{AI_EDITOR_DIR_NAME}/{skill_rel_under_ai}"),
        template_meta_path,
        motion_module_path,
        created_at: now_rfc3339_millis(),
    };

    let skill_md = render_learned_skill_markdown(&proposal, &entry);
    atomic_write(&skill_abs, &skill_md)?;

    active_entries.push(entry.clone());
    let registry_path = resolve_ai_editor_path(
        root_dir,
        &format!("skills/learned/{LEARNED_SKILLS_REGISTRY_FILE_NAME}"),
    )?;
    let mut reg_json = serde_json::to_string_pretty(&LearnedRegistryFile {
        version: 1,
        entries: active_entries.clone(),
    })?;
    reg_json.push('\n');
    atomic_write(&registry_path, &reg_json)?;

    let index_path = resolve_ai_editor_path(
        root_dir,
        &format!("skills/learned/{LEARNED_SKILLS_INDEX_FILE_NAME}"),
    )?;
    let index_md = render_learned_skills_index(&active_entries);
    atomic_write(&index_path, &index_md)?;

    fs::remove_file(&pending_path)?;
    Ok(Some(entry))
}

/// The `.ai-editor/AGENT_GUIDE.md` content for a project.
pub fn agent_guide(project_name: &str) -> String {
    AGENT_GUIDE_TEMPLATE.replace("{{project_name}}", project_name)
}

fn validate_manifest(manifest: &ProjectManifest) -> Result<(), WorkspaceError> {
    if manifest.id.trim().is_empty() {
        return Err(WorkspaceError::InvalidProject(
            "project id cannot be empty".to_string(),
        ));
    }
    if manifest.name.trim().is_empty() {
        return Err(WorkspaceError::InvalidProject(
            "project name cannot be empty".to_string(),
        ));
    }
    if manifest.root_dir.trim().is_empty() {
        return Err(WorkspaceError::InvalidProject(
            "rootDir cannot be empty".to_string(),
        ));
    }
    if manifest.width == 0 || manifest.height == 0 {
        return Err(WorkspaceError::InvalidProject(
            "width and height must be greater than zero".to_string(),
        ));
    }
    if !manifest.fps.is_finite() || manifest.fps <= 0.0 {
        return Err(WorkspaceError::InvalidProject(
            "fps must be a positive number".to_string(),
        ));
    }

    let mut track_ids = HashSet::new();
    for track in &manifest.tracks {
        if track.id.trim().is_empty() {
            return Err(WorkspaceError::InvalidProject(
                "track id cannot be empty".to_string(),
            ));
        }
        if !track_ids.insert(track.id.as_str()) {
            return Err(WorkspaceError::InvalidProject(format!(
                "duplicate track id: {}",
                track.id
            )));
        }
    }

    let mut clip_ids = HashSet::new();
    for clip in &manifest.clips {
        if clip.id.trim().is_empty() {
            return Err(WorkspaceError::InvalidProject(
                "clip id cannot be empty".to_string(),
            ));
        }
        if !clip_ids.insert(clip.id.as_str()) {
            return Err(WorkspaceError::InvalidProject(format!(
                "duplicate clip id: {}",
                clip.id
            )));
        }
        if !track_ids.contains(clip.track_id.as_str()) {
            return Err(WorkspaceError::InvalidProject(format!(
                "clip {} references unknown track {}",
                clip.id, clip.track_id
            )));
        }
        if !clip.timeline_start.is_finite() || clip.timeline_start < 0.0 {
            return Err(WorkspaceError::InvalidProject(format!(
                "clip {} has an invalid timelineStart",
                clip.id
            )));
        }
        if !clip.duration.is_finite() || clip.duration < 0.0 {
            return Err(WorkspaceError::InvalidProject(format!(
                "clip {} has an invalid duration",
                clip.id
            )));
        }
    }

    Ok(())
}

fn prepare_root(path: &Path) -> Result<PathBuf, WorkspaceError> {
    if path.as_os_str().is_empty() {
        return Err(WorkspaceError::InvalidPath(
            "project root cannot be empty".to_string(),
        ));
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    fs::create_dir_all(&absolute)?;
    Ok(fs::canonicalize(&absolute).unwrap_or(absolute))
}

fn collect_motion_files(
    root: &Path,
    dir: &Path,
    out: &mut Vec<MotionFileEntry>,
) -> Result<(), WorkspaceError> {
    let mut children: Vec<fs::DirEntry> = fs::read_dir(dir)?.filter_map(|e| e.ok()).collect();
    children.sort_by_key(|entry| entry.path());

    for entry in children {
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            collect_motion_files(root, &entry.path(), out)?;
        } else if file_type.is_file() && is_motion_source(&entry.path()) {
            let path = entry.path();
            let content = fs::read_to_string(&path)?;
            let relative = path.strip_prefix(root).unwrap_or(&path);
            let updated_at = entry
                .metadata()
                .ok()
                .and_then(|meta| meta.modified().ok())
                .map(to_rfc3339);
            out.push(MotionFileEntry {
                relative_path: to_slash(relative),
                content,
                updated_at,
            });
        }
    }
    Ok(())
}

fn is_motion_source(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("ts") || ext.eq_ignore_ascii_case("tsx"))
        .unwrap_or(false)
}

fn to_slash(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn to_rfc3339(time: std::time::SystemTime) -> String {
    DateTime::<Utc>::from(time).to_rfc3339_opts(SecondsFormat::Secs, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_project_scaffolds_expected_layout() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("My Project");

        let manifest = create_project(&root, "My Project").unwrap();

        assert_eq!(manifest.name, "My Project");
        assert_eq!(manifest.width, 1920);
        assert_eq!(manifest.height, 1080);
        assert_eq!(manifest.fps, 30.0);
        assert_eq!(manifest.tracks.len(), 4);
        assert_eq!(manifest.tracks[0].kind, TrackKind::MotionGfx);
        assert_eq!(manifest.tracks[3].kind, TrackKind::Voice);

        for dir in SCAFFOLD_DIRS {
            assert!(root.join(dir).is_dir(), "missing scaffold dir {dir}");
        }

        let guide = fs::read_to_string(root.join(".ai-editor/AGENT_GUIDE.md")).unwrap();
        assert!(guide.contains("My Project"));
        assert!(guide.contains("motion/"));
        assert!(guide.contains(".ai-editor/skills/cutcode-video-editor/SKILL.md"));

        for (relative, content) in crate::agents::skill::SKILL_FILES {
            let path = crate::agents::skill::skill_file_path(&root, relative);
            assert!(path.is_file(), "missing skill file {}", path.display());
            assert_eq!(fs::read_to_string(&path).unwrap(), *content);
        }

        let raw = fs::read_to_string(project_file(&root)).unwrap();
        assert!(raw.ends_with('\n'));
        let parsed: ProjectManifest = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed, manifest);
        assert_eq!(
            parsed.root_dir,
            root.canonicalize().unwrap().to_string_lossy()
        );
    }

    #[test]
    fn create_project_rejects_existing_manifest() {
        let tmp = tempfile::tempdir().unwrap();
        create_project(tmp.path(), "First").unwrap();

        let err = create_project(tmp.path(), "Second").unwrap_err();
        assert!(matches!(err, WorkspaceError::ProjectExists(_)));

        let manifest = open_project(tmp.path()).unwrap();
        assert_eq!(manifest.name, "First");
    }

    #[test]
    fn create_project_rejects_empty_name() {
        let tmp = tempfile::tempdir().unwrap();
        let err = create_project(tmp.path().join("empty"), "   ").unwrap_err();
        assert!(matches!(err, WorkspaceError::InvalidName(_)));
    }

    #[test]
    fn save_project_is_atomic_and_leaves_no_tmp_file() {
        let tmp = tempfile::tempdir().unwrap();
        let mut manifest = create_project(tmp.path(), "Atomic").unwrap();
        manifest.name = "Atomic Renamed".to_string();

        let saved_path = save_project(&manifest).unwrap();

        assert_eq!(PathBuf::from(saved_path), project_file(tmp.path()));
        assert!(!tmp.path().join("project.json.tmp").exists());
        let raw = fs::read_to_string(project_file(tmp.path())).unwrap();
        assert!(raw.ends_with('\n'));
        let parsed: ProjectManifest = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed.name, "Atomic Renamed");
    }

    #[test]
    fn save_project_rejects_invalid_manifests() {
        let tmp = tempfile::tempdir().unwrap();
        let mut manifest = create_project(tmp.path(), "Invalid").unwrap();

        manifest.tracks.push(manifest.tracks[0].clone());
        let err = save_project(&manifest).unwrap_err();
        assert!(matches!(err, WorkspaceError::InvalidProject(_)));

        let mut manifest = create_project(tmp.path().join("other"), "Invalid 2").unwrap();
        manifest.clips.push(crate::models::project::Clip {
            id: "clip-orphan".to_string(),
            track_id: "missing-track".to_string(),
            kind: TrackKind::ACut,
            name: "Orphan".to_string(),
            timeline_start: 0.0,
            duration: 1.0,
            source_path: None,
            source_in: 0.0,
            source_duration: None,
            motion_module: None,
            props: None,
            transform: Default::default(),
            volume: 1.0,
            muted: None,
            fade_in: None,
            fade_out: None,
            waveform_peaks: None,
            keyframes: None,
            color: None,
            notes: None,
            strip_type: None,
            blend_mode: None,
            locked: None,
            color_tag: None,
            effect: None,
            text: None,
            modifiers: None,
            filter: None,
            flip_x: None,
            flip_y: None,
            crop: None,
            saturation: None,
            multiply: None,
            meta_clips: None,
            connected_group_id: None,
            reverse_frames: None,
            pan: None,
            show_waveform: None,
            sound_offset: None,
            hold_start: None,
            hold_end: None,
            color_width: None,
            color_height: None,
            multiply_alpha: None,
            strobe: None,
        });
        let err = save_project(&manifest).unwrap_err();
        assert!(matches!(err, WorkspaceError::InvalidProject(_)));
    }

    #[test]
    fn open_project_rebases_root_dir_after_move() {
        let tmp = tempfile::tempdir().unwrap();
        let original = tmp.path().join("before");
        create_project(&original, "Movable").unwrap();

        let moved = tmp.path().join("after");
        fs::rename(&original, &moved).unwrap();

        let manifest = open_project(&moved).unwrap();
        assert_eq!(manifest.name, "Movable");
        assert_eq!(
            PathBuf::from(&manifest.root_dir),
            moved.canonicalize().unwrap()
        );
    }

    #[test]
    fn open_project_missing_manifest_errors() {
        let tmp = tempfile::tempdir().unwrap();
        let err = open_project(tmp.path()).unwrap_err();
        assert!(matches!(err, WorkspaceError::ProjectNotFound(_)));
    }

    #[test]
    fn write_motion_file_accepts_nested_paths_and_motion_prefix() {
        let tmp = tempfile::tempdir().unwrap();
        create_project(tmp.path(), "Motion").unwrap();

        let entry =
            write_motion_file(tmp.path(), "motion/effects/glow.ts", "export const a = 1;").unwrap();
        assert_eq!(entry.relative_path, "motion/effects/glow.ts");
        assert!(tmp.path().join("motion/effects/glow.ts").is_file());

        let entry = write_motion_file(tmp.path(), "intro.ts", "export const b = 2;").unwrap();
        assert_eq!(entry.relative_path, "motion/intro.ts");
        assert!(entry.updated_at.is_some());
    }

    #[test]
    fn write_motion_file_rejects_path_traversal() {
        let tmp = tempfile::tempdir().unwrap();
        create_project(tmp.path(), "Traversal").unwrap();
        let outside = tmp.path().join("escaped.ts");

        for bad in [
            "../escaped.ts",
            "motion/../../escaped.ts",
            "motion/../escaped.ts",
            "/etc/passwd",
            "",
            "motion/",
        ] {
            let err = write_motion_file(tmp.path(), bad, "nope").unwrap_err();
            assert!(
                matches!(err, WorkspaceError::PathTraversal(_)),
                "expected traversal error for {bad:?}, got {err:?}"
            );
        }

        assert!(!outside.exists());
    }

    #[cfg(unix)]
    #[test]
    fn write_motion_file_rejects_symlink_escape() {
        let tmp = tempfile::tempdir().unwrap();
        create_project(tmp.path(), "Symlink").unwrap();
        let outside = tmp.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, tmp.path().join("motion/link")).unwrap();

        let err = write_motion_file(tmp.path(), "motion/link/evil.ts", "nope").unwrap_err();
        assert!(matches!(err, WorkspaceError::PathTraversal(_)));
        assert!(!outside.join("evil.ts").exists());
    }

    #[test]
    fn read_motion_files_returns_sorted_relative_entries() {
        let tmp = tempfile::tempdir().unwrap();
        create_project(tmp.path(), "Reader").unwrap();

        write_motion_file(tmp.path(), "motion/zeta.ts", "z").unwrap();
        write_motion_file(tmp.path(), "motion/alpha.ts", "a").unwrap();
        write_motion_file(tmp.path(), "motion/nested/beta.ts", "b").unwrap();
        fs::write(tmp.path().join("motion/ignored.js"), "ignored").unwrap();

        let entries = read_motion_files(tmp.path()).unwrap();
        let paths: Vec<_> = entries.iter().map(|e| e.relative_path.as_str()).collect();
        assert_eq!(
            paths,
            vec!["motion/alpha.ts", "motion/nested/beta.ts", "motion/zeta.ts"]
        );
        assert_eq!(entries[1].content, "b");
    }

    #[test]
    fn read_motion_files_handles_missing_motion_dir() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(read_motion_files(tmp.path()).unwrap().is_empty());
    }

    #[test]
    fn agent_guide_mentions_contract() {
        let guide = agent_guide("Guide Test");
        assert!(guide.contains("Guide Test"));
        assert!(guide.contains("export function render"));
        assert!(guide.contains("project.json"));
        assert!(guide.contains("motion_gfx"));
        assert!(guide.contains("sequencer-and-effects.md"));
        assert!(guide.contains("blendMode"));
        assert!(guide.contains("stripType"));
        assert!(guide.contains("modifiers"));
        assert!(guide.contains("markers"));
        for needle in [
            "## Editorial craft",
            "Hook in the first 3 seconds",
            "## Choosing a template",
            "## Reference video blueprint",
            "## Voiceover generation (zero-leak Gemini TTS)",
            "voiceover-tts.md",
            "ANAKOT_CLI_BIN",
            "--tts-cli",
            "secrets.json",
            "GEMINI_API_KEY",
            "--api-key",
            "## Available Templates",
            "## Reference Video Blueprint",
            ".ai-editor/reference_frames/",
            "aspectRatios",
            "previewThumbnail",
            "kinetic-lower-third",
            "motion/kinetic-lower-third.ts",
        ] {
            assert!(guide.contains(needle), "agent guide missing {needle}");
        }
    }

    #[test]
    fn default_tracks_are_stable_and_ordered() {
        let tracks = default_tracks();
        assert_eq!(tracks.len(), 4);
        assert_eq!(tracks[0].id, "track-motion");
        assert_eq!(tracks[1].id, "track-bcut");
        assert_eq!(tracks[2].id, "track-acut");
        assert_eq!(tracks[3].id, "track-voice");
        for (index, track) in tracks.iter().enumerate() {
            assert_eq!(track.order, index as i32);
        }
    }

    #[test]
    fn agent_history_persists_caps_at_200_and_recovers_from_corrupt_json() {
        use crate::models::agent::{AgentHistoryEntry, AgentHistoryRole, AiProviderId};

        let tmp = tempfile::tempdir().unwrap();
        assert!(read_agent_history(tmp.path()).unwrap().is_empty());

        for i in 1..=205 {
            append_agent_history(
                tmp.path(),
                AgentHistoryEntry {
                    id: format!("msg-{i}"),
                    run_id: Some(format!("run-{i}")),
                    role: AgentHistoryRole::User,
                    content: format!("Turn {i}"),
                    provider_id: Some(AiProviderId::Claude),
                    model: None,
                    status: None,
                    error: None,
                    images: None,
                    selected_object: None,
                    reference_video_name: None,
                    timestamp: String::new(),
                },
            )
            .unwrap();
        }
        let history = read_agent_history(tmp.path()).unwrap();
        assert_eq!(history.len(), MAX_CHAT_HISTORY_ENTRIES);
        assert_eq!(history.first().unwrap().id, "msg-6");
        assert_eq!(history.last().unwrap().id, "msg-205");
        assert!(!history.last().unwrap().timestamp.is_empty());

        // Corrupt JSON recovers cleanly as empty list instead of crashing.
        fs::write(tmp.path().join(".ai-editor/chat_history.json"), "{corrupt").unwrap();
        assert!(read_agent_history(tmp.path()).unwrap().is_empty());
    }

    #[test]
    fn save_chat_attachment_validates_extension_magic_bytes_and_size_limit() {
        let tmp = tempfile::tempdir().unwrap();
        let png_bytes: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D,
        ];
        let png_b64 = base64::engine::general_purpose::STANDARD.encode(png_bytes);
        let saved = save_chat_attachment(
            tmp.path(),
            "../../sneaky/photo.PNG",
            &format!("data:image/png;base64,{png_b64}"),
        )
        .unwrap();
        assert_eq!(saved.file_name, "photo.PNG");
        assert_eq!(saved.mime_type, "image/png");
        assert!(saved.relative_path.starts_with(".ai-editor/attachments/att_"));
        assert!(saved.relative_path.ends_with(".png"));
        assert_eq!(saved.size_bytes, png_bytes.len() as u64);
        assert!(Path::new(&saved.absolute_path).is_file());

        // Valid JPEG, GIF, WEBP magic bytes pass.
        let jpeg_b64 = base64::engine::general_purpose::STANDARD.encode([0xFF, 0xD8, 0xFF, 0xE0]);
        assert_eq!(
            save_chat_attachment(tmp.path(), "shot.jpeg", &jpeg_b64)
                .unwrap()
                .mime_type,
            "image/jpeg"
        );
        let gif_b64 = base64::engine::general_purpose::STANDARD.encode(b"GIF89a1234");
        assert_eq!(
            save_chat_attachment(tmp.path(), "anim.gif", &gif_b64)
                .unwrap()
                .mime_type,
            "image/gif"
        );
        let webp_b64 = base64::engine::general_purpose::STANDARD.encode(b"RIFF\x10\x00\x00\x00WEBP");
        assert_eq!(
            save_chat_attachment(tmp.path(), "frame.webp", &webp_b64)
                .unwrap()
                .mime_type,
            "image/webp"
        );

        // Mismatched magic bytes vs extension rejected.
        assert!(save_chat_attachment(tmp.path(), "fake.png", &jpeg_b64).is_err());
        let text_b64 = base64::engine::general_purpose::STANDARD.encode(b"<html>not an image</html>");
        assert!(save_chat_attachment(tmp.path(), "xss.png", &text_b64).is_err());
        // Unsupported extension rejected.
        assert!(save_chat_attachment(tmp.path(), "vector.svg", &png_b64).is_err());
        // Oversized (> 10 MiB) rejected.
        let oversized = vec![0x89_u8; MAX_ATTACHMENT_BYTES + 1];
        let oversized_b64 = base64::engine::general_purpose::STANDARD.encode(&oversized);
        assert!(save_chat_attachment(tmp.path(), "huge.png", &oversized_b64).is_err());
    }

    #[test]
    fn project_preferences_round_trip_and_handle_corrupt_json() {
        use crate::models::agent::{VideoFormat, VoiceoverMode};

        let tmp = tempfile::tempdir().unwrap();
        let initial = read_project_preferences(tmp.path()).unwrap();
        assert_eq!(initial.video_format, None);
        assert_eq!(initial.voiceover_mode, None);
        assert!(!initial.onboarding_completed);

        let saved = write_project_preferences(
            tmp.path(),
            ProjectPreferences {
                video_format: Some(VideoFormat::Portrait9x16),
                voiceover_mode: Some(VoiceoverMode::Tts),
                onboarding_completed: true,
                updated_at: None,
            },
        )
        .unwrap();
        assert!(saved.updated_at.is_some());

        let reloaded = read_project_preferences(tmp.path()).unwrap();
        assert_eq!(reloaded.video_format, Some(VideoFormat::Portrait9x16));
        assert_eq!(reloaded.voiceover_mode, Some(VoiceoverMode::Tts));
        assert!(reloaded.onboarding_completed);

        fs::write(tmp.path().join(".ai-editor/preferences.json"), "not json").unwrap();
        assert_eq!(
            read_project_preferences(tmp.path()).unwrap(),
            ProjectPreferences::default()
        );
    }

    #[test]
    fn learned_skill_proposals_accept_promotes_without_overwrite_and_reject_deletes() {
        use crate::models::project::TemplateMeta;

        let tmp = tempfile::tempdir().unwrap();
        let pending_dir = tmp.path().join(".ai-editor/skills/learned/pending");
        fs::create_dir_all(&pending_dir).unwrap();

        let make_proposal = |id: &str, title: &str| LearnedSkillProposal {
            id: id.to_string(),
            run_id: Some("run-10".to_string()),
            slug: Some("punchy-hook".to_string()),
            title: title.to_string(),
            summary: "High-energy 3s opener".to_string(),
            kind: LearnedSkillKind::Both,
            category: Some("Hooks".to_string()),
            tags: Some(vec!["9:16".to_string(), "hook".to_string()]),
            aspect_ratios: Some(vec!["9:16".to_string()]),
            default_duration: Some(3.0),
            workflow_markdown: Some("1. Cut to strongest hook line.".to_string()),
            template_meta: Some(TemplateMeta {
                id: "punchy-hook".to_string(),
                name: "Punchy Hook".to_string(),
                description: "Bold hook caption".to_string(),
                category: Some("Hooks".to_string()),
                default_duration: 3.0,
                module_path: Some("motion/punchy-hook.ts".to_string()),
                source: None,
                prop_schema: Vec::new(),
                tags: Some(vec!["hook".to_string()]),
                aspect_ratios: Some(vec!["9:16".to_string()]),
                preview_thumbnail: None,
            }),
            motion_module_source: Some("export function render() {}\n".to_string()),
            created_at: Some("2026-12-27T00:00:00Z".to_string()),
            proposal_path: None,
        };

        fs::write(
            pending_dir.join("run-10-p1.json"),
            serde_json::to_string_pretty(&make_proposal("prop-1", "Punchy Hook v1")).unwrap(),
        )
        .unwrap();
        fs::write(
            pending_dir.join("run-10-p2.json"),
            serde_json::to_string_pretty(&make_proposal("prop-2", "Punchy Hook v2")).unwrap(),
        )
        .unwrap();
        fs::write(
            pending_dir.join("run-10-reject.json"),
            serde_json::to_string_pretty(&make_proposal("prop-reject", "Discard Me")).unwrap(),
        )
        .unwrap();
        // Corrupt and secret-containing proposals are ignored safely.
        fs::write(pending_dir.join("corrupt.json"), "{broken").unwrap();
        fs::write(
            pending_dir.join("secret.json"),
            r#"{"id":"secret","title":"Bad","summary":"AIzaSyLEAKED_KEY_1234567890"}"#,
        )
        .unwrap();

        let listed = list_learned_skill_proposals(tmp.path()).unwrap();
        assert_eq!(listed.len(), 3);

        // Accept first proposal.
        let first = resolve_learned_skill_proposal(tmp.path(), "prop-1", true)
            .unwrap()
            .expect("accepted entry");
        assert_eq!(first.slug, "punchy-hook");
        assert!(tmp.path().join(&first.skill_path).is_file());
        assert!(tmp
            .path()
            .join(first.template_meta_path.as_deref().unwrap())
            .is_file());
        assert!(tmp
            .path()
            .join(first.motion_module_path.as_deref().unwrap())
            .is_file());
        assert!(!pending_dir.join("run-10-p1.json").exists());

        // Accept second proposal with same slug -> gets unique slug, does NOT overwrite first.
        let second = resolve_learned_skill_proposal(tmp.path(), "prop-2", true)
            .unwrap()
            .expect("second accepted entry");
        assert_eq!(second.slug, "punchy-hook-2");
        assert!(fs::read_to_string(tmp.path().join(&first.skill_path))
            .unwrap()
            .contains("Punchy Hook v1"));
        assert!(fs::read_to_string(tmp.path().join(&second.skill_path))
            .unwrap()
            .contains("Punchy Hook v2"));

        let index = fs::read_to_string(tmp.path().join(".ai-editor/skills/learned/INDEX.md")).unwrap();
        assert!(index.contains("Punchy Hook v1"));
        assert!(index.contains("Punchy Hook v2"));

        // Reject removes pending file and returns None.
        let rejected = resolve_learned_skill_proposal(tmp.path(), "prop-reject", false).unwrap();
        assert!(rejected.is_none());
        assert!(!pending_dir.join("run-10-reject.json").exists());

        // Path traversal rejected.
        assert!(resolve_learned_skill_proposal(tmp.path(), "../evil", false).is_err());

        let active = read_active_learned_skills(tmp.path()).unwrap();
        assert_eq!(active.len(), 2);
    }

    #[test]
    fn export_overlay_dir_validation_and_safe_cleanup() {
        let tmp = tempfile::tempdir().unwrap();
        let created = create_export_overlay_dir(tmp.path(), "run/unsafe 1").unwrap();
        assert!(created.is_dir());
        assert!(created
            .to_string_lossy()
            .contains(".ai-editor/export_overlays/run_unsafe_1"));

        // Traversal rejected.
        assert!(validate_overlay_dir_path(tmp.path(), "../outside").is_err());
        assert!(validate_overlay_dir_path(tmp.path(), "").is_err());

        // Refuses to clean up project root or overlays parent directory.
        assert!(cleanup_export_overlay_dir(tmp.path(), tmp.path()).is_err());
        assert!(
            cleanup_export_overlay_dir(tmp.path(), &tmp.path().join(".ai-editor/export_overlays"))
                .is_err()
        );

        // Cleans up valid run directory.
        cleanup_export_overlay_dir(tmp.path(), &created).unwrap();
        assert!(!created.exists());
    }

    #[test]
    fn append_agent_history_scrubs_configured_secrets_and_aizasy_keys() {
        use crate::models::agent::{AgentHistoryEntry, AgentHistoryRole, AiProviderId};

        let tmp = tempfile::tempdir().unwrap();
        let aizasy_key = "AIzaSyTEST_SECRET_KEY_LEAK_CHECK_9999";
        let custom_secret = "custom-non-aiza-secret-token-xyz123";
        let entry = append_agent_history_with_secrets(
            tmp.path(),
            AgentHistoryEntry {
                id: "msg-sec".to_string(),
                run_id: Some("run-sec".to_string()),
                role: AgentHistoryRole::User,
                content: format!("Do not leak {aizasy_key} or {custom_secret}"),
                provider_id: Some(AiProviderId::Claude),
                model: None,
                status: None,
                error: Some(format!("stderr echoed {aizasy_key} and {custom_secret}")),
                images: None,
                selected_object: None,
                reference_video_name: None,
                timestamp: "2026-12-27T00:00:00Z".to_string(),
            },
            &[custom_secret.to_string()],
        )
        .unwrap();

        assert!(!entry.content.contains(aizasy_key));
        assert!(!entry.content.contains(custom_secret));
        assert!(entry.content.contains("[REDACTED]"));
        let err_text = entry.error.as_deref().unwrap_or("");
        assert!(!err_text.contains(aizasy_key));
        assert!(!err_text.contains(custom_secret));

        let on_disk = fs::read_to_string(tmp.path().join(".ai-editor/chat_history.json")).unwrap();
        assert!(!on_disk.contains(aizasy_key));
        assert!(!on_disk.contains(custom_secret));
    }

    #[test]
    fn proposal_contains_secret_checks_all_fields_and_configured_secrets() {
        let secret = "non-aizasy-configured-key-9999";
        let secrets = vec![secret.to_string()];
        let base = LearnedSkillProposal {
            id: "prop-clean".to_string(),
            run_id: Some("run-1".to_string()),
            slug: Some("clean-slug".to_string()),
            title: "Clean Title".to_string(),
            summary: "Clean summary".to_string(),
            kind: LearnedSkillKind::Both,
            category: Some("Titles".to_string()),
            tags: Some(vec!["clean".to_string()]),
            aspect_ratios: Some(vec!["16:9".to_string()]),
            default_duration: Some(3.0),
            workflow_markdown: Some("Steps".to_string()),
            template_meta: None,
            motion_module_source: Some("export function render() {}".to_string()),
            created_at: None,
            proposal_path: None,
        };
        assert!(!proposal_contains_secret_with(&base, &secrets));

        let mut in_id = base.clone();
        in_id.id = format!("id-{secret}");
        assert!(proposal_contains_secret_with(&in_id, &secrets));

        let mut in_slug = base.clone();
        in_slug.slug = Some(secret.to_string());
        assert!(proposal_contains_secret_with(&in_slug, &secrets));

        let mut in_category = base.clone();
        in_category.category = Some(format!("cat-{secret}"));
        assert!(proposal_contains_secret_with(&in_category, &secrets));

        let mut in_tags = base.clone();
        in_tags.tags = Some(vec!["ok".to_string(), secret.to_string()]);
        assert!(proposal_contains_secret_with(&in_tags, &secrets));

        let mut in_body = base.clone();
        in_body.workflow_markdown = Some(format!("use {secret}"));
        assert!(proposal_contains_secret_with(&in_body, &secrets));
    }

    #[cfg(unix)]
    #[test]
    fn validate_overlay_dir_path_enforces_project_confinement_and_walks_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("proj");
        let outside = tmp.path().join("outside");
        let real_subdir = outside.join("real_subdir");
        fs::create_dir_all(proj.join(".ai-editor/export_overlays/valid-run")).unwrap();
        fs::create_dir_all(&real_subdir).unwrap();

        // Valid relative and absolute overlay dirs inside project_root pass.
        assert!(validate_overlay_dir_path(&proj, ".ai-editor/export_overlays/valid-run").is_ok());
        assert!(validate_overlay_dir_path(
            &proj,
            &proj
                .join(".ai-editor/export_overlays/valid-run")
                .to_string_lossy()
        )
        .is_ok());

        // Reject arbitrary absolute path outside project_root.
        assert!(matches!(
            validate_overlay_dir_path(&proj, &outside.to_string_lossy()),
            Err(WorkspaceError::PathTraversal(_))
        ));

        // Reject project_root itself.
        assert!(matches!(
            validate_overlay_dir_path(&proj, &proj.to_string_lossy()),
            Err(WorkspaceError::PathTraversal(_))
        ));
        assert!(matches!(
            validate_overlay_dir_path(&proj, "."),
            Err(WorkspaceError::PathTraversal(_))
        ));

        // Create intermediate symlink `<proj>/escape_link -> outside`.
        std::os::unix::fs::symlink(&outside, proj.join("escape_link")).unwrap();
        let escaped_abs = proj.join("escape_link/real_subdir");
        assert!(matches!(
            validate_overlay_dir_path(&proj, "escape_link/real_subdir"),
            Err(WorkspaceError::PathTraversal(_))
        ));
        assert!(matches!(
            validate_overlay_dir_path(&proj, &escaped_abs.to_string_lossy()),
            Err(WorkspaceError::PathTraversal(_))
        ));
        // Also reject when project_root is relative (e.g. `.`).
        assert!(matches!(
            validate_overlay_dir_path(Path::new("."), &escaped_abs.to_string_lossy()),
            Err(WorkspaceError::PathTraversal(_))
        ));
    }

    #[test]
    fn learned_skill_proposal_avoids_reserved_slugs_and_template_file_collisions() {
        let tmp = tempfile::tempdir().unwrap();
        let learned_dir = tmp.path().join(".ai-editor/skills/learned");
        let pending_dir = learned_dir.join("pending");
        let templates_dir = learned_dir.join("templates");
        fs::create_dir_all(&pending_dir).unwrap();
        fs::create_dir_all(&templates_dir).unwrap();

        // Pre-existing template file without a matching `.md` must not be overwritten.
        fs::write(templates_dir.join("custom-bar.ts"), "// existing template").unwrap();

        for (id, slug) in [
            ("p-idx", "INDEX"),
            ("p-reg", "registry"),
            ("p-pend", "pending"),
            ("p-tmpl", "templates"),
            ("p-col", "custom-bar"),
        ] {
            let prop = LearnedSkillProposal {
                id: id.to_string(),
                run_id: Some("run-res".to_string()),
                slug: Some(slug.to_string()),
                title: format!("Title {slug}"),
                summary: "Summary".to_string(),
                kind: LearnedSkillKind::Both,
                category: None,
                tags: None,
                aspect_ratios: None,
                default_duration: None,
                workflow_markdown: Some("Steps".to_string()),
                template_meta: None,
                motion_module_source: Some("// new template".to_string()),
                created_at: Some("2026-12-27T00:00:00Z".to_string()),
                proposal_path: None,
            };
            fs::write(
                pending_dir.join(format!("{id}.json")),
                serde_json::to_string_pretty(&prop).unwrap(),
            )
            .unwrap();
        }

        let idx_entry = resolve_learned_skill_proposal(tmp.path(), "p-idx", true)
            .unwrap()
            .unwrap();
        assert_eq!(idx_entry.slug, "index-skill");
        assert!(!learned_dir.join("index.md").exists());

        let reg_entry = resolve_learned_skill_proposal(tmp.path(), "p-reg", true)
            .unwrap()
            .unwrap();
        assert_eq!(reg_entry.slug, "registry-skill");

        let pend_entry = resolve_learned_skill_proposal(tmp.path(), "p-pend", true)
            .unwrap()
            .unwrap();
        assert_eq!(pend_entry.slug, "pending-skill");

        let tmpl_entry = resolve_learned_skill_proposal(tmp.path(), "p-tmpl", true)
            .unwrap()
            .unwrap();
        assert_eq!(tmpl_entry.slug, "templates-skill");

        let col_entry = resolve_learned_skill_proposal(tmp.path(), "p-col", true)
            .unwrap()
            .unwrap();
        assert_eq!(col_entry.slug, "custom-bar-2");
        assert_eq!(
            fs::read_to_string(templates_dir.join("custom-bar.ts")).unwrap(),
            "// existing template"
        );
        assert_eq!(
            fs::read_to_string(templates_dir.join("custom-bar-2.ts")).unwrap(),
            "// new template"
        );

        let index = fs::read_to_string(learned_dir.join("INDEX.md")).unwrap();
        assert!(index.contains("Title INDEX"));
        assert!(index.contains("Title custom-bar"));
    }

    #[test]
    fn read_only_workspace_calls_do_not_create_ai_editor_directories() {
        let tmp = tempfile::tempdir().unwrap();
        let clean = tmp.path().join("clean");
        fs::create_dir_all(&clean).unwrap();

        assert!(read_agent_history(&clean).unwrap().is_empty());
        assert_eq!(
            read_project_preferences(&clean).unwrap(),
            ProjectPreferences::default()
        );
        assert!(read_active_learned_skills(&clean).unwrap().is_empty());
        assert!(list_learned_skill_proposals(&clean).unwrap().is_empty());
        assert!(
            !clean.join(".ai-editor").exists(),
            "read-only workspace calls must not create .ai-editor/"
        );

        // Also works on a not-yet-existing root without creating it.
        let missing = tmp.path().join("does-not-exist");
        assert!(read_agent_history(&missing).unwrap().is_empty());
        assert!(!missing.exists());
    }
}
