//! Two-pane searchable Application Settings modal backed by `anakot-settings`.
//!
//! Layout adapts smoothly between desktop (left category rail) and narrow
//! viewports (`< 640px`, top category strip). Every preference row is driven
//! from [`PreferenceMeta`] and strictly skips entries with `implemented == false`
//! so no dead or placeholder control is ever rendered.

use crate::cache_manager::{CacheBucketKind, CacheConfirmTarget, CacheManagerState};
use crate::state::{EditorState, FileDialogTarget};
use crate::ui_updater::UpdaterUiPhase;
use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_settings::{
    matches_words, parse_hex_color, visible_in_category, ControlKind, PreferenceCategory,
    PreferenceGroup, PreferenceId, PreferenceMeta, PreferenceSource, PreferenceValue,
};
use anakot_tts::TtsKeySource;
use anakot_ui::theme;
use anakot_ui::{
    draw_choice_popover, draw_choice_row, draw_color_field, draw_icon, draw_icon_button,
    draw_modal_frame, draw_numeric_spinner, draw_path_row, draw_scrollbar,
    draw_settings_section_header, draw_status_row, draw_text_button, draw_text_input_ex,
    draw_toggle_switch, ButtonTone, HitMap, Icon, InputState, KeyAction, StatusTone, TextAlign,
    TextEditState, TextRenderer, TextStyle,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

/// Pick the first category that currently has implemented preferences so the
/// Settings dialog always opens on populated content.
pub fn default_initial_category() -> PreferenceCategory {
    PreferenceCategory::ALL
        .into_iter()
        .find(|&cat| visible_in_category(cat).next().is_some())
        .unwrap_or(PreferenceCategory::General)
}

fn category_icon(cat: PreferenceCategory) -> Icon {
    match cat {
        PreferenceCategory::Appearance => Icon::Palette,
        PreferenceCategory::General => Icon::Sliders,
        PreferenceCategory::Performance => Icon::Bolt,
        PreferenceCategory::Cache => Icon::Trash,
        PreferenceCategory::Integrations => Icon::Link,
        PreferenceCategory::Trust => Icon::Lock,
    }
}

/// Live background probe status for the configured or auto-detected FFmpeg binary.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum FfmpegProbeState {
    #[default]
    Idle,
    Checking,
    Available {
        path: PathBuf,
        version: String,
    },
    Unavailable(String),
}

/// Interactive state of the Settings modal.
#[derive(Debug)]
pub struct SettingsUiState {
    pub active_category: PreferenceCategory,
    pub search_edit: TextEditState,
    pub scroll_y: f32,
    pub scrollbar_dragging: bool,
    pub scrollbar_drag_grab_y: f32,
    /// Open choice popover (`(preference_id, trigger_rect)`), drawn outside clip.
    pub open_choice: Option<(PreferenceId, UiRect)>,
    /// Uncommitted text drafts for numeric, color, font, and path fields.
    pub drafts: HashMap<PreferenceId, TextEditState>,
    /// Inline validation errors keyed by preference id.
    pub errors: HashMap<PreferenceId, String>,
    /// Footer status message (e.g. `"Changes save automatically"` or save error).
    pub save_status: String,
    /// Field id to focus on the next frame (e.g. `"settings:search"` on `Ctrl+F`).
    pub pending_focus_field: Option<String>,
    /// Previously focused preference text input, used to commit drafts on blur.
    prev_focused_pref: Option<PreferenceId>,
    last_search_text: String,
    /// Gemini BYOK editor state (always masked; cleared on save/cancel/close).
    pub gemini_key_editing: bool,
    pub gemini_key_edit: TextEditState,
    pub gemini_key_error: Option<String>,
    /// Background FFmpeg `-version` probe state.
    pub ffmpeg_probe: FfmpegProbeState,
    ffmpeg_probe_rx: Option<Receiver<(u64, FfmpegProbeState)>>,
    ffmpeg_probe_gen: u64,
    /// Background Anakot cache scanner & safe clearer.
    pub cache: CacheManagerState,
}

impl Clone for SettingsUiState {
    fn clone(&self) -> Self {
        Self {
            active_category: self.active_category,
            search_edit: self.search_edit.clone(),
            scroll_y: self.scroll_y,
            scrollbar_dragging: self.scrollbar_dragging,
            scrollbar_drag_grab_y: self.scrollbar_drag_grab_y,
            open_choice: self.open_choice,
            drafts: self.drafts.clone(),
            errors: self.errors.clone(),
            save_status: self.save_status.clone(),
            pending_focus_field: self.pending_focus_field.clone(),
            prev_focused_pref: self.prev_focused_pref,
            last_search_text: self.last_search_text.clone(),
            gemini_key_editing: self.gemini_key_editing,
            gemini_key_edit: TextEditState::new("", false),
            gemini_key_error: self.gemini_key_error.clone(),
            ffmpeg_probe: self.ffmpeg_probe.clone(),
            ffmpeg_probe_rx: None,
            ffmpeg_probe_gen: self.ffmpeg_probe_gen,
            cache: self.cache.clone(),
        }
    }
}

impl Default for SettingsUiState {
    fn default() -> Self {
        Self {
            active_category: default_initial_category(),
            search_edit: TextEditState::new("", false),
            scroll_y: 0.0,
            scrollbar_dragging: false,
            scrollbar_drag_grab_y: 0.0,
            open_choice: None,
            drafts: HashMap::new(),
            errors: HashMap::new(),
            save_status: "Changes save automatically".to_string(),
            pending_focus_field: None,
            prev_focused_pref: None,
            last_search_text: String::new(),
            gemini_key_editing: false,
            gemini_key_edit: TextEditState::new("", false),
            gemini_key_error: None,
            ffmpeg_probe: FfmpegProbeState::Idle,
            ffmpeg_probe_rx: None,
            ffmpeg_probe_gen: 0,
            cache: CacheManagerState::default(),
        }
    }
}

impl SettingsUiState {
    /// Clear transient popovers/errors when opening the Settings modal.
    pub fn on_open(&mut self) {
        self.open_choice = None;
        self.scrollbar_dragging = false;
        self.errors.clear();
        self.drafts.clear();
        self.gemini_key_edit.clear();
        self.gemini_key_editing = false;
        self.gemini_key_error = None;
        self.cache.pending_confirm = None;
        self.save_status = "Changes save automatically".to_string();
    }

    /// Clear sensitive API-key input buffers and pending destructive confirmations.
    pub fn clear_sensitive_drafts(&mut self) {
        self.gemini_key_edit.clear();
        self.gemini_key_editing = false;
        self.gemini_key_error = None;
        self.cache.pending_confirm = None;
    }

    pub fn select_category(&mut self, cat: PreferenceCategory) {
        if self.active_category != cat {
            self.active_category = cat;
            self.scroll_y = 0.0;
            self.open_choice = None;
            self.cache.pending_confirm = None;
        }
    }

    pub fn clear_search(&mut self) {
        self.search_edit.set_text("");
        self.last_search_text.clear();
        self.scroll_y = 0.0;
        self.open_choice = None;
    }

    /// Close an open choice popover if one exists. Returns `true` if handled.
    pub fn close_choice_popover(&mut self) -> bool {
        self.open_choice.take().is_some()
    }

    /// Spawn a background `<ffmpeg> -version` probe without blocking the UI thread.
    pub fn start_ffmpeg_probe(&mut self, override_path: Option<PathBuf>) {
        self.ffmpeg_probe_gen = self.ffmpeg_probe_gen.wrapping_add(1);
        let generation = self.ffmpeg_probe_gen;
        let (tx, rx) = mpsc::channel();
        self.ffmpeg_probe = FfmpegProbeState::Checking;
        self.ffmpeg_probe_rx = Some(rx);
        std::thread::spawn(move || {
            let result = match anakot_media::waveform::probe_ffmpeg_version(override_path.as_deref())
            {
                Ok((path, version)) => FfmpegProbeState::Available { path, version },
                Err(err) => FfmpegProbeState::Unavailable(err),
            };
            let _ = tx.send((generation, result));
        });
    }

    /// Async background refresh hook polled from `EditorState::tick`.
    pub fn poll_changes(&mut self) -> bool {
        let mut changed = false;

        let probe_done = self.ffmpeg_probe_rx.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(res) => Some(Some(res)),
            Err(mpsc::TryRecvError::Disconnected) => Some(None),
            Err(mpsc::TryRecvError::Empty) => None,
        });
        if let Some(res) = probe_done {
            self.ffmpeg_probe_rx = None;
            if let Some((generation, state)) = res {
                if generation == self.ffmpeg_probe_gen {
                    self.ffmpeg_probe = state;
                    changed = true;
                }
            } else if self.ffmpeg_probe == FfmpegProbeState::Checking {
                self.ffmpeg_probe = FfmpegProbeState::Unavailable("Probe interrupted".to_string());
                changed = true;
            }
        }

        if self.cache.poll() {
            changed = true;
        }

        changed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsSection {
    PrefGroup(PreferenceGroup),
    SpeechTts,
    CacheStorage,
}

impl SettingsSection {
    fn category(self) -> PreferenceCategory {
        match self {
            Self::PrefGroup(g) => g.category(),
            Self::SpeechTts => PreferenceCategory::Integrations,
            Self::CacheStorage => PreferenceCategory::Cache,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::PrefGroup(g) => g.label(),
            Self::SpeechTts => "Speech & TTS",
            Self::CacheStorage => "Local Cache",
        }
    }
}

