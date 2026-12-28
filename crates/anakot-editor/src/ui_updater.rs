//! Phase 5 In-App Self-Updater UI (`UpdaterUiState` + click-through-protected
//! Update Modal + non-intrusive Header Badge support).

use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::theme::{
    self, ACCENT_CRIMSON, ACCENT_CRIMSON_BRIGHT, ACCENT_CRIMSON_SOFT, BG_CANVAS, BG_ELEVATED,
    BG_INPUT, BG_PANEL, BORDER, BORDER_SUBTLE, RADIUS_CARD, RADIUS_CONTROL, RADIUS_PILL,
    STATUS_ERR, STATUS_OK, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use anakot_ui::{
    draw_badge, draw_icon, draw_icon_button, draw_text_button, ButtonTone, HitMap, Icon,
    InputState, TextAlign, TextRenderer, TextStyle,
};
use anakot_updater::{
    restart_into_updated_binary, ReleaseInfo, UpdateCheckResult, UpdateConfig, UpdateEvent,
    UpdateProgress, UpdaterHandle,
};
use std::path::PathBuf;

/// Current visual phase of the in-app self-updater.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdaterUiPhase {
    Idle,
    Checking,
    UpToDate { current: String },
    Available { release: ReleaseInfo },
    Downloading {
        release: ReleaseInfo,
        downloaded_bytes: u64,
        total_bytes: u64,
    },
    Verifying { release: ReleaseInfo },
    Installing { release: ReleaseInfo },
    ReadyToRestart { exe_path: PathBuf, version: String },
    Error {
        message: String,
        retry_release: Option<ReleaseInfo>,
    },
}

/// Self-contained UI state wrapping [`UpdaterHandle`].
pub struct UpdaterUiState {
    pub handle: UpdaterHandle,
    pub modal_open: bool,
    pub phase: UpdaterUiPhase,
    /// Non-null whenever an update is available and the user dismissed the modal
    /// via "Later" or cancelled a download — drives the subtle `Update vX.Y.Z`
    /// top header badge.
    pub available_badge: Option<ReleaseInfo>,
    pub notes_scroll_y: f32,
    pub startup_args: Vec<String>,
    pub current_version: String,
    /// True from startup check launch until `UpdateEvent::CheckFinished` is drained,
    /// ensuring fast local/network startup checks cannot be stranded in the mpsc channel
    /// if the worker thread exits before `about_to_wait` inspects `handle.is_busy()`.
    pub startup_check_pending: bool,
}

impl UpdaterUiState {
    pub fn new(enable_startup_check: bool, startup_args: Vec<String>) -> Self {
        let current_version = env!("CARGO_PKG_VERSION").to_string();
        let config = UpdateConfig::new(&current_version);
        Self::with_config(config, enable_startup_check, startup_args)
    }

    pub fn with_config(
        config: UpdateConfig,
        enable_startup_check: bool,
        startup_args: Vec<String>,
    ) -> Self {
        let current_version = config.current_version.clone();
        let handle = UpdaterHandle::new(config);
        if enable_startup_check {
            handle.check_for_updates(false);
        }
        Self {
            handle,
            modal_open: false,
            phase: UpdaterUiPhase::Idle,
            available_badge: None,
            notes_scroll_y: 0.0,
            startup_args,
            current_version,
            startup_check_pending: enable_startup_check,
        }
    }

    /// True while a check or download/verify/install job is running in the background
    /// or a startup check result has not yet been drained from the channel.
    pub fn is_busy(&self) -> bool {
        self.startup_check_pending
            || self.handle.is_busy()
            || matches!(
                self.phase,
                UpdaterUiPhase::Checking
                    | UpdaterUiPhase::Downloading { .. }
                    | UpdaterUiPhase::Verifying { .. }
                    | UpdaterUiPhase::Installing { .. }
            )
    }

    /// Short status line rendered next to "Check for Updates" in the Header Menu.
    pub fn menu_status_label(&self) -> String {
        match &self.phase {
            UpdaterUiPhase::Checking => "Checking…".to_string(),
            UpdaterUiPhase::Downloading {
                downloaded_bytes,
                total_bytes,
                ..
            } => {
                if *total_bytes > 0 {
                    let pct = (*downloaded_bytes * 100 / (*total_bytes).max(1)).min(100);
                    format!("Downloading {pct}%")
                } else {
                    "Downloading…".to_string()
                }
            }
            UpdaterUiPhase::Verifying { .. } => "Verifying…".to_string(),
            UpdaterUiPhase::Installing { .. } => "Installing…".to_string(),
            UpdaterUiPhase::ReadyToRestart { version, .. } => format!("Restart for v{version}"),
            _ => {
                if let Some(rel) = &self.available_badge {
                    format!("Update v{}", rel.version)
                } else {
                    format!("v{}", self.current_version)
                }
            }
        }
    }

