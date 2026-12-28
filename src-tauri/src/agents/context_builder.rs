//! Generates `<projectRoot>/.ai-editor/CONTEXT.md` for AI agent runs.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::models::agent::{
    AgentHistoryEntry, AgentHistoryRole, AgentHistoryStatus, AgentPromptRequest, AiProviderId,
    LearnedSkillEntry, LearnedSkillKind, ProjectPreferences, VideoFormat, VoiceoverMode,
    CHAT_IMAGE_MAX_COUNT,
};
use crate::models::project::{
    channel_of_track, infer_strip_type, BlendMode, Clip, ColorViewTransform, EffectStripType,
    PropFieldType, PropValue, ProjectManifest, StripColorTag, StripFilter, StripModifier,
    StripModifierType, StripType, TemplateMeta, TextAlign, TextValign, Track, TrackKind,
    WipeTransition,
};
use crate::project::workspace;

pub const CONTEXT_DIR: &str = ".ai-editor";
pub const CONTEXT_FILE_NAME: &str = "CONTEXT.md";
pub const CONVERSATION_FILE_NAME: &str = "CONVERSATION.md";
/// Number of most-recent shared chat turns written to `.ai-editor/CONVERSATION.md`.
pub const MAX_CONVERSATION_TURNS: usize = 20;
/// Maximum characters included per turn in `.ai-editor/CONVERSATION.md`.
pub const MAX_CONVERSATION_TURN_CHARS: usize = 2000;

/// Optional workspace-derived context injected into `CONTEXT.md`.
#[derive(Debug, Clone, Copy)]
pub struct ContextExtras<'a> {
    pub tts_configured: bool,
    pub preferences: Option<&'a ProjectPreferences>,
    pub learned_skills: &'a [LearnedSkillEntry],
    pub conversation_turns: usize,
}

/// Build the full markdown context document for a prompt request.
pub fn build_context_markdown(request: &AgentPromptRequest) -> String {
    build_context_markdown_with_tts(request, crate::tts::gemini_client::is_api_key_configured())
}

/// Build the full markdown context document with an explicit boolean TTS
/// configuration flag (NEVER raw or masked API key material).
pub fn build_context_markdown_with_tts(
    request: &AgentPromptRequest,
    tts_configured: bool,
) -> String {
    build_context_markdown_with_extras(
        request,
        ContextExtras {
            tts_configured,
            preferences: None,
            learned_skills: &[],
            conversation_turns: 0,
        },
    )
}

/// Build the full markdown context document with explicit workspace extras
/// (TTS boolean status, editorial preferences, active learned skills, and
/// shared conversation turn count).
pub fn build_context_markdown_with_extras(
    request: &AgentPromptRequest,
    extras: ContextExtras<'_>,
) -> String {
    let manifest = &request.manifest;
    let mut out = String::new();

    writeln!(out, "# anakot Project Context").unwrap();
    writeln!(out).unwrap();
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
        format_number(project_duration(manifest)),
        manifest.clips.len(),
        manifest.tracks.len()
    )
    .unwrap();
    writeln!(out, "- Project Root: {}", manifest.root_dir).unwrap();
    write_scene_settings(&mut out, manifest);
    writeln!(out).unwrap();

    if let Some(prefs) = extras.preferences {
        write_editorial_preferences(&mut out, prefs);
    }

    write_tracks(&mut out, manifest);
    write_markers(&mut out, manifest);

    if request.include_playhead_context {
        writeln!(out, "## Playhead").unwrap();
        let frame = if manifest.fps > 0.0 {
            (request.playhead_time * manifest.fps).round() as i64
        } else {
            0
        };
        writeln!(
            out,
            "- Time: {}s (frame {} at {} fps)",
            format_number(request.playhead_time),
            frame,
            manifest.fps
        )
        .unwrap();
        writeln!(out).unwrap();
    }

    if let Some(selected_object) = &request.selected_object {
        write_selected_object(&mut out, manifest, selected_object);
    }

    if request.include_selected_clip_context {
        write_selected_clips(&mut out, manifest, &request.selected_clip_ids);
    }

    if let Some(images) = request.images.as_deref() {
        if !images.is_empty() {
            write_attached_images(&mut out, images);
        }
    }

    if request.include_templates_context {
        write_templates(&mut out, &manifest.templates);
    }

    write_learned_skills_section(&mut out, extras.learned_skills);
    write_conversation_pointer(&mut out, extras.conversation_turns);

    if let Some(reference) = &request.reference_video {
        writeln!(out, "## Reference Video Blueprint").unwrap();
        writeln!(out, "- File: {}", reference.file_name).unwrap();
        writeln!(out, "- Source Path: {}", reference.source_path).unwrap();
        writeln!(out, "- Duration: {}s", format_number(reference.duration)).unwrap();
        writeln!(out, "- Frame Rate: {} fps", format_number(reference.fps)).unwrap();
        writeln!(
            out,
            "- Dimensions: {}x{}",
            reference.width, reference.height
        )
        .unwrap();
        writeln!(
            out,
            "- Storyboard Frames ({}):",
            reference.frame_paths.len()
        )
        .unwrap();
        if reference.frame_paths.is_empty() {
            writeln!(out, "  - (no storyboard frames)").unwrap();
        } else {
            for frame_path in &reference.frame_paths {
                writeln!(out, "  - `{}`", frame_path).unwrap();
            }
        }
        writeln!(out, "- Analysis Checklist:").unwrap();
        for item in [
            "Shot timing & cut rhythm: map each shot's start/end and hard cuts vs dissolves",
            "Pacing & hook: describe the first 3 seconds and average shot length (B-roll every 3-5s)",
            "Layout & framing: subject placement, headroom, title-safe margins, caption/lower-third zones",
            "Palette & lighting: dominant colors, contrast, temperature, background treatment",
            "Typography & graphics: font weight/case, sizes, colors, in/out animation, accent shapes",
            "Audio: voice/music balance, ducking, SFX hits, silence, and beat alignment",
            "Rebuild plan: map each beat to editable timeline clips and pick matching templates",
        ] {
            writeln!(out, "  - [ ] {}", item).unwrap();
        }
        writeln!(out).unwrap();
    }

    write_voiceover_tts_section(&mut out, extras.tts_configured);

    write_available_capabilities(&mut out);

    out.push_str("## Editing Skill\n");
    out.push_str(
        "Before editing, read `.ai-editor/CONVERSATION.md` (shared cross-provider chat history), \
`.ai-editor/skills/cutcode-video-editor/SKILL.md`, and the relevant \
reference under `.ai-editor/skills/cutcode-video-editor/references/`:\n\
- `sequencer-and-effects.md` — channels, strip types, effects/transitions, blend modes, modifiers, markers\n\
- `footage-editing.md` — cutting, trimming, splitting, layering, audio, captions, reference matching\n\
- `long-video-rough-cut.md` — fast keyframe-only rough cut for footage >2 min (2–4 contact sheets, no OpenCV loops/OCR)\n\
- `motion-graphics.md` — Canvas2D motion module recipes and runtime contract\n\
- `keyframes.md` — transform, prop, and volume keyframes\n\
- `templates-and-export.md` — templates and exported-MP4 capabilities\n\
- `voiceover-tts.md` — zero-leak Gemini 3.8 TTS voiceover CLI, script prep, Khmer/vocal tags, timeline placement\n\
- `learned-skills.md` — consulting active learned skills and staging pending workflow/template proposals\n\
- `troubleshooting.md` — validation checklist and errors\n\n",
    );

    out.push_str("## Instructions\n");
    out.push_str(
        "Use the timeline snapshot above as the source of truth. Project state lives in `project.json`, \
motion modules live under `motion/`, and edits should keep the project runnable in anakot.\n\n\
Keep `project.json` valid camelCase JSON, preserve existing ids, and do not modify locked clips or tracks \
unless explicitly asked. `motion/*.ts` modules must export a named `render(ctx, state)` function, stay \
self-contained (no imports), and be deterministic (no random or clock calls). Times are seconds; keyframe \
`time` and motion `state.time` are clip-local. Make edits directly on disk (atomic write for `project.json`) \
and report what changed.\n\n\
Export facts: the extended sequencer pipeline renders channels, strip types (`movie`/`image`/`color`/`text`/\
`adjustment`/`effect`/`motion`/`meta`), blend modes, all 8 modifiers (approximate visual filters plus audio \
`sound_eq`), static transforms/crop/flip, `reverseFrames`, `holdStart`/`holdEnd`, `strobe`, \
`colorWidth`/`colorHeight`, `multiplyAlpha`, recursive meta flattening, and approximate `colorManagement` \
curves; exported audio also applies `volume`/`fadeIn`/`fadeOut`, `pan`, `soundOffset`, holds, \
`reverseFrames`, `sound_eq`, and `speed` `atempo` (with master limiting). Preview audio is basic sync and ignores extended audio \
fields/`sound_eq`; animated non-motion keyframes (transform/opacity/volume) are preview-only (`motion` \
keyframes export via the PNG overlay pass). `previewRange` restricts preview transport playback only \
(export renders the full timeline), `showWaveform` toggles timeline waveform display only, and proxy/cache \
controls are local UI state only; none alters export.\n",
    );

    out
}

/// Render the shared cross-provider conversation history into markdown for
/// `<project_root>/.ai-editor/CONVERSATION.md`, scrubbing configured secrets
/// and `AIzaSy...` tokens.
pub fn build_conversation_markdown(history: &[AgentHistoryEntry]) -> String {
    let secrets = crate::tts::gemini_client::all_configured_secrets();
    build_conversation_markdown_with_secrets(history, &secrets)
}

/// Pure helper allowing unit tests to verify secret scrubbing with explicit
/// secret values.
pub fn build_conversation_markdown_with_secrets(
    history: &[AgentHistoryEntry],
    secrets: &[String],
) -> String {
    let scrub = |text: &str| workspace::scrub_sensitive_text_with(text, secrets);
    let mut out = String::new();
    writeln!(out, "# anakot Shared Conversation History").unwrap();
    writeln!(out).unwrap();
    writeln!(
        out,
        "This transcript is shared across all AI providers/agents (Claude, Codex, Antigravity, OpenCode) \
in this project. Continue the prior plan, style, and editorial decisions unless the user redirects."
    )
    .unwrap();
    writeln!(out).unwrap();

    if history.is_empty() {
        writeln!(out, "- (no previous turns in this project yet)").unwrap();
        return out;
    }

    let start_idx = history.len().saturating_sub(MAX_CONVERSATION_TURNS);
    let recent = &history[start_idx..];
    if start_idx > 0 {
        writeln!(
            out,
            "_Showing the most recent {} of {} saved turns._",
            recent.len(),
            history.len()
        )
        .unwrap();
        writeln!(out).unwrap();
    }

    for (offset, entry) in recent.iter().enumerate() {
        let turn_no = start_idx + offset + 1;
        let role = match entry.role {
            AgentHistoryRole::User => "User",
            AgentHistoryRole::Assistant => "Assistant",
            AgentHistoryRole::System => "System",
        };
        let mut meta_parts: Vec<String> = Vec::new();
        if !entry.timestamp.trim().is_empty() {
            meta_parts.push(entry.timestamp.trim().to_string());
        }
        if let Some(provider) = entry.provider_id {
            let prov_label = provider_label(provider);
            if let Some(model) = entry.model.as_deref().filter(|m| !m.trim().is_empty()) {
                meta_parts.push(format!("{prov_label} / {}", scrub(model.trim())));
            } else {
                meta_parts.push(prov_label.to_string());
            }
        }
        if let Some(status) = entry.status {
            let status_str = match status {
                AgentHistoryStatus::Completed => "completed",
                AgentHistoryStatus::Error => "error",
                AgentHistoryStatus::Stopped => "stopped",
            };
            meta_parts.push(format!("status: {status_str}"));
        }
        if meta_parts.is_empty() {
            writeln!(out, "## Turn {turn_no} — {role}").unwrap();
        } else {
            writeln!(out, "## Turn {turn_no} — {role} ({})", meta_parts.join(" | ")).unwrap();
        }
        if let Some(sel) = &entry.selected_object {
            writeln!(
                out,
                "- Selected Object: \"{}\" (`{}`, {})",
                scrub(&sel.name),
                sel.clip_id,
                strip_type_label(sel.strip_type)
            )
            .unwrap();
        }
        if let Some(images) = entry.images.as_deref().filter(|imgs| !imgs.is_empty()) {
            let refs: Vec<String> = images
                .iter()
                .filter(|img| is_safe_relative_ref(&img.relative_path))
                .take(CHAT_IMAGE_MAX_COUNT)
                .map(|img| format!("`{}` ({})", img.relative_path, scrub(&img.file_name)))
                .collect();
            if !refs.is_empty() {
                writeln!(out, "- Attached Images: {}", refs.join(", ")).unwrap();
            }
        }
        if let Some(ref_name) = entry
            .reference_video_name
            .as_deref()
            .filter(|name| !name.trim().is_empty())
        {
            writeln!(out, "- Reference Video: {}", scrub(ref_name.trim())).unwrap();
        }

        let body = cap_turn_body(&scrub(&entry.content), MAX_CONVERSATION_TURN_CHARS);
        if !body.is_empty() {
            writeln!(out).unwrap();
            writeln!(out, "{body}").unwrap();
        }
        if let Some(err) = entry.error.as_deref().filter(|e| !e.trim().is_empty()) {
            writeln!(out).unwrap();
            writeln!(out, "- Error: {}", cap_turn_body(&scrub(err), 500)).unwrap();
        }
        writeln!(out).unwrap();
    }

    out
}

