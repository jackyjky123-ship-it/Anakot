//! Bundled Anakot Native video-editing skill for AI agents.

use anakot_core::{infer_strip_type, AgentPromptRequest, StripType, CHAT_IMAGE_MAX_COUNT};
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const SKILL_ID: &str = "cutcode-video-editor";
pub const SKILL_RELATIVE_DIR: &str = ".ai-editor/skills/cutcode-video-editor";
pub const SKILL_ENTRY_RELATIVE: &str = ".ai-editor/skills/cutcode-video-editor/SKILL.md";
pub const CONTEXT_ENTRY_RELATIVE: &str = ".ai-editor/CONTEXT.md";
pub const CONVERSATION_ENTRY_RELATIVE: &str = ".ai-editor/CONVERSATION.md";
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

pub fn skill_file_path(project_root: &Path, relative_within_skill: &str) -> PathBuf {
    project_root
        .join(SKILL_RELATIVE_DIR)
        .join(relative_within_skill)
}

/// Materialize (or refresh) every bundled skill file atomically under
/// `<project_root>/.ai-editor/skills/cutcode-video-editor/`.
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

pub fn build_agent_prompt(user_prompt: &str) -> String {
    let request = user_prompt.trim();
    format!("{SKILL_PROMPT_PREAMBLE}\n\n---\n\nUser request:\n{request}")
}

fn strip_type_wire(strip_type: StripType) -> &'static str {
    match strip_type {
        StripType::Movie => "movie",
        StripType::Image => "image",
        StripType::Sound => "sound",
        StripType::Text => "text",
        StripType::Shape => "shape",
        StripType::Paint => "paint",
        StripType::Background => "background",
        StripType::Color => "color",
        StripType::Adjustment => "adjustment",
        StripType::Effect => "effect",
        StripType::Motion => "motion",
        StripType::Meta => "meta",
    }
}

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
            let _ = writeln!(
                extras,
                "- Selected clip: \"{}\" (id: `{}`, stripType: `{}`, track: `{}`, {:.3}s–{:.3}s). Treat vague references (\"this\", \"it\") as targeting `{}`.",
                clip.name,
                clip.id,
                strip_type_wire(strip_type),
                clip.track_id,
                clip.timeline_start,
                end,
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
            let _ = writeln!(extras, "- Attached images:");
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
        "{SKILL_PROMPT_PREAMBLE}\n\n{}\n---\n\nUser request:\n{user_text}",
        extras.trim_end()
    )
}

const SKILL_PROMPT_PREAMBLE: &str = concat!(
    "You are the AI co-editor embedded in Anakot Native (pure-Rust wgpu + Slang NLE). ",
    "The current working directory is a live watched Anakot project folder.\n\n",
    "CRITICAL INCREMENTAL SCENE-BY-SCENE COMMIT RULE:\n",
    "- NEVER batch all scenes until the end. Commit ONE scene at a time atomically:\n",
    "  1. Write `motion/scene-1.motion.json` (declarative JSON MotionScene graph)\n",
    "  2. Atomically update `project.json` (temp sibling + rename) adding Scene 1's clip (`motionScene: \"motion/scene-1.motion.json\"`, `stripType: \"motion\"`)\n",
    "  3. Immediately proceed to Scene 2 -> write `motion/scene-2.motion.json` -> atomically update `project.json`\n",
    "  4. Repeat per scene so the studio's Follow-AI mode streams every scene live onto the timeline and 60fps wgpu preview.\n\n",
    "WORKFLOW RULES:\n",
    "1. Read `.ai-editor/CONTEXT.md`, `.ai-editor/CONVERSATION.md`, and `.ai-editor/skills/cutcode-video-editor/SKILL.md`.\n",
    "2. Keep `project.json` valid camelCase JSON, preserve existing IDs, and never modify locked clips/tracks unless asked.\n",
    "3. Zero-leak Gemini TTS: NEVER read `secrets.json`, inspect `GEMINI_API_KEY`, or pass `--api-key`. Use `\"$ANAKOT_CLI_BIN\" --tts-cli`.\n",
    "4. Never launch GUI apps or headless browsers; saving files hot-reloads the GPU preview automatically.\n"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_skill_documents_json_motion_scenes_and_incremental_commits() {
        assert_eq!(SKILL_FILES.len(), 9);
        let skill = SKILL_FILES
            .iter()
            .find(|(p, _)| *p == "SKILL.md")
            .map(|(_, c)| *c)
            .unwrap();
        assert!(skill.contains("motion/scene-1.motion.json"));
        assert!(skill.contains("Follow-AI") || skill.contains("Follow AI"));
        assert!(skill.contains("project.json"));
        assert!(skill.contains("rounded_rect"));
        assert!(skill.contains("shader_quad"));

        let prompt = build_agent_prompt("Create a 3-scene intro video");
        assert!(prompt.contains("motion/scene-1.motion.json"));
        assert!(prompt.contains("INCREMENTAL SCENE-BY-SCENE"));
    }

    #[test]
    fn ensure_project_skill_files_is_idempotent() {
        let tmp = tempfile::tempdir().unwrap();
        let first = ensure_project_skill_files(tmp.path()).unwrap();
        assert_eq!(first.len(), SKILL_FILES.len());
        let second = ensure_project_skill_files(tmp.path()).unwrap();
        assert!(second.is_empty());
    }
}
