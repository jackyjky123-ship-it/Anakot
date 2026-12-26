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

use crate::models::project::{
    normalize_manifest, normalized_manifest, MotionFileEntry, ProjectManifest, Track, TrackKind,
};
use chrono::{DateTime, SecondsFormat, Utc};
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use thiserror::Error;

/// Canonical manifest file name inside a project root.
pub const PROJECT_FILE_NAME: &str = "project.json";
/// Folder that holds AI-authored motion-graphics modules.
pub const MOTION_DIR_NAME: &str = "motion";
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
.ai-editor/           Agent metadata (this guide, caches, skill)
.ai-editor/skills/cutcode-video-editor/
                      Bundled AI video-editing skill (SKILL.md + references/)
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
- `motion-graphics.md` — Canvas2D motion-graphics contract, helpers, and recipes.
- `keyframes.md` — keyframe schema, easings, timing patterns, and split/trim
  remapping.
- `templates-and-export.md` — built-in/custom templates and what the MP4 export
  actually renders.
- `voiceover-tts.md` — zero-leak Gemini 3.8 TTS voiceover CLI
  (`"$ANAKOT_CLI_BIN" --tts-cli`), script cleanup, Khmer/vocal tags, and
  placing generated speech onto the voice track.
- `troubleshooting.md` — validation checklist and common error fixes.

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

/// Write `content` to `path` via `<file>.tmp` + rename.
pub fn atomic_write(path: &Path, content: &str) -> Result<(), WorkspaceError> {
    let parent = path
        .parent()
        .ok_or_else(|| WorkspaceError::InvalidPath(path.display().to_string()))?;
    let file_name = path
        .file_name()
        .ok_or_else(|| WorkspaceError::InvalidPath(path.display().to_string()))?;
    fs::create_dir_all(parent)?;

    let tmp_path = parent.join(format!("{}.tmp", file_name.to_string_lossy()));
    {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
    }

    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.into());
    }
    Ok(())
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
}