    /// User clicked "Check for Updates" in the Header Menu (includes previously skipped versions).
    pub fn trigger_manual_check(&mut self) {
        self.modal_open = true;
        self.notes_scroll_y = 0.0;
        self.phase = UpdaterUiPhase::Checking;
        self.handle.check_for_updates(true);
    }

    /// User clicked the subtle `Update vX.Y.Z` header badge to re-open the modal.
    pub fn open_from_badge(&mut self) {
        if let Some(rel) = self.available_badge.clone() {
            if !matches!(
                self.phase,
                UpdaterUiPhase::Downloading { .. }
                    | UpdaterUiPhase::Verifying { .. }
                    | UpdaterUiPhase::Installing { .. }
                    | UpdaterUiPhase::ReadyToRestart { .. }
            ) {
                self.phase = UpdaterUiPhase::Available { release: rel };
            }
            self.modal_open = true;
        }
    }

    /// Start downloading & installing the available release.
    pub fn start_update(&mut self, release: ReleaseInfo) {
        self.available_badge = Some(release.clone());
        let total = release.size_bytes;
        self.phase = UpdaterUiPhase::Downloading {
            release: release.clone(),
            downloaded_bytes: 0,
            total_bytes: total,
        };
        self.handle.start_download_and_install(release);
    }

    /// Dismiss the modal while keeping the non-intrusive `Update vX.Y.Z` header badge.
    pub fn dismiss_later(&mut self) {
        if let UpdaterUiPhase::Available { release } = &self.phase {
            self.available_badge = Some(release.clone());
        }
        self.modal_open = false;
    }

    /// Persist `Skip Version`, hide the header badge, and close the modal.
    pub fn skip_version(&mut self, version: &str) {
        let _ = self.handle.skip_version(version);
        self.available_badge = None;
        self.phase = UpdaterUiPhase::Idle;
        self.modal_open = false;
    }

    /// Cancel an active download cleanly without touching the installed binary.
    pub fn cancel_download(&mut self) {
        self.handle.cancel_download();
        if let Some(rel) = self.current_release().cloned() {
            self.available_badge = Some(rel.clone());
            self.phase = UpdaterUiPhase::Available { release: rel };
        } else {
            self.phase = UpdaterUiPhase::Idle;
        }
    }

    /// Relaunch into the freshly installed binary preserving `--project` args.
    pub fn restart_now(&mut self) -> Result<(), String> {
        let UpdaterUiPhase::ReadyToRestart { exe_path, .. } = &self.phase else {
            return Err("No installed update is ready to restart".to_string());
        };
        let path = exe_path.clone();
        match restart_into_updated_binary(&path, &self.startup_args) {
            Ok(_) => Ok(()),
            Err(err) => {
                let msg = err.to_string();
                self.phase = UpdaterUiPhase::Error {
                    message: msg.clone(),
                    retry_release: None,
                };
                Err(msg)
            }
        }
    }

    fn current_release(&self) -> Option<&ReleaseInfo> {
        match &self.phase {
            UpdaterUiPhase::Available { release }
            | UpdaterUiPhase::Downloading { release, .. }
            | UpdaterUiPhase::Verifying { release }
            | UpdaterUiPhase::Installing { release } => Some(release),
            UpdaterUiPhase::Error { retry_release, .. } => retry_release.as_ref(),
            _ => self.available_badge.as_ref(),
        }
    }

    /// Drain background [`UpdateEvent`]s and transition UI state. Returns `true`
    /// if anything changed and a frame redraw should be requested.
    pub fn poll_events(&mut self) -> bool {
        let events = self.handle.drain_events();
        if events.is_empty() {
            return false;
        }
        for evt in events {
            self.apply_event(evt);
        }
        true
    }