/// Write `.ai-editor/CONVERSATION.md` atomically inside `project_root`.
pub fn write_conversation_file(
    project_root: &Path,
    history: &[AgentHistoryEntry],
) -> Result<PathBuf, String> {
    let path = workspace::resolve_ai_editor_path(project_root, CONVERSATION_FILE_NAME)
        .map_err(|err| format!("Failed to resolve {}: {err}", CONVERSATION_FILE_NAME))?;
    let markdown = build_conversation_markdown(history);
    workspace::atomic_write(&path, &markdown)
        .map_err(|err| format!("Failed to write {}: {err}", path.display()))?;
    Ok(path)
}

/// Write `CONTEXT.md` to `<project_root>/.ai-editor/CONTEXT.md`, creating directories as needed.
pub fn write_context_file(
    project_root: &Path,
    request: &AgentPromptRequest,
) -> Result<PathBuf, String> {
    let path = workspace::resolve_ai_editor_path(project_root, CONTEXT_FILE_NAME)
        .map_err(|err| format!("Failed to resolve {}: {err}", CONTEXT_FILE_NAME))?;
    let preferences = workspace::read_project_preferences(project_root).ok();
    let learned_skills = workspace::read_active_learned_skills(project_root).unwrap_or_default();
    let history_turns = workspace::read_agent_history(project_root)
        .map(|items| items.len())
        .unwrap_or(0);
    let markdown = build_context_markdown_with_extras(
        request,
        ContextExtras {
            tts_configured: crate::tts::gemini_client::is_api_key_configured(),
            preferences: preferences.as_ref(),
            learned_skills: &learned_skills,
            conversation_turns: history_turns,
        },
    );
    workspace::atomic_write(&path, &markdown)
        .map_err(|err| format!("Failed to write {}: {err}", path.display()))?;
    Ok(path)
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

fn write_editorial_preferences(out: &mut String, prefs: &ProjectPreferences) {
    writeln!(out, "## Editorial Preferences").unwrap();
    let format_desc = match prefs.video_format {
        Some(VideoFormat::Landscape16x9) => "16:9 (1920x1080 landscape)",
        Some(VideoFormat::Portrait9x16) => "9:16 (1080x1920 vertical)",
        None => "not set",
    };
    let voice_desc = match prefs.voiceover_mode {
        Some(VoiceoverMode::Tts) => {
            "tts — generated AI narration via zero-leak `\"$ANAKOT_CLI_BIN\" --tts-cli`"
        }
        Some(VoiceoverMode::User) => {
            "user — user-recorded voiceover (do NOT generate AI TTS; leave narration to the user's audio)"
        }
        None => "not set",
    };
    writeln!(out, "- Video Format: {format_desc}").unwrap();
    writeln!(out, "- Voiceover Mode: {voice_desc}").unwrap();
    writeln!(
        out,
        "- Onboarding Completed: {}",
        if prefs.onboarding_completed { "yes" } else { "no" }
    )
    .unwrap();
    if !prefs.onboarding_completed || prefs.video_format.is_none() || prefs.voiceover_mode.is_none() {
        writeln!(
            out,
            "- First-Time Onboarding Rule: Preferences are incomplete. On first footage drop or first editing prompt in this project, ask the user for video format (`16:9` vs `9:16`) and voiceover choice (generated AI TTS vs user-recorded voiceover) using a `cutcode-question` block unless already specified."
        )
        .unwrap();
    } else {
        writeln!(
            out,
            "- Compliance: Follow this format for canvas sizing, pacing, safe margins, and template `aspectRatios`, and obey the voiceover mode strictly."
        )
        .unwrap();
    }
    writeln!(out).unwrap();
}

fn write_selected_object(
    out: &mut String,
    manifest: &ProjectManifest,
    selected: &crate::models::agent::SelectedObjectRef,
) {
    writeln!(out, "## Selected Object").unwrap();
    let Some(clip) = manifest.clips.iter().find(|c| c.id == selected.clip_id) else {
        writeln!(
            out,
            "- Note: Selected object `{}` (\"{}\") was not found in the current manifest; verify the target clip before editing.",
            selected.clip_id, selected.name
        )
        .unwrap();
        writeln!(out).unwrap();
        return;
    };

    let strip_type = effective_strip_type(clip);
    writeln!(out, "- ID: `{}`", clip.id).unwrap();
    writeln!(out, "- Name: {}", clip.name).unwrap();
    writeln!(out, "- Strip Type: {}", strip_type_label(strip_type)).unwrap();
    if let Some(track) = manifest.tracks.iter().find(|t| t.id == clip.track_id) {
        let channel = channel_of_track(track, &manifest.tracks);
        writeln!(
            out,
            "- Track: {} (`{}`, Channel {})",
            track.name, track.id, channel
        )
        .unwrap();
    } else {
        writeln!(out, "- Track: `{}`", clip.track_id).unwrap();
    }
    writeln!(
        out,
        "- Time Window: {}s – {}s (duration {}s)",
        format_number(clip.timeline_start),
        format_number(clip.timeline_start + clip.duration),
        format_number(clip.duration)
    )
    .unwrap();
    writeln!(
        out,
        "- Transform: x={}, y={}, scale={}, rotation={}, opacity={}",
        format_number(clip.transform.x),
        format_number(clip.transform.y),
        format_number(clip.transform.scale),
        format_number(clip.transform.rotation),
        format_number(clip.transform.opacity)
    )
    .unwrap();
    if let Some(module) = clip.motion_module.as_deref().filter(|m| !m.trim().is_empty()) {
        writeln!(out, "- Motion Module: `{module}`").unwrap();
    }
    if let Some(source) = clip.source_path.as_deref().filter(|s| !s.trim().is_empty()) {
        writeln!(out, "- Source Path: `{source}`").unwrap();
    }
    writeln!(
        out,
        "- Reference Rule: Vague references in the user's request (\"this\", \"it\", \"this object\", \"that text\") target clip `{}`.",
        clip.id
    )
    .unwrap();
    writeln!(out).unwrap();
}

fn write_attached_images(
    out: &mut String,
    images: &[crate::models::agent::ChatImageAttachment],
) {
    let valid: Vec<_> = images
        .iter()
        .filter(|img| is_safe_relative_ref(&img.relative_path))
        .take(CHAT_IMAGE_MAX_COUNT)
        .collect();
    if valid.is_empty() {
        return;
    }
    writeln!(out, "## Attached Images").unwrap();
    writeln!(
        out,
        "The user attached reference image(s) to this prompt. Inspect the actual image files using your file/image reading tools; never guess their contents from filenames."
    )
    .unwrap();
    for img in valid {
        writeln!(
            out,
            "- **{}** — `{}` ({}, {} bytes)",
            img.file_name, img.relative_path, img.mime_type, img.size_bytes
        )
        .unwrap();
    }
    writeln!(out).unwrap();
}

fn write_learned_skills_section(out: &mut String, learned_skills: &[LearnedSkillEntry]) {
    writeln!(out, "## Learned Skills & Templates").unwrap();
    if learned_skills.is_empty() {
        writeln!(
            out,
            "- (no active learned skills yet; index: `.ai-editor/skills/learned/INDEX.md`)"
        )
        .unwrap();
    } else {
        writeln!(
            out,
            "Consult these active user-approved workflows and templates (index: `.ai-editor/skills/learned/INDEX.md`) before inventing new ones:"
        )
        .unwrap();
        for entry in learned_skills {
            write!(
                out,
                "- `{}` — **{}** ({})",
                entry.slug,
                entry.title,
                learned_kind_label(entry.kind)
            )
            .unwrap();
            if let Some(category) = entry.category.as_deref().filter(|c| !c.trim().is_empty()) {
                write!(out, " [{category}]").unwrap();
            }
            writeln!(out, ": {}", entry.summary).unwrap();
            writeln!(out, "  - Skill Doc: `{}`", entry.skill_path).unwrap();
            if let Some(ratios) = entry.aspect_ratios.as_ref().filter(|r| !r.is_empty()) {
                writeln!(out, "  - Aspect Ratios: {}", ratios.join(", ")).unwrap();
            }
            if let Some(tags) = entry.tags.as_ref().filter(|t| !t.is_empty()) {
                writeln!(out, "  - Tags: {}", tags.join(", ")).unwrap();
            }
            if let Some(meta_path) = entry.template_meta_path.as_deref() {
                writeln!(out, "  - Template Metadata: `{meta_path}`").unwrap();
            }
            if let Some(module_path) = entry.motion_module_path.as_deref() {
                writeln!(out, "  - Motion Module: `{module_path}`").unwrap();
            }
        }
    }
    writeln!(
        out,
        "- Proposal Rule: Stage reusable workflows/templates ONLY under `.ai-editor/skills/learned/pending/<runId>-<slug>.json` (using `$ANAKOT_RUN_ID`). Never overwrite active learned files; pending items are not active until accepted by the user. See `references/learned-skills.md`."
    )
    .unwrap();
    writeln!(out).unwrap();
}

fn write_conversation_pointer(out: &mut String, conversation_turns: usize) {
    writeln!(out, "## Shared Conversation").unwrap();
    writeln!(
        out,
        "- Transcript: `.ai-editor/CONVERSATION.md` ({conversation_turns} saved turn{})",
        if conversation_turns == 1 { "" } else { "s" }
    )
    .unwrap();
    writeln!(
        out,
        "- Cross-Provider Continuity: Conversation history can span Claude, Codex, Antigravity, and OpenCode. Read `.ai-editor/CONVERSATION.md` and continue prior decisions unless the user redirects."
    )
    .unwrap();
    writeln!(out).unwrap();
}

fn project_duration(manifest: &ProjectManifest) -> f64 {
    manifest
        .clips
        .iter()
        .map(|clip| clip.timeline_start + clip.duration)
        .fold(0.0_f64, f64::max)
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
        formatted = "0".to_string();
    }
    formatted
}

fn write_scene_settings(out: &mut String, manifest: &ProjectManifest) {
    if let Some(range) = &manifest.preview_range {
        writeln!(
            out,
            "- Preview Range: enabled={}, start={} frame, end={} frame",
            range.enabled,
            format_number(range.start),
            format_number(range.end)
        )
        .unwrap();
    }
    if let Some(cm) = &manifest.color_management {
        writeln!(
            out,
            "- Color Management: viewTransform={}, exposure={}, gamma={}",
            color_view_transform_label(cm.view_transform),
            format_number(cm.exposure),
            format_number(cm.gamma)
        )
        .unwrap();
    }
}

