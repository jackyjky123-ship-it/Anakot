//! Bundled anakot video-editing skill for AI agents.
//!
//! The canonical skill source lives in the repository at
//! `skills/cutcode-video-editor/` and is embedded into the desktop binary via
//! `include_str!`. Before every agent run the files are materialized under
//! `<project>/.ai-editor/skills/cutcode-video-editor/`, and the prompt preamble
//! tells the provider CLI to read `CONTEXT.md` plus the skill before editing.
//!
//! The skill covers cutting/trimming/layering footage, Canvas2D motion
//! graphics, keyframes, templates, and what the FFmpeg exporter actually
//! renders (including documented approximations and preview/export limits).

use crate::models::agent::{AgentPromptRequest, CHAT_IMAGE_MAX_COUNT};
use crate::models::project::{infer_strip_type, StripType};
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Stable directory name / id of the bundled skill.
pub const SKILL_ID: &str = "cutcode-video-editor";
/// Location of the materialized skill inside a project, relative to its root.
pub const SKILL_RELATIVE_DIR: &str = ".ai-editor/skills/cutcode-video-editor";
/// Relative path of the top-level skill instructions.
pub const SKILL_ENTRY_RELATIVE: &str = ".ai-editor/skills/cutcode-video-editor/SKILL.md";
/// Relative path of the context snapshot written for every agent run.
pub const CONTEXT_ENTRY_RELATIVE: &str = ".ai-editor/CONTEXT.md";
/// Relative path of the shared cross-provider conversation history.
pub const CONVERSATION_ENTRY_RELATIVE: &str = ".ai-editor/CONVERSATION.md";
/// Relative path of the active learned skills index.
pub const LEARNED_SKILLS_INDEX_RELATIVE: &str = ".ai-editor/skills/learned/INDEX.md";

/// Files bundled into the skill: `(relative_path_within_skill, content)`.
pub const SKILL_FILES: &[(&str, &str)] = &[
    (
        "SKILL.md",
        include_str!("../../../skills/cutcode-video-editor/SKILL.md"),
    ),
    (
        "references/sequencer-and-effects.md",
        include_str!("../../../skills/cutcode-video-editor/references/sequencer-and-effects.md"),
    ),
    (
        "references/footage-editing.md",
        include_str!("../../../skills/cutcode-video-editor/references/footage-editing.md"),
    ),
    (
        "references/long-video-rough-cut.md",
        include_str!("../../../skills/cutcode-video-editor/references/long-video-rough-cut.md"),
    ),
    (
        "references/motion-graphics.md",
        include_str!("../../../skills/cutcode-video-editor/references/motion-graphics.md"),
    ),
    (
        "references/keyframes.md",
        include_str!("../../../skills/cutcode-video-editor/references/keyframes.md"),
    ),
    (
        "references/templates-and-export.md",
        include_str!("../../../skills/cutcode-video-editor/references/templates-and-export.md"),
    ),
    (
        "references/voiceover-tts.md",
        include_str!("../../../skills/cutcode-video-editor/references/voiceover-tts.md"),
    ),
    (
        "references/learned-skills.md",
        include_str!("../../../skills/cutcode-video-editor/references/learned-skills.md"),
    ),
    (
        "references/troubleshooting.md",
        include_str!("../../../skills/cutcode-video-editor/references/troubleshooting.md"),
    ),
];

/// Absolute/relative path of a skill file inside `project_root`.
pub fn skill_file_path(project_root: &Path, relative_within_skill: &str) -> PathBuf {
    project_root
        .join(SKILL_RELATIVE_DIR)
        .join(relative_within_skill)
}

/// Materialize (or refresh) every bundled skill file under
/// `<project_root>/.ai-editor/skills/cutcode-video-editor/`.
///
/// Files are only rewritten when missing or changed. Writes go through a
/// sibling `.tmp` + rename so readers never see a partial file. Returns the
/// list of paths written.
pub fn ensure_project_skill_files(project_root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut written = Vec::new();
    for (relative, content) in SKILL_FILES {
        let path = skill_file_path(project_root, relative);
        if write_if_changed(&path, content)? {
            written.push(path);
        }
    }
    Ok(written)
}