    /// Apply a single [`UpdateEvent`] (directly callable from unit tests).
    pub fn apply_event(&mut self, event: UpdateEvent) {
        match event {
            UpdateEvent::CheckFinished { manual, result } => {
                self.startup_check_pending = false;
                match result {
                Ok(UpdateCheckResult::UpdateAvailable(release)) => {
                    self.available_badge = Some(release.clone());
                    self.phase = UpdaterUiPhase::Available { release };
                    self.modal_open = true;
                    self.notes_scroll_y = 0.0;
                }
                Ok(UpdateCheckResult::UpToDate { current }) => {
                    self.available_badge = None;
                    self.phase = UpdaterUiPhase::UpToDate { current };
                    if manual {
                        self.modal_open = true;
                    }
                }
                Ok(UpdateCheckResult::Skipped(_release)) => {
                    // Respect user's skipped version quietly on startup.
                    if !manual {
                        self.phase = UpdaterUiPhase::Idle;
                    }
                }
                Err(err) => {
                    // Startup offline/rate-limit errors stay completely silent!
                    if manual {
                        self.phase = UpdaterUiPhase::Error {
                            message: err,
                            retry_release: None,
                        };
                        self.modal_open = true;
                    } else {
                        self.phase = UpdaterUiPhase::Idle;
                    }
                }
            }
            }
            UpdateEvent::Progress(progress) => match progress {
                UpdateProgress::Downloading {
                    downloaded_bytes,
                    total_bytes,
                } => {
                    if let Some(release) = self.current_release().cloned() {
                        self.phase = UpdaterUiPhase::Downloading {
                            release,
                            downloaded_bytes,
                            total_bytes,
                        };
                    }
                }
                UpdateProgress::Verifying => {
                    if let Some(release) = self.current_release().cloned() {
                        self.phase = UpdaterUiPhase::Verifying { release };
                    }
                }
                UpdateProgress::Installing => {
                    if let Some(release) = self.current_release().cloned() {
                        self.phase = UpdaterUiPhase::Installing { release };
                    }
                }
                UpdateProgress::ReadyToRestart { exe_path, version } => {
                    self.phase = UpdaterUiPhase::ReadyToRestart { exe_path, version };
                    self.modal_open = true;
                }
                UpdateProgress::Cancelled => {
                    if let Some(release) = self.available_badge.clone() {
                        self.phase = UpdaterUiPhase::Available { release };
                    } else {
                        self.phase = UpdaterUiPhase::Idle;
                    }
                }
                UpdateProgress::Failed(message) => {
                    let retry_release = self.current_release().cloned();
                    self.phase = UpdaterUiPhase::Error {
                        message,
                        retry_release,
                    };
                    self.modal_open = true;
                }
            },
        }
    }

    /// Seed a realistic Update Available modal for `--demo-update-modal` visual QA.
    pub fn seed_demo_update_modal(&mut self) {
        let release = ReleaseInfo {
            version: "0.2.0".to_string(),
            tag_name: "v0.2.0".to_string(),
            notes: "Highlights in Anakot Native v0.2.0:\n\
                    • Razor-sharp HiDPI nearest-neighbor glyph rendering with zero atlas glitches\n\
                    • Full Shrimply-parity 28 GPU Visual Modifiers & 13 Audio Effects\n\
                    • 29 smooth Transitions with Easing & Linked Intro/Outro toggle\n\
                    • Keyframe diamonds (◆) on every Transform & Modifier property\n\
                    • Verified SHA-256 atomic Linux self-updater with instant rollback"
                .to_string(),
            asset_name: "anakot-v0.2.0-linux-x86_64.tar.gz".to_string(),
            download_url: "https://github.com/jackyjky123-ship-it/anakot/releases/download/v0.2.0/anakot-v0.2.0-linux-x86_64.tar.gz".to_string(),
            sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".to_string(),
            size_bytes: 23_174_912,
            published_at: Some("2026-12-27T23:00:00Z".to_string()),
        };
        self.available_badge = Some(release.clone());
        self.phase = UpdaterUiPhase::Available { release };
        self.modal_open = true;
    }
}

