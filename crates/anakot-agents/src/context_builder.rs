//! Generates `<projectRoot>/.ai-editor/CONTEXT.md` and `CONVERSATION.md` before every AI run.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anakot_core::{
    channel_of_track, infer_strip_type, AgentHistoryEntry, AgentHistoryRole, AgentHistoryStatus,
    AgentPromptRequest, AiProviderId, LearnedSkillEntry, LearnedSkillKind, ProjectManifest,
    ProjectPreferences, StripType, TrackKind, VideoFormat, VoiceoverMode, CHAT_IMAGE_MAX_COUNT,
};
use anakot_project::workspace;

pub const CONTEXT_FILE_NAME: &str = "CONTEXT.md";
pub const CONVERSATION_FILE_NAME: &str = "CONVERSATION.md";
pub const MAX_CONVERSATION_TURNS: usize = 20;
pub const MAX_CONVERSATION_TURN_CHARS: usize = 2000;

#[derive(Debug, Clone, Copy)]
pub struct ContextExtras<'a> {
    pub tts_configured: bool,
    pub preferences: Option<&'a ProjectPreferences>,
    pub learned_skills: &'a [LearnedSkillEntry],
    pub conversation_turns: usize,
}

fn format_number(value: f64) -> String {
    let mut formatted = format!("{value:.3}");
    while formatted.contains('.') && formatted.ends_with('0') {
        formatted.pop();
    }
    if formatted.ends_with('.') {
        formatted.pop();
    }
    if formatted == "-0" {
        "0".to_string()
    } else {
        formatted
    }
}

fn track_kind_label(kind: TrackKind) -> &'static str {
    match kind {
        TrackKind::Video => "video",
        TrackKind::Audio => "audio",
        TrackKind::Caption => "caption",
        TrackKind::Comment => "comment",
    }
}

fn strip_type_label(strip_type: StripType) -> &'static str {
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

fn provider_label(id: AiProviderId) -> &'static str {
    match id {
        AiProviderId::Claude => "claude",
        AiProviderId::Codex => "codex",
        AiProviderId::Agy => "agy",
        AiProviderId::OpenCode => "opencode",
    }
}

fn learned_kind_label(kind: LearnedSkillKind) -> &'static str {
    match kind {
        LearnedSkillKind::Workflow => "workflow",
        LearnedSkillKind::Template => "template",
        LearnedSkillKind::Both => "both",
    }
}

fn cap_turn_body(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let prefix: String = trimmed.chars().take(max_chars).collect();
        format!("{prefix}\n... [truncated]")
    }
}

fn is_safe_relative_ref(path: &str) -> bool {
    let trimmed = path.trim();
    !trimmed.is_empty()
        && !Path::new(trimmed).is_absolute()
        && !trimmed.contains("..")
        && !trimmed.contains('\0')
}