fn write_if_changed(path: &Path, content: &str) -> io::Result<bool> {
    if let Ok(existing) = fs::read_to_string(path) {
        if existing == content {
            return Ok(false);
        }
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid skill path"))?
        .to_string_lossy();
    let tmp_path = path.with_file_name(format!("{file_name}.tmp"));
    {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
    }
    if let Err(first_err) = fs::rename(&tmp_path, path) {
        // Windows does not replace an existing destination atomically. Retry
        // after removing the destination; keep the original error otherwise.
        if path.exists() && fs::remove_file(path).is_ok() {
            if let Err(second_err) = fs::rename(&tmp_path, path) {
                let _ = fs::remove_file(&tmp_path);
                return Err(second_err);
            }
        } else {
            let _ = fs::remove_file(&tmp_path);
            return Err(first_err);
        }
    }
    Ok(true)
}

/// Prompt preamble prepended to every user request sent to a provider CLI.
///
/// Provider CLIs only receive the prompt text via CLI arguments (they do not
/// automatically read `.ai-editor/CONTEXT.md`), so the bundled skill and
/// context paths must be referenced explicitly. The key invariants are also
/// stated inline so the agent can act correctly even before loading the
/// detailed reference files.
pub fn build_agent_prompt(user_prompt: &str) -> String {
    let request = user_prompt.trim();
    format!(
        "{preamble}\n\n---\n\nUser request:\n{request}",
        preamble = SKILL_PROMPT_PREAMBLE,
        request = request
    )
}

fn strip_type_wire(strip_type: StripType) -> &'static str {
    match strip_type {
        StripType::Movie => "movie",
        StripType::Image => "image",
        StripType::Sound => "sound",
        StripType::Text => "text",
        StripType::Color => "color",
        StripType::Adjustment => "adjustment",
        StripType::Effect => "effect",
        StripType::Motion => "motion",
        StripType::Meta => "meta",
    }
}

/// Build the full CLI prompt for a structured `AgentPromptRequest`, adding
/// inline lines for `run_id`, `.ai-editor/CONVERSATION.md`, validated
/// `selectedObject`, and saved `images` attachment paths.
pub fn build_agent_prompt_for_request(request: &AgentPromptRequest, run_id: &str) -> String {
    let mut extras = String::new();
    let _ = writeln!(extras, "RUN CONTEXT:");
    let _ = writeln!(extras, "- Run ID (`$ANAKOT_RUN_ID`): `{run_id}`");
    let _ = writeln!(
        extras,
        "- Shared conversation history: `{CONVERSATION_ENTRY_RELATIVE}`"
    );

    if let Some(selected) = &request.selected_object {
        if let Some(clip) = request
            .manifest
            .clips
            .iter()
            .find(|clip| clip.id == selected.clip_id)
        {
            let strip_type = clip.strip_type.unwrap_or_else(|| infer_strip_type(clip));
            let end = clip.timeline_start + clip.duration;
            let module_suffix = clip
                .motion_module
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .map(|m| format!(", motionModule: {m}"))
                .unwrap_or_default();
            let _ = writeln!(
                extras,
                "- Selected object in preview: \"{}\" (id: `{}`, stripType: `{}`, track: `{}`, {:.3}s–{:.3}s{}). Treat vague references (\"this\", \"it\", \"this object\") as targeting clip `{}`.",
                clip.name,
                clip.id,
                strip_type_wire(strip_type),
                clip.track_id,
                clip.timeline_start,
                end,
                module_suffix,
                clip.id
            );
        }
    }

    if let Some(images) = request.images.as_deref() {
        let safe_images: Vec<_> = images
            .iter()
            .filter(|img| {
                let rel = img.relative_path.trim();
                !rel.is_empty() && !Path::new(rel).is_absolute() && !rel.contains("..")
            })
            .take(CHAT_IMAGE_MAX_COUNT)
            .collect();
        if !safe_images.is_empty() {
            let _ = writeln!(
                extras,
                "- Attached images (inspect these files directly with your file/image reading tools; do not guess from filenames):"
            );
            for img in safe_images {
                let _ = writeln!(
                    extras,
                    "  - `{}` ({}, {})",
                    img.relative_path, img.file_name, img.mime_type
                );
            }
        }
    }

    let user_text = request.prompt.trim();
    format!(
        "{preamble}\n\n{extras}\n---\n\nUser request:\n{user_text}",
        preamble = SKILL_PROMPT_PREAMBLE,
        extras = extras.trim_end(),
        user_text = user_text
    )
}