/// Render the topmost click-through-protected Update Modal on `overlay`.
pub fn render_update_modal(
    updater: &mut UpdaterUiState,
    win: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &mut InputState,
) {
    if !updater.modal_open {
        return;
    }

    overlay.push_rect(win, theme::hex_alpha(0x000000, 0.58));
    let mw = 468.0_f32.min(win.w - 36.0);
    let mh = (match updater.phase {
        UpdaterUiPhase::Available { .. } => 332.0_f32,
        UpdaterUiPhase::Downloading { .. }
        | UpdaterUiPhase::Verifying { .. }
        | UpdaterUiPhase::Installing { .. } => 210.0_f32,
        UpdaterUiPhase::ReadyToRestart { .. } => 206.0_f32,
        UpdaterUiPhase::Error { .. } => 224.0_f32,
        _ => 176.0_f32,
    })
    .min(win.h - 36.0);
    let mr = UiRect::new((win.w - mw) * 0.5, (win.h - mh) * 0.5, mw, mh);
    hits.register("modal:update_backdrop", win, 65);
    hits.register("modal:update_card", mr, 68);

    // Clicking dimmed backdrop dismisses safely when not mid-install/verify.
    if input.mouse_pressed && !mr.contains(input.mouse_pos[0], input.mouse_pos[1]) {
        if !matches!(
            updater.phase,
            UpdaterUiPhase::Downloading { .. }
                | UpdaterUiPhase::Verifying { .. }
                | UpdaterUiPhase::Installing { .. }
        ) {
            updater.dismiss_later();
        }
        return;
    }

    overlay.push_shadow(mr, RADIUS_CARD, 20.0, theme::hex_alpha(0x000000, 0.72));
    overlay.push_rounded_rect(mr, BG_PANEL, RADIUS_CARD, BORDER, 1.0);

    // Header bar inside modal
    draw_icon(
        overlay,
        Icon::Download,
        UiRect::new(mr.x + 16.0, mr.y + 15.0, 16.0, 16.0),
        ACCENT_CRIMSON_BRIGHT,
    );
    let title = match &updater.phase {
        UpdaterUiPhase::Checking => "Checking for Updates…",
        UpdaterUiPhase::UpToDate { .. } => "Anakot Studio is Up to Date",
        UpdaterUiPhase::Available { .. } => "Update Available",
        UpdaterUiPhase::Downloading { .. } => "Downloading Update…",
        UpdaterUiPhase::Verifying { .. } => "Verifying SHA-256 Checksum…",
        UpdaterUiPhase::Installing { .. } => "Installing Update…",
        UpdaterUiPhase::ReadyToRestart { .. } => "Update Ready to Restart",
        UpdaterUiPhase::Error { .. } => "Update Failed",
        UpdaterUiPhase::Idle => "Software Update",
    };
    text.draw_label(
        overlay,
        UiRect::new(mr.x + 38.0, mr.y + 12.0, mr.w - 80.0, 22.0),
        title,
        TextStyle::ui_bold(14.0, TEXT_PRIMARY),
    );

    let can_close = !matches!(
        updater.phase,
        UpdaterUiPhase::Verifying { .. } | UpdaterUiPhase::Installing { .. }
    );
    if can_close
        && draw_icon_button(
            overlay,
            hits,
            input,
            "modal:update_close",
            UiRect::new(mr.x + mr.w - 36.0, mr.y + 10.0, 24.0, 24.0),
            Icon::Close,
            ButtonTone::Subtle,
            70,
        )
        .clicked
    {
        if matches!(updater.phase, UpdaterUiPhase::Downloading { .. }) {
            updater.cancel_download();
        }
        updater.dismiss_later();
        return;
    }

    overlay.push_line(
        [mr.x + 14.0, mr.y + 42.0],
        [mr.x + mr.w - 14.0, mr.y + 42.0],
        1.0,
        BORDER_SUBTLE,
    );

    let phase_snapshot = updater.phase.clone();
    let ix = mr.x + 18.0;
    let iw = mr.w - 36.0;
    let footer_y = mr.y + mr.h - 46.0;

    match phase_snapshot {
        UpdaterUiPhase::Idle | UpdaterUiPhase::Checking => {
            text.draw_label(
                overlay,
                UiRect::new(ix, mr.y + 62.0, iw, 22.0),
                &format!(
                    "Current version: v{} — contacting GitHub Releases…",
                    updater.current_version
                ),
                TextStyle::ui(12.5, TEXT_SECONDARY),
            );
            if draw_text_button(
                overlay,
                text,
                hits,
                input,
                "modal:update_close_btn",
                UiRect::new(mr.x + mr.w - 104.0, footer_y, 86.0, 30.0),
                "Close",
                None,
                ButtonTone::Filled,
                RADIUS_CONTROL,
                70,
            )
            .clicked
            {
                updater.modal_open = false;
            }
        }
        UpdaterUiPhase::UpToDate { current } => {
            draw_badge(
                overlay,
                text,
                UiRect::new(ix, mr.y + 56.0, 118.0, 24.0),
                &format!("v{current} · Latest"),
                theme::hex_alpha(0x2ecc87, 0.16),
                STATUS_OK,
                STATUS_OK,
            );
            text.draw_label(
                overlay,
                UiRect::new(ix, mr.y + 90.0, iw, 22.0),
                "You are running the newest release of Anakot Studio.",
                TextStyle::ui(12.5, TEXT_SECONDARY),
            );
            if draw_text_button(
                overlay,
                text,
                hits,
                input,
                "modal:update_ok",
                UiRect::new(mr.x + mr.w - 104.0, footer_y, 86.0, 30.0),
                "Done",
                None,
                ButtonTone::Crimson,
                RADIUS_CONTROL,
                70,
            )
            .clicked
            {
                updater.modal_open = false;
            }
        }
        UpdaterUiPhase::Available { release } => {
            // Version progression badge + size readout
            let ver_text = format!("v{} → v{}", updater.current_version, release.version);
            draw_badge(
                overlay,
                text,
                UiRect::new(ix, mr.y + 54.0, 146.0, 24.0),
                &ver_text,
                ACCENT_CRIMSON_SOFT,
                ACCENT_CRIMSON,
                ACCENT_CRIMSON_BRIGHT,
            );
            let size_label = if release.size_bytes > 0 {
                format!("Download size: {}", format_bytes(release.size_bytes))
            } else {
                release.asset_name.clone()
            };
            text.draw_label(
                overlay,
                UiRect::new(ix + 156.0, mr.y + 54.0, iw - 156.0, 24.0),
                &size_label,
                TextStyle::mono(11.5, TEXT_SECONDARY).with_align(TextAlign::Right),
            );

            // Scrollable release notes box
            let notes_r = UiRect::new(ix, mr.y + 88.0, iw, (footer_y - (mr.y + 98.0)).max(60.0));
            overlay.push_rounded_rect(notes_r, BG_CANVAS, RADIUS_CONTROL, BORDER_SUBTLE, 1.0);
            let notes_text = if release.notes.trim().is_empty() {
                "Includes stability, rendering, and editing improvements.".to_string()
            } else {
                release.notes.clone()
            };
            let notes_inner = UiRect::new(
                notes_r.x + 10.0,
                notes_r.y + 8.0,
                (notes_r.w - 20.0).max(40.0),
                (notes_r.h - 16.0).max(20.0),
            );
            let notes_style = TextStyle::ui(12.0, TEXT_PRIMARY);
            let content_h = text.measure_wrapped_height(&notes_text, notes_inner.w, notes_style);
            let max_scroll = (content_h - notes_inner.h).max(0.0);
            if notes_r.contains(input.mouse_pos[0], input.mouse_pos[1])
                && input.wheel_delta[1].abs() > 0.01
            {
                updater.notes_scroll_y =
                    (updater.notes_scroll_y - input.wheel_delta[1] * 24.0).clamp(0.0, max_scroll);
            }
            overlay.push_clip(notes_inner);
            text.draw_wrapped(
                overlay,
                UiRect::new(
                    notes_inner.x,
                    notes_inner.y - updater.notes_scroll_y,
                    notes_inner.w,
                    content_h + 12.0,
                ),
                &notes_text,
                notes_style,
            );
            overlay.pop_clip();

            // Footer buttons: Skip Version (left) | Later | Update Now (right crimson CTA)
            if draw_text_button(
                overlay,
                text,
                hits,
                input,
                "modal:update_skip",
                UiRect::new(ix, footer_y, 108.0, 30.0),
                "Skip Version",
                None,
                ButtonTone::Subtle,
                RADIUS_CONTROL,
                70,
            )
            .clicked
            {
                updater.skip_version(&release.version);
                return;
            }

            if draw_text_button(
                overlay,
                text,
                hits,
                input,
                "modal:update_later",
                UiRect::new(mr.x + mr.w - 220.0, footer_y, 82.0, 30.0),
                "Later",
                None,
                ButtonTone::Filled,
                RADIUS_CONTROL,
                70,
            )
            .clicked
            {
                updater.dismiss_later();
                return;
            }

            if draw_text_button(
                overlay,
                text,
                hits,
                input,
                "modal:update_now",
                UiRect::new(mr.x + mr.w - 130.0, footer_y, 112.0, 30.0),
                "Update Now",
                Some(Icon::Download),
                ButtonTone::Crimson,
                RADIUS_CONTROL,
                70,
            )
            .clicked
            {
                updater.start_update(release);
            }
        }
        UpdaterUiPhase::Downloading {
            release,
            downloaded_bytes,
            total_bytes,
        } => {
            let effective_total = total_bytes.max(release.size_bytes);
            let frac = if effective_total > 0 {
                (downloaded_bytes as f32 / effective_total as f32).clamp(0.0, 1.0)
            } else {
                0.25
            };
            let pct = (frac * 100.0).round() as u32;
            text.draw_label(
                overlay,
                UiRect::new(ix, mr.y + 56.0, iw, 20.0),
                &format!("Downloading Anakot v{} ({})", release.version, release.asset_name),
                TextStyle::ui(12.5, TEXT_PRIMARY),
            );

            // Progress bar
            let bar_r = UiRect::new(ix, mr.y + 88.0, iw, 10.0);
            overlay.push_rounded_rect(bar_r, BG_INPUT, 5.0, BORDER_SUBTLE, 1.0);
            if frac > 0.01 {
                overlay.push_rounded_rect(
                    UiRect::new(bar_r.x, bar_r.y, (bar_r.w * frac).max(10.0), bar_r.h),
                    ACCENT_CRIMSON,
                    5.0,
                    [0.0; 4],
                    0.0,
                );
            }

            let stats = if effective_total > 0 {
                format!(
                    "{} / {} · {}%",
                    format_bytes(downloaded_bytes),
                    format_bytes(effective_total),
                    pct
                )
            } else {
                format!("{} downloaded…", format_bytes(downloaded_bytes))
            };
            text.draw_label(
                overlay,
                UiRect::new(ix, mr.y + 106.0, iw, 18.0),
                &stats,
                TextStyle::mono(11.5, TEXT_SECONDARY),
            );

            if draw_text_button(
                overlay,
                text,
                hits,
                input,
                "modal:update_cancel_dl",
                UiRect::new(mr.x + mr.w - 114.0, footer_y, 96.0, 30.0),
                "Cancel",
                None,
                ButtonTone::Filled,
                RADIUS_CONTROL,
                70,
            )
            .clicked
            {
                updater.cancel_download();
            }
        }
        UpdaterUiPhase::Verifying { release } | UpdaterUiPhase::Installing { release } => {
            let status_txt = if matches!(updater.phase, UpdaterUiPhase::Verifying { .. }) {
                format!("Verifying SHA-256 checksum for v{}…", release.version)
            } else {
                format!("Atomically installing Anakot v{}…", release.version)
            };
            text.draw_label(
                overlay,
                UiRect::new(ix, mr.y + 62.0, iw, 22.0),
                &status_txt,
                TextStyle::ui(12.5, TEXT_PRIMARY),
            );
            let bar_r = UiRect::new(ix, mr.y + 96.0, iw, 10.0);
            overlay.push_rounded_rect(bar_r, ACCENT_CRIMSON, 5.0, [0.0; 4], 0.0);
            text.draw_label(
                overlay,
                UiRect::new(ix, mr.y + 114.0, iw, 18.0),
                "Original binary stays backed up until swap succeeds.",
                TextStyle::ui(11.0, TEXT_MUTED),
            );
        }
        UpdaterUiPhase::ReadyToRestart { version, .. } => {
            draw_badge(
                overlay,
                text,
                UiRect::new(ix, mr.y + 56.0, 146.0, 24.0),
                &format!("Updated to v{version}"),
                theme::hex_alpha(0x2ecc87, 0.16),
                STATUS_OK,
                STATUS_OK,
            );
            text.draw_label(
                overlay,
                UiRect::new(ix, mr.y + 92.0, iw, 22.0),
                "Restart Anakot Studio to launch the new release (your project path is preserved).",
                TextStyle::ui(12.0, TEXT_SECONDARY),
            );
            if draw_text_button(
                overlay,
                text,
                hits,
                input,
                "modal:update_restart_later",
                UiRect::new(mr.x + mr.w - 236.0, footer_y, 108.0, 30.0),
                "Restart Later",
                None,
                ButtonTone::Filled,
                RADIUS_CONTROL,
                70,
            )
            .clicked
            {
                updater.modal_open = false;
                return;
            }
            if draw_text_button(
                overlay,
                text,
                hits,
                input,
                "modal:update_restart_now",
                UiRect::new(mr.x + mr.w - 120.0, footer_y, 102.0, 30.0),
                "Restart Now",
                None,
                ButtonTone::Crimson,
                RADIUS_CONTROL,
                70,
            )
            .clicked
            {
                let _ = updater.restart_now();
            }
        }
        UpdaterUiPhase::Error {
            message,
            retry_release,
        } => {
            let err_box = UiRect::new(ix, mr.y + 56.0, iw, (footer_y - (mr.y + 68.0)).max(54.0));
            overlay.push_rounded_rect(
                err_box,
                theme::hex_alpha(0xf2556b, 0.14),
                RADIUS_CONTROL,
                STATUS_ERR,
                1.0,
            );
            text.draw_wrapped(
                overlay,
                UiRect::new(
                    err_box.x + 10.0,
                    err_box.y + 8.0,
                    err_box.w - 20.0,
                    err_box.h - 14.0,
                ),
                &message,
                TextStyle::ui(12.0, STATUS_ERR),
            );

            if draw_text_button(
                overlay,
                text,
                hits,
                input,
                "modal:update_err_close",
                UiRect::new(mr.x + mr.w - 196.0, footer_y, 82.0, 30.0),
                "Close",
                None,
                ButtonTone::Filled,
                RADIUS_CONTROL,
                70,
            )
            .clicked
            {
                updater.modal_open = false;
                return;
            }
            if draw_text_button(
                overlay,
                text,
                hits,
                input,
                "modal:update_retry",
                UiRect::new(mr.x + mr.w - 106.0, footer_y, 88.0, 30.0),
                "Retry",
                None,
                ButtonTone::Crimson,
                RADIUS_CONTROL,
                70,
            )
            .clicked
            {
                if let Some(rel) = retry_release {
                    updater.start_update(rel);
                } else {
                    updater.trigger_manual_check();
                }
            }
        }
    }
}