pub fn build_context_markdown_with_extras(
    request: &AgentPromptRequest,
    extras: ContextExtras<'_>,
) -> String {
    let manifest = &request.manifest;
    let mut out = String::new();

    writeln!(out, "# Anakot Native Project Context\n").unwrap();
    writeln!(out, "## Timeline Snapshot").unwrap();
    writeln!(out, "- Project: {}", manifest.name).unwrap();
    writeln!(
        out,
        "- Canvas: {}x{} @ {} fps",
        manifest.width, manifest.height, manifest.fps
    )
    .unwrap();
    writeln!(
        out,
        "- Duration: {}s ({} clips across {} tracks)",
        format_number(manifest.duration_sec()),
        manifest.clips.len(),
        manifest.tracks.len()
    )
    .unwrap();
    writeln!(out, "- Project Root: {}\n", manifest.root_dir).unwrap();

    if let Some(prefs) = extras.preferences {
        writeln!(out, "## Editorial Preferences").unwrap();
        let format_desc = match prefs.video_format {
            Some(VideoFormat::Landscape16x9) => "16:9 (1920x1080 landscape)",
            Some(VideoFormat::Portrait9x16) => "9:16 (1080x1920 vertical)",
            None => "not set",
        };
        let voice_desc = match prefs.voiceover_mode {
            Some(VoiceoverMode::Tts) => "tts (zero-leak `--tts-cli`)",
            Some(VoiceoverMode::User) => "user (do not generate AI TTS)",
            None => "not set",
        };
        writeln!(out, "- Video Format: {format_desc}").unwrap();
        writeln!(out, "- Voiceover Mode: {voice_desc}\n").unwrap();
    }

    writeln!(out, "## Tracks & Clips").unwrap();
    for track in &manifest.tracks {
        let ch = channel_of_track(track, &manifest.tracks);
        writeln!(
            out,
            "- **{}** (`{}`, kind: `{}`, channel: {}, muted: {}, hidden: {}, locked: {})",
            track.name,
            track.id,
            track_kind_label(track.kind),
            ch,
            track.muted,
            track.hidden,
            track.locked
        )
        .unwrap();
        for clip in manifest.clips.iter().filter(|c| c.track_id == track.id) {
            let st = clip.strip_type.unwrap_or_else(|| infer_strip_type(clip));
            let mut extra = String::new();
            if let Some(scene) = clip.motion_path() {
                let _ = write!(extra, ", motionScene: `{scene}`");
            }
            if let Some(src) = clip.source_path.as_deref() {
                let _ = write!(extra, ", source: `{src}`");
            }
            writeln!(
                out,
                "  - `{}` \"{}\" [{}s..{}s, {}]{}",
                clip.id,
                clip.name,
                format_number(clip.timeline_start),
                format_number(clip.timeline_end()),
                strip_type_label(st),
                extra
            )
            .unwrap();
        }
    }
    writeln!(out).unwrap();

    if let Some(markers) = manifest.markers.as_ref().filter(|m| !m.is_empty()) {
        writeln!(out, "## Markers").unwrap();
        for m in markers {
            writeln!(out, "- `{}` \"{}\" @ {}s", m.id, m.name, format_number(m.time)).unwrap();
        }
        writeln!(out).unwrap();
    }

    if request.include_playhead_context {
        writeln!(out, "## Playhead").unwrap();
        let frame = if manifest.fps > 0.0 {
            (request.playhead_time * manifest.fps).round() as i64
        } else {
            0
        };
        writeln!(
            out,
            "- Time: {}s (frame {} at {} fps)\n",
            format_number(request.playhead_time),
            frame,
            manifest.fps
        )
        .unwrap();
    }

    if let Some(sel) = &request.selected_object {
        writeln!(out, "## Selected Object").unwrap();
        writeln!(
            out,
            "- `{}` (\"{}\", track: `{}`)\n",
            sel.clip_id, sel.name, sel.track_id
        )
        .unwrap();
    }

    if let Some(images) = request.images.as_deref().filter(|imgs| !imgs.is_empty()) {
        writeln!(out, "## Attached Images").unwrap();
        for img in images
            .iter()
            .filter(|i| is_safe_relative_ref(&i.relative_path))
            .take(CHAT_IMAGE_MAX_COUNT)
        {
            writeln!(
                out,
                "- **{}** — `{}` ({}, {} bytes)",
                img.file_name, img.relative_path, img.mime_type, img.size_bytes
            )
            .unwrap();
        }
        writeln!(out).unwrap();
    }

    if !extras.learned_skills.is_empty() {
        writeln!(out, "## Learned Skills & Templates").unwrap();
        for entry in extras.learned_skills {
            writeln!(
                out,
                "- `{}` — **{}** ({}): {} (`{}`)",
                entry.slug,
                entry.title,
                learned_kind_label(entry.kind),
                entry.summary,
                entry.skill_path
            )
            .unwrap();
        }
        writeln!(out).unwrap();
    }

    if let Some(reference) = &request.reference_video {
        writeln!(out, "## Reference Video Blueprint").unwrap();
        writeln!(
            out,
            "- File: {} ({}x{} @ {} fps, {}s)",
            reference.file_name,
            reference.width,
            reference.height,
            format_number(reference.fps),
            format_number(reference.duration)
        )
        .unwrap();
        for frame_path in &reference.frame_paths {
            writeln!(out, "  - `{frame_path}`").unwrap();
        }
        writeln!(out).unwrap();
    }

    writeln!(out, "## Voiceover / Gemini TTS").unwrap();
    writeln!(
        out,
        "- Configured: {}",
        if extras.tts_configured { "yes" } else { "no" }
    )
    .unwrap();
    writeln!(
        out,
        "- Zero-leak CLI: `\"$ANAKOT_CLI_BIN\" --tts-cli --project-root . --text \"...\"`\n"
    )
    .unwrap();

    writeln!(out, "## Shared Conversation").unwrap();
    writeln!(
        out,
        "- Transcript: `.ai-editor/CONVERSATION.md` ({} saved turns)\n",
        extras.conversation_turns
    )
    .unwrap();

    out.push_str("## Incremental Scene Streaming Protocol\n");
    out.push_str(
        "Commit scenes ONE BY ONE so the native studio streams them live onto the timeline and GPU stage:\n\
         1. Write `motion/scene-1.motion.json` (JSON MotionScene graph).\n\
         2. Atomically update `project.json` adding Scene 1's clip.\n\
         3. Repeat immediately for Scene 2, Scene 3, ...\n",
    );

    out
}