const SKILL_PROMPT_PREAMBLE: &str = concat!(
    "You are the AI video-editing agent embedded in anakot. ",
    "The current working directory is a anakot project folder (plain files; ",
    "the desktop studio watches the folder and updates its live preview).\n\n",
    "WORKFLOW & SPEED RULES (CRITICAL):\n",
    "1. Read `.ai-editor/CONTEXT.md` (live timeline snapshot, `## Editorial Preferences`, ",
    "playhead/selection, `## Selected Object`, `## Attached Images`, markers, ",
    "`## Available Templates`, `## Learned Skills & Templates`, `## Reference Video Blueprint` ",
    "with `.ai-editor/reference_frames/`, `## Voiceover / Gemini TTS`) AND `.ai-editor/CONVERSATION.md` ",
    "(shared conversation history that may span Claude, Codex, Antigravity, and OpenCode — continue ",
    "the established plan and decisions unless the user redirects; no provider-native resume flags ",
    "are required). Read only the specific `project.json` / `motion/*.ts` files needed.\n",
    "2. Consult `.ai-editor/skills/cutcode-video-editor/SKILL.md` or a single relevant reference ",
    "under `.ai-editor/skills/cutcode-video-editor/references/` ONLY when you need schema/recipe ",
    "details not already stated below: ",
    "`sequencer-and-effects.md` (channels, strip types, effects/transitions, blend modes, modifiers, markers), ",
    "`footage-editing.md` (cut/trim/split/layer/pacing/audio/captions/reference workflow), ",
    "`long-video-rough-cut.md` (fast keyframe-only rough cut for footage >2 min; max 2–4 contact sheets, no OpenCV loops/OCR), ",
    "`motion-graphics.md` (Canvas2D module recipes and runtime contract), ",
    "`keyframes.md` (transform/prop/volume animation), ",
    "`templates-and-export.md` (built-in/custom templates and what the MP4 export supports), ",
    "`voiceover-tts.md` (zero-leak Gemini 3.8 TTS voiceover CLI, script prep, Khmer/vocal tags, voice track placement), ",
    "`learned-skills.md` (consulting active learned skills and staging pending workflow/template proposals), ",
    "`troubleshooting.md` (validation checklist and errors).\n",
    "3. Be fast, direct, and concise: batch file reads and edits in parallel, do at most one quick ",
    "JSON/syntax sanity check, and finish promptly. For long footage (>2 min), follow ",
    "`references/long-video-rough-cut.md`: run ONE fast keyframe-only pass (`ffmpeg -skip_frame nokey`) ",
    "into 2–4 small contact sheets plus `silencedetect`, read at most 8 images total into context, ",
    "and NEVER run full-video `cv2.VideoCapture` loops, `pip install`, or OCR (`rapidocr`/`tesseract`). ",
    "Do NOT over-think, do NOT explore the anakot application source repo outside this project folder, ",
    "and do NOT build custom headless-browser / Chrome / Playwright / screenshot render scripts — ",
    "saving files automatically hot-reloads the running studio preview.\n",
    "4. NEVER run `\"$ANAKOT_CLI_BIN\"` with `--help`, no args, or any flag other than `--tts-cli` ",
    "(it is the running desktop GUI app; only `--tts-cli` is supported in headless CLI mode).\n\n",
    "EDITORIAL CRAFT & PREFERENCES:\n",
    "- Preferences & onboarding: obey `## Editorial Preferences` in `CONTEXT.md` (16:9 -> 1920x1080, ",
    "9:16 -> 1080x1920; `tts` -> generate voiceover via zero-leak `\"$ANAKOT_CLI_BIN\" --tts-cli`; ",
    "`user` -> do NOT generate TTS, leave narration to user audio). On first footage drop or first ",
    "editing prompt when preferences are incomplete, ask the user for 16:9 vs 9:16 and generated TTS ",
    "vs user voiceover using a `cutcode-question` block unless already specified.\n",
    "- Selected object & attached images: when `## Selected Object` is present, vague references ",
    "(\"this\", \"it\", \"this object\") target that exact clip id. When `## Attached Images` lists ",
    "files under `.ai-editor/attachments/`, inspect them with your file/image tools.\n",
    "- Learned skills & templates: consult active learned assets in `## Learned Skills & Templates` ",
    "(`.ai-editor/skills/learned/INDEX.md`) before inventing new workflows. After a reusable video or ",
    "motion task, stage a proposal JSON ONLY under `.ai-editor/skills/learned/pending/<runId>-<slug>.json` ",
    "(using `$ANAKOT_RUN_ID`), never overwrite active learned files, remember pending items are not active ",
    "until accepted, and ask the user in your final reply whether to save the staged skill/template.\n",
    "- Hook in the first 3 seconds; cut dead air/filler and keep the point moving. ",
    "Use J-cuts/L-cuts (audio 0.2–0.5s ahead/behind the video cut), B-roll rhythm every ",
    "3–5 seconds, clean hard cuts over transition gimmicks, and cut on action/beats.\n",
    "- Keep titles, captions, and lower thirds inside title-safe margins (1920x1080: >=80px ",
    "sides, >=100px top/bottom), high contrast, bold, and legible. Balance voice vs music: ",
    "dialogue is primary; duck/lower music under speech (~0.15–0.30) with short audio fades.\n",
    "- Template selection: match each template's `category`, `tags`, `aspectRatios`, ",
    "`defaultDuration`, and `propSchema` from `## Available Templates` to the edit; insert a ",
    "`motion_gfx` clip using `motionModule` and props. If none fits, create `motion/<id>.ts` ",
    "and register a `TemplateMeta` (id, name, description, defaultDuration, category, tags, ",
    "aspectRatios, previewThumbnail, modulePath, propSchema) in `project.json.templates[]`.\n",
    "- Reference video reverse-engineering: when `## Reference Video Blueprint` is present, ",
    "inspect the actual `.ai-editor/reference_frames/*.jpg` frames; analyze shot timing/cut ",
    "rhythm, pacing/energy, layout/framing, palette/lighting, typography/graphics, and audio ",
    "vibe, then rebuild the style as editable timeline clips and `motion/*.ts` modules ",
    "(never copy watermarks/faces/logos).\n",
    "- Zero-leak AI voiceovers: NEVER read `~/.config/anakot/secrets.json`, inspect `GEMINI_API_KEY`, ",
    "or pass `--api-key`. Generate voiceovers via `\"$ANAKOT_CLI_BIN\" --tts-cli` (check `--status` ",
    "or `## Voiceover / Gemini TTS` in `CONTEXT.md`; use UTF-8 `--text-file` for long or Khmer ",
    "scripts; batch into 1–3 calls to avoid the 3 RPM free-tier limit, and skip TTS on video-only ",
    "rough cuts unless asked), then place `relativePath`, `durationSec`, and `waveformPeaks` onto ",
    "an unlocked `voice` track (`stripType: \"sound\"`) and sync captions/B-roll to the actual `durationSec`.\n\n",
    "KEY FACTS:\n",
    "- `project.json` is the camelCase timeline manifest. Tracks are 1-based sequencer channels ",
    "(higher `channel` composites on top) with kind `motion_gfx`, `b_cut`, `a_cut`, `voice`, or ",
    "`channel`; clips are strips carrying `id`, `trackId`, `kind`, `timelineStart`, `duration`, ",
    "`sourcePath`/`sourceIn`, `motionModule`/`props`, `volume`/`muted`/`fadeIn`/`fadeOut`, ",
    "`transform`, `keyframes`, and optional `stripType`, `blendMode`, `effect`, `text`, ",
    "`modifiers`, `crop`, `flipX`/`flipY`, `filter`, `saturation`, `multiply`, `colorTag`, ",
    "`locked`, `muted`, extended fields `metaClips`, `connectedGroupId`, `reverseFrames`, `pan`, ",
    "`showWaveform`, `soundOffset`, `holdStart`/`holdEnd`, `colorWidth`/`colorHeight`, ",
    "`multiplyAlpha`, `strobe`; the manifest also supports `markers[]`, `previewRange`, and ",
    "`colorManagement`. Keep it valid JSON, preserve existing ids, and do not modify locked ",
    "strips/tracks unless asked.\n",
    "- Modifier types (8): `brightness_contrast`, `blur`, `color_balance`, `curves`, `hue_correct`, ",
    "`white_balance`, `tone_map`, `sound_eq`. Preview applies the 7 visual modifiers as approximate ",
    "CSS/Canvas filters and ignores `sound_eq`; export applies all 8 approximately (visual filters ",
    "plus `sound_eq` peaking bands on exported audio), with `maskInfluence` scaling both. Meta strips ",
    "(`stripType: \"meta\"` + `metaClips`), `reverseFrames`, `holdStart`/`holdEnd`, `strobe`, ",
    "`colorWidth`/`colorHeight`, and `multiplyAlpha` render/export with documented approximations. ",
    "Exported audio also applies `pan`, `soundOffset`, audio holds, `reverseFrames`, and `sound_eq`; ",
    "preview audio is basic sync and ignores those. `colorManagement` applies approximate final-composite ",
    "curves in preview/export; `previewRange` restricts preview transport playback to its frame range ",
    "(frames map to seconds via `frame / fps`, Start/End seek to range edges; export still renders the ",
    "full timeline); `showWaveform` toggles timeline waveform visibility (no render/export effect); ",
    "`connectedGroupId` drives editor connected selection. ",
    "Proxy/cache controls are local UI state only (not persisted; no proxy generation or export execution).\n",
    "- `motion/<name>.ts` modules are self-contained Canvas2D code exporting ",
    "`export function render(ctx, state)`; no imports/React/DOM/network, no Math.random or ",
    "Date.now, deterministic from `state.time`/`state.progress`/`state.props`.\n",
    "- Times are seconds. Keyframe `time` and motion `state.time` are clip-local (0 = clip start).\n",
    "- Act on the files, don't just explain edits. Write `project.json` atomically (temp file + ",
    "rename), then report the files changed and the clip ids/time ranges touched.\n",
    "- Export facts: the extended sequencer export renders channels, strip types (movie/image/",
    "color/text/adjustment/effect/motion/meta), blend modes, all 8 modifiers (approximate visual ",
    "filters plus audio `sound_eq`), static transforms/crop/flip, `reverseFrames`, `holdStart`/`holdEnd`, ",
    "`strobe`, `colorWidth`/`colorHeight`, `multiplyAlpha`, recursive meta flattening, and approximate ",
    "`colorManagement` curves; exported audio also applies `volume`/`fadeIn`/`fadeOut`, `pan`, ",
    "`soundOffset`, holds, `reverseFrames`, `sound_eq`, and `speed` `atempo` (with master limiting). Preview audio is basic ",
    "sync and ignores extended audio fields/`sound_eq`; animated non-motion keyframes ",
    "(transform/opacity/volume) are preview-only (`motion` keyframes export via the overlay PNG pass). ",
    "`previewRange` restricts preview transport playback only (export renders the full timeline), ",
    "`showWaveform` only toggles timeline waveform display, and proxy/cache controls are local UI state ",
    "only; none alters export. Use native ",
    "`effect` strips (`crossfade`/`gamma_cross`/`wipe`) or a short `motion_gfx` overlay for exported ",
    "transitions.\n\n",
    "INTERACTIVE QUESTIONS:\n",
    "- If you need a decision from the user before continuing, finish your reply with a fenced ",
    "`cutcode-question` block containing JSON such as ",
    "{\"questions\":[{\"id\":\"style\",\"header\":\"Style\",\"question\":\"Which look should I use?\",",
    "\"multiSelect\":false,\"options\":[{\"label\":\"Cinematic\",\"description\":\"Moody, slow pacing\",",
    "\"recommended\":true},{\"label\":\"Playful\",\"description\":\"Bright, fast pacing\"}]}]}. ",
    "The studio renders these as selectable choices (highlighting recommended options) and sends ",
    "the user's answer back in the next turn.\n"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_skill_files_are_present_and_complete() {
        assert_eq!(SKILL_FILES.len(), 10);
        let skill = SKILL_FILES
            .iter()
            .find(|(path, _)| *path == "SKILL.md")
            .map(|(_, content)| *content)
            .expect("SKILL.md is bundled");
        assert!(skill.contains("name: cutcode-video-editor"));
        assert!(skill.contains("export function render"));
        assert!(skill.contains("project.json"));
        for reference in [
            "sequencer-and-effects.md",
            "footage-editing.md",
            "long-video-rough-cut.md",
            "motion-graphics.md",
            "keyframes.md",
            "templates-and-export.md",
            "voiceover-tts.md",
            "learned-skills.md",
            "troubleshooting.md",
        ] {
            assert!(skill.contains(reference), "SKILL.md should link {reference}");
            assert!(
                SKILL_FILES
                    .iter()
                    .any(|(path, content)| path.ends_with(reference) && !content.trim().is_empty()),
                "missing bundled reference {reference}"
            );
        }
        for (path, content) in SKILL_FILES {
            assert!(!content.trim().is_empty(), "bundled skill file {path} is empty");
            assert!(
                !content.contains("AIzaSy"),
                "bundled skill file {path} must never contain an API key"
            );
        }
    }

    #[test]
    fn bundled_voiceover_skill_enforces_zero_leak_and_covers_workflow() {
        let skill = SKILL_FILES
            .iter()
            .find(|(path, _)| *path == "SKILL.md")
            .map(|(_, content)| *content)
            .expect("SKILL.md is bundled");
        let voiceover = SKILL_FILES
            .iter()
            .find(|(path, _)| *path == "references/voiceover-tts.md")
            .map(|(_, content)| *content)
            .expect("references/voiceover-tts.md is bundled");

        for needle in [
            "## Voiceover generation",
            "voiceover-tts.md",
            "ANAKOT_CLI_BIN",
            "--tts-cli",
            "secrets.json",
            "GEMINI_API_KEY",
            "--api-key",
            "durationSec",
        ] {
            assert!(skill.contains(needle), "SKILL.md missing voiceover {needle}");
        }

        for needle in [
            "NEVER",
            "secrets.json",
            "GEMINI_API_KEY",
            "--api-key",
            "ANAKOT_CLI_BIN",
            "--tts-cli",
            "--status",
            "--text-file",
            "--style",
            "gemini-3.8-flash-lite-tts",
            "gemini-3.8-flash-tts",
            "Khmer",
            "។",
            "៕",
            "<short pause>",
            "stripType",
            "waveformPeaks",
            "fadeIn",
            "fadeOut",
            "Speech",
        ] {
            assert!(
                voiceover.contains(needle),
                "references/voiceover-tts.md missing {needle}"
            );
        }
    }

    #[test]
    fn bundled_skill_is_crisp_pro_manual_with_template_and_reference_guidance() {
        let skill = SKILL_FILES
            .iter()
            .find(|(path, _)| *path == "SKILL.md")
            .map(|(_, content)| *content)
            .expect("SKILL.md is bundled");
        let lines = skill.lines().count();
        assert!(
            (180..=220).contains(&lines),
            "SKILL.md should stay a crisp manual (~180-220 lines), got {lines} lines"
        );
        for needle in [
            "Editorial craft rules",
            "Hook in the first 3 seconds",
            "Cut dead air",
            "J-cuts and L-cuts",
            "0.2–0.5s",
            "B-roll rhythm every 3–5s",
            "title-safe margins",
            "Balance voice and music",
            "Tasteful cuts",
            "Edit atomically",
            "## Motion template selection",
            "## Available Templates",
            "aspectRatios",
            "## Reference video reverse-engineering",
            "## Reference Video Blueprint",
            ".ai-editor/reference_frames/",
        ] {
            assert!(skill.contains(needle), "SKILL.md missing {needle}");
        }
    }

    #[test]
    fn bundled_skill_documents_all_modifiers_extended_fields_and_limits() {
        let combined: String = SKILL_FILES
            .iter()
            .map(|(_, content)| *content)
            .collect::<Vec<_>>()
            .join("\n");
        for modifier in [
            "brightness_contrast",
            "blur",
            "color_balance",
            "curves",
            "hue_correct",
            "white_balance",
            "tone_map",
            "sound_eq",
        ] {
            assert!(
                combined.contains(modifier),
                "bundled skill docs should document modifier {modifier}"
            );
        }
        for field in [
            "reverseFrames",
            "pan",
            "showWaveform",
            "soundOffset",
            "holdStart",
            "holdEnd",
            "colorWidth",
            "colorHeight",
            "multiplyAlpha",
            "strobe",
            "connectedGroupId",
            "metaClips",
            "previewRange",
            "colorManagement",
        ] {
            assert!(
                combined.contains(field),
                "bundled skill docs should document field {field}"
            );
        }
        assert!(combined.contains("Proxy/cache"));
        assert!(!combined.contains("Out of scope in v1:"));
        assert!(!combined.contains("`STRIP_MODIFIER_TYPES`, 2 total"));
    }

    #[test]
    fn ensure_project_skill_files_writes_all_files_and_is_idempotent() {
        let temp = tempfile::tempdir().unwrap();
        let written = ensure_project_skill_files(temp.path()).unwrap();
        assert_eq!(written.len(), SKILL_FILES.len());

        for (relative, content) in SKILL_FILES {
            let path = skill_file_path(temp.path(), relative);
            assert!(path.is_file(), "missing {}", path.display());
            assert_eq!(fs::read_to_string(&path).unwrap(), *content);
            assert!(!path.with_extension("md.tmp").exists());
        }
        assert!(temp
            .path()
            .join(SKILL_ENTRY_RELATIVE)
            .is_file());

        // Second run does not rewrite unchanged files.
        let again = ensure_project_skill_files(temp.path()).unwrap();
        assert!(again.is_empty());

        // Stale content is refreshed.
        let entry = temp.path().join(SKILL_ENTRY_RELATIVE);
        fs::write(&entry, "stale").unwrap();
        let refreshed = ensure_project_skill_files(temp.path()).unwrap();
        assert_eq!(refreshed.len(), 1);
        assert!(fs::read_to_string(&entry).unwrap().contains("anakot"));
    }

    #[test]
    fn agent_prompt_includes_skill_paths_and_user_request() {
        let prompt = build_agent_prompt("  Cut the intro at 3.2s and add a caption  ");
        assert!(prompt.contains(SKILL_ENTRY_RELATIVE));
        assert!(prompt.contains(".ai-editor/skills/cutcode-video-editor/references/"));
        assert!(prompt.contains("CONTEXT.md"));
        assert!(prompt.contains("sequencer-and-effects.md"));
        assert!(prompt.contains("motion-graphics.md"));
        assert!(prompt.contains("footage-editing.md"));
        assert!(prompt.contains("long-video-rough-cut.md"));
        assert!(prompt.contains("-skip_frame nokey"));
        assert!(prompt.contains("voiceover-tts.md"));
        assert!(prompt.contains("## Voiceover / Gemini TTS"));
        assert!(prompt.contains("ANAKOT_CLI_BIN"));
        assert!(prompt.contains("--tts-cli"));
        assert!(prompt.contains("secrets.json"));
        assert!(prompt.contains("GEMINI_API_KEY"));
        assert!(prompt.contains("--api-key"));
        assert!(prompt.contains("export function render"));
        assert!(prompt.contains("brightness_contrast"));
        assert!(prompt.contains("sound_eq"));
        assert!(prompt.contains("metaClips"));
        assert!(prompt.contains("previewRange"));
        assert!(prompt.contains("colorManagement"));
        assert!(prompt.contains("Proxy/cache"));
        assert!(prompt.contains("## Available Templates"));
        assert!(prompt.contains("## Reference Video Blueprint"));
        assert!(prompt.contains(".ai-editor/reference_frames/"));
        assert!(prompt.contains("Hook in the first 3 seconds"));
        assert!(prompt.contains("J-cuts/L-cuts"));
        assert!(prompt.contains("title-safe"));
        assert!(prompt.contains("TemplateMeta"));
        assert!(prompt.contains("User request:\nCut the intro at 3.2s and add a caption"));
        assert!(!prompt.contains("  Cut the intro at 3.2s"));
        assert!(prompt.contains(CONVERSATION_ENTRY_RELATIVE));
        assert!(prompt.contains("learned-skills.md"));
        assert!(prompt.contains("## Editorial Preferences"));
        assert!(prompt.contains("## Selected Object"));
        assert!(prompt.contains("## Attached Images"));
        assert!(prompt.contains("## Learned Skills & Templates"));
        assert!(prompt.contains("ANAKOT_RUN_ID"));
    }

    #[test]
    fn ensure_project_skill_files_never_modifies_learned_skills_directory() {
        let temp = tempfile::tempdir().unwrap();
        let learned_dir = temp.path().join(".ai-editor/skills/learned");
        let pending_dir = learned_dir.join("pending");
        fs::create_dir_all(&pending_dir).unwrap();
        let index_file = learned_dir.join("INDEX.md");
        let active_file = learned_dir.join("brand-intro.md");
        let pending_file = pending_dir.join("run-1-draft.json");
        fs::write(&index_file, "# Custom Learned Index\n").unwrap();
        fs::write(&active_file, "# Brand Intro\n").unwrap();
        fs::write(&pending_file, "{\"title\":\"Draft\"}").unwrap();

        ensure_project_skill_files(temp.path()).unwrap();
        // Refresh again after staleness.
        fs::write(temp.path().join(SKILL_ENTRY_RELATIVE), "stale").unwrap();
        ensure_project_skill_files(temp.path()).unwrap();

        assert_eq!(
            fs::read_to_string(&index_file).unwrap(),
            "# Custom Learned Index\n"
        );
        assert_eq!(fs::read_to_string(&active_file).unwrap(), "# Brand Intro\n");
        assert_eq!(
            fs::read_to_string(&pending_file).unwrap(),
            "{\"title\":\"Draft\"}"
        );
    }

    #[test]
    fn build_agent_prompt_for_request_includes_run_id_selected_object_and_safe_images() {
        use crate::models::agent::{AiProviderId, ChatImageAttachment, SelectedObjectRef};
        use crate::models::project::{Clip, ClipTransform, ProjectManifest, Track, TrackKind};

        let manifest = ProjectManifest {
            version: "1.0.0".to_string(),
            id: "proj-1".to_string(),
            name: "Demo".to_string(),
            root_dir: "/tmp/demo".to_string(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            tracks: vec![Track {
                id: "track-motion".to_string(),
                kind: TrackKind::MotionGfx,
                name: "Motion GFX".to_string(),
                muted: false,
                hidden: false,
                locked: false,
                order: 0,
                channel: Some(4),
            }],
            clips: vec![Clip {
                id: "clip-badge".to_string(),
                track_id: "track-motion".to_string(),
                kind: TrackKind::MotionGfx,
                name: "Callout Badge".to_string(),
                timeline_start: 1.5,
                duration: 3.0,
                source_path: None,
                source_in: 0.0,
                source_duration: None,
                motion_module: Some("motion/callout-badge.ts".to_string()),
                props: None,
                transform: ClipTransform::default(),
                volume: 1.0,
                muted: None,
                fade_in: None,
                fade_out: None,
                waveform_peaks: None,
                keyframes: None,
                color: None,
                notes: None,
                strip_type: Some(StripType::Motion),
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
            }],
            templates: Vec::new(),
            markers: None,
            start_frame: None,
            end_frame: None,
            preview_range: None,
            color_management: None,
            created_at: "2026-12-27T00:00:00Z".to_string(),
            updated_at: "2026-12-27T00:00:00Z".to_string(),
        };

        let request = AgentPromptRequest {
            run_id: Some("run-42".to_string()),
            provider_id: AiProviderId::OpenCode,
            project_root: "/tmp/demo".to_string(),
            prompt: "Make this bigger and match the attached palette".to_string(),
            manifest,
            playhead_time: 2.0,
            selected_clip_ids: vec!["clip-badge".to_string()],
            include_playhead_context: true,
            include_selected_clip_context: true,
            include_templates_context: true,
            reference_video: None,
            custom_binary_path: None,
            model: None,
            pty_session_id: None,
            images: Some(vec![
                ChatImageAttachment {
                    id: "att-1".to_string(),
                    file_name: "palette.png".to_string(),
                    relative_path: ".ai-editor/attachments/att-1.png".to_string(),
                    absolute_path: "/tmp/demo/.ai-editor/attachments/att-1.png".to_string(),
                    mime_type: "image/png".to_string(),
                    size_bytes: 1234,
                    created_at: "2026-12-27T00:00:00Z".to_string(),
                },
                ChatImageAttachment {
                    id: "att-evil".to_string(),
                    file_name: "secret.png".to_string(),
                    relative_path: "../../etc/passwd".to_string(),
                    absolute_path: "/etc/passwd".to_string(),
                    mime_type: "image/png".to_string(),
                    size_bytes: 10,
                    created_at: "2026-12-27T00:00:00Z".to_string(),
                },
            ]),
            selected_object: Some(SelectedObjectRef {
                clip_id: "clip-badge".to_string(),
                name: "Callout Badge".to_string(),
                strip_type: StripType::Motion,
                track_id: "track-motion".to_string(),
                track_name: Some("Motion GFX".to_string()),
                motion_module: Some("motion/callout-badge.ts".to_string()),
            }),
        };

        let prompt = build_agent_prompt_for_request(&request, "run-42");
        assert!(prompt.contains("`run-42`"));
        assert!(prompt.contains(".ai-editor/CONVERSATION.md"));
        assert!(prompt.contains("Selected object in preview: \"Callout Badge\""));
        assert!(prompt.contains("`clip-badge`"));
        assert!(prompt.contains("motion/callout-badge.ts"));
        assert!(prompt.contains(".ai-editor/attachments/att-1.png"));
        assert!(!prompt.contains("../../etc/passwd"));

        // Passing more than CHAT_IMAGE_MAX_COUNT (4) valid images caps at 4.
        let mut many_req = request;
        many_req.images = Some(
            (1..=6)
                .map(|i| ChatImageAttachment {
                    id: format!("att-{i}"),
                    file_name: format!("img-{i}.png"),
                    relative_path: format!(".ai-editor/attachments/att-{i}.png"),
                    absolute_path: format!("/tmp/demo/.ai-editor/attachments/att-{i}.png"),
                    mime_type: "image/png".to_string(),
                    size_bytes: 128,
                    created_at: "2026-12-27T00:00:00Z".to_string(),
                })
                .collect(),
        );
        let capped_prompt = build_agent_prompt_for_request(&many_req, "run-43");
        for i in 1..=CHAT_IMAGE_MAX_COUNT {
            assert!(capped_prompt.contains(&format!("att-{i}.png")));
        }
        assert!(!capped_prompt.contains("att-5.png"));
        assert!(!capped_prompt.contains("att-6.png"));
    }
}