fn color_view_transform_label(view_transform: ColorViewTransform) -> &'static str {
    match view_transform {
        ColorViewTransform::Standard => "standard",
        ColorViewTransform::Agx => "agx",
        ColorViewTransform::Filmic => "filmic",
    }
}

fn track_kind_label(kind: TrackKind) -> &'static str {
    match kind {
        TrackKind::MotionGfx => "motion_gfx",
        TrackKind::BCut => "b_cut",
        TrackKind::ACut => "a_cut",
        TrackKind::Voice => "voice",
        TrackKind::Channel => "Channel",
    }
}

fn strip_type_label(strip_type: StripType) -> &'static str {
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

fn effect_type_label(effect_type: EffectStripType) -> &'static str {
    match effect_type {
        EffectStripType::Crossfade => "crossfade",
        EffectStripType::GammaCross => "gamma_cross",
        EffectStripType::Wipe => "wipe",
        EffectStripType::Add => "add",
        EffectStripType::Subtract => "subtract",
        EffectStripType::Multiply => "multiply",
        EffectStripType::AlphaOver => "alpha_over",
        EffectStripType::AlphaUnder => "alpha_under",
        EffectStripType::ColorMix => "color_mix",
        EffectStripType::Glow => "glow",
        EffectStripType::GaussianBlur => "gaussian_blur",
        EffectStripType::Speed => "speed",
    }
}

fn blend_mode_label(mode: BlendMode) -> &'static str {
    match mode {
        BlendMode::Normal => "normal",
        BlendMode::AlphaOver => "alpha_over",
        BlendMode::Add => "add",
        BlendMode::Multiply => "multiply",
        BlendMode::Screen => "screen",
        BlendMode::Overlay => "overlay",
        BlendMode::Darken => "darken",
        BlendMode::Lighten => "lighten",
        BlendMode::SoftLight => "soft_light",
        BlendMode::HardLight => "hard_light",
        BlendMode::Difference => "difference",
        BlendMode::Exclusion => "exclusion",
        BlendMode::ColorDodge => "color_dodge",
        BlendMode::ColorBurn => "color_burn",
    }
}

fn modifier_type_label(modifier_type: StripModifierType) -> &'static str {
    match modifier_type {
        StripModifierType::BrightnessContrast => "brightness_contrast",
        StripModifierType::Blur => "blur",
        StripModifierType::ColorBalance => "color_balance",
        StripModifierType::Curves => "curves",
        StripModifierType::HueCorrect => "hue_correct",
        StripModifierType::WhiteBalance => "white_balance",
        StripModifierType::ToneMap => "tone_map",
        StripModifierType::SoundEq => "sound_eq",
    }
}

fn filter_label(filter: StripFilter) -> &'static str {
    match filter {
        StripFilter::Nearest => "nearest",
        StripFilter::Bilinear => "bilinear",
        StripFilter::Bicubic => "bicubic",
    }
}

fn color_tag_label(tag: StripColorTag) -> &'static str {
    match tag {
        StripColorTag::None => "none",
        StripColorTag::Red => "red",
        StripColorTag::Orange => "orange",
        StripColorTag::Yellow => "yellow",
        StripColorTag::Green => "green",
        StripColorTag::Teal => "teal",
        StripColorTag::Blue => "blue",
        StripColorTag::Indigo => "indigo",
        StripColorTag::Purple => "purple",
        StripColorTag::Pink => "pink",
    }
}

fn wipe_transition_label(transition: WipeTransition) -> &'static str {
    match transition {
        WipeTransition::Single => "single",
        WipeTransition::Double => "double",
        WipeTransition::Iris => "iris",
        WipeTransition::Clock => "clock",
    }
}

fn text_align_label(align: TextAlign) -> &'static str {
    match align {
        TextAlign::Left => "left",
        TextAlign::Center => "center",
        TextAlign::Right => "right",
    }
}

fn text_valign_label(valign: TextValign) -> &'static str {
    match valign {
        TextValign::Top => "top",
        TextValign::Middle => "middle",
        TextValign::Bottom => "bottom",
    }
}

fn effective_strip_type(clip: &Clip) -> StripType {
    clip.strip_type.unwrap_or_else(|| infer_strip_type(clip))
}

fn truncate_text(raw: &str, max_chars: usize) -> String {
    let normalized = raw
        .replace("\r\n", " ")
        .replace(['\n', '\r'], " ");
    let trimmed = normalized.trim();
    let count = trimmed.chars().count();
    if count <= max_chars {
        trimmed.to_string()
    } else {
        let prefix: String = trimmed.chars().take(max_chars).collect();
        format!("{prefix}...")
    }
}

fn write_tracks(out: &mut String, manifest: &ProjectManifest) {
    writeln!(out, "### Tracks").unwrap();
    if manifest.tracks.is_empty() {
        writeln!(out, "- (no tracks)").unwrap();
        writeln!(out).unwrap();
        return;
    }

    let mut tracks: Vec<(&Track, i32)> = manifest
        .tracks
        .iter()
        .map(|track| (track, channel_of_track(track, &manifest.tracks)))
        .collect();
    tracks.sort_by(|(a, ch_a), (b, ch_b)| {
        ch_b.cmp(ch_a)
            .then_with(|| a.order.cmp(&b.order))
            .then_with(|| a.id.cmp(&b.id))
    });

    for (track, channel) in tracks {
        let flags = track_flags(track);
        if flags.is_empty() {
            writeln!(
                out,
                "- **Channel {} — {}** (`{}`, kind: {})",
                channel,
                track.name,
                track.id,
                track_kind_label(track.kind)
            )
            .unwrap();
        } else {
            writeln!(
                out,
                "- **Channel {} — {}** (`{}`, kind: {}, {})",
                channel,
                track.name,
                track.id,
                track_kind_label(track.kind),
                flags
            )
            .unwrap();
        }

        let mut clips: Vec<&Clip> = manifest
            .clips
            .iter()
            .filter(|clip| clip.track_id == track.id)
            .collect();
        clips.sort_by(|a, b| a.timeline_start.total_cmp(&b.timeline_start));
        if clips.is_empty() {
            writeln!(out, "  - (no clips)").unwrap();
        } else {
            for clip in clips {
                write_clip_summary(out, clip);
            }
        }
    }

    let orphan_clips: Vec<&Clip> = manifest
        .clips
        .iter()
        .filter(|clip| !manifest.tracks.iter().any(|track| track.id == clip.track_id))
        .collect();
    if !orphan_clips.is_empty() {
        writeln!(out, "- **Unassigned Clips**").unwrap();
        for clip in orphan_clips {
            write_clip_summary(out, clip);
        }
    }
    writeln!(out).unwrap();
}

fn write_markers(out: &mut String, manifest: &ProjectManifest) {
    writeln!(out, "## Markers").unwrap();
    let Some(markers) = manifest.markers.as_deref() else {
        writeln!(out, "- (none)").unwrap();
        writeln!(out).unwrap();
        return;
    };
    if markers.is_empty() {
        writeln!(out, "- (none)").unwrap();
        writeln!(out).unwrap();
        return;
    }

    let mut sorted: Vec<_> = markers.iter().collect();
    sorted.sort_by(|a, b| a.time.total_cmp(&b.time).then_with(|| a.id.cmp(&b.id)));
    for marker in sorted {
        if let Some(color) = marker.color.as_deref().filter(|c| !c.trim().is_empty()) {
            writeln!(
                out,
                "- {}s — {} (`{}`, {})",
                format_number(marker.time),
                marker.name,
                marker.id,
                color
            )
            .unwrap();
        } else {
            writeln!(
                out,
                "- {}s — {} (`{}`)",
                format_number(marker.time),
                marker.name,
                marker.id
            )
            .unwrap();
        }
    }
    writeln!(out).unwrap();
}

fn write_voiceover_tts_section(out: &mut String, tts_configured: bool) {
    writeln!(out, "## Voiceover / Gemini TTS").unwrap();
    writeln!(
        out,
        "- Configured: {}",
        if tts_configured { "yes" } else { "no" }
    )
    .unwrap();
    writeln!(
        out,
        "- Security: NEVER read `~/.config/anakot/secrets.json`, inspect `GEMINI_API_KEY`, or pass `--api-key`. Keys stay isolated inside the desktop binary."
    )
    .unwrap();
    writeln!(
        out,
        "- Status check: `\"$ANAKOT_CLI_BIN\" --tts-cli --status`"
    )
    .unwrap();
    writeln!(
        out,
        "- Short narration: `\"$ANAKOT_CLI_BIN\" --tts-cli --project-root . --voice Charon --model gemini-3.8-flash-lite-tts --text \"Your spoken narration here.\"`"
    )
    .unwrap();
    writeln!(
        out,
        "- Long / multi-line / Khmer narration (UTF-8 file): `\"$ANAKOT_CLI_BIN\" --tts-cli --project-root . --voice Charon --model gemini-3.8-flash-lite-tts --style \"warm, clear narrator\" --text-file .ai-editor/vo-script.txt`"
    )
    .unwrap();
    writeln!(
        out,
        "- Voices: `Kore` (default), `Puck`, `Charon`, `Fenrir`, `Aoede`, `Leda`, `Orus`, `Zephyr` | Models: `gemini-3.8-flash-lite-tts` (default), `gemini-3.8-flash-tts`"
    )
    .unwrap();
    writeln!(
        out,
        "- Output JSON: `{{\"ok\":true,\"audioPath\":...,\"relativePath\":\".cache/tts/<hash>.wav\",\"durationSec\":...,\"waveformPeaks\":[...],\"cached\":...,\"chunksCount\":...,\"model\":...,\"voice\":...}}`"
    )
    .unwrap();
    writeln!(
        out,
        "- Placement: add a `sound` strip (`kind: \"voice\"`, `stripType: \"sound\"`, `sourcePath: relativePath`, `duration: durationSec`, `waveformPeaks`, subtle `fadeIn`/`fadeOut`) on an unlocked `voice` track. See `.ai-editor/skills/cutcode-video-editor/references/voiceover-tts.md`."
    )
    .unwrap();
    if !tts_configured {
        writeln!(
            out,
            "- Note: Gemini TTS is not configured yet. If the user asks for voiceover generation, guide them to open Voice → Speech settings and save their Gemini API key, then retry."
        )
        .unwrap();
    }
    writeln!(out).unwrap();
}

fn write_available_capabilities(out: &mut String) {
    writeln!(out, "## Available strip capabilities").unwrap();
    writeln!(
        out,
        "- Strip types: `movie`, `image`, `sound`, `text`, `color`, `adjustment`, `effect`, `motion`, `meta`"
    )
    .unwrap();
    writeln!(
        out,
        "- Effect types: `crossfade`, `gamma_cross`, `wipe` (`single`|`double`|`iris`|`clock`), `add`, `subtract`, `multiply`, `alpha_over`, `alpha_under`, `color_mix`, `glow`, `gaussian_blur`, `speed`"
    )
    .unwrap();
    writeln!(
        out,
        "- Blend modes: `normal`, `alpha_over`, `add`, `multiply`, `screen`, `overlay`, `darken`, `lighten`, `soft_light`, `hard_light`, `difference`, `exclusion`, `color_dodge`, `color_burn`"
    )
    .unwrap();
    writeln!(
        out,
        "- Modifiers (8): `brightness_contrast` (brightness -1..1, contrast -100..100), `blur` (0..100 px), `color_balance` (lift/gamma/gain RGB), `curves` (lift/gamma/gain RGB), `hue_correct` (hueShift, satShift, valShift), `white_balance` (whiteColor hex), `tone_map` (toneKey), `sound_eq` (eqBands[]); optional `name`, `maskInfluence` 0..1. Preview applies the 7 visual modifiers approximately and ignores `sound_eq`; export applies all 8 approximately (`sound_eq` peaking bands on exported audio)."
    )
    .unwrap();
    writeln!(
        out,
        "- Extended clip fields: `metaClips` (nested strips for `meta`, flattened in preview/export), `connectedGroupId` (editor grouping; no render effect), `reverseFrames` (visual preview/export and exported audio), `pan` (-2..2, exported audio only), `showWaveform` (timeline waveform visibility; hidden when false or global Show Waveforms overlay is off; no render/export effect), `soundOffset` (exported audio only), `holdStart`/`holdEnd` (>= 0, visual preview/export and exported audio), `colorWidth`/`colorHeight` (>= 1, centered color raster), `multiplyAlpha` (alpha scaling with `multiply`), `strobe` (>= 1, visual preview/export)"
    )
    .unwrap();
    writeln!(
        out,
        "- Filters: `nearest`, `bilinear`, `bicubic` | Color tags: `none`, `red`, `orange`, `yellow`, `green`, `teal`, `blue`, `indigo`, `purple`, `pink`"
    )
    .unwrap();
    writeln!(
        out,
        "- Scene settings: `previewRange` (`enabled`/`start`/`end`, frame numbers mapped to seconds via `frame / fps`; restricts preview transport playback and loops/pauses within the range, Start/End seek to range edges, export still renders the full timeline), `colorManagement` (`viewTransform`: standard|agx|filmic, `exposure` -10..10, `gamma` 0.1..5; approximate final-composite curves in preview/export). Proxy/cache controls are local UI state only."
    )
    .unwrap();
    writeln!(out).unwrap();
}