/// Format byte sizes cleanly (`22.1 MB`, `842 KB`).
pub fn format_bytes(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    const KIB: f64 = 1024.0;
    if bytes as f64 >= MIB {
        format!("{:.1} MB", bytes as f64 / MIB)
    } else if bytes as f64 >= KIB {
        format!("{:.0} KB", bytes as f64 / KIB)
    } else {
        format!("{bytes} B")
    }
}

/// Render the subtle top-header `Update vX.Y.Z` pill when available and dismissed.
pub fn draw_header_update_pill(
    updater: &mut UpdaterUiState,
    rect: UiRect,
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) {
    let Some(rel) = updater.available_badge.clone() else {
        return;
    };
    hits.register("header:update_badge", rect, 10);
    let hov = rect.contains(input.mouse_pos[0], input.mouse_pos[1]);
    ui.push_rounded_rect(
        rect,
        if hov {
            theme::hex_alpha(0xe0315a, 0.30)
        } else {
            ACCENT_CRIMSON_SOFT
        },
        RADIUS_PILL,
        ACCENT_CRIMSON,
        1.0,
    );
    draw_icon(
        ui,
        Icon::Download,
        UiRect::new(rect.x + 7.0, rect.y + (rect.h - 11.0) * 0.5, 11.0, 11.0),
        ACCENT_CRIMSON_BRIGHT,
    );
    text.draw_label(
        ui,
        UiRect::new(rect.x + 21.0, rect.y, (rect.w - 26.0).max(20.0), rect.h),
        &format!("Update v{}", rel.version),
        TextStyle::ui_bold(10.5, ACCENT_CRIMSON_BRIGHT),
    );
    if hov && input.mouse_pressed {
        updater.open_from_badge();
    }
}