pub fn build_conversation_markdown_with_secrets(
    history: &[AgentHistoryEntry],
    secrets: &[String],
) -> String {
    let scrub = |text: &str| workspace::scrub_sensitive_text_with(text, secrets);
    let mut out = String::new();
    writeln!(out, "# Anakot Shared Conversation History\n").unwrap();
    if history.is_empty() {
        writeln!(out, "- (no previous turns in this project yet)").unwrap();
        return out;
    }

    let start_idx = history.len().saturating_sub(MAX_CONVERSATION_TURNS);
    for (offset, entry) in history[start_idx..].iter().enumerate() {
        let turn_no = start_idx + offset + 1;
        let role = match entry.role {
            AgentHistoryRole::User => "User",
            AgentHistoryRole::Assistant => "Assistant",
            AgentHistoryRole::System => "System",
        };
        let mut meta = Vec::new();
        if !entry.timestamp.trim().is_empty() {
            meta.push(entry.timestamp.trim().to_string());
        }
        if let Some(provider) = entry.provider_id {
            meta.push(provider_label(provider).to_string());
        }
        if let Some(status) = entry.status {
            let label = match status {
                AgentHistoryStatus::Completed => "completed",
                AgentHistoryStatus::Error => "error",
                AgentHistoryStatus::Stopped => "stopped",
            };
            meta.push(format!("status: {label}"));
        }
        if meta.is_empty() {
            writeln!(out, "## Turn {turn_no} — {role}").unwrap();
        } else {
            writeln!(out, "## Turn {turn_no} — {role} ({})", meta.join(" | ")).unwrap();
        }
        let body = cap_turn_body(&scrub(&entry.content), MAX_CONVERSATION_TURN_CHARS);
        if !body.is_empty() {
            writeln!(out, "\n{body}\n").unwrap();
        }
    }
    out
}

pub fn build_conversation_markdown(history: &[AgentHistoryEntry]) -> String {
    let secrets = anakot_tts::gemini_client::all_configured_secrets();
    build_conversation_markdown_with_secrets(history, &secrets)
}

pub fn write_conversation_file(
    project_root: &Path,
    history: &[AgentHistoryEntry],
) -> Result<PathBuf, String> {
    let path = workspace::resolve_ai_editor_path(project_root, CONVERSATION_FILE_NAME)
        .map_err(|err| format!("Failed to resolve {CONVERSATION_FILE_NAME}: {err}"))?;
    let markdown = build_conversation_markdown(history);
    workspace::atomic_write(&path, &markdown)
        .map_err(|err| format!("Failed to write {}: {err}", path.display()))?;
    Ok(path)
}

pub fn write_context_file(
    project_root: &Path,
    request: &AgentPromptRequest,
) -> Result<PathBuf, String> {
    let path = workspace::resolve_ai_editor_path(project_root, CONTEXT_FILE_NAME)
        .map_err(|err| format!("Failed to resolve {CONTEXT_FILE_NAME}: {err}"))?;
    let preferences = workspace::read_project_preferences(project_root).ok();
    let learned_skills = workspace::read_active_learned_skills(project_root).unwrap_or_default();
    let history_turns = workspace::read_agent_history(project_root)
        .map(|items| items.len())
        .unwrap_or(0);
    let markdown = build_context_markdown_with_extras(
        request,
        ContextExtras {
            tts_configured: anakot_tts::gemini_client::is_api_key_configured(),
            preferences: preferences.as_ref(),
            learned_skills: &learned_skills,
            conversation_turns: history_turns,
        },
    );
    workspace::atomic_write(&path, &markdown)
        .map_err(|err| format!("Failed to write {}: {err}", path.display()))?;
    Ok(path)
}

/// Convenience snapshot check for tests and diagnostics.
pub fn summarize_manifest_scenes(manifest: &ProjectManifest) -> Vec<String> {
    manifest
        .clips
        .iter()
        .map(|c| format!("{} ({:.2}s)", c.name, c.timeline_start))
        .collect()
}