fn track_flags(track: &Track) -> String {
    let mut flags = Vec::new();
    if track.muted {
        flags.push("muted");
    }
    if track.hidden {
        flags.push("hidden");
    }
    if track.locked {
        flags.push("locked");
    }
    flags.join(", ")
}

fn write_clip_summary(out: &mut String, clip: &Clip) {
    let end = clip.timeline_start + clip.duration;
    let strip_type = effective_strip_type(clip);
    let type_tag = match (&clip.effect, strip_type) {
        (Some(effect), StripType::Effect) => format!(
            "effect/{}",
            effect_type_label(effect.effect_type)
        ),
        _ => strip_type_label(strip_type).to_string(),
    };
    let mut line = format!(
        "  - Clip `{}` \"{}\" ({}): start {}s, duration {}s, end {}s",
        clip.id,
        clip.name,
        type_tag,
        format_number(clip.timeline_start),
        format_number(clip.duration),
        format_number(end),
    );
    if let Some(module) = &clip.motion_module {
        write!(line, ", module: {}", module).unwrap();
    }
    if let Some(source) = &clip.source_path {
        write!(line, ", source: {}", source).unwrap();
    }
    if let Some(blend) = clip.blend_mode {
        if blend != BlendMode::Normal {
            write!(line, ", blend: {}", blend_mode_label(blend)).unwrap();
        }
    }
    if (clip.transform.opacity - 1.0).abs() > 1e-6 {
        write!(line, ", opacity: {}", format_number(clip.transform.opacity)).unwrap();
    }
    if clip.transform.x != 0.0 || clip.transform.y != 0.0 {
        write!(
            line,
            ", transform: ({}, {})",
            format_number(clip.transform.x),
            format_number(clip.transform.y)
        )
        .unwrap();
    }
    if let Some(effect) = &clip.effect {
        let mut inputs = Vec::new();
        if let Some(in1) = effect.input1.as_deref().filter(|v| !v.trim().is_empty()) {
            inputs.push(format!("input1={in1}"));
        }
        if let Some(in2) = effect.input2.as_deref().filter(|v| !v.trim().is_empty()) {
            inputs.push(format!("input2={in2}"));
        }
        if !inputs.is_empty() {
            write!(
                line,
                ", effect: {} ({})",
                effect_type_label(effect.effect_type),
                inputs.join(", ")
            )
            .unwrap();
        } else if strip_type != StripType::Effect {
            write!(line, ", effect: {}", effect_type_label(effect.effect_type)).unwrap();
        }
    }
    if let Some(text) = &clip.text {
        write!(line, ", text: \"{}\"", truncate_text(&text.text, 40)).unwrap();
    }
    if let Some(modifiers) = &clip.modifiers {
        if !modifiers.is_empty() {
            let names: Vec<String> = modifiers
                .iter()
                .map(|m| {
                    let name = modifier_type_label(m.modifier_type);
                    if m.enabled {
                        name.to_string()
                    } else {
                        format!("{name}(off)")
                    }
                })
                .collect();
            write!(line, ", modifiers: [{}]", names.join(", ")).unwrap();
        }
    }
    if clip.reverse_frames == Some(true) {
        line.push_str(", reverseFrames");
    }
    if let Some(pan) = clip.pan {
        write!(line, ", pan: {}", format_number(pan)).unwrap();
    }
    if let Some(show_waveform) = clip.show_waveform {
        write!(line, ", showWaveform: {show_waveform}").unwrap();
    }
    if let Some(sound_offset) = clip.sound_offset {
        write!(line, ", soundOffset: {}s", format_number(sound_offset)).unwrap();
    }
    if let Some(hold_start) = clip.hold_start {
        write!(line, ", holdStart: {}s", format_number(hold_start)).unwrap();
    }
    if let Some(hold_end) = clip.hold_end {
        write!(line, ", holdEnd: {}s", format_number(hold_end)).unwrap();
    }
    if let Some(color_width) = clip.color_width {
        write!(line, ", colorWidth: {}", format_number(color_width)).unwrap();
    }
    if let Some(color_height) = clip.color_height {
        write!(line, ", colorHeight: {}", format_number(color_height)).unwrap();
    }
    if let Some(multiply_alpha) = clip.multiply_alpha {
        write!(line, ", multiplyAlpha: {multiply_alpha}").unwrap();
    }
    if let Some(strobe) = clip.strobe {
        write!(line, ", strobe: {}", format_number(strobe)).unwrap();
    }
    if let Some(group_id) = clip
        .connected_group_id
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        write!(line, ", connectedGroup: {group_id}").unwrap();
    }
    if let Some(meta_clips) = &clip.meta_clips {
        write!(line, ", metaClips: {}", meta_clips.len()).unwrap();
    }
    if clip.locked == Some(true) {
        line.push_str(", locked");
    }
    if clip.muted == Some(true) {
        line.push_str(", muted");
    }
    writeln!(out, "{line}").unwrap();
}

fn resolve_effect_input_labels(
    manifest: &ProjectManifest,
    effect_clip: &Clip,
) -> (Option<String>, Option<String>) {
    let Some(effect) = effect_clip.effect.as_ref() else {
        return (None, None);
    };
    let required_two = !matches!(
        effect.effect_type,
        EffectStripType::Glow | EffectStripType::GaussianBlur | EffectStripType::Speed
    );
    let effect_channel = manifest
        .tracks
        .iter()
        .find(|t| t.id == effect_clip.track_id)
        .map(|t| channel_of_track(t, &manifest.tracks))
        .unwrap_or(1);

    let format_clip_ref = |id: &str, auto: bool| -> String {
        let suffix = if auto { " (auto)" } else { "" };
        match manifest.clips.iter().find(|c| c.id == id) {
            Some(found) => format!("`{}` \"{}\"{suffix}", found.id, found.name),
            None => format!("`{id}` (not found)"),
        }
    };

    let explicit1 = effect
        .input1
        .as_deref()
        .filter(|value| !value.trim().is_empty());
    let explicit2 = if required_two {
        effect
            .input2
            .as_deref()
            .filter(|value| !value.trim().is_empty())
    } else {
        None
    };

    let mut label1 = explicit1.map(|id| format_clip_ref(id, false));
    let mut label2 = explicit2.map(|id| format_clip_ref(id, false));

    if label1.is_none() || (required_two && label2.is_none()) {
        let effect_start = effect_clip.timeline_start;
        let effect_end = effect_start + effect_clip.duration;
        let mut candidates: Vec<(&Clip, i32)> = manifest
            .clips
            .iter()
            .filter_map(|candidate| {
                if candidate.id == effect_clip.id {
                    return None;
                }
                let track = manifest.tracks.iter().find(|t| t.id == candidate.track_id)?;
                if track.hidden {
                    return None;
                }
                let ch = channel_of_track(track, &manifest.tracks);
                if ch >= effect_channel {
                    return None;
                }
                if effective_strip_type(candidate) == StripType::Sound {
                    return None;
                }
                let c_start = candidate.timeline_start;
                let c_end = c_start + candidate.duration;
                if c_start < effect_end && c_end > effect_start {
                    Some((candidate, ch))
                } else {
                    None
                }
            })
            .collect();
        candidates.sort_by(|(a, ch_a), (b, ch_b)| {
            ch_b.cmp(ch_a)
                .then_with(|| a.timeline_start.total_cmp(&b.timeline_start))
                .then_with(|| a.id.cmp(&b.id))
        });

        let mut used: Vec<&str> = Vec::new();
        if let Some(id) = explicit1 {
            used.push(id);
        }
        if let Some(id) = explicit2 {
            used.push(id);
        }
        let mut pick_next = || -> Option<String> {
            for (clip, _) in &candidates {
                if !used.contains(&clip.id.as_str()) {
                    used.push(clip.id.as_str());
                    return Some(format_clip_ref(&clip.id, true));
                }
            }
            None
        };
        if label1.is_none() {
            label1 = pick_next();
        }
        if required_two && label2.is_none() {
            label2 = pick_next();
        }
    }

    (label1, label2)
}

fn format_rgb_tuple(tuple: [f64; 3]) -> String {
    format!(
        "[{}, {}, {}]",
        format_number(tuple[0]),
        format_number(tuple[1]),
        format_number(tuple[2])
    )
}

fn modifier_detail_strings(modifier: &StripModifier) -> Vec<String> {
    let mut details = vec![format!("enabled={}", modifier.enabled)];
    if let Some(name) = modifier.name.as_deref().filter(|value| !value.trim().is_empty()) {
        details.push(format!("name=\"{}\"", name.replace('"', "\\\"")));
    }
    if let Some(influence) = modifier.mask_influence {
        details.push(format!("maskInfluence={}", format_number(influence)));
    }
    if let Some(brightness) = modifier.brightness {
        details.push(format!("brightness={}", format_number(brightness)));
    }
    if let Some(contrast) = modifier.contrast {
        details.push(format!("contrast={}", format_number(contrast)));
    }
    if let Some(blur) = modifier.blur {
        details.push(format!("blur={}", format_number(blur)));
    }
    if let Some(lift) = modifier.lift {
        details.push(format!("lift={}", format_rgb_tuple(lift)));
    }
    if let Some(gamma) = modifier.gamma {
        details.push(format!("gamma={}", format_rgb_tuple(gamma)));
    }
    if let Some(gain) = modifier.gain {
        details.push(format!("gain={}", format_rgb_tuple(gain)));
    }
    if let Some(hue_shift) = modifier.hue_shift {
        details.push(format!("hueShift={}", format_number(hue_shift)));
    }
    if let Some(sat_shift) = modifier.sat_shift {
        details.push(format!("satShift={}", format_number(sat_shift)));
    }
    if let Some(val_shift) = modifier.val_shift {
        details.push(format!("valShift={}", format_number(val_shift)));
    }
    if let Some(white_color) = modifier.white_color.as_deref() {
        details.push(format!("whiteColor={white_color}"));
    }
    if let Some(tone_key) = modifier.tone_key {
        details.push(format!("toneKey={}", format_number(tone_key)));
    }
    if let Some(eq_bands) = &modifier.eq_bands {
        let bands: Vec<String> = eq_bands.iter().map(|band| format_number(*band)).collect();
        details.push(format!("eqBands=[{}]", bands.join(", ")));
    }
    details
}