/// Items rendered in one grouped section inside the Settings content pane.
enum SettingsItem {
    Pref(&'static PreferenceMeta),
    CodeThemePreview,
    UpdatesCard,
    McpCard,
    GeminiKeyCard,
    CliInstallCard,
    CacheSummaryCard,
    CacheBucketCard(CacheBucketKind),
    TrustSummaryCard,
    TrustedFolderCard(usize),
    TrustEmptyCard,
}

fn format_pref_text(meta: &PreferenceMeta, val: &PreferenceValue) -> String {
    match (meta.control, val) {
        (ControlKind::Integer { .. }, PreferenceValue::Int(i)) => i.to_string(),
        (ControlKind::Decimal { .. }, PreferenceValue::Float(f)) => {
            if (f - f.round()).abs() < 1e-6 {
                format!("{f:.1}")
            } else {
                let s = format!("{f:.2}");
                s.trim_end_matches('0').trim_end_matches('.').to_string()
            }
        }
        (_, PreferenceValue::Text(s)) => s.clone(),
        (_, PreferenceValue::Bool(b)) => b.to_string(),
        (_, PreferenceValue::Int(i)) => i.to_string(),
        (_, PreferenceValue::Float(f)) => f.to_string(),
    }
}

fn item_height(state: &EditorState, item: &SettingsItem) -> f32 {
    match item {
        SettingsItem::Pref(meta) => {
            if meta.id == PreferenceId::ThemeColor {
                78.0
            } else {
                match meta.control {
                    ControlKind::Path => 70.0,
                    _ => 42.0,
                }
            }
        }
        SettingsItem::CodeThemePreview => 76.0,
        SettingsItem::UpdatesCard | SettingsItem::McpCard | SettingsItem::CliInstallCard => 68.0,
        SettingsItem::GeminiKeyCard => {
            let env_active = state.tts_key_status.source == TtsKeySource::Env;
            match (state.settings_ui.gemini_key_editing, env_active) {
                (false, false) => 78.0,
                (false, true) => 98.0,
                (true, false) => 114.0,
                (true, true) => 134.0,
            }
        }
        SettingsItem::CacheSummaryCard => 72.0,
        SettingsItem::CacheBucketCard(_) => 72.0,
        SettingsItem::TrustSummaryCard => 72.0,
        SettingsItem::TrustedFolderCard(_) => 54.0,
        SettingsItem::TrustEmptyCard => 44.0,
    }
}

fn build_sections(
    active_category: PreferenceCategory,
    query: &str,
    trusted_count: usize,
) -> Vec<(SettingsSection, Vec<SettingsItem>)> {
    let trimmed = query.trim();
    let is_search = !trimmed.is_empty();
    let mut groups: Vec<(SettingsSection, Vec<SettingsItem>)> = Vec::new();
    let push_item = |groups: &mut Vec<(SettingsSection, Vec<SettingsItem>)>,
                     section: SettingsSection,
                     item: SettingsItem| {
        if let Some((_, items)) = groups.iter_mut().find(|(g, _)| *g == section) {
            items.push(item);
        } else {
            groups.push((section, vec![item]));
        }
    };

    if is_search {
        if matches_words(
            trimmed,
            &[
                "integrations",
                "gemini",
                "api",
                "key",
                "byok",
                "tts",
                "speech",
                "voiceover",
                "secrets",
            ],
        ) {
            push_item(&mut groups, SettingsSection::SpeechTts, SettingsItem::GeminiKeyCard);
        }
        for meta in anakot_settings::search(trimmed) {
            push_item(&mut groups, SettingsSection::PrefGroup(meta.group), SettingsItem::Pref(meta));
            if meta.id == PreferenceId::CodeTheme {
                push_item(
                    &mut groups,
                    SettingsSection::PrefGroup(meta.group),
                    SettingsItem::CodeThemePreview,
                );
            }
        }
        if matches_words(
            trimmed,
            &[
                "general",
                "updates",
                "software updates",
                "check for updates",
                "version",
                "release",
                "upgrade",
            ],
        ) {
            push_item(
                &mut groups,
                SettingsSection::PrefGroup(PreferenceGroup::Updates),
                SettingsItem::UpdatesCard,
            );
        }
        if matches_words(
            trimmed,
            &[
                "integrations",
                "external ai bridge",
                "mcp",
                "configure",
                "claude",
                "codex",
                "antigravity",
                "opencode",
                "bridge",
            ],
        ) {
            push_item(
                &mut groups,
                SettingsSection::PrefGroup(PreferenceGroup::AiBridge),
                SettingsItem::McpCard,
            );
        }
        if matches_words(
            trimmed,
            &[
                "integrations",
                "tools",
                "cli",
                "command line",
                "path",
                "symlink",
                "terminal",
                "install",
                "anakot",
            ],
        ) {
            push_item(
                &mut groups,
                SettingsSection::PrefGroup(PreferenceGroup::Tools),
                SettingsItem::CliInstallCard,
            );
        }
        if matches_words(
            trimmed,
            &[
                "trust",
                "trusted",
                "security",
                "folder",
                "allowlist",
                "project trust",
                "permission",
                "ai",
                "mcp",
            ],
        ) {
            push_item(
                &mut groups,
                SettingsSection::PrefGroup(PreferenceGroup::Trust),
                SettingsItem::TrustSummaryCard,
            );
            if trusted_count == 0 {
                push_item(
                    &mut groups,
                    SettingsSection::PrefGroup(PreferenceGroup::Trust),
                    SettingsItem::TrustEmptyCard,
                );
            } else {
                for idx in 0..trusted_count {
                    push_item(
                        &mut groups,
                        SettingsSection::PrefGroup(PreferenceGroup::Trust),
                        SettingsItem::TrustedFolderCard(idx),
                    );
                }
            }
        }
        if matches_words(
            trimmed,
            &["cache", "storage", "clear", "disk", "workspaces", "tts", "temp"],
        ) {
            push_item(
                &mut groups,
                SettingsSection::CacheStorage,
                SettingsItem::CacheSummaryCard,
            );
            for kind in CacheBucketKind::ALL {
                push_item(
                    &mut groups,
                    SettingsSection::CacheStorage,
                    SettingsItem::CacheBucketCard(kind),
                );
            }
        }
    } else {
        match active_category {
            PreferenceCategory::Integrations => {
                // Keep Speech & TTS and External AI Bridge above Tools so
                // MCP controls and FFmpeg path stay visible without scrolling at 1440x900.
                push_item(
                    &mut groups,
                    SettingsSection::SpeechTts,
                    SettingsItem::GeminiKeyCard,
                );
                for meta in visible_in_category(active_category)
                    .filter(|m| m.group == PreferenceGroup::AiBridge)
                {
                    push_item(
                        &mut groups,
                        SettingsSection::PrefGroup(meta.group),
                        SettingsItem::Pref(meta),
                    );
                }
                push_item(
                    &mut groups,
                    SettingsSection::PrefGroup(PreferenceGroup::AiBridge),
                    SettingsItem::McpCard,
                );
                for meta in visible_in_category(active_category)
                    .filter(|m| m.group == PreferenceGroup::Tools)
                {
                    push_item(
                        &mut groups,
                        SettingsSection::PrefGroup(meta.group),
                        SettingsItem::Pref(meta),
                    );
                }
                push_item(
                    &mut groups,
                    SettingsSection::PrefGroup(PreferenceGroup::Tools),
                    SettingsItem::CliInstallCard,
                );
            }
            PreferenceCategory::Trust => {
                for meta in visible_in_category(active_category) {
                    push_item(
                        &mut groups,
                        SettingsSection::PrefGroup(meta.group),
                        SettingsItem::Pref(meta),
                    );
                }
                push_item(
                    &mut groups,
                    SettingsSection::PrefGroup(PreferenceGroup::Trust),
                    SettingsItem::TrustSummaryCard,
                );
                if trusted_count == 0 {
                    push_item(
                        &mut groups,
                        SettingsSection::PrefGroup(PreferenceGroup::Trust),
                        SettingsItem::TrustEmptyCard,
                    );
                } else {
                    for idx in 0..trusted_count {
                        push_item(
                            &mut groups,
                            SettingsSection::PrefGroup(PreferenceGroup::Trust),
                            SettingsItem::TrustedFolderCard(idx),
                        );
                    }
                }
            }
            PreferenceCategory::Cache => {
                push_item(
                    &mut groups,
                    SettingsSection::CacheStorage,
                    SettingsItem::CacheSummaryCard,
                );
                for kind in CacheBucketKind::ALL {
                    push_item(
                        &mut groups,
                        SettingsSection::CacheStorage,
                        SettingsItem::CacheBucketCard(kind),
                    );
                }
            }
            PreferenceCategory::General => {
                for meta in visible_in_category(active_category) {
                    push_item(
                        &mut groups,
                        SettingsSection::PrefGroup(meta.group),
                        SettingsItem::Pref(meta),
                    );
                }
                push_item(
                    &mut groups,
                    SettingsSection::PrefGroup(PreferenceGroup::Updates),
                    SettingsItem::UpdatesCard,
                );
            }
            _ => {
                for meta in visible_in_category(active_category) {
                    push_item(
                        &mut groups,
                        SettingsSection::PrefGroup(meta.group),
                        SettingsItem::Pref(meta),
                    );
                    if meta.id == PreferenceId::CodeTheme {
                        push_item(
                            &mut groups,
                            SettingsSection::PrefGroup(meta.group),
                            SettingsItem::CodeThemePreview,
                        );
                    }
                }
            }
        }
    }

    groups
}

/// Whether `category` has any implemented preference currently differing from default.
fn category_has_overrides(state: &EditorState, category: PreferenceCategory) -> bool {
    visible_in_category(category).any(|m| !state.settings_store.is_default(m.id))
}

/// Render and handle the two-pane searchable Settings modal on `overlay`.
pub fn render_settings_modal(
    state: &mut EditorState,
    win: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    if state.active_modal() != crate::state::ActiveModal::Settings {
        return;
    }

    // Apply pending focus requests (e.g. `Ctrl+F` opening search).
    if let Some(fid) = state.settings_ui.pending_focus_field.take() {
        input.focus(fid);
    }

    // Intercept `Ctrl+F` inside Settings even when a field is already focused.
    if input.modifiers.primary()
        && input.keys_pressed.iter().any(|k| {
            matches!(k, KeyAction::Character(ch) if ch.eq_ignore_ascii_case("f"))
        })
    {
        input.keys_pressed.retain(|k| {
            !matches!(k, KeyAction::Character(ch) if ch.eq_ignore_ascii_case("f"))
        });
        input.focus("settings:search");
    }

    let frame = draw_modal_frame(
        overlay,
        text,
        hits,
        input,
        "settings",
        win,
        740.0,
        540.0,
        Icon::Settings,
        "Settings",
        58,
    );
    if frame.close_clicked {
        state.close_modal();
        return;
    }
    if frame.backdrop_clicked {
        if state.settings_ui.close_choice_popover() {
            return;
        }
        state.close_modal();
        return;
    }

    let card = frame.card;
    let body = frame.body;
    let narrow = card.w < 640.0;

    // 1. Category navigation (left rail on desktop, top strip when narrow).
    let (content_x, content_y, content_w) = if narrow {
        let strip_h = 38.0;
        let strip_r = UiRect::new(body.x + 10.0, body.y + 6.0, body.w - 20.0, strip_h);
        let tab_w = ((strip_r.w - (PreferenceCategory::ALL.len() as f32 - 1.0) * 4.0)
            / PreferenceCategory::ALL.len() as f32)
            .max(60.0);
        let mut tx = strip_r.x;
        for cat in PreferenceCategory::ALL {
            let r = UiRect::new(tx, strip_r.y + 4.0, tab_w, 28.0);
            let active = state.settings_ui.active_category == cat
                && state.settings_ui.search_edit.text.trim().is_empty();
            let id = format!("settings:cat:{}", cat.key());
            hits.register(&id, r, 62);
            let hov = r.contains(input.mouse_pos[0], input.mouse_pos[1]);
            let fill = if active {
                theme::active_theme().bg_active_control
            } else if hov {
                theme::active_theme().bg_input_hover
            } else {
                [0.0; 4]
            };
            let border = if active { theme::active_theme().border } else { [0.0; 4] };
            if fill[3] > 0.0 || border[3] > 0.0 {
                overlay.push_rounded_rect(r, fill, 6.0, border, if border[3] > 0.0 { 1.0 } else { 0.0 });
            }
            text.draw_label(
                overlay,
                r,
                cat.label(),
                TextStyle::ui(11.0, if active || hov { theme::active_theme().text_primary } else { theme::active_theme().text_secondary })
                    .with_align(TextAlign::Center),
            );
            if hov && input.mouse_pressed {
                state.settings_ui.select_category(cat);
                if cat == PreferenceCategory::Cache {
                    state
                        .settings_ui
                        .cache
                        .start_scan(state.project_root.as_deref());
                } else if cat == PreferenceCategory::Integrations {
                    state.refresh_tts_api_key_status();
                    state.trigger_ffmpeg_probe();
                    state.refresh_cli_install_status();
                }
                if !state.settings_ui.search_edit.text.is_empty() {
                    state.settings_ui.clear_search();
                }
            }
            tx += tab_w + 4.0;
        }
        overlay.push_line(
            [body.x + 10.0, body.y + strip_h + 6.0],
            [body.x + body.w - 10.0, body.y + strip_h + 6.0],
            1.0,
            theme::active_theme().border_subtle,
        );
        (
            body.x + 12.0,
            body.y + strip_h + 14.0,
            (body.w - 24.0).max(160.0),
        )
    } else {
        let rail_w = 176.0;
        let rail_r = UiRect::new(body.x, body.y, rail_w, body.h);
        overlay.push_rect(rail_r, theme::with_alpha(theme::active_theme().bg_canvas, 0.35));
        overlay.push_line(
            [body.x + rail_w, body.y],
            [body.x + rail_w, body.y + body.h],
            1.0,
            theme::active_theme().border_subtle,
        );

        let mut ry = body.y + 12.0;
        for cat in PreferenceCategory::ALL {
            let r = UiRect::new(body.x + 10.0, ry, rail_w - 20.0, 32.0);
            let active = state.settings_ui.active_category == cat
                && state.settings_ui.search_edit.text.trim().is_empty();
            let id = format!("settings:cat:{}", cat.key());
            hits.register(&id, r, 62);
            let hov = r.contains(input.mouse_pos[0], input.mouse_pos[1]);
            if active {
                overlay.push_rounded_rect(r, theme::active_theme().bg_elevated, 7.0, theme::active_theme().border_subtle, 1.0);
                overlay.push_rounded_rect(
                    UiRect::new(r.x + 2.0, r.y + 7.0, 3.0, r.h - 14.0),
                    theme::active_theme().accent,
                    1.5,
                    [0.0; 4],
                    0.0,
                );
            } else if hov {
                overlay.push_rounded_rect(r, theme::active_theme().bg_input_hover, 7.0, [0.0; 4], 0.0);
            }
            let ic_col = if active {
                theme::active_theme().accent_hover
            } else if hov {
                theme::active_theme().text_primary
            } else {
                theme::active_theme().text_secondary
            };
            draw_icon(
                overlay,
                text,
                category_icon(cat),
                UiRect::new(r.x + 12.0, r.y + 9.0, 14.0, 14.0),
                ic_col,
            );
            text.draw_label(
                overlay,
                UiRect::new(r.x + 32.0, r.y, r.w - 40.0, r.h),
                cat.label(),
                TextStyle::ui(12.0, if active || hov { theme::active_theme().text_primary } else { theme::active_theme().text_secondary }),
            );
            if hov && input.mouse_pressed {
                state.settings_ui.select_category(cat);
                if cat == PreferenceCategory::Cache {
                    state
                        .settings_ui
                        .cache
                        .start_scan(state.project_root.as_deref());
                } else if cat == PreferenceCategory::Integrations {
                    state.refresh_tts_api_key_status();
                    state.trigger_ffmpeg_probe();
                    state.refresh_cli_install_status();
                }
                if !state.settings_ui.search_edit.text.is_empty() {
                    state.settings_ui.clear_search();
                }
            }
            ry += 36.0;
        }

        (
            body.x + rail_w + 14.0,
            body.y + 12.0,
            (body.w - rail_w - 28.0).max(200.0),
        )
    };

    // 2. Search bar (always visible at top of content pane).
    let search_h = 32.0;
    let search_r = UiRect::new(content_x, content_y, content_w, search_h);
    let has_query = !state.settings_ui.search_edit.text.is_empty();
    let search_res = draw_text_input_ex(
        overlay,
        text,
        hits,
        input,
        "settings:search",
        search_r,
        &mut state.settings_ui.search_edit,
        "Search settings… (Ctrl+F)",
        false,
        false,
        false,
        false,
        state.time_sec,
        62,
    );
    if search_res.cancelled {
        if has_query {
            state.settings_ui.clear_search();
        } else {
            input.blur();
            state.close_modal();
            return;
        }
    }
    if has_query {
        let clear_r = UiRect::new(search_r.x + search_r.w - 28.0, search_r.y + 4.0, 24.0, 24.0);
        if draw_icon_button(
            overlay,
            text,
            hits,
            input,
            "settings:search_clear",
            clear_r,
            Icon::Close,
            ButtonTone::Subtle,
            64,
        )
        .clicked
        {
            state.settings_ui.clear_search();
        }
    } else {
        draw_icon(
            overlay,
            text,
            Icon::Search,
            UiRect::new(search_r.x + search_r.w - 23.0, search_r.y + 9.0, 14.0, 14.0),
            theme::active_theme().text_muted,
        );
    }

    if state.settings_ui.search_edit.text != state.settings_ui.last_search_text {
        state.settings_ui.last_search_text = state.settings_ui.search_edit.text.clone();
        state.settings_ui.scroll_y = 0.0;
        state.settings_ui.open_choice = None;
    }

    // 3. Scrollable content viewport + footer reservation.
    let footer_h = 46.0;
    let footer_y = body.y + body.h - footer_h;
    let viewport = UiRect::new(
        content_x,
        search_r.y + search_h + 10.0,
        content_w,
        (footer_y - 8.0 - (search_r.y + search_h + 10.0)).max(60.0),
    );

    let query = state.settings_ui.search_edit.text.clone();
    let is_search = !query.trim().is_empty();
    let trusted_entries = state.trusted_sources();
    let groups = build_sections(
        state.settings_ui.active_category,
        &query,
        trusted_entries.len(),
    );

    // Precompute total height for scrollbar clamping.
    let mut total_h = 0.0_f32;
    if !groups.is_empty() {
        for (gi, (_, items)) in groups.iter().enumerate() {
            if gi > 0 {
                total_h += 10.0;
            }
            total_h += 24.0; // section header
            for item in items {
                total_h += item_height(state, item) + 4.0;
            }
        }
        total_h += 6.0;
    }

    // When a choice popover is open, handle it first (logically) so clicks
    // inside it never click through to underlying rows or close prematurely.
    let mut choice_consumed = false;
    let mut pending_choice_update: Option<(PreferenceId, PreferenceValue)> = None;
    let mut close_choice_popover = false;
    if let Some((choice_id, anchor)) = state.settings_ui.open_choice {
        if let ControlKind::Choice { options } = choice_id.meta().control {
            // Measure hit target before drawing later so rendering stays above scroll clip.
            let row_h = 28.0;
            let pad = 5.0;
            let w = anchor.w.max(168.0).min((win.w - 16.0).max(120.0));
            let h = pad * 2.0 + options.len() as f32 * row_h;
            let px = anchor.x.clamp(win.x + 8.0, (win.x + win.w - w - 8.0).max(win.x + 8.0));
            let below_y = anchor.y + anchor.h + 4.0;
            let py = if below_y + h <= win.y + win.h - 8.0 {
                below_y
            } else {
                (anchor.y - h - 4.0).max(win.y + 8.0)
            };
            let menu_r = UiRect::new(px, py, w, h);
            if input.mouse_pressed {
                choice_consumed = true;
                if !menu_r.contains(input.mouse_pos[0], input.mouse_pos[1]) {
                    close_choice_popover = true;
                }
            }
        }
    }

    // Keep row pointer input strictly inside the visible scroll viewport (and
    // masked when a choice popover is intercepting clicks).
    let row_interactive = viewport.contains(input.mouse_pos[0], input.mouse_pos[1])
        && !choice_consumed;
    let mut row_input = input.clone();
    if !row_interactive {
        row_input.mouse_pressed = false;
        row_input.mouse_down = false;
        row_input.right_pressed = false;
        row_input.double_clicked = false;
    }

    let scroll_reserve = if total_h > viewport.h + 0.5 { 12.0 } else { 0.0 };
    let row_w = (viewport.w - scroll_reserve).max(120.0);

    let mut pending_toggle: Option<(PreferenceId, bool)> = None;
    let mut pending_set: Option<(PreferenceId, PreferenceValue)> = None;
    let mut pending_input: Option<(PreferenceId, String)> = None;
    let mut pending_reset: Option<PreferenceId> = None;
    let mut pending_open_choice: Option<(PreferenceId, UiRect)> = None;
    let mut open_mcp = false;
    let mut check_updates = false;
    let mut browse_ffmpeg = false;
    let mut gemini_save: Option<String> = None;
    let mut gemini_clear = false;
    let mut cache_refresh = false;
    let mut cache_clear_req: Option<Option<CacheBucketKind>> = None;
    let mut cli_install = false;
    let mut cli_uninstall = false;
    let mut trust_current = false;
    let mut trust_browse = false;
    let mut trust_clear_all = false;
    let mut trust_remove_path: Option<String> = None;
    let cache_busy = state.export_loading || state.tts_loading || state.settings_ui.cache.clearing;
    if cache_busy {
        state.settings_ui.cache.pending_confirm = None;
    }

    let max_scroll = (total_h - viewport.h).max(0.0);
    state.settings_ui.scroll_y = state.settings_ui.scroll_y.clamp(0.0, max_scroll);
    let mut y = viewport.y - state.settings_ui.scroll_y;

    overlay.push_clip(viewport);

    if groups.is_empty() {
        let empty_msg = if is_search {
            "No matching settings"
        } else {
            "No settings available in this section yet."
        };
        let cy = viewport.y + viewport.h * 0.36;
        text.draw_label(
            overlay,
            UiRect::new(viewport.x, cy, viewport.w, 24.0),
            empty_msg,
            TextStyle::ui_bold(13.0, theme::active_theme().text_secondary).with_align(TextAlign::Center),
        );
        if is_search {
            let btn_w = 128.0;
            let btn_r = UiRect::new(
                viewport.x + (viewport.w - btn_w) * 0.5,
                cy + 32.0,
                btn_w,
                30.0,
            );
            if draw_text_button(
                overlay,
                text,
                hits,
                &row_input,
                "settings:search_empty_clear",
                btn_r,
                "Clear Search",
                Some(Icon::Close),
                ButtonTone::Filled,
                theme::active_theme().radius_control,
                64,
            )
            .clicked
            {
                state.settings_ui.clear_search();
            }
        }
    } else {
        for (gi, (group, items)) in groups.iter().enumerate() {
            if gi > 0 {
                y += 10.0;
            }
            let heading = if is_search {
                format!("{} › {}", group.category().label(), group.label())
            } else {
                group.label().to_string()
            };
            draw_settings_section_header(
                overlay,
                text,
                UiRect::new(viewport.x, y, row_w, 22.0),
                &heading,
            );
            y += 24.0;

            for item in items {
                let h = item_height(state, item);
                let rect = UiRect::new(viewport.x, y, row_w, h);
                if rect.y + rect.h <= viewport.y || rect.y >= viewport.y + viewport.h {
                    y += h + 4.0;
                    continue;
                }
                match item {
                    SettingsItem::Pref(meta) => {
                        let id = meta.id;
                        let is_default = state.settings_store.is_default(id);
                        let pref_hit_id = format!("settings:pref:{}", meta.key);
                        let reset_hit_id = format!("settings:reset:{}", meta.key);
                        let current_val = state.settings_store.value(id).clone();

                        match meta.control {
                            ControlKind::Toggle => {
                                let value = current_val.as_bool().unwrap_or(false);
                                let hov = row_interactive
                                    && rect.contains(row_input.mouse_pos[0], row_input.mouse_pos[1]);
                                if hov {
                                    overlay.push_rounded_rect(
                                        rect,
                                        theme::active_theme().bg_input,
                                        6.0,
                                        [0.0; 4],
                                        0.0,
                                    );
                                }
                                let mut right_edge = rect.x + rect.w - 10.0;
                                let sw_r = UiRect::new(
                                    right_edge - 38.0,
                                    rect.y + (rect.h - 20.0) * 0.5,
                                    38.0,
                                    20.0,
                                );
                                right_edge = sw_r.x - 8.0;

                                let mut reset_clicked = false;
                                if !is_default {
                                    right_edge -= 22.0;
                                    let rr = UiRect::new(
                                        right_edge,
                                        rect.y + (rect.h - 22.0) * 0.5,
                                        22.0,
                                        22.0,
                                    );
                                    if draw_icon_button(
                                        overlay,
                                        text,
                                        hits,
                                        &row_input,
                                        &reset_hit_id,
                                        rr,
                                        Icon::Reset,
                                        ButtonTone::Subtle,
                                        66,
                                    )
                                    .clicked
                                    {
                                        reset_clicked = true;
                                    }
                                    right_edge -= 6.0;
                                }

                                let text_w = (right_edge - (rect.x + 10.0)).max(40.0);
                                text.draw_label(
                                    overlay,
                                    UiRect::new(rect.x + 10.0, rect.y + 5.0, text_w, 16.0),
                                    meta.label,
                                    TextStyle::ui(12.0, theme::active_theme().text_primary),
                                );
                                text.draw_label(
                                    overlay,
                                    UiRect::new(rect.x + 10.0, rect.y + 22.0, text_w, 14.0),
                                    meta.description,
                                    TextStyle::ui(10.0, theme::active_theme().text_muted),
                                );

                                // Register full visible row as toggle hit target so clicking the label works too.
                                let row_hit_w = (sw_r.x + sw_r.w - rect.x).max(40.0);
                                let visible_hit =
                                    UiRect::new(rect.x, rect.y, row_hit_w, rect.h)
                                        .intersect(viewport);
                                if visible_hit.w > 0.0 && visible_hit.h > 0.0 {
                                    hits.register(&pref_hit_id, visible_hit, 64);
                                }
                                let _ = draw_toggle_switch(
                                    overlay,
                                    hits,
                                    &row_input,
                                    &format!("{pref_hit_id}:switch"),
                                    sw_r,
                                    value,
                                    false,
                                    65,
                                );
                                if reset_clicked {
                                    pending_reset = Some(id);
                                } else if hov && row_input.mouse_pressed {
                                    pending_toggle = Some((id, !value));
                                }
                            }
                            ControlKind::Choice { options } => {
                                let cur_key = current_val.as_text().unwrap_or_default();
                                let cur_label = options
                                    .iter()
                                    .find(|o| o.key == cur_key)
                                    .map(|o| o.label)
                                    .unwrap_or(cur_key);
                                let is_open = state
                                    .settings_ui
                                    .open_choice
                                    .is_some_and(|(open_id, _)| open_id == id);
                                let resp = draw_choice_row(
                                    overlay,
                                    text,
                                    hits,
                                    &row_input,
                                    &pref_hit_id,
                                    rect,
                                    meta.label,
                                    meta.description,
                                    cur_label,
                                    is_open,
                                    !is_default,
                                    false,
                                    64,
                                );
                                if resp.reset_clicked {
                                    pending_reset = Some(id);
                                } else if resp.trigger_clicked {
                                    pending_open_choice = Some((id, resp.trigger_rect));
                                }
                            }
                            ControlKind::Integer { step, .. } => {
                                let draft = state
                                    .settings_ui
                                    .drafts
                                    .entry(id)
                                    .or_insert_with(|| {
                                        TextEditState::new(
                                            format_pref_text(meta, &current_val),
                                            false,
                                        )
                                    });
                                let err = state.settings_ui.errors.get(&id).cloned();
                                let desc = err.as_deref().unwrap_or(meta.description);
                                let resp = draw_numeric_spinner(
                                    overlay,
                                    text,
                                    hits,
                                    &mut row_input,
                                    &pref_hit_id,
                                    rect,
                                    meta.label,
                                    desc,
                                    draft,
                                    !is_default,
                                    false,
                                    err.is_some(),
                                    state.time_sec,
                                    64,
                                );
                                if resp.reset_clicked {
                                    pending_reset = Some(id);
                                } else if resp.stepped_delta != 0 {
                                    let cur = current_val.as_int().unwrap_or(0);
                                    let next = cur + step * resp.stepped_delta as i64;
                                    pending_set = Some((id, PreferenceValue::Int(next)));
                                } else if resp.committed {
                                    pending_input = Some((id, draft.text.clone()));
                                } else if resp.reverted {
                                    draft.set_text(format_pref_text(meta, &current_val));
                                    state.settings_ui.errors.remove(&id);
                                }
                            }
                            ControlKind::Decimal { step, .. } => {
                                let draft = state
                                    .settings_ui
                                    .drafts
                                    .entry(id)
                                    .or_insert_with(|| {
                                        TextEditState::new(
                                            format_pref_text(meta, &current_val),
                                            false,
                                        )
                                    });
                                let err = state.settings_ui.errors.get(&id).cloned();
                                let desc = err.as_deref().unwrap_or(meta.description);
                                let resp = draw_numeric_spinner(
                                    overlay,
                                    text,
                                    hits,
                                    &mut row_input,
                                    &pref_hit_id,
                                    rect,
                                    meta.label,
                                    desc,
                                    draft,
                                    !is_default,
                                    false,
                                    err.is_some(),
                                    state.time_sec,
                                    64,
                                );
                                if resp.reset_clicked {
                                    pending_reset = Some(id);
                                } else if resp.stepped_delta != 0 {
                                    let cur = current_val.as_float().unwrap_or(0.0);
                                    let next = ((cur + step * resp.stepped_delta as f64) * 100.0)
                                        .round()
                                        / 100.0;
                                    pending_set = Some((id, PreferenceValue::Float(next)));
                                } else if resp.committed {
                                    pending_input = Some((id, draft.text.clone()));
                                } else if resp.reverted {
                                    draft.set_text(format_pref_text(meta, &current_val));
                                    state.settings_ui.errors.remove(&id);
                                }
                            }
                            ControlKind::Color { .. } => {
                                let draft = state
                                    .settings_ui
                                    .drafts
                                    .entry(id)
                                    .or_insert_with(|| {
                                        TextEditState::new(
                                            format_pref_text(meta, &current_val),
                                            false,
                                        )
                                    });
                                let rgba_u8 = parse_hex_color(current_val.as_text().unwrap_or("#cba6f7"))
                                    .unwrap_or([0xcb, 0xa6, 0xf7, 0xff]);
                                let swatch = [
                                    rgba_u8[0] as f32 / 255.0,
                                    rgba_u8[1] as f32 / 255.0,
                                    rgba_u8[2] as f32 / 255.0,
                                    rgba_u8[3] as f32 / 255.0,
                                ];
                                let err = state.settings_ui.errors.get(&id).cloned();
                                let desc = err.as_deref().unwrap_or(meta.description);
                                let field_rect = if id == PreferenceId::ThemeColor {
                                    UiRect::new(rect.x, rect.y, rect.w, 42.0)
                                } else {
                                    rect
                                };
                                let resp = draw_color_field(
                                    overlay,
                                    text,
                                    hits,
                                    &mut row_input,
                                    &pref_hit_id,
                                    field_rect,
                                    meta.label,
                                    desc,
                                    swatch,
                                    draft,
                                    !is_default,
                                    false,
                                    err.is_some(),
                                    state.time_sec,
                                    64,
                                );
                                if resp.reset_clicked {
                                    pending_reset = Some(id);
                                } else if resp.committed {
                                    pending_input = Some((id, draft.text.clone()));
                                } else if resp.reverted {
                                    draft.set_text(format_pref_text(meta, &current_val));
                                    state.settings_ui.errors.remove(&id);
                                }

                                // Render 8 curated accent presets under Theme Color.
                                if id == PreferenceId::ThemeColor {
                                    let presets = anakot_ui::theme::THEME_COLOR_PRESETS;
                                    let sw_size = 22.0;
                                    let gap = 8.0;
                                    let mut sx = rect.x + 10.0;
                                    let sy = rect.y + 46.0;
                                    let cur_hex = current_val.as_text().unwrap_or_default();
                                    for (pi, preset) in presets.iter().enumerate() {
                                        let sr = UiRect::new(sx, sy, sw_size, sw_size);
                                        let vis = sr.intersect(viewport);
                                        let hit_id = format!("settings:theme_preset:{pi}");
                                        if vis.w > 0.0 && vis.h > 0.0 {
                                            hits.register(&hit_id, vis, 65);
                                        }
                                        let col = [
                                            preset.rgb[0] as f32 / 255.0,
                                            preset.rgb[1] as f32 / 255.0,
                                            preset.rgb[2] as f32 / 255.0,
                                            1.0,
                                        ];
                                        let selected = cur_hex.eq_ignore_ascii_case(preset.hex);
                                        let hov = row_interactive
                                            && sr.contains(row_input.mouse_pos[0], row_input.mouse_pos[1]);
                                        let th = theme::active_theme();
                                        let border = if selected {
                                            th.text_primary
                                        } else if hov {
                                            th.text_secondary
                                        } else {
                                            th.border
                                        };
                                        overlay.push_rounded_rect(
                                            sr,
                                            col,
                                            6.0,
                                            border,
                                            if selected { 2.0 } else { 1.0 },
                                        );
                                        if selected {
                                            let ck_col = anakot_ui::theme::contrast_text_on(col);
                                            draw_icon(
                                                overlay,
                                                text,
                                                Icon::Check,
                                                UiRect::new(sr.x + 5.0, sr.y + 5.0, 12.0, 12.0),
                                                ck_col,
                                            );
                                        }
                                        if hov && row_input.mouse_pressed {
                                            pending_set = Some((
                                                id,
                                                PreferenceValue::Text(preset.hex.to_string()),
                                            ));
                                        }
                                        sx += sw_size + gap;
                                    }
                                }
                            }
                            ControlKind::Text { .. } | ControlKind::FontFamily => {
                                let draft = state
                                    .settings_ui
                                    .drafts
                                    .entry(id)
                                    .or_insert_with(|| {
                                        TextEditState::new(
                                            format_pref_text(meta, &current_val),
                                            false,
                                        )
                                    });
                                let mut right_edge = rect.x + rect.w - 8.0;
                                let input_w = 180.0_f32.min((rect.w * 0.42).max(110.0));
                                let input_r = UiRect::new(
                                    right_edge - input_w,
                                    rect.y + (rect.h - 26.0) * 0.5,
                                    input_w,
                                    26.0,
                                );
                                right_edge = input_r.x - 6.0;
                                if !is_default {
                                    right_edge -= 22.0;
                                    if draw_icon_button(
                                        overlay,
                                        text,
                                        hits,
                                        &row_input,
                                        &reset_hit_id,
                                        UiRect::new(
                                            right_edge,
                                            rect.y + (rect.h - 22.0) * 0.5,
                                            22.0,
                                            22.0,
                                        ),
                                        Icon::Reset,
                                        ButtonTone::Subtle,
                                        66,
                                    )
                                    .clicked
                                    {
                                        pending_reset = Some(id);
                                    }
                                    right_edge -= 4.0;
                                }
                                let text_w = (right_edge - (rect.x + 10.0)).max(40.0);
                                let err = state.settings_ui.errors.get(&id).cloned();
                                text.draw_label(
                                    overlay,
                                    UiRect::new(rect.x + 10.0, rect.y + 4.0, text_w, 16.0),
                                    meta.label,
                                    TextStyle::ui(12.0, theme::active_theme().text_primary),
                                );
                                text.draw_label(
                                    overlay,
                                    UiRect::new(rect.x + 10.0, rect.y + 20.0, text_w, 14.0),
                                    err.as_deref().unwrap_or(meta.description),
                                    TextStyle::ui(10.0, theme::active_theme().text_muted),
                                );
                                let edit_res = draw_text_input_ex(
                                    overlay,
                                    text,
                                    hits,
                                    &mut row_input,
                                    &pref_hit_id,
                                    input_r,
                                    draft,
                                    "",
                                    false,
                                    false,
                                    err.is_some(),
                                    false,
                                    state.time_sec,
                                    64,
                                );
                                if edit_res.submitted {
                                    pending_input = Some((id, draft.text.clone()));
                                } else if edit_res.cancelled {
                                    draft.set_text(format_pref_text(meta, &current_val));
                                    state.settings_ui.errors.remove(&id);
                                }
                            }
                            ControlKind::Path => {
                                let (badge, desc_text) = match &state.settings_ui.ffmpeg_probe {
                                    FfmpegProbeState::Idle => (None, meta.description.to_string()),
                                    FfmpegProbeState::Checking => (
                                        Some(("Checking…".to_string(), StatusTone::Neutral)),
                                        meta.description.to_string(),
                                    ),
                                    FfmpegProbeState::Available { path, version } => (
                                        Some((version.clone(), StatusTone::Ok)),
                                        format!("Resolved: {}", path.display()),
                                    ),
                                    FfmpegProbeState::Unavailable(err) => (
                                        Some(("Not found".to_string(), StatusTone::Error)),
                                        err.clone(),
                                    ),
                                };
                                let draft = state
                                    .settings_ui
                                    .drafts
                                    .entry(id)
                                    .or_insert_with(|| {
                                        TextEditState::new(
                                            format_pref_text(meta, &current_val),
                                            false,
                                        )
                                    });
                                let badge_ref = badge.as_ref().map(|(s, t)| (s.as_str(), *t));
                                let resp = draw_path_row(
                                    overlay,
                                    text,
                                    hits,
                                    &mut row_input,
                                    &pref_hit_id,
                                    rect,
                                    meta.label,
                                    &desc_text,
                                    draft,
                                    "Auto-detect",
                                    badge_ref,
                                    !is_default,
                                    false,
                                    state.time_sec,
                                    64,
                                );
                                if resp.reset_clicked || resp.clear_clicked {
                                    pending_reset = Some(id);
                                } else if resp.browse_clicked && id == PreferenceId::FfmpegBinaryPath
                                {
                                    browse_ffmpeg = true;
                                } else if resp.committed {
                                    pending_input = Some((id, draft.text.clone()));
                                }
                            }
                        }
                    }
                    SettingsItem::CodeThemePreview => {
                        let preview_rect = UiRect::new(
                            rect.x + 10.0,
                            rect.y + 4.0,
                            (rect.w - 20.0).max(60.0),
                            (rect.h - 8.0).max(40.0),
                        );
                        crate::code_highlight::draw_highlighted_code_block(
                            overlay,
                            text,
                            preview_rect,
                            crate::code_highlight::CODE_THEME_SAMPLE,
                            3,
                            10.5,
                            state.code_theme(),
                        );
                    }
                    SettingsItem::CliInstallCard => {
                        let th = theme::active_theme();
                        overlay.push_rounded_rect(
                            rect,
                            th.bg_canvas,
                            th.radius_control,
                            th.border_subtle,
                            th.border_width,
                        );
                        let (status_line, tone, primary_btn, show_remove) =
                            match &state.cli_install_status {
                                crate::cli_installer::CliInstallStatus::Installed {
                                    link_path,
                                    on_path,
                                    is_symlink,
                                    ..
                                } => {
                                    let msg = if *on_path {
                                        format!("Installed ({})", link_path.display())
                                    } else {
                                        format!(
                                            "Linked ({}) — add folder to PATH",
                                            link_path.display()
                                        )
                                    };
                                    let tone = if *on_path {
                                        StatusTone::Ok
                                    } else {
                                        StatusTone::Warn
                                    };
                                    (msg, tone, None, *is_symlink)
                                }
                                crate::cli_installer::CliInstallStatus::Outdated {
                                    link_path,
                                    is_symlink,
                                    ..
                                } => (
                                    format!("Points to another build ({})", link_path.display()),
                                    StatusTone::Warn,
                                    if *is_symlink {
                                        Some("Update Symlink")
                                    } else {
                                        None
                                    },
                                    *is_symlink,
                                ),
                                crate::cli_installer::CliInstallStatus::NotInstalled {
                                    target_link,
                                } => (
                                    format!("Not installed ({})", target_link.display()),
                                    StatusTone::Neutral,
                                    Some("Install CLI"),
                                    false,
                                ),
                                crate::cli_installer::CliInstallStatus::Unavailable(err) => (
                                    err.clone(),
                                    StatusTone::Error,
                                    None,
                                    false,
                                ),
                            };
                        let tx = rect.x + 12.0;
                        let mut right_edge = rect.x + rect.w - 10.0;
                        if show_remove {
                            let rw = 76.0;
                            right_edge -= rw;
                            if draw_text_button(
                                overlay,
                                text,
                                hits,
                                &row_input,
                                "settings:cli:uninstall",
                                UiRect::new(right_edge, rect.y + 20.0, rw, 28.0),
                                "Remove",
                                Some(Icon::Trash),
                                ButtonTone::Filled,
                                th.radius_control,
                                64,
                            )
                            .clicked
                            {
                                cli_uninstall = true;
                            }
                            right_edge -= 6.0;
                        }
                        if let Some(label) = primary_btn {
                            let bw = if label.len() > 12 { 116.0 } else { 94.0 };
                            right_edge -= bw;
                            if draw_text_button(
                                overlay,
                                text,
                                hits,
                                &row_input,
                                "settings:cli:install",
                                UiRect::new(right_edge, rect.y + 20.0, bw, 28.0),
                                label,
                                Some(Icon::Link),
                                ButtonTone::AccentOutline,
                                th.radius_control,
                                64,
                            )
                            .clicked
                            {
                                cli_install = true;
                            }
                            right_edge -= 8.0;
                        } else if !show_remove
                            && matches!(
                                state.cli_install_status,
                                crate::cli_installer::CliInstallStatus::Installed {
                                    is_symlink: false,
                                    ..
                                } | crate::cli_installer::CliInstallStatus::Outdated {
                                    is_symlink: false,
                                    ..
                                }
                            )
                        {
                            let badge_w = 122.0;
                            right_edge -= badge_w;
                            text.draw_label(
                                overlay,
                                UiRect::new(right_edge, rect.y + 20.0, badge_w, 28.0),
                                "Managed externally",
                                TextStyle::ui(10.0, th.text_muted).with_align(TextAlign::Center),
                            );
                            right_edge -= 8.0;
                        }
                        let text_w = (right_edge - tx).max(60.0);
                        text.draw_label(
                            overlay,
                            UiRect::new(tx, rect.y + 9.0, text_w, 16.0),
                            "Anakot CLI (PATH Symlink)",
                            TextStyle::ui_bold(12.0, th.text_primary),
                        );
                        text.draw_label(
                            overlay,
                            UiRect::new(tx, rect.y + 26.0, text_w, 14.0),
                            "Symlinks `anakot` into ~/.local/bin without overwriting external binaries.",
                            TextStyle::ui(10.0, th.text_secondary),
                        );
                        overlay.push_circle(tx + 4.0, rect.y + 50.0, 3.0, tone.color(), [0.0; 4], 0.0);
                        text.draw_label(
                            overlay,
                            UiRect::new(tx + 12.0, rect.y + 43.0, (text_w - 12.0).max(40.0), 14.0),
                            &status_line,
                            TextStyle::ui(10.0, tone.color()),
                        );
                    }
                    SettingsItem::TrustSummaryCard => {
                        let th = theme::active_theme();
                        overlay.push_rounded_rect(
                            rect,
                            th.bg_canvas,
                            th.radius_control,
                            th.border_subtle,
                            th.border_width,
                        );
                        let (status_line, tone, can_trust_current) = match &state.project_root {
                            None => (
                                "Demo session (no disk folder to trust)".to_string(),
                                StatusTone::Neutral,
                                false,
                            ),
                            Some(root) => {
                                if state.settings_store.is_path_trusted(root) {
                                    (
                                        format!("Current project trusted: {}", root.display()),
                                        StatusTone::Ok,
                                        false,
                                    )
                                } else {
                                    (
                                        format!("Current project untrusted: {}", root.display()),
                                        if state.require_project_trust() {
                                            StatusTone::Warn
                                        } else {
                                            StatusTone::Neutral
                                        },
                                        true,
                                    )
                                }
                            }
                        };
                        let tx = rect.x + 12.0;
                        let mut right_edge = rect.x + rect.w - 10.0;
                        if !trusted_entries.is_empty() {
                            let cw = 76.0;
                            right_edge -= cw;
                            if draw_text_button(
                                overlay,
                                text,
                                hits,
                                &row_input,
                                "settings:trust:clear_all",
                                UiRect::new(right_edge, rect.y + 22.0, cw, 28.0),
                                "Clear All",
                                Some(Icon::Trash),
                                ButtonTone::Filled,
                                th.radius_control,
                                64,
                            )
                            .clicked
                            {
                                trust_clear_all = true;
                            }
                            right_edge -= 6.0;
                        }
                        let add_w = 104.0;
                        right_edge -= add_w;
                        if draw_text_button(
                            overlay,
                            text,
                            hits,
                            &row_input,
                            "settings:trust:add",
                            UiRect::new(right_edge, rect.y + 22.0, add_w, 28.0),
                            "Add Folder…",
                            Some(Icon::FolderPlus),
                            ButtonTone::Filled,
                            th.radius_control,
                            64,
                        )
                        .clicked
                        {
                            trust_browse = true;
                        }
                        right_edge -= 6.0;
                        if can_trust_current {
                            let cur_w = 106.0;
                            right_edge -= cur_w;
                            if draw_text_button(
                                overlay,
                                text,
                                hits,
                                &row_input,
                                "settings:trust:current",
                                UiRect::new(right_edge, rect.y + 22.0, cur_w, 28.0),
                                "Trust Current",
                                Some(Icon::Check),
                                ButtonTone::Accent,
                                th.radius_control,
                                64,
                            )
                            .clicked
                            {
                                trust_current = true;
                            }
                            right_edge -= 8.0;
                        } else {
                            right_edge -= 2.0;
                        }
                        let text_w = (right_edge - tx).max(60.0);
                        text.draw_label(
                            overlay,
                            UiRect::new(tx, rect.y + 10.0, text_w, 16.0),
                            "Trusted Project Folders",
                            TextStyle::ui_bold(12.5, th.text_primary),
                        );
                        text.draw_label(
                            overlay,
                            UiRect::new(tx, rect.y + 28.0, text_w, 14.0),
                            "Subfolders inherit trust automatically when Project Trust is enabled.",
                            TextStyle::ui(10.0, th.text_secondary),
                        );
                        overlay.push_circle(tx + 4.0, rect.y + 52.0, 3.0, tone.color(), [0.0; 4], 0.0);
                        text.draw_label(
                            overlay,
                            UiRect::new(tx + 12.0, rect.y + 45.0, (text_w - 12.0).max(40.0), 14.0),
                            &status_line,
                            TextStyle::ui(10.0, tone.color()),
                        );
                    }
                    SettingsItem::TrustedFolderCard(idx) => {
                        if let Some(entry) = trusted_entries.get(*idx) {
                            let th = theme::active_theme();
                            overlay.push_rounded_rect(
                                rect,
                                th.bg_canvas,
                                th.radius_control,
                                th.border_subtle,
                                th.border_width,
                            );
                            draw_icon(
                                overlay,
                                text,
                                Icon::Folder,
                                UiRect::new(rect.x + 12.0, rect.y + 19.0, 15.0, 15.0),
                                th.accent_hover,
                            );
                            let rm_w = 78.0;
                            let rm_r = UiRect::new(
                                rect.x + rect.w - 10.0 - rm_w,
                                rect.y + 13.0,
                                rm_w,
                                28.0,
                            );
                            let tx = rect.x + 34.0;
                            let text_w = (rm_r.x - 8.0 - tx).max(40.0);
                            text.draw_label(
                                overlay,
                                UiRect::new(tx, rect.y + 10.0, text_w, 16.0),
                                &entry.label,
                                TextStyle::ui_bold(12.0, th.text_primary),
                            );
                            text.draw_label(
                                overlay,
                                UiRect::new(tx, rect.y + 28.0, text_w, 14.0),
                                &entry.path,
                                TextStyle::mono(9.5, th.text_muted),
                            );
                            if draw_text_button(
                                overlay,
                                text,
                                hits,
                                &row_input,
                                &format!("settings:trust:remove:{idx}"),
                                rm_r,
                                "Remove",
                                Some(Icon::Trash),
                                ButtonTone::Filled,
                                th.radius_control,
                                64,
                            )
                            .clicked
                            {
                                trust_remove_path = Some(entry.path.clone());
                            }
                        }
                    }
                    SettingsItem::TrustEmptyCard => {
                        let th = theme::active_theme();
                        overlay.push_rounded_rect(
                            rect,
                            th.bg_canvas,
                            th.radius_control,
                            th.border_subtle,
                            th.border_width,
                        );
                        text.draw_label(
                            overlay,
                            UiRect::new(rect.x + 12.0, rect.y, (rect.w - 24.0).max(40.0), rect.h),
                            "No trusted folders yet. Add a project folder or click Trust Current above.",
                            TextStyle::ui(10.5, th.text_muted).with_align(TextAlign::Center),
                        );
                    }
                    SettingsItem::GeminiKeyCard => {
                        let th = theme::active_theme();
                        overlay.push_rounded_rect(
                            rect,
                            th.bg_canvas,
                            th.radius_control,
                            th.border_subtle,
                            th.border_width,
                        );
                        let env_active = state.tts_key_status.source == TtsKeySource::Env;
                        let (status_line, tone) = match state.tts_key_status.source {
                            TtsKeySource::Env => {
                                let masked = state
                                    .tts_key_status
                                    .masked_key
                                    .as_deref()
                                    .unwrap_or("...");
                                (format!("Using GEMINI_API_KEY env ({masked})"), StatusTone::Warn)
                            }
                            TtsKeySource::SecretsFile => {
                                let masked = state
                                    .tts_key_status
                                    .masked_key
                                    .as_deref()
                                    .unwrap_or("...");
                                (format!("Configured via secrets.json ({masked})"), StatusTone::Ok)
                            }
                            TtsKeySource::None => (
                                "Not configured — required for Text-to-Speech".to_string(),
                                StatusTone::Neutral,
                            ),
                        };

                        let tx = rect.x + 12.0;
                        let mut right_edge = rect.x + rect.w - 10.0;
                        if !state.settings_ui.gemini_key_editing {
                            if state.tts_saved_key_present {
                                let cw = 64.0;
                                right_edge -= cw;
                                if draw_text_button(
                                    overlay,
                                    text,
                                    hits,
                                    &row_input,
                                    "settings:gemini_key_clear_btn",
                                    UiRect::new(right_edge, rect.y + 12.0, cw, 26.0),
                                    "Clear",
                                    None,
                                    ButtonTone::Filled,
                                    th.radius_control,
                                    64,
                                )
                                .clicked
                                {
                                    gemini_clear = true;
                                }
                                right_edge -= 6.0;
                            }
                            let edit_label = if state.tts_saved_key_present {
                                "Change Key"
                            } else {
                                "Set Key"
                            };
                            let ew = if state.tts_saved_key_present { 94.0 } else { 78.0 };
                            right_edge -= ew;
                            if draw_text_button(
                                overlay,
                                text,
                                hits,
                                &row_input,
                                "settings:gemini_key_edit_btn",
                                UiRect::new(right_edge, rect.y + 12.0, ew, 26.0),
                                edit_label,
                                None,
                                ButtonTone::AccentOutline,
                                th.radius_control,
                                64,
                            )
                            .clicked
                            {
                                state.settings_ui.gemini_key_editing = true;
                                state.settings_ui.gemini_key_edit.clear();
                                state.settings_ui.gemini_key_error = None;
                                row_input.focus("settings:gemini_key_input");
                            }
                            right_edge -= 8.0;
                        }

                        let text_w = (right_edge - tx).max(60.0);
                        text.draw_label(
                            overlay,
                            UiRect::new(tx, rect.y + 8.0, text_w, 16.0),
                            "Gemini API Key (BYOK)",
                            TextStyle::ui_bold(12.0, th.text_primary),
                        );
                        text.draw_label(
                            overlay,
                            UiRect::new(tx, rect.y + 25.0, text_w, 14.0),
                            "Stored locally in secrets.json (0600). Never written to settings.json.",
                            TextStyle::ui(10.0, th.text_secondary),
                        );
                        overlay.push_circle(tx + 4.0, rect.y + 49.0, 3.0, tone.color(), [0.0; 4], 0.0);
                        text.draw_label(
                            overlay,
                            UiRect::new(tx + 12.0, rect.y + 42.0, (rect.w - 34.0).max(40.0), 14.0),
                            &status_line,
                            TextStyle::ui(10.5, tone.color()),
                        );

                        let mut sub_y = rect.y + 59.0;
                        if env_active {
                            text.draw_label(
                                overlay,
                                UiRect::new(tx, sub_y, (rect.w - 24.0).max(40.0), 14.0),
                                "GEMINI_API_KEY environment variable takes precedence over saved key.",
                                TextStyle::ui(9.5, th.status_warn),
                            );
                            sub_y += 18.0;
                        }

                        if state.settings_ui.gemini_key_editing {
                            let cancel_w = 64.0;
                            let save_w = 60.0;
                            let cancel_r =
                                UiRect::new(rect.x + rect.w - 10.0 - cancel_w, sub_y + 2.0, cancel_w, 26.0);
                            let save_r =
                                UiRect::new(cancel_r.x - 6.0 - save_w, sub_y + 2.0, save_w, 26.0);
                            let input_r = UiRect::new(
                                tx,
                                sub_y + 2.0,
                                (save_r.x - 6.0 - tx).max(80.0),
                                26.0,
                            );
                            let has_err = state.settings_ui.gemini_key_error.is_some();
                            let res = draw_text_input_ex(
                                overlay,
                                text,
                                hits,
                                &mut row_input,
                                "settings:gemini_key_input",
                                input_r,
                                &mut state.settings_ui.gemini_key_edit,
                                "Paste Gemini API key…",
                                false,
                                false,
                                has_err,
                                true, // Always masked, no reveal toggle
                                state.time_sec,
                                64,
                            );
                            if res.submitted {
                                gemini_save = Some(state.settings_ui.gemini_key_edit.text.clone());
                            } else if res.cancelled {
                                state.settings_ui.gemini_key_edit.clear();
                                state.settings_ui.gemini_key_editing = false;
                                state.settings_ui.gemini_key_error = None;
                            }
                            if draw_text_button(
                                overlay,
                                text,
                                hits,
                                &row_input,
                                "settings:gemini_key_save_btn",
                                save_r,
                                "Save",
                                None,
                                ButtonTone::Accent,
                                th.radius_control,
                                64,
                            )
                            .clicked
                            {
                                gemini_save = Some(state.settings_ui.gemini_key_edit.text.clone());
                            }
                            if draw_text_button(
                                overlay,
                                text,
                                hits,
                                &row_input,
                                "settings:gemini_key_cancel_btn",
                                cancel_r,
                                "Cancel",
                                None,
                                ButtonTone::Filled,
                                th.radius_control,
                                64,
                            )
                            .clicked
                            {
                                state.settings_ui.gemini_key_edit.clear();
                                state.settings_ui.gemini_key_editing = false;
                                state.settings_ui.gemini_key_error = None;
                            }
                            if let Some(ref err) = state.settings_ui.gemini_key_error {
                                text.draw_label(
                                    overlay,
                                    UiRect::new(tx, sub_y + 30.0, (rect.w - 24.0).max(40.0), 14.0),
                                    err,
                                    TextStyle::ui(9.5, th.status_err),
                                );
                            }
                        } else if let Some(ref err) = state.settings_ui.gemini_key_error {
                            text.draw_label(
                                overlay,
                                UiRect::new(tx, sub_y, (rect.w - 24.0).max(40.0), 14.0),
                                err,
                                TextStyle::ui(9.5, th.status_err),
                            );
                        }
                    }
                    SettingsItem::CacheSummaryCard => {
                        let th = theme::active_theme();
                        overlay.push_rounded_rect(
                            rect,
                            th.bg_canvas,
                            th.radius_control,
                            th.border_subtle,
                            th.border_width,
                        );
                        let (summary_text, tone) = if state.settings_ui.cache.clearing {
                            ("Clearing cache…".to_string(), StatusTone::Warn)
                        } else if state.export_loading || state.tts_loading {
                            (
                                "Disabled while export or TTS synthesis is active".to_string(),
                                StatusTone::Warn,
                            )
                        } else if let Some((ref msg, is_err)) = state.settings_ui.cache.last_message
                        {
                            (
                                msg.clone(),
                                if is_err {
                                    StatusTone::Error
                                } else {
                                    StatusTone::Ok
                                },
                            )
                        } else if state.settings_ui.cache.scanning {
                            ("Scanning cache directories…".to_string(), StatusTone::Neutral)
                        } else if let Some(ref rep) = state.settings_ui.cache.report {
                            (
                                format!(
                                    "{} across {} {}",
                                    crate::cache_manager::format_bytes(rep.total_bytes),
                                    rep.total_files,
                                    if rep.total_files == 1 { "file" } else { "files" }
                                ),
                                StatusTone::Ok,
                            )
                        } else {
                            ("Click Refresh to measure cache usage".to_string(), StatusTone::Neutral)
                        };

                        let tx = rect.x + 12.0;
                        let mut right_edge = rect.x + rect.w - 10.0;
                        let confirming_all = state.settings_ui.cache.pending_confirm
                            == Some(CacheConfirmTarget::All);
                        let can_clear_all = !cache_busy
                            && state
                                .settings_ui
                                .cache
                                .report
                                .as_ref()
                                .is_some_and(|r| r.total_files > 0 || r.total_bytes > 0);
                        if confirming_all && !cache_busy {
                            let cancel_w = 64.0;
                            right_edge -= cancel_w;
                            if draw_text_button(
                                overlay,
                                text,
                                hits,
                                &row_input,
                                "settings:cache:cancel",
                                UiRect::new(right_edge, rect.y + 22.0, cancel_w, 28.0),
                                "Cancel",
                                None,
                                ButtonTone::Filled,
                                th.radius_control,
                                64,
                            )
                            .clicked
                            {
                                state.settings_ui.cache.pending_confirm = None;
                            }
                            right_edge -= 6.0;
                            let confirm_w = 104.0;
                            right_edge -= confirm_w;
                            if draw_text_button(
                                overlay,
                                text,
                                hits,
                                &row_input,
                                "settings:cache:confirm_all",
                                UiRect::new(right_edge, rect.y + 22.0, confirm_w, 28.0),
                                "Confirm Clear",
                                Some(Icon::Trash),
                                ButtonTone::Accent,
                                th.radius_control,
                                64,
                            )
                            .clicked
                            {
                                cache_clear_req = Some(None);
                            }
                            right_edge -= 8.0;
                        } else {
                            let clr_w = 122.0;
                            right_edge -= clr_w;
                            let resp = draw_text_button(
                                overlay,
                                text,
                                hits,
                                &row_input,
                                "settings:cache:clear_all",
                                UiRect::new(right_edge, rect.y + 22.0, clr_w, 28.0),
                                "Clear All Cache",
                                Some(Icon::Trash),
                                if can_clear_all {
                                    ButtonTone::Filled
                                } else {
                                    ButtonTone::Subtle
                                },
                                th.radius_control,
                                64,
                            );
                            if resp.clicked && can_clear_all {
                                state.settings_ui.cache.pending_confirm =
                                    Some(CacheConfirmTarget::All);
                            }
                            right_edge -= 6.0;
                            let ref_w = 78.0;
                            right_edge -= ref_w;
                            let ref_resp = draw_text_button(
                                overlay,
                                text,
                                hits,
                                &row_input,
                                "settings:cache:refresh",
                                UiRect::new(right_edge, rect.y + 22.0, ref_w, 28.0),
                                "Refresh",
                                Some(Icon::Reset),
                                if cache_busy {
                                    ButtonTone::Subtle
                                } else {
                                    ButtonTone::Filled
                                },
                                th.radius_control,
                                64,
                            );
                            if ref_resp.clicked && !cache_busy {
                                cache_refresh = true;
                            }
                            right_edge -= 8.0;
                        }

                        let text_w = (right_edge - tx).max(60.0);
                        text.draw_label(
                            overlay,
                            UiRect::new(tx, rect.y + 10.0, text_w, 16.0),
                            "Anakot Cache Storage",
                            TextStyle::ui_bold(12.5, th.text_primary),
                        );
                        text.draw_label(
                            overlay,
                            UiRect::new(tx, rect.y + 28.0, text_w, 14.0),
                            "Only Anakot-owned temporary folders are scanned or cleared.",
                            TextStyle::ui(10.0, th.text_secondary),
                        );
                        overlay.push_circle(tx + 4.0, rect.y + 52.0, 3.0, tone.color(), [0.0; 4], 0.0);
                        text.draw_label(
                            overlay,
                            UiRect::new(tx + 12.0, rect.y + 45.0, (text_w - 12.0).max(40.0), 14.0),
                            &summary_text,
                            TextStyle::ui(10.5, tone.color()),
                        );
                    }
                    SettingsItem::CacheBucketCard(kind) => {
                        let th = theme::active_theme();
                        overlay.push_rounded_rect(
                            rect,
                            th.bg_canvas,
                            th.radius_control,
                            th.border_subtle,
                            th.border_width,
                        );
                        let bucket = state
                            .settings_ui
                            .cache
                            .report
                            .as_ref()
                            .and_then(|r| r.buckets.iter().find(|b| b.kind == *kind));
                        let (path_label, metric_label, tone, has_files) = match bucket {
                            Some(b) => {
                                let p_str = b
                                    .path
                                    .as_ref()
                                    .map(|p| p.display().to_string())
                                    .unwrap_or_else(|| "No disk-backed project open".to_string());
                                if let Some(ref err) = b.error {
                                    (p_str, err.clone(), StatusTone::Error, false)
                                } else if b.path.is_none() {
                                    (p_str, "Unavailable in demo mode".to_string(), StatusTone::Neutral, false)
                                } else if !b.exists || (b.bytes == 0 && b.file_count == 0) {
                                    (p_str, "Empty (0 B)".to_string(), StatusTone::Neutral, false)
                                } else {
                                    (
                                        p_str,
                                        format!(
                                            "{} ({} {})",
                                            crate::cache_manager::format_bytes(b.bytes),
                                            b.file_count,
                                            if b.file_count == 1 { "file" } else { "files" }
                                        ),
                                        StatusTone::Ok,
                                        true,
                                    )
                                }
                            }
                            None => (
                                kind.description().to_string(),
                                if state.settings_ui.cache.scanning {
                                    "Scanning…".to_string()
                                } else {
                                    "Not scanned yet".to_string()
                                },
                                StatusTone::Neutral,
                                false,
                            ),
                        };

                        let tx = rect.x + 12.0;
                        let mut right_edge = rect.x + rect.w - 10.0;
                        let confirming = state.settings_ui.cache.pending_confirm
                            == Some(CacheConfirmTarget::Bucket(*kind));
                        let can_clear = !cache_busy && has_files;
                        if confirming && !cache_busy {
                            let cancel_w = 64.0;
                            right_edge -= cancel_w;
                            if draw_text_button(
                                overlay,
                                text,
                                hits,
                                &row_input,
                                "settings:cache:cancel",
                                UiRect::new(right_edge, rect.y + 22.0, cancel_w, 28.0),
                                "Cancel",
                                None,
                                ButtonTone::Filled,
                                th.radius_control,
                                64,
                            )
                            .clicked
                            {
                                state.settings_ui.cache.pending_confirm = None;
                            }
                            right_edge -= 6.0;
                            let confirm_w = 82.0;
                            right_edge -= confirm_w;
                            if draw_text_button(
                                overlay,
                                text,
                                hits,
                                &row_input,
                                &format!("settings:cache:confirm:{}", kind.key()),
                                UiRect::new(right_edge, rect.y + 22.0, confirm_w, 28.0),
                                "Confirm",
                                Some(Icon::Trash),
                                ButtonTone::Accent,
                                th.radius_control,
                                64,
                            )
                            .clicked
                            {
                                cache_clear_req = Some(Some(*kind));
                            }
                            right_edge -= 8.0;
                        } else {
                            let clr_w = 78.0;
                            right_edge -= clr_w;
                            let resp = draw_text_button(
                                overlay,
                                text,
                                hits,
                                &row_input,
                                &format!("settings:cache:clear:{}", kind.key()),
                                UiRect::new(right_edge, rect.y + 22.0, clr_w, 28.0),
                                "Clear",
                                Some(Icon::Trash),
                                if can_clear {
                                    ButtonTone::Filled
                                } else {
                                    ButtonTone::Subtle
                                },
                                th.radius_control,
                                64,
                            );
                            if resp.clicked && can_clear {
                                state.settings_ui.cache.pending_confirm =
                                    Some(CacheConfirmTarget::Bucket(*kind));
                            }
                            right_edge -= 8.0;
                        }

                        let text_w = (right_edge - tx).max(60.0);
                        text.draw_label(
                            overlay,
                            UiRect::new(tx, rect.y + 9.0, text_w, 16.0),
                            kind.label(),
                            TextStyle::ui_bold(12.0, th.text_primary),
                        );
                        text.draw_label(
                            overlay,
                            UiRect::new(tx, rect.y + 26.0, text_w, 14.0),
                            &path_label,
                            TextStyle::mono(9.5, th.text_muted),
                        );
                        overlay.push_circle(tx + 4.0, rect.y + 51.0, 3.0, tone.color(), [0.0; 4], 0.0);
                        text.draw_label(
                            overlay,
                            UiRect::new(tx + 12.0, rect.y + 44.0, (text_w - 12.0).max(40.0), 14.0),
                            &metric_label,
                            TextStyle::ui(10.5, tone.color()),
                        );
                    }
                    SettingsItem::UpdatesCard => {
                        let current = state.updater.current_version.clone();
                        let (status, tone) = match &state.updater.phase {
                            UpdaterUiPhase::Idle => {
                                if let Some(rel) = &state.updater.available_badge {
                                    (format!("Update v{} available", rel.version), StatusTone::Ok)
                                } else {
                                    ("Ready to check for updates".to_string(), StatusTone::Neutral)
                                }
                            }
                            _ => (state.updater.menu_status_label(), StatusTone::Ok),
                        };
                        let busy = state.updater.is_busy();
                        if draw_status_row(
                            overlay,
                            text,
                            hits,
                            &row_input,
                            "settings:check_updates",
                            rect,
                            "Software Updates",
                            &format!("Current version: v{current}"),
                            &status,
                            tone,
                            Some(if busy { "Checking…" } else { "Check for Updates" }),
                            Some(Icon::Download),
                            ButtonTone::Accent,
                            busy,
                            64,
                        )
                        .action_clicked
                        {
                            check_updates = true;
                        }
                    }
                    SettingsItem::McpCard => {
                        let (status_line, tone) = if let Some(b) = &state.mcp_bridge {
                            (
                                format!("Listening on 127.0.0.1:{}", b.port()),
                                StatusTone::Ok,
                            )
                        } else if state.settings.mcp_enabled {
                            (
                                "Starting loopback bridge…".to_string(),
                                StatusTone::Warn,
                            )
                        } else {
                            ("Bridge disabled".to_string(), StatusTone::Neutral)
                        };
                        if draw_status_row(
                            overlay,
                            text,
                            hits,
                            &row_input,
                            "settings:open_mcp",
                            rect,
                            "Desktop AI Clients (MCP)",
                            "Connect Antigravity, Claude, Codex, and OpenCode",
                            &status_line,
                            tone,
                            Some("Configure…"),
                            Some(Icon::Link),
                            ButtonTone::AccentOutline,
                            false,
                            64,
                        )
                        .action_clicked
                        {
                            open_mcp = true;
                        }
                    }
                }
                y += h + 4.0;
            }
        }
    }

    overlay.pop_clip();

    // Propagate focus changes made inside scroll viewport back to `input`.
    if row_interactive {
        input.focused_field = row_input.focused_field;
    }

    // 4. Vertical scrollbar (rendered outside clip).
    let sb = draw_scrollbar(
        overlay,
        hits,
        input,
        "settings:scrollbar",
        viewport,
        total_h,
        state.settings_ui.scroll_y,
        state.settings_ui.scrollbar_dragging,
        &mut state.settings_ui.scrollbar_drag_grab_y,
        68,
    );
    state.settings_ui.scroll_y = sb.scroll_y;
    state.settings_ui.scrollbar_dragging = sb.dragging;

    // 5. Footer bar: Reset <Category> | Live save status | Done.
    let mut footer_input = input.clone();
    if choice_consumed {
        footer_input.mouse_pressed = false;
        footer_input.mouse_down = false;
    }
    overlay.push_line(
        [content_x, footer_y],
        [content_x + content_w, footer_y],
        1.0,
        theme::active_theme().border_subtle,
    );
    let can_reset_cat = !is_search
        && state.settings_ui.active_category != PreferenceCategory::Cache
        && category_has_overrides(state, state.settings_ui.active_category);
    let reset_label = format!("Reset {}", state.settings_ui.active_category.label());
    let reset_w = 148.0_f32.min((content_w * 0.36).max(110.0));
    if draw_text_button(
        overlay,
        text,
        hits,
        &footer_input,
        "settings:reset_category",
        UiRect::new(content_x, footer_y + 8.0, reset_w, 30.0),
        &reset_label,
        Some(Icon::Reset),
        if can_reset_cat {
            ButtonTone::Filled
        } else {
            ButtonTone::Subtle
        },
        theme::active_theme().radius_control,
        70,
    )
    .clicked
        && can_reset_cat
    {
        state.reset_settings_category(state.settings_ui.active_category);
    }

    let status_x = content_x + reset_w + 10.0;
    let status_w = (content_w - reset_w - 106.0).max(20.0);
    text.draw_label(
        overlay,
        UiRect::new(status_x, footer_y + 8.0, status_w, 30.0),
        &state.settings_ui.save_status,
        TextStyle::ui(10.0, theme::active_theme().text_muted).with_align(TextAlign::Center),
    );

    if draw_text_button(
        overlay,
        text,
        hits,
        &footer_input,
        "settings:done",
        UiRect::new(content_x + content_w - 86.0, footer_y + 8.0, 86.0, 30.0),
        "Done",
        None,
        ButtonTone::Accent,
        theme::active_theme().radius_control,
        70,
    )
    .clicked
    {
        state.close_modal();
        return;
    }

    // 6. Floating choice popover rendered last so it stays above the scroll clip.
    if let Some((choice_id, anchor)) = state.settings_ui.open_choice {
        if let ControlKind::Choice { options } = choice_id.meta().control {
            let labels: Vec<&str> = options.iter().map(|o| o.label).collect();
            let current_key = state.settings_store.text(choice_id);
            let selected_idx = options.iter().position(|o| o.key == current_key);
            let (chosen, dismissed) = draw_choice_popover(
                overlay,
                text,
                hits,
                input,
                &format!("settings:choice:{}", choice_id.key()),
                anchor,
                win,
                &labels,
                selected_idx,
                85,
            );
            if let Some(idx) = chosen {
                pending_choice_update = Some((
                    choice_id,
                    PreferenceValue::Text(options[idx].key.to_string()),
                ));
                close_choice_popover = true;
            } else if dismissed {
                close_choice_popover = true;
            }
        }
    }

    // Commit edited preference text drafts cleanly when focus leaves the field.
    let cur_focused_pref = input
        .focused_field
        .as_deref()
        .and_then(|s| s.strip_prefix("settings:pref:"))
        .and_then(PreferenceId::from_key);
    if let Some(prev_id) = state.settings_ui.prev_focused_pref {
        if cur_focused_pref != Some(prev_id) && pending_input.is_none() && pending_set.is_none() && pending_reset.is_none() {
            if let Some(draft) = state.settings_ui.drafts.get(&prev_id) {
                let stored = format_pref_text(prev_id.meta(), state.settings_store.value(prev_id));
                if draft.text != stored {
                    pending_input = Some((prev_id, draft.text.clone()));
                }
            }
        }
    }
    state.settings_ui.prev_focused_pref = cur_focused_pref;

    // Apply mutations after rendering so all controls saw a consistent snapshot.
    if close_choice_popover {
        state.settings_ui.open_choice = None;
    }
    if let Some((id, anchor)) = pending_open_choice {
        if state
            .settings_ui
            .open_choice
            .is_some_and(|(open_id, _)| open_id == id)
        {
            state.settings_ui.open_choice = None;
        } else {
            state.settings_ui.open_choice = Some((id, anchor));
        }
    }
    if let Some((id, val)) = pending_choice_update {
        let _ = state.set_preference(id, val);
    }
    if let Some((id, val)) = pending_toggle {
        let _ = state.set_preference(id, PreferenceValue::Bool(val));
    }
    if let Some((id, val)) = pending_set {
        let _ = state.set_preference(id, val);
        state.settings_ui.drafts.remove(&id);
        state.settings_ui.errors.remove(&id);
    }
    if let Some((id, raw)) = pending_input {
        match state.set_preference_input(id, &raw) {
            Ok(()) => {
                state.settings_ui.drafts.remove(&id);
                state.settings_ui.errors.remove(&id);
            }
            Err(err) => {
                let stored = format_pref_text(id.meta(), state.settings_store.value(id));
                if let Some(d) = state.settings_ui.drafts.get_mut(&id) {
                    d.set_text(stored);
                }
                state.settings_ui.errors.insert(id, err);
            }
        }
    }
    if let Some(id) = pending_reset {
        state.reset_preference(id);
        state.settings_ui.drafts.remove(&id);
        state.settings_ui.errors.remove(&id);
    }
    if open_mcp {
        state.open_mcp_modal();
    } else if check_updates {
        state.close_modal();
        state.updater.trigger_manual_check();
    } else if browse_ffmpeg {
        state.open_file_dialog(FileDialogTarget::PickFfmpegBinary);
    }
    if let Some(key) = gemini_save {
        let _ = state.save_tts_api_key(&key);
    } else if gemini_clear {
        let _ = state.clear_tts_api_key();
    }
    if cache_refresh {
        state
            .settings_ui
            .cache
            .start_scan(state.project_root.as_deref());
    }
    if let Some(target) = cache_clear_req {
        state
            .settings_ui
            .cache
            .start_clear(state.project_root.as_deref(), target);
    }
    if cli_install {
        state.install_anakot_cli();
    } else if cli_uninstall {
        state.uninstall_anakot_cli();
    }
    if trust_current {
        state.trust_current_project();
    } else if trust_browse {
        state.open_file_dialog(FileDialogTarget::PickTrustedFolder);
    } else if trust_clear_all {
        state.clear_trusted_folders();
    } else if let Some(path) = trust_remove_path {
        state.untrust_folder(&path);
    }
}