/// Render a clean label row inside the Header Menu dropdown for "Check for Updates".
pub fn draw_header_menu_update_row(
    updater: &mut UpdaterUiState,
    row: UiRect,
    overlay: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    hits: &mut HitMap,
    input: &InputState,
) -> bool {
    hits.register("header_menu:check_updates", row, 50);
    let hov = row.contains(input.mouse_pos[0], input.mouse_pos[1]);
    if hov {
        overlay.push_rounded_rect(row, BG_ELEVATED, 6.0, [0.0; 4], 0.0);
    }
    draw_icon(
        overlay,
        Icon::Download,
        UiRect::new(row.x + 8.0, row.y + (row.h - 13.0) * 0.5, 13.0, 13.0),
        if updater.available_badge.is_some() {
            ACCENT_CRIMSON_BRIGHT
        } else {
            TEXT_SECONDARY
        },
    );
    text.draw_label(
        overlay,
        UiRect::new(row.x + 26.0, row.y, 116.0, row.h),
        "Check for Updates",
        TextStyle::ui(11.5, TEXT_PRIMARY),
    );
    let status = updater.menu_status_label();
    text.draw_label(
        overlay,
        UiRect::new(row.x + 142.0, row.y, (row.w - 150.0).max(24.0), row.h),
        &status,
        TextStyle::mono(
            10.5,
            if updater.available_badge.is_some() {
                ACCENT_CRIMSON_BRIGHT
            } else {
                TEXT_MUTED
            },
        )
        .with_align(TextAlign::Right),
    );
    if hov && input.mouse_pressed {
        updater.trigger_manual_check();
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_release() -> ReleaseInfo {
        ReleaseInfo {
            version: "0.2.0".into(),
            tag_name: "v0.2.0".into(),
            notes: "Bug fixes and crisp fonts".into(),
            asset_name: "anakot-linux-x86_64".into(),
            download_url: "http://127.0.0.1:9999/anakot".into(),
            sha256: "a".repeat(64),
            size_bytes: 22_000_000,
            published_at: None,
        }
    }

    #[test]
    fn updater_state_handles_available_later_badge_skip_cancel_and_ready() {
        let tmp = tempfile::tempdir().unwrap();
        let mut cfg = UpdateConfig::new("0.1.0");
        cfg.state_path = tmp.path().join("updater.json");
        let mut ui = UpdaterUiState::with_config(cfg, false, vec![]);

        // Silent offline error on startup never opens modal.
        ui.apply_event(UpdateEvent::CheckFinished {
            manual: false,
            result: Err("offline".into()),
        });
        assert!(!ui.modal_open);
        assert_eq!(ui.phase, UpdaterUiPhase::Idle);

        // Update available opens modal and sets header badge.
        let rel = sample_release();
        ui.apply_event(UpdateEvent::CheckFinished {
            manual: false,
            result: Ok(UpdateCheckResult::UpdateAvailable(rel.clone())),
        });
        assert!(ui.modal_open);
        assert_eq!(ui.available_badge.as_ref().map(|r| r.version.as_str()), Some("0.2.0"));

        // Clicking Later dismisses modal while keeping the header badge.
        ui.dismiss_later();
        assert!(!ui.modal_open);
        assert!(ui.available_badge.is_some());

        // Clicking badge re-opens Available modal.
        ui.open_from_badge();
        assert!(ui.modal_open);

        // Progress updates transition Downloading -> Verifying -> ReadyToRestart.
        ui.apply_event(UpdateEvent::Progress(UpdateProgress::Downloading {
            downloaded_bytes: 11_000_000,
            total_bytes: 22_000_000,
        }));
        assert!(matches!(ui.phase, UpdaterUiPhase::Downloading { downloaded_bytes: 11_000_000, .. }));

        // Cancel returns cleanly to Available with badge preserved.
        ui.cancel_download();
        assert!(matches!(ui.phase, UpdaterUiPhase::Available { .. }));
        assert!(ui.available_badge.is_some());

        // ReadyToRestart opens modal cleanly.
        ui.apply_event(UpdateEvent::Progress(UpdateProgress::ReadyToRestart {
            exe_path: tmp.path().join("anakot"),
            version: "0.2.0".into(),
        }));
        assert!(matches!(ui.phase, UpdaterUiPhase::ReadyToRestart { .. }));
        assert!(ui.modal_open);

        // Skip Version persists to disk and clears badge + closes modal.
        ui.skip_version("0.2.0");
        assert!(!ui.modal_open);
        assert!(ui.available_badge.is_none());
        let saved = anakot_updater::load_updater_state(&tmp.path().join("updater.json"));
        assert_eq!(saved.skipped_version.as_deref(), Some("0.2.0"));
    }
}