fn write_selected_extended_fields(out: &mut String, clip: &Clip) {
    if clip.reverse_frames == Some(true) {
        writeln!(out, "- Reverse Frames: true").unwrap();
    }
    if let Some(pan) = clip.pan {
        writeln!(out, "- Pan: {}", format_number(pan)).unwrap();
    }
    if let Some(show_waveform) = clip.show_waveform {
        writeln!(out, "- Show Waveform: {show_waveform}").unwrap();
    }
    if let Some(sound_offset) = clip.sound_offset {
        writeln!(out, "- Sound Offset: {}s", format_number(sound_offset)).unwrap();
    }
    if let Some(hold_start) = clip.hold_start {
        writeln!(out, "- Hold Start: {}s", format_number(hold_start)).unwrap();
    }
    if let Some(hold_end) = clip.hold_end {
        writeln!(out, "- Hold End: {}s", format_number(hold_end)).unwrap();
    }
    if let Some(color_width) = clip.color_width {
        writeln!(out, "- Color Width: {}", format_number(color_width)).unwrap();
    }
    if let Some(color_height) = clip.color_height {
        writeln!(out, "- Color Height: {}", format_number(color_height)).unwrap();
    }
    if let Some(multiply_alpha) = clip.multiply_alpha {
        writeln!(out, "- Multiply Alpha: {multiply_alpha}").unwrap();
    }
    if let Some(strobe) = clip.strobe {
        writeln!(out, "- Strobe: {}", format_number(strobe)).unwrap();
    }
    if let Some(group_id) = clip
        .connected_group_id
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        writeln!(out, "- Connected Group: {group_id}").unwrap();
    }
    if let Some(meta_clips) = &clip.meta_clips {
        writeln!(out, "- Meta Clips: {} nested", meta_clips.len()).unwrap();
        for nested in meta_clips {
            writeln!(
                out,
                "  - `{}` \"{}\" ({}): start {}s, duration {}s",
                nested.id,
                nested.name,
                strip_type_label(effective_strip_type(nested)),
                format_number(nested.timeline_start),
                format_number(nested.duration)
            )
            .unwrap();
        }
    }
}

fn write_selected_clips(out: &mut String, manifest: &ProjectManifest, selected_ids: &[String]) {
    writeln!(out, "## Selected Clip Details").unwrap();
    if selected_ids.is_empty() {
        writeln!(out, "- (no clips selected)").unwrap();
        writeln!(out).unwrap();
        return;
    }

    let mut found_any = false;
    for id in selected_ids {
        let Some(clip) = manifest.clips.iter().find(|clip| &clip.id == id) else {
            continue;
        };
        found_any = true;
        writeln!(out, "### Clip `{}`: {}", clip.id, clip.name).unwrap();
        if let Some(track) = manifest.tracks.iter().find(|t| t.id == clip.track_id) {
            let channel = channel_of_track(track, &manifest.tracks);
            writeln!(out, "- Track: {} (Channel {})", clip.track_id, channel).unwrap();
        } else {
            writeln!(out, "- Track: {}", clip.track_id).unwrap();
        }
        writeln!(out, "- Kind: {}", track_kind_label(clip.kind)).unwrap();
        writeln!(
            out,
            "- Strip Type: {}",
            strip_type_label(effective_strip_type(clip))
        )
        .unwrap();
        writeln!(
            out,
            "- Timing: start {}s, duration {}s, end {}s",
            format_number(clip.timeline_start),
            format_number(clip.duration),
            format_number(clip.timeline_start + clip.duration)
        )
        .unwrap();
        if let Some(source) = &clip.source_path {
            writeln!(out, "- Source: {}", source).unwrap();
            writeln!(
                out,
                "- Source In: {}s, Source Duration: {}s",
                format_number(clip.source_in),
                format_number(clip.source_duration.unwrap_or(clip.duration))
            )
            .unwrap();
        }
        if let Some(module) = &clip.motion_module {
            writeln!(out, "- Motion Module: {}", module).unwrap();
        }
        writeln!(
            out,
            "- Transform: x={}, y={}, scale={}, rotation={}, opacity={}",
            format_number(clip.transform.x),
            format_number(clip.transform.y),
            format_number(clip.transform.scale),
            format_number(clip.transform.rotation),
            format_number(clip.transform.opacity)
        )
        .unwrap();
        writeln!(
            out,
            "- Blend Mode: {}",
            blend_mode_label(clip.blend_mode.unwrap_or_default())
        )
        .unwrap();
        if clip.locked == Some(true) {
            writeln!(out, "- Locked: true").unwrap();
        }
        if let Some(tag) = clip.color_tag {
            if tag != StripColorTag::None {
                writeln!(out, "- Color Tag: {}", color_tag_label(tag)).unwrap();
            }
        }
        if let Some(filter) = clip.filter {
            writeln!(out, "- Filter: {}", filter_label(filter)).unwrap();
        }
        if clip.flip_x == Some(true) || clip.flip_y == Some(true) {
            writeln!(
                out,
                "- Flip: flipX={}, flipY={}",
                clip.flip_x.unwrap_or(false),
                clip.flip_y.unwrap_or(false)
            )
            .unwrap();
        }
        if let Some(crop) = &clip.crop {
            writeln!(
                out,
                "- Crop: left={}, right={}, top={}, bottom={}",
                format_number(crop.left),
                format_number(crop.right),
                format_number(crop.top),
                format_number(crop.bottom)
            )
            .unwrap();
        }
        if clip.saturation.is_some() || clip.multiply.is_some() {
            writeln!(
                out,
                "- Color Adjust: saturation={}, multiply={}",
                format_number(clip.saturation.unwrap_or(1.0)),
                format_number(clip.multiply.unwrap_or(1.0))
            )
            .unwrap();
        }
        if let Some(effect) = &clip.effect {
            let mut details = vec![format!("type={}", effect_type_label(effect.effect_type))];
            if let Some(power) = effect.power {
                details.push(format!("power={}", format_number(power)));
            }
            if let Some(angle) = effect.angle {
                details.push(format!("angle={}", format_number(angle)));
            }
            if let Some(transition) = effect.transition {
                details.push(format!("transition={}", wipe_transition_label(transition)));
            }
            if let Some(blur) = effect.blur {
                details.push(format!("blur={}", format_number(blur)));
            }
            if let Some(speed) = effect.speed {
                details.push(format!("speed={}", format_number(speed)));
            }
            writeln!(out, "- Effect: {}", details.join(", ")).unwrap();
            let (in1, in2) = resolve_effect_input_labels(manifest, clip);
            if let Some(label) = in1 {
                writeln!(out, "  - Input 1: {}", label).unwrap();
            }
            if let Some(label) = in2 {
                writeln!(out, "  - Input 2: {}", label).unwrap();
            }
        }
        if let Some(text) = &clip.text {
            let mut details = vec![
                format!("text=\"{}\"", text.text.replace('\n', "\\n")),
                format!("size={}", format_number(text.size)),
                format!("color={}", text.color),
                format!("align={}", text_align_label(text.align)),
            ];
            if let Some(valign) = text.valign {
                details.push(format!("valign={}", text_valign_label(valign)));
            }
            if let Some(wrap_width) = text.wrap_width {
                details.push(format!("wrapWidth={}", format_number(wrap_width)));
            }
            if let Some(outline) = &text.outline {
                details.push(format!(
                    "outline={}px {}",
                    format_number(outline.width),
                    outline.color
                ));
            }
            if let Some(shadow) = &text.shadow {
                details.push(format!(
                    "shadow=({}, {}, blur {} {})",
                    format_number(shadow.dx),
                    format_number(shadow.dy),
                    format_number(shadow.blur),
                    shadow.color
                ));
            }
            writeln!(out, "- Text: {}", details.join(", ")).unwrap();
        }
        if let Some(modifiers) = &clip.modifiers {
            if !modifiers.is_empty() {
                writeln!(out, "- Modifiers:").unwrap();
                for modifier in modifiers {
                    let details = modifier_detail_strings(modifier);
                    writeln!(
                        out,
                        "  - `{}` ({}, {})",
                        modifier.id,
                        modifier_type_label(modifier.modifier_type),
                        details.join(", ")
                    )
                    .unwrap();
                }
            }
        }
        write_selected_extended_fields(out, clip);
        writeln!(
            out,
            "- Audio: volume={}, muted={}, fadeIn={}, fadeOut={}",
            format_number(clip.volume),
            clip.muted.unwrap_or(false),
            clip.fade_in.map(format_number).unwrap_or_else(|| "none".to_string()),
            clip.fade_out.map(format_number).unwrap_or_else(|| "none".to_string()),
        )
        .unwrap();
        if let Some(color) = &clip.color {
            writeln!(out, "- Color: {}", color).unwrap();
        }
        if let Some(notes) = &clip.notes {
            writeln!(out, "- Notes: {}", notes).unwrap();
        }
        if let Some(props) = &clip.props {
            if props.is_empty() {
                writeln!(out, "- Props: (none)").unwrap();
            } else {
                writeln!(out, "- Props:").unwrap();
                for (key, value) in props {
                    writeln!(out, "  - `{}` = {}", key, format_prop_value(value)).unwrap();
                }
            }
        }
        if let Some(keyframes) = &clip.keyframes {
            if !keyframes.is_empty() {
                writeln!(out, "- Keyframed Properties:").unwrap();
                for (prop, frames) in keyframes {
                    let summary = frames
                        .iter()
                        .map(|frame| {
                            format!(
                                "{}s→{}",
                                format_number(frame.time),
                                format_number(frame.value)
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    writeln!(out, "  - `{}`: {}", prop, summary).unwrap();
                }
            }
        }
        writeln!(out).unwrap();
    }

    if !found_any {
        writeln!(out, "- (selected clip ids not found in the current manifest)").unwrap();
        writeln!(out).unwrap();
    }
}

fn write_templates(out: &mut String, templates: &[TemplateMeta]) {
    writeln!(out, "## Available Templates").unwrap();
    if templates.is_empty() {
        writeln!(out, "- (no templates available)").unwrap();
        writeln!(
            out,
            "  - To add one, create `motion/<id>.ts` and register a `TemplateMeta` entry in `project.json.templates[]`."
        )
        .unwrap();
        writeln!(out).unwrap();
        return;
    }
    writeln!(
        out,
        "Select a template by matching its category, tags, aspect ratios, and props to the edit; then insert a `motion_gfx` clip with `motionModule` pointing at its module and populate `props`."
    )
    .unwrap();
    for template in templates {
        write!(out, "- `{}` — **{}**", template.id, template.name).unwrap();
        if let Some(category) = &template.category {
            write!(out, " [{}]", category).unwrap();
        }
        writeln!(
            out,
            ": {} (default duration {}s)",
            template.description,
            format_number(template.default_duration)
        )
        .unwrap();
        if let Some(module_path) = &template.module_path {
            writeln!(out, "  - Module: {}", module_path).unwrap();
        }
        if let Some(source) = &template.source {
            writeln!(out, "  - Source: {}", source).unwrap();
        }
        if let Some(tags) = &template.tags {
            if !tags.is_empty() {
                writeln!(out, "  - Tags: {}", tags.join(", ")).unwrap();
            }
        }
        if let Some(aspect_ratios) = &template.aspect_ratios {
            if !aspect_ratios.is_empty() {
                writeln!(out, "  - Aspect Ratios: {}", aspect_ratios.join(", ")).unwrap();
            }
        }
        if let Some(thumbnail) = &template.preview_thumbnail {
            writeln!(out, "  - Preview Thumbnail: {}", thumbnail).unwrap();
        }
        if !template.prop_schema.is_empty() {
            writeln!(out, "  - Props:").unwrap();
            for field in &template.prop_schema {
                writeln!(
                    out,
                    "    - `{}` ({}): {} — default {}",
                    field.key,
                    field.label,
                    field_type_label(field.field_type),
                    format_prop_value(&field.default_value)
                )
                .unwrap();
            }
        }
    }
    writeln!(out).unwrap();
}

fn field_type_label(kind: PropFieldType) -> &'static str {
    match kind {
        PropFieldType::Text => "text",
        PropFieldType::Color => "color",
        PropFieldType::Number => "number",
        PropFieldType::Boolean => "boolean",
        PropFieldType::Select => "select",
    }
}

fn format_prop_value(value: &PropValue) -> String {
    match value {
        PropValue::Bool(value) => value.to_string(),
        PropValue::Number(value) => format_number(*value),
        PropValue::String(value) => format!("\"{value}\""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::agent::AiProviderId;
    use crate::models::project::{
        ClipTransform, Keyframe, PropSchemaField, ReferenceVideoInfo, TemplateMeta, Track,
    };
    use std::collections::BTreeMap;

    fn sample_manifest() -> ProjectManifest {
        let mut props = BTreeMap::new();
        props.insert("title".to_string(), PropValue::String("Speaker Name".to_string()));
        props.insert("accentWidth".to_string(), PropValue::Number(8.0));

        let mut keyframes = BTreeMap::new();
        keyframes.insert(
            "opacity".to_string(),
            vec![
                Keyframe {
                    id: "kf-1".to_string(),
                    time: 0.0,
                    value: 0.0,
                    easing: Default::default(),
                },
                Keyframe {
                    id: "kf-2".to_string(),
                    time: 0.5,
                    value: 1.0,
                    easing: Default::default(),
                },
            ],
        );

        ProjectManifest {
            version: "1.0.0".to_string(),
            id: "proj-1".to_string(),
            name: "Demo Video".to_string(),
            root_dir: "/tmp/demo".to_string(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            tracks: vec![
                Track {
                    id: "t-motion".to_string(),
                    kind: TrackKind::MotionGfx,
                    name: "Motion GFX".to_string(),
                    muted: false,
                    hidden: false,
                    locked: false,
                    order: 0,
                    channel: None,
                },
                Track {
                    id: "t-voice".to_string(),
                    kind: TrackKind::Voice,
                    name: "Voice".to_string(),
                    muted: true,
                    hidden: false,
                    locked: false,
                    order: 3,
                    channel: None,
                },
            ],
            clips: vec![
                Clip {
                    id: "clip-1".to_string(),
                    track_id: "t-motion".to_string(),
                    kind: TrackKind::MotionGfx,
                    name: "Lower Third".to_string(),
                    timeline_start: 1.25,
                    duration: 4.0,
                    source_path: None,
                    source_in: 0.0,
                    source_duration: None,
                    motion_module: Some("motion/kinetic-lower-third.ts".to_string()),
                    props: Some(props),
                    transform: ClipTransform::default(),
                    volume: 1.0,
                    muted: Some(false),
                    fade_in: None,
                    fade_out: None,
                    waveform_peaks: None,
                    keyframes: Some(keyframes),
                    color: Some("#38BDF8".to_string()),
                    notes: Some("Keep the title readable".to_string()),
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
                },
                Clip {
                    id: "clip-2".to_string(),
                    track_id: "t-voice".to_string(),
                    kind: TrackKind::Voice,
                    name: "Narration".to_string(),
                    timeline_start: 0.0,
                    duration: 6.5,
                    source_path: Some("assets/voice/narration.wav".to_string()),
                    source_in: 0.0,
                    source_duration: Some(6.5),
                    motion_module: None,
                    props: None,
                    transform: ClipTransform::default(),
                    volume: 0.9,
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
                },
            ],
            templates: vec![TemplateMeta {
                id: "kinetic-lower-third".to_string(),
                name: "Kinetic Lower Third".to_string(),
                description: "Animated bar and title".to_string(),
                category: Some("Lower Thirds".to_string()),
                default_duration: 4.0,
                module_path: Some("motion/kinetic-lower-third.ts".to_string()),
                source: None,
                prop_schema: vec![PropSchemaField {
                    key: "title".to_string(),
                    label: "Title".to_string(),
                    field_type: PropFieldType::Text,
                    default_value: PropValue::String("Speaker Name".to_string()),
                    min: None,
                    max: None,
                    step: None,
                    options: None,
                    keyframable: Some(false),
                }],
                tags: Some(vec!["lower-third".to_string()]),
                aspect_ratios: Some(vec!["16:9".to_string(), "9:16".to_string()]),
                preview_thumbnail: Some("templates/kinetic-lower-third.png".to_string()),
            }],
            markers: None,
            start_frame: None,
            end_frame: None,
            preview_range: None,
            color_management: None,
            created_at: "2026-12-14T00:00:00Z".to_string(),
            updated_at: "2026-12-14T00:00:00Z".to_string(),
        }
    }

    fn sample_request() -> AgentPromptRequest {
        AgentPromptRequest {
            run_id: Some("run-1".to_string()),
            provider_id: AiProviderId::Claude,
            project_root: "/tmp/demo".to_string(),
            prompt: "Add a lower third".to_string(),
            manifest: sample_manifest(),
            playhead_time: 2.5,
            selected_clip_ids: vec!["clip-1".to_string()],
            include_playhead_context: true,
            include_selected_clip_context: true,
            include_templates_context: true,
            reference_video: Some(ReferenceVideoInfo {
                id: "ref-1".to_string(),
                source_path: "/tmp/reference.mp4".to_string(),
                file_name: "reference.mp4".to_string(),
                duration: 6.0,
                width: 1920,
                height: 1080,
                fps: 60.0,
                frame_paths: vec![
                    ".ai-editor/reference_frames/ref_1_01.jpg".to_string(),
                    ".ai-editor/reference_frames/ref_1_02.jpg".to_string(),
                ],
            }),
            custom_binary_path: None,
            model: None,
            pty_session_id: None,
            images: None,
            selected_object: None,
        }
    }

    #[test]
    fn context_markdown_includes_full_timeline_snapshot() {
        let request = sample_request();
        let md = build_context_markdown(&request);

        assert!(md.contains("# anakot Project Context"));
        assert!(md.contains("Project: Demo Video"));
        assert!(md.contains("Canvas: 1920x1080 @ 30 fps"));
        assert!(md.contains("Duration: 6.5s"));
        assert!(md.contains("Motion GFX"));
        assert!(md.contains("Lower Third"));
        assert!(md.contains("Narration"));
        assert!(md.contains("motion/kinetic-lower-third.ts"));
        assert!(md.contains("Track") || md.contains("Tracks"));
    }

    #[test]
    fn context_markdown_includes_playhead_selected_clip_templates_and_reference_frames() {
        let request = sample_request();
        let md = build_context_markdown(&request);

        assert!(md.contains("## Playhead"));
        assert!(md.contains("2.5s"));
        assert!(md.contains("frame 75"));

        assert!(md.contains("## Selected Clip Details"));
        assert!(md.contains("Clip `clip-1`: Lower Third"));
        assert!(md.contains("Keep the title readable"));
        assert!(md.contains("`title` = \"Speaker Name\""));
        assert!(md.contains("opacity"));
        assert!(md.contains("#38BDF8"));

        assert!(md.contains("## Available Templates"));
        assert!(md.contains("Kinetic Lower Third"));
        assert!(md.contains("kinetic-lower-third"));
        assert!(md.contains("Animated bar and title"));
        assert!(md.contains("Aspect Ratios: 16:9, 9:16"));
        assert!(md.contains("Preview Thumbnail: templates/kinetic-lower-third.png"));
        assert!(md.contains("Select a template by matching"));

        assert!(md.contains("## Reference Video Blueprint"));
        assert!(md.contains("reference.mp4"));
        assert!(md.contains("- Duration: 6s"));
        assert!(md.contains("- Frame Rate: 60 fps"));
        assert!(md.contains("- Dimensions: 1920x1080"));
        assert!(md.contains("Analysis Checklist"));
        assert!(md.contains("Shot timing & cut rhythm"));
        assert!(md.contains("Rebuild plan"));
        assert!(md.contains(".ai-editor/reference_frames/ref_1_01.jpg"));
        assert!(md.contains(".ai-editor/reference_frames/ref_1_02.jpg"));

        assert!(md.contains("## Editing Skill"));
        assert!(md.contains(".ai-editor/skills/cutcode-video-editor/SKILL.md"));
        assert!(md.contains("references/"));
        assert!(md.contains("preview-only"));
    }

    #[test]
    fn context_markdown_respects_include_flags() {
        let mut request = sample_request();
        request.include_playhead_context = false;
        request.include_selected_clip_context = false;
        request.include_templates_context = false;
        let md = build_context_markdown(&request);

        assert!(!md.contains("## Playhead"));
        assert!(!md.contains("## Selected Clip Details"));
        assert!(!md.contains("## Available Templates"));
        assert!(!md.contains("Keep the title readable"));
        assert!(!md.contains("Kinetic Lower Third"));

        // Timeline snapshot and reference storyboard frames are still present.
        assert!(md.contains("## Timeline Snapshot"));
        assert!(md.contains("Lower Third"));
        assert!(md.contains("## Reference Video Blueprint"));
        assert!(md.contains(".ai-editor/reference_frames/ref_1_01.jpg"));
    }

    #[test]
    fn context_markdown_without_reference_omits_reference_section() {
        let mut request = sample_request();
        request.reference_video = None;
        let md = build_context_markdown(&request);
        assert!(!md.contains("## Reference Video Blueprint"));
        assert!(!md.contains("Analysis Checklist"));
    }

    #[test]
    fn context_markdown_blueprint_and_template_hooks_cover_future_pipelines() {
        let mut request = sample_request();
        request.manifest.templates.clear();
        let md = build_context_markdown(&request);

        assert!(md.contains("## Available Templates"));
        assert!(md.contains("(no templates available)"));
        assert!(md.contains("TemplateMeta"));
        assert!(md.contains("motion/<id>.ts"));

        assert!(md.contains("## Reference Video Blueprint"));
        for field in [
            "- Duration: 6s",
            "- Frame Rate: 60 fps",
            "- Dimensions: 1920x1080",
            "Storyboard Frames (2):",
            "Pacing & hook",
            "Layout & framing",
            "Palette & lighting",
            "Typography & graphics",
            "Audio:",
        ] {
            assert!(md.contains(field), "blueprint missing {field}");
        }
        assert!(md.contains("- Source Path: /tmp/reference.mp4"));
        assert!(md.contains(".ai-editor/reference_frames/ref_1_02.jpg"));
    }

    #[test]
    fn write_context_file_creates_ai_editor_directory() {
        let temp = tempfile::tempdir().unwrap();
        let mut request = sample_request();
        request.project_root = temp.path().to_string_lossy().into_owned();
        request.manifest.root_dir = request.project_root.clone();

        let path = write_context_file(temp.path(), &request).unwrap();
        assert_eq!(path, temp.path().join(".ai-editor").join("CONTEXT.md"));
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("Demo Video"));
        assert!(content.contains("## Playhead"));
    }

    #[test]
    fn context_markdown_includes_channel_labels_markers_and_capabilities() {
        let request = sample_request();
        let md = build_context_markdown(&request);

        // Derived channels from legacy orders (Motion GFX order 0 -> Channel 2, Voice order 3 -> Channel 1).
        assert!(md.contains("Channel 2 — Motion GFX"));
        assert!(md.contains("Channel 1 — Voice"));
        assert!(md.contains("## Markers\n- (none)"));
        assert!(md.contains("## Available strip capabilities"));
        assert!(md.contains("`crossfade`"));
        assert!(md.contains("`screen`"));
        assert!(md.contains("`brightness_contrast`"));
        assert!(md.contains("sequencer-and-effects.md"));
    }

    #[test]
    fn context_markdown_renders_sequencer_strips_effects_modifiers_and_markers() {
        use crate::models::project::{
            Marker, StripCrop, StripEffect, StripModifier, TextOutline, TextShadow, TextStripData,
        };

        let mut request = sample_request();
        request.manifest.tracks = vec![
            Track {
                id: "ch-1".to_string(),
                kind: TrackKind::Channel,
                name: "Base".to_string(),
                muted: false,
                hidden: false,
                locked: false,
                order: 2,
                channel: Some(1),
            },
            Track {
                id: "ch-2".to_string(),
                kind: TrackKind::Channel,
                name: "Overlay".to_string(),
                muted: false,
                hidden: false,
                locked: false,
                order: 1,
                channel: Some(2),
            },
            Track {
                id: "ch-3".to_string(),
                kind: TrackKind::Channel,
                name: "Effects".to_string(),
                muted: false,
                hidden: false,
                locked: false,
                order: 0,
                channel: Some(3),
            },
        ];
        request.manifest.clips = vec![
            Clip {
                id: "clip-a".to_string(),
                track_id: "ch-1".to_string(),
                kind: TrackKind::Channel,
                name: "Shot A".to_string(),
                timeline_start: 0.0,
                duration: 5.0,
                source_path: Some("assets/a-cut/a.mp4".to_string()),
                source_in: 0.0,
                source_duration: Some(8.0),
                motion_module: None,
                props: None,
                transform: ClipTransform::default(),
                volume: 1.0,
                muted: Some(true),
                fade_in: None,
                fade_out: None,
                waveform_peaks: None,
                keyframes: None,
                color: None,
                notes: None,
                strip_type: Some(StripType::Movie),
                blend_mode: None,
                locked: Some(true),
                color_tag: Some(StripColorTag::Blue),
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
            },
            Clip {
                id: "clip-title".to_string(),
                track_id: "ch-2".to_string(),
                kind: TrackKind::Channel,
                name: "Title".to_string(),
                timeline_start: 1.0,
                duration: 4.0,
                source_path: None,
                source_in: 0.0,
                source_duration: None,
                motion_module: None,
                props: None,
                transform: ClipTransform {
                    opacity: 0.6,
                    ..ClipTransform::default()
                },
                volume: 1.0,
                muted: None,
                fade_in: None,
                fade_out: None,
                waveform_peaks: None,
                keyframes: None,
                color: None,
                notes: None,
                strip_type: Some(StripType::Text),
                blend_mode: Some(BlendMode::Screen),
                locked: None,
                color_tag: Some(StripColorTag::Yellow),
                effect: None,
                text: Some(TextStripData {
                    text: "A very long headline text that should definitely be truncated in the compact track summary".to_string(),
                    size: 64.0,
                    color: "#FFFFFF".to_string(),
                    align: TextAlign::Center,
                    valign: Some(TextValign::Middle),
                    wrap_width: Some(1200.0),
                    outline: Some(TextOutline {
                        width: 2.0,
                        color: "#000000".to_string(),
                    }),
                    shadow: Some(TextShadow {
                        dx: 2.0,
                        dy: 4.0,
                        blur: 6.0,
                        color: "#00000080".to_string(),
                    }),
                    font_family: None,
                    bold: None,
                    italic: None,
                    box_enabled: None,
                    box_color: None,
                    box_margin: None,
                }),
                modifiers: Some(vec![
                    StripModifier {
                        id: "mod-1".to_string(),
                        modifier_type: StripModifierType::BrightnessContrast,
                        enabled: true,
                        name: None,
                        mask_influence: None,
                        brightness: Some(0.15),
                        contrast: Some(20.0),
                        blur: None,
                        lift: None,
                        gamma: None,
                        gain: None,
                        hue_shift: None,
                        sat_shift: None,
                        val_shift: None,
                        white_color: None,
                        tone_key: None,
                        eq_bands: None,
                    },
                    StripModifier {
                        id: "mod-2".to_string(),
                        modifier_type: StripModifierType::Blur,
                        enabled: false,
                        name: None,
                        mask_influence: None,
                        brightness: None,
                        contrast: None,
                        blur: Some(6.0),
                        lift: None,
                        gamma: None,
                        gain: None,
                        hue_shift: None,
                        sat_shift: None,
                        val_shift: None,
                        white_color: None,
                        tone_key: None,
                        eq_bands: None,
                    },
                ]),
                filter: Some(StripFilter::Bicubic),
                flip_x: Some(true),
                flip_y: Some(false),
                crop: Some(StripCrop {
                    left: 0.1,
                    right: 0.1,
                    top: 0.0,
                    bottom: 0.0,
                }),
                saturation: Some(1.2),
                multiply: Some(0.95),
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
            },
            Clip {
                id: "clip-fx".to_string(),
                track_id: "ch-3".to_string(),
                kind: TrackKind::Channel,
                name: "Crossfade FX".to_string(),
                timeline_start: 2.0,
                duration: 1.5,
                source_path: None,
                source_in: 0.0,
                source_duration: None,
                motion_module: None,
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
                strip_type: Some(StripType::Effect),
                blend_mode: None,
                locked: None,
                color_tag: None,
                effect: Some(StripEffect {
                    effect_type: EffectStripType::Crossfade,
                    power: Some(1.0),
                    angle: None,
                    transition: None,
                    blur: None,
                    speed: None,
                    input1: Some("clip-a".to_string()),
                    input2: Some("clip-title".to_string()),
                }),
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
            },
        ];
        request.manifest.markers = Some(vec![
            Marker {
                id: "m-2".to_string(),
                name: "Outro".to_string(),
                time: 4.5,
                color: None,
            },
            Marker {
                id: "m-1".to_string(),
                name: "Beat".to_string(),
                time: 1.25,
                color: Some("#F59E0B".to_string()),
            },
        ]);
        request.selected_clip_ids = vec!["clip-title".to_string(), "clip-fx".to_string()];

        let md = build_context_markdown(&request);

        assert!(md.contains("Channel 3 — Effects"));
        assert!(md.contains("kind: Channel"));
        assert!(md.contains("(effect/crossfade)"));
        assert!(md.contains("blend: screen"));
        assert!(md.contains("opacity: 0.6"));
        assert!(md.contains("modifiers: [brightness_contrast, blur(off)]"));
        assert!(md.contains(", locked, muted"));
        assert!(md.contains("text: \"A very long headline text that should de...\""));
        assert!(md.contains("effect: crossfade (input1=clip-a, input2=clip-title)"));

        // Selected clip details include new fields & resolved effect input names.
        assert!(md.contains("- Strip Type: text"));
        assert!(md.contains("- Blend Mode: screen"));
        assert!(md.contains("- Color Tag: yellow"));
        assert!(md.contains("- Filter: bicubic"));
        assert!(md.contains("- Flip: flipX=true, flipY=false"));
        assert!(md.contains("- Crop: left=0.1, right=0.1, top=0, bottom=0"));
        assert!(md.contains("- Color Adjust: saturation=1.2, multiply=0.95"));
        assert!(md.contains("- Input 1: `clip-a` \"Shot A\""));
        assert!(md.contains("- Input 2: `clip-title` \"Title\""));

        // Markers sorted ascending by time.
        let beat_pos = md.find("1.25s — Beat").expect("Beat marker present");
        let outro_pos = md.find("4.5s — Outro").expect("Outro marker present");
        assert!(beat_pos < outro_pos);
    }

    #[test]
    fn context_markdown_renders_all_modifiers_extended_fields_and_scene_settings() {
        use crate::models::project::{
            ColorManagementSettings, ColorViewTransform, PreviewRange, StripModifier,
        };

        let make_modifier = |id: &str, modifier_type: StripModifierType| StripModifier {
            id: id.to_string(),
            modifier_type,
            enabled: true,
            name: None,
            mask_influence: None,
            brightness: None,
            contrast: None,
            blur: None,
            lift: None,
            gamma: None,
            gain: None,
            hue_shift: None,
            sat_shift: None,
            val_shift: None,
            white_color: None,
            tone_key: None,
            eq_bands: None,
        };

        let mut modifiers = vec![
            make_modifier("mod-bc", StripModifierType::BrightnessContrast),
            make_modifier("mod-blur", StripModifierType::Blur),
            make_modifier("mod-cb", StripModifierType::ColorBalance),
            make_modifier("mod-curves", StripModifierType::Curves),
            make_modifier("mod-hue", StripModifierType::HueCorrect),
            make_modifier("mod-wb", StripModifierType::WhiteBalance),
            make_modifier("mod-tone", StripModifierType::ToneMap),
            make_modifier("mod-eq", StripModifierType::SoundEq),
        ];
        modifiers[0].name = Some("Grade".to_string());
        modifiers[0].mask_influence = Some(0.8);
        modifiers[0].brightness = Some(0.15);
        modifiers[0].contrast = Some(20.0);
        modifiers[1].blur = Some(6.0);
        modifiers[2].lift = Some([1.0, 1.0, 1.0]);
        modifiers[2].gamma = Some([1.0, 1.0, 1.0]);
        modifiers[2].gain = Some([1.1, 1.0, 0.9]);
        modifiers[3].lift = Some([0.98, 1.0, 1.02]);
        modifiers[4].hue_shift = Some(12.0);
        modifiers[4].sat_shift = Some(0.1);
        modifiers[4].val_shift = Some(0.05);
        modifiers[5].white_color = Some("#FFF4E6".to_string());
        modifiers[6].tone_key = Some(0.18);
        modifiers[7].eq_bands = Some(vec![2.0, 0.0, -1.5]);

        let mut request = sample_request();
        request.manifest.preview_range = Some(PreviewRange {
            enabled: true,
            start: 1.0,
            end: 5.0,
        });
        request.manifest.color_management = Some(ColorManagementSettings {
            view_transform: ColorViewTransform::Agx,
            exposure: 0.5,
            gamma: 1.1,
        });
        request.manifest.clips = vec![Clip {
            id: "clip-extended".to_string(),
            track_id: "t-motion".to_string(),
            kind: TrackKind::Channel,
            name: "Extended Meta".to_string(),
            timeline_start: 0.0,
            duration: 4.0,
            source_path: None,
            source_in: 0.0,
            source_duration: None,
            motion_module: None,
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
            strip_type: Some(StripType::Meta),
            blend_mode: None,
            locked: None,
            color_tag: None,
            effect: None,
            text: None,
            modifiers: Some(modifiers),
            filter: None,
            flip_x: None,
            flip_y: None,
            crop: None,
            saturation: None,
            multiply: None,
            meta_clips: Some(vec![Clip {
                id: "inner-1".to_string(),
                track_id: "t-motion".to_string(),
                kind: TrackKind::Channel,
                name: "Inner".to_string(),
                timeline_start: 0.5,
                duration: 2.0,
                source_path: None,
                source_in: 0.0,
                source_duration: None,
                motion_module: None,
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
                strip_type: Some(StripType::Text),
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
            }]),
            connected_group_id: Some("grp-1".to_string()),
            reverse_frames: Some(true),
            pan: Some(-0.5),
            show_waveform: Some(true),
            sound_offset: Some(0.02),
            hold_start: Some(0.5),
            hold_end: Some(0.25),
            color_width: Some(640.0),
            color_height: Some(360.0),
            multiply_alpha: Some(true),
            strobe: Some(2.0),
        }];
        request.selected_clip_ids = vec!["clip-extended".to_string()];

        let md = build_context_markdown(&request);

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
                md.contains(&format!("`{modifier}`")),
                "capabilities should list modifier {modifier}"
            );
        }
        assert!(md.contains("- Preview Range: enabled=true, start=1 frame, end=5 frame"));
        assert!(md.contains("- Color Management: viewTransform=agx, exposure=0.5, gamma=1.1"));
        assert!(md.contains("- Strip Type: meta"));
        assert!(md.contains("name=\"Grade\""));
        assert!(md.contains("maskInfluence=0.8"));
        assert!(md.contains("brightness=0.15"));
        assert!(md.contains("contrast=20"));
        assert!(md.contains("blur=6"));
        assert!(md.contains("lift=[1, 1, 1]"));
        assert!(md.contains("gain=[1.1, 1, 0.9]"));
        assert!(md.contains("lift=[0.98, 1, 1.02]"));
        assert!(md.contains("hueShift=12"));
        assert!(md.contains("satShift=0.1"));
        assert!(md.contains("valShift=0.05"));
        assert!(md.contains("whiteColor=#FFF4E6"));
        assert!(md.contains("toneKey=0.18"));
        assert!(md.contains("eqBands=[2, 0, -1.5]"));
        assert!(md.contains("- Reverse Frames: true"));
        assert!(md.contains("- Pan: -0.5"));
        assert!(md.contains("- Show Waveform: true"));
        assert!(md.contains("- Sound Offset: 0.02s"));
        assert!(md.contains("- Hold Start: 0.5s"));
        assert!(md.contains("- Hold End: 0.25s"));
        assert!(md.contains("- Color Width: 640"));
        assert!(md.contains("- Color Height: 360"));
        assert!(md.contains("- Multiply Alpha: true"));
        assert!(md.contains("- Strobe: 2"));
        assert!(md.contains("- Connected Group: grp-1"));
        assert!(md.contains("- Meta Clips: 1 nested"));
        assert!(md.contains("`inner-1` \"Inner\" (text): start 0.5s, duration 2s"));
        assert!(md.contains(
            ", reverseFrames, pan: -0.5, showWaveform: true, soundOffset: 0.02s, holdStart: 0.5s, holdEnd: 0.25s, colorWidth: 640, colorHeight: 360, multiplyAlpha: true, strobe: 2, connectedGroup: grp-1, metaClips: 1"
        ));
    }

    #[test]
    fn context_markdown_includes_zero_leak_voiceover_tts_section_for_both_states() {
        let request = sample_request();
        let configured_md = build_context_markdown_with_tts(&request, true);
        let unconfigured_md = build_context_markdown_with_tts(&request, false);

        assert!(configured_md.contains("## Voiceover / Gemini TTS"));
        assert!(configured_md.contains("- Configured: yes"));
        assert!(!configured_md.contains("- Configured: no"));
        assert!(!configured_md.contains("Gemini TTS is not configured yet"));

        assert!(unconfigured_md.contains("## Voiceover / Gemini TTS"));
        assert!(unconfigured_md.contains("- Configured: no"));
        assert!(!unconfigured_md.contains("- Configured: yes"));
        assert!(unconfigured_md.contains("Gemini TTS is not configured yet"));
        assert!(unconfigured_md.contains("Speech settings"));

        for md in [&configured_md, &unconfigured_md] {
            assert!(md.contains("ANAKOT_CLI_BIN"));
            assert!(md.contains("--tts-cli"));
            assert!(md.contains("--status"));
            assert!(md.contains("--text-file"));
            assert!(md.contains("voiceover-tts.md"));
            assert!(md.contains("NEVER read"));
            assert!(md.contains("--api-key"));
            assert!(md.contains("gemini-3.8-flash-lite-tts"));
            assert!(md.contains("gemini-3.8-flash-tts"));
        }
    }

    #[test]
    fn context_markdown_never_leaks_raw_or_masked_gemini_api_key() {
        let tmp = tempfile::tempdir().unwrap();
        let secrets_path = crate::tts::gemini_client::secrets_file_path_in(tmp.path());
        let raw_secret = "AIzaSyCONTEXT_SHOULD_NEVER_LEAK_7890";
        let saved =
            crate::tts::gemini_client::save_api_key_to_path(&secrets_path, raw_secret).unwrap();
        let masked = saved.masked_key.expect("masked key for assertion");
        assert!(saved.configured);

        let request = sample_request();
        let md = build_context_markdown_with_tts(&request, saved.configured);
        assert!(md.contains("- Configured: yes"));
        assert!(!md.contains(raw_secret), "raw key leaked into CONTEXT.md");
        assert!(!md.contains(&masked), "masked key leaked into CONTEXT.md");

        // Also assert that the real `build_context_markdown` leaks neither any
        // real configured secret nor its masked form.
        let real_md = build_context_markdown(&request);
        assert!(real_md.contains("## Voiceover / Gemini TTS"));
        for secret in crate::tts::gemini_client::all_configured_secrets() {
            assert!(!real_md.contains(&secret), "real raw key leaked into CONTEXT.md");
            if let Some(real_masked) = crate::tts::gemini_client::mask_api_key(&secret) {
                if real_masked != "..." {
                    assert!(
                        !real_md.contains(&real_masked),
                        "real masked key leaked into CONTEXT.md"
                    );
                }
            }
        }
    }

    #[test]
    fn context_markdown_renders_preferences_selected_object_images_and_learned_skills() {
        use crate::models::agent::{ChatImageAttachment, SelectedObjectRef};

        let mut request = sample_request();
        request.selected_object = Some(SelectedObjectRef {
            clip_id: "clip-1".to_string(),
            name: "Lower Third".to_string(),
            strip_type: StripType::Motion,
            track_id: "t-motion".to_string(),
            track_name: Some("Motion GFX".to_string()),
            motion_module: Some("motion/kinetic-lower-third.ts".to_string()),
        });
        request.images = Some(vec![ChatImageAttachment {
            id: "att-1".to_string(),
            file_name: "style-ref.png".to_string(),
            relative_path: ".ai-editor/attachments/att-1.png".to_string(),
            absolute_path: "/tmp/demo/.ai-editor/attachments/att-1.png".to_string(),
            mime_type: "image/png".to_string(),
            size_bytes: 4096,
            created_at: "2026-12-27T00:00:00Z".to_string(),
        }]);

        let prefs = ProjectPreferences {
            video_format: Some(VideoFormat::Portrait9x16),
            voiceover_mode: Some(VoiceoverMode::User),
            onboarding_completed: true,
            updated_at: Some("2026-12-27T00:00:00Z".to_string()),
        };
        let learned = vec![LearnedSkillEntry {
            id: "skill-1".to_string(),
            slug: "fast-vertical-hook".to_string(),
            title: "Fast Vertical Hook".to_string(),
            summary: "High-energy 3s vertical opener".to_string(),
            kind: LearnedSkillKind::Both,
            category: Some("Hooks".to_string()),
            tags: Some(vec!["9:16".to_string(), "hook".to_string()]),
            aspect_ratios: Some(vec!["9:16".to_string()]),
            default_duration: Some(3.0),
            skill_path: ".ai-editor/skills/learned/fast-vertical-hook.md".to_string(),
            template_meta_path: Some(
                ".ai-editor/skills/learned/templates/fast-vertical-hook.template.json".to_string(),
            ),
            motion_module_path: Some(
                ".ai-editor/skills/learned/templates/fast-vertical-hook.ts".to_string(),
            ),
            created_at: "2026-12-27T00:00:00Z".to_string(),
        }];

        let md = build_context_markdown_with_extras(
            &request,
            ContextExtras {
                tts_configured: true,
                preferences: Some(&prefs),
                learned_skills: &learned,
                conversation_turns: 4,
            },
        );

        assert!(md.contains("## Editorial Preferences"));
        assert!(md.contains("9:16 (1080x1920 vertical)"));
        assert!(md.contains("do NOT generate AI TTS"));
        assert!(md.contains("Onboarding Completed: yes"));

        assert!(md.contains("## Selected Object"));
        assert!(md.contains("- ID: `clip-1`"));
        assert!(md.contains("- Name: Lower Third"));
        assert!(md.contains("- Strip Type: motion"));
        assert!(md.contains("motion/kinetic-lower-third.ts"));
        assert!(md.contains("Vague references"));

        assert!(md.contains("## Attached Images"));
        assert!(md.contains("style-ref.png"));
        assert!(md.contains(".ai-editor/attachments/att-1.png"));

        assert!(md.contains("## Learned Skills & Templates"));
        assert!(md.contains("Fast Vertical Hook"));
        assert!(md.contains(".ai-editor/skills/learned/fast-vertical-hook.md"));
        assert!(md.contains("pending items are not active until accepted"));

        assert!(md.contains("## Shared Conversation"));
        assert!(md.contains(".ai-editor/CONVERSATION.md"));
        assert!(md.contains("4 saved turns"));

        // Incomplete preferences include onboarding rule.
        let incomplete = ProjectPreferences::default();
        let md_incomplete = build_context_markdown_with_extras(
            &request,
            ContextExtras {
                tts_configured: false,
                preferences: Some(&incomplete),
                learned_skills: &[],
                conversation_turns: 0,
            },
        );
        assert!(md_incomplete.contains("Onboarding Completed: no"));
        assert!(md_incomplete.contains("First-Time Onboarding Rule"));
        assert!(md_incomplete.contains("cutcode-question"));
    }

    #[test]
    fn conversation_markdown_caps_turns_and_lengths_with_provider_labels() {
        use crate::models::agent::{ChatImageAttachment, SelectedObjectRef};

        let mut entries = Vec::new();
        for i in 1..=25 {
            entries.push(AgentHistoryEntry {
                id: format!("msg-{i}"),
                run_id: Some(format!("run-{i}")),
                role: if i % 2 == 1 {
                    AgentHistoryRole::User
                } else {
                    AgentHistoryRole::Assistant
                },
                content: if i == 25 {
                    "X".repeat(2500)
                } else {
                    format!("Message number {i}")
                },
                provider_id: Some(if i % 2 == 1 {
                    AiProviderId::Claude
                } else {
                    AiProviderId::OpenCode
                }),
                model: Some("sonnet".to_string()),
                status: Some(AgentHistoryStatus::Completed),
                error: None,
                images: if i == 24 {
                    Some(vec![ChatImageAttachment {
                        id: "att-1".to_string(),
                        file_name: "frame.png".to_string(),
                        relative_path: ".ai-editor/attachments/att-1.png".to_string(),
                        absolute_path: "/tmp/frame.png".to_string(),
                        mime_type: "image/png".to_string(),
                        size_bytes: 512,
                        created_at: "2026-12-27T00:00:00Z".to_string(),
                    }])
                } else {
                    None
                },
                selected_object: if i == 24 {
                    Some(SelectedObjectRef {
                        clip_id: "clip-9".to_string(),
                        name: "Hero Title".to_string(),
                        strip_type: StripType::Motion,
                        track_id: "track-motion".to_string(),
                        track_name: None,
                        motion_module: None,
                    })
                } else {
                    None
                },
                reference_video_name: None,
                timestamp: format!("2026-12-27T00:00:{i:02}Z"),
            });
        }

        let md = build_conversation_markdown(&entries);
        assert!(md.contains("Showing the most recent 20 of 25 saved turns"));
        assert!(!md.contains("Message number 1\n"));
        assert!(!md.contains("Message number 5\n"));
        assert!(md.contains("Message number 6"));
        assert!(md.contains("opencode / sonnet"));
        assert!(md.contains("claude / sonnet"));
        assert!(md.contains("Selected Object: \"Hero Title\" (`clip-9`, motion)"));
        assert!(md.contains("`.ai-editor/attachments/att-1.png` (frame.png)"));
        assert!(md.contains("... [truncated]"));
    }

    #[test]
    fn conversation_markdown_scrubs_configured_secrets_and_aizasy_keys() {
        let aizasy_key = "AIzaSyCONVERSATION_LEAK_CHECK_9999";
        let custom_secret = "configured-secret-non-aizasy-4242";
        let entry = AgentHistoryEntry {
            id: "msg-1".to_string(),
            run_id: Some("run-1".to_string()),
            role: AgentHistoryRole::User,
            content: format!("Check {aizasy_key} and {custom_secret}"),
            provider_id: Some(AiProviderId::Claude),
            model: None,
            status: Some(AgentHistoryStatus::Error),
            error: Some(format!("Error with {aizasy_key} and {custom_secret}")),
            images: None,
            selected_object: None,
            reference_video_name: None,
            timestamp: "2026-12-27T00:00:00Z".to_string(),
        };

        let md = build_conversation_markdown_with_secrets(&[entry], &[custom_secret.to_string()]);
        assert!(!md.contains(aizasy_key));
        assert!(!md.contains(custom_secret));
        assert!(md.contains("[REDACTED]"));
    }

    #[test]
    fn attached_images_are_capped_to_chat_image_max_count() {
        use crate::models::agent::ChatImageAttachment;

        let mut request = sample_request();
        request.images = Some(
            (1..=6)
                .map(|i| ChatImageAttachment {
                    id: format!("att-{i}"),
                    file_name: format!("img-{i}.png"),
                    relative_path: format!(".ai-editor/attachments/att-{i}.png"),
                    absolute_path: format!("/tmp/demo/.ai-editor/attachments/att-{i}.png"),
                    mime_type: "image/png".to_string(),
                    size_bytes: 100,
                    created_at: "2026-12-27T00:00:00Z".to_string(),
                })
                .collect(),
        );
        let md = build_context_markdown_with_tts(&request, false);
        for i in 1..=CHAT_IMAGE_MAX_COUNT {
            assert!(md.contains(&format!("att-{i}.png")), "missing image {i}");
        }
        assert!(!md.contains("att-5.png"));
        assert!(!md.contains("att-6.png"));
    }
}
