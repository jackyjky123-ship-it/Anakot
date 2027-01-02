# Anakot Studio — Settings & Project Options Menu Tasks

> **Status:** Completed (Phases 0–8 + Phase 9 real-backend subset verified: Trust, Code Theme, CLI symlink installer; Remote Servers & Blender/Browser/yt-dlp remain deferred).
> **Scope:** `crates/anakot-settings` (new), `crates/anakot-ui`, `crates/anakot-gpu`, `crates/anakot-media`, `crates/anakot-project`, `crates/anakot-tts`, `crates/anakot-editor`.
> **Existing `plan.md`:** Left untouched.
> **Clean-room rule:** Write original Rust, copy, icons, presets, and styling in Anakot's Catppuccin Mocha identity. Never copy source/assets/strings from external GPL apps or read/write their config or databases at runtime. Never render a dead/placeholder control.

---

## Confirmed Architectural Decisions

1. **Persistence (`anakot-settings`):** Versioned JSON (`schema_version: 2`) at `~/.config/anakot/settings.json` (honoring `ANAKOT_SETTINGS_PATH` and `ANAKOT_CONFIG_DIR`), automatically migrating existing legacy flat `AppSettings` keys (`auto_check_updates`, `show_guides`, `show_ruler`, `magnet_snap`, `follow_ai`, `mcp_enabled`). Internal `SettingsBackend` trait; no SQLite dependency.
2. **Secrets isolation:** Gemini API keys remain exclusively in `anakot-tts` (`~/.config/anakot/secrets.json`, mode `0600`, `GEMINI_API_KEY` env fallback). Never written to `settings.json` or logged.
3. **Theme & Window Styles:** Preserve the current **Catppuccin Mocha Mauve (`#cba6f7`)** default palette and existing palette unit tests. Three original Window Style presets: **Studio** (default), **Compact** (tighter chrome/radii), and **Elevated** (higher surface contrast & card shadows).
4. **Project Lifecycle Dialogs:** Hybrid approach — reuse existing non-blocking `rfd 0.18` native pickers for Open/Save As/Locate Media/FFmpeg browse, paired with in-app `New Project` and path dialogs for deterministic headless testing.
5. **Shortcuts & Deferred Modules:** Ship a searchable read-only shortcut catalog backed by one shared registry (`shortcuts.rs`). Omit unsupported modules (`Trust`, `Servers`, `Blender`, `Browser`, `yt-dlp`, `Codecs`, `Code Theme`) until corresponding backends exist.
6. **Header Integration:** Keep the standalone `header:settings` (`Ctrl+,`) and `header:export` (`Ctrl+E`) buttons in the header bar while upgrading `header:menu` to the sectioned **Project options** menu (retaining **Connect AI App (MCP)** and **Check for Updates**).
7. **Save & Dirty Tracking (Phase 7):** Keep immediate auto-save (`persist_if_disk()`) for disk-backed projects so `ProjectWatcher` and the MCP Live Bridge stay live-synced. Track `is_dirty()` (`last_saved_manifest_hash`) for modified demo/unsaved projects, failed disk writes, and uncommitted live drafts; trigger `ConfirmUnsaved` on Close/Open/New whenever `is_dirty()` is true.
8. **Settings Reset UX (Phase 3):** Provide a per-row reset icon on non-default rows plus a `"Reset <Category>"` button in the footer (never clears Gemini API keys in `secrets.json`).
9. **Light Mode Surfaces (Phase 4):** Full uniform Catppuccin Latte light surfaces everywhere, including a light canvas surround (`#dce0e8`) around the preview stage, with high-contrast dark text and legible timeline clip colors.
10. **Show Preview Controls (Phase 5):** Turning `preview_controls_visible` off hides the left Preview Rail and bottom Transport Bar (expanding the preview stage) while keeping the right Tool Rail accessible.
11. **Caption & Text Defaults (Phase 5):** Apply `caption_font_size` and `text_font_family` to both Caption and Video text clips; auto-enable `box_enabled = Some(true)` with `box_color = caption_background_color` on **Caption tracks only** (pre-seed `box_color` with `box_enabled = Some(false)` on Video tracks).
12. **Selection Follows Playhead (Phase 5):** Pick the topmost visible unlocked visual/caption clip (fallback to audio if none); clear selection on empty gaps; skip while dragging or editing text.
13. **Gemini BYOK API Key UX (Phase 6):** Always masked (`••••`) with no reveal toggle; local save/clear only (no network test ping); allow saving/clearing `secrets.json` while displaying a clear env-override banner when `GEMINI_API_KEY` is set.
14. **Cache Page Controls (Phase 6):** Per-bucket Clear buttons plus global `"Clear All Cache"`, both with inline two-step confirmation and disabled during active export/TTS jobs.
15. **Save As… Semantics (Phase 7):** Scaffold the new folder, write `project.json`, copy `motion/` and project-local files inside `assets/`, and keep external absolute media paths as references.
16. **Find Missing Media… Relinking (Phase 7):** Relink the located clip plus any other missing clips sharing that exact path or matching by filename in the chosen folder (showing a toast with the relinked count), alongside per-row `Locate…` and `Remove Clip`.

---

## Phase 0 — Baseline & Clean-Room Guardrails

- [x] Verify existing uncommitted work in the workspace is untouched and `plan.md` remains unmodified.
- [x] Run targeted baseline checks on affected crates (`cargo test -p anakot-ui -p anakot-editor`) and record results.
- [x] Capture baseline headless PNG snapshots (`--snapshot`) to `/tmp/anakot-baseline/` for default studio, current header menu, `--demo-settings`, `--demo-shortcuts`, `--demo-mcp`, and `--demo-update-modal`.
- [x] Confirm data locations: `settings.json`, `secrets.json`, `ui.json`, `recent_projects.json`, `catalog.json`, and Anakot cache directories.

> **Phase 0 notes:**
> - **Workspace & `plan.md`:** `plan.md` is unmodified (`git diff --stat plan.md` empty); only Phase 1 changes (`Cargo.toml`, `Cargo.lock`, `crates/anakot-settings/`, `crates/anakot-editor/Cargo.toml`, `crates/anakot-editor/src/settings.rs`, `tasks.md`) are in the working tree.
> - **Targeted baseline tests:** `cargo test -p anakot-ui --offline` (14 passed, 0 failed) and `cargo test -p anakot-editor --offline` (95 passed, 0 failed).
> - **Baseline snapshots (`/tmp/anakot-baseline/`, 1440x900, isolated via `ANAKOT_CONFIG_DIR=/tmp/anakot-baseline-cfg`):** `default-studio.png` (358K), `demo-settings.png` (361K), `demo-shortcuts.png` (374K), `demo-mcp.png` (348K), `demo-update-modal.png` (358K). *(Note: current header menu has no standalone `--demo-*` CLI flag yet; `--demo-project-menu` is added in Phase 2.)*
> - **Confirmed data locations:**
>   - Config (`~/.config/anakot/`, honoring `ANAKOT_CONFIG_DIR` and `ANAKOT_SETTINGS_PATH` for `settings.json`): `settings.json`, `secrets.json` (mode `0600`), `ui.json`, `recent_projects.json`, `catalog.json`, `updater.json`.
>   - Cache: `~/.cache/anakot/workspaces/` (via `dirs::cache_dir()/anakot/workspaces`) and per-project `<project_root>/.cache/tts/` (with quota fallback to `~/.config/anakot/` when no project root is active).

**Exit criteria:** Baseline test results and reference PNGs recorded before implementation changes begin.

---

## Phase 1 — Settings Core, Validation & Persistence (`crates/anakot-settings`)

- [x] Add `"crates/anakot-settings"` to `[workspace.members]` and `[workspace.dependencies]` in `Cargo.toml`.
- [x] Create `crates/anakot-settings/Cargo.toml` (`serde`, `serde_json`, `dirs`, `chrono`, `thiserror`; dev-dep `tempfile`).
- [x] Create `crates/anakot-settings/src/registry.rs` with `PreferenceId`, `PreferenceMeta`, `PreferenceCategory`, `PreferenceGroup`, `ControlKind` (`Toggle`, `Integer`, `Decimal`, `Color`, `Choice`, `Text`, `FontFamily`, `Path`), `WindowStyle`, `ColorScheme`, `PlayheadFollowMode`, `GpuPowerPreference`, defaults, bounds, search keywords, and `implemented` capability gating:
  - Interface: `window_style`, `color_scheme`, `theme_color` (`#cba6f7`)
  - General / Studio (migrated from `AppSettings`): `auto_check_updates`, `show_guides`, `show_ruler`, `magnet_snap`, `follow_ai`, `mcp_enabled`
  - Captions & Text: `caption_font_size` (8..=240, default 48), `caption_background_color` (`#11111bcc`), `text_font_family`
  - Timeline: `default_visual_duration_sec` (0.1..=60.0, default 5.0), `timeline_snap_radius_px` (1..=50, default 10), `timeline_selection_follows_playhead` (false), `timeline_scrub_stops_playback` (true), `timeline_playhead_follow` (`edge` | `page` | `center` | `off`), `timeline_scroll_speed_pct` (25..=400, default 100), `default_audio_crossfade_sec` (0.0..=10.0, default 0.5)
  - Preview: `preview_controls_visible` (true), `text_selection_color` (`#cba6f759`), `preview_padding_px` (0..=200, default 16), `preview_shadow_size_px` (0..=200, default 14)
  - Performance: `gpu_power_preference` (`high_performance` | `default` | `low_power`)
  - Integrations: `ffmpeg_binary_path` (blank = auto-detect)
- [x] Create `crates/anakot-settings/src/store.rs` implementing `SettingsBackend` (`JsonFileBackend`), `SettingsStore`, `SettingsSnapshot`, and `SettingsWarning`:
  - Path resolution: `ANAKOT_SETTINGS_PATH` -> `ANAKOT_CONFIG_DIR/settings.json` -> `dirs::config_dir()/anakot/settings.json`.
  - Schema v2 (`schema_version`, `key_values`, reserved `trusted_sources`).
  - Automatic migration from legacy flat v1 `AppSettings` JSON files.
  - Preservation of unknown keys across saves.
  - Corrupt/truncated JSON recovery with backup to `settings.json.bak` and non-fatal warning.
  - Atomic write via unique `.settings.json.<pid>.<seq>.tmp` + `sync_all()` + `rename()` and `0o700` config dir permissions on Unix.
  - Change tracking (`take_dirty_keys()`) for live runtime updates.
- [x] Update `crates/anakot-editor/src/settings.rs` to delegate to `anakot-settings` while preserving `settings_path()` compatibility.
- [x] Write unit tests in `anakot-settings` covering defaults, round-trip persistence, legacy v1 migration, unknown-key preservation, corrupt-file `.bak` recovery, clamping/validation for every control type, and `ANAKOT_SETTINGS_PATH` isolation.
- [x] Verify: `cargo test -p anakot-settings && cargo clippy -p anakot-settings --all-targets -- -D warnings`.

> **Phase 1 notes:** 31 `anakot-settings` tests + clippy clean; `cargo test -p anakot-editor settings` (5 tests) passes. Only explicitly-set keys are written to `key_values`. Non-legacy preferences ship with `implemented: false` and are flipped on as Phases 4–6 wire their runtime hooks. Type-invalid known values fall back to defaults but are preserved raw until changed.

**Exit criteria:** `anakot-settings` passes all unit/clippy checks; no UI/menu module parses raw settings JSON.

---

## Phase 2 — Project Options (Hamburger) Menu Shell

- [x] Create `crates/anakot-editor/src/project_menu.rs` with a pure menu model (`ProjectMenuAction`, `MenuEntry`, `MenuSection`, `MenuCapabilities`, `MenuContext`, `ProjectMenuUiState`):
  - Section 1: New Project, Open Project…, New Track submenu (`Comment Track`, `Caption Track`, `Video Track`, `Audio Track`), Import, Find Missing Media…, Save, Save As…
  - Section 2: Undo, Redo (gated by history availability)
  - Section 3: Settings, Connect AI App (MCP), Shortcuts, Check for Updates, Restart Local Service (capability-hidden)
  - Section 4: About Anakot, Close
  - Pure `filter()` that removes unimplemented actions, hides Close/Save when inapplicable, filters submenu children, and drops empty sections.
- [x] Upgrade `crates/anakot-editor/src/ui_header.rs`:
  - Set `header:menu` tooltip/accessible label to `"Project options"` with active highlight when open.
  - Render sectioned dropdown and `New Track` submenu on `ui_popover` (Pass F) before panels, right-aligned and clamped to window bounds, with dividers, chevrons, disabled styling, and hover-tunnel stability.
  - Implement pointer interaction (select action, outside-click dismissal with zero click-through) and keyboard navigation (`Up`/`Down`, `Right`/`Left` for submenu, `Enter`/`Space`, `Esc`).
- [x] Wire `EditorState::activate_project_action` in `crates/anakot-editor/src/state.rs` and `request_exit` handling in `crates/anakot-editor/src/app.rs` for immediately backed actions (`NewTrack`, `Save` when disk-backed, `Undo`, `Redo`, `Settings`, `ConnectMcp`, `Shortcuts`, `CheckForUpdates`, `AboutAnakot`, `Close`). Keep Phase 7 actions capability-hidden until implemented.
- [x] Update existing header-menu tests and add unit/simulated-UI tests for section ordering, filtering, New Track submenu navigation, keyboard activation, and zero click-through.
- [x] Add `--demo-project-menu` and `--demo-project-submenu` CLI flags in `crates/anakot-editor/src/main.rs`.
- [x] Verify: `cargo test -p anakot-editor project_menu header_menu`.

> **Phase 2 notes:** Verified 12/12 tests passing (`cargo test -p anakot-editor --offline -- project_menu header_menu`); `exit_requested` is wired in `app.rs` (`RedrawRequested` and `about_to_wait`). `AboutAnakot` and Phase 7 actions remain capability-hidden in `MenuCapabilities::CURRENT`.

**Exit criteria:** Hamburger button opens the sectioned menu; every visible entry executes a tested action with zero click-through.

---

## Phase 3 — Modal State Machine, Reusable Controls & Settings Panel Shell

- [x] Introduce `ActiveModal` enum (`None`, `Settings`, `Shortcuts`, `Export`, `Mcp`, `Updater`, `About`, `NewProject`, `OpenProjectPath`, `SaveAs`, `MissingMedia`, `ConfirmUnsaved`) in `crates/anakot-editor/src/state.rs`.
- [x] Migrate `crates/anakot-editor/src/renderer.rs` (both Hub and Studio modes) and `app.rs` to drive modal masking, popover dismissal, Esc close, and fresh-modal click suppression from `ActiveModal`.
- [x] Add reusable original settings controls in `crates/anakot-ui/src/widgets.rs` and any needed vector icons in `crates/anakot-ui/src/icons.rs`:
  - `draw_toggle_switch`, `draw_choice_row` (with anchored popover), `draw_numeric_spinner` (clamped + stepper buttons + commit/revert), `draw_color_field` (swatch + hex/RGBA input), `draw_path_row` (input + Browse/Clear + status badge), `draw_settings_section_header`, `draw_status_row`, `draw_modal_frame`, `draw_scrollbar`.
  - Support hover, active, focus, disabled, and error states.
- [x] Rebuild `crates/anakot-editor/src/ui_settings.rs` with `SettingsUiState`:
  - Two-pane layout: left category rail (`Appearance`, `General`, `Performance`, `Cache`, `Integrations`) + scrollable right content pane, collapsing cleanly to a top strip on narrow viewports (`< 640px`).
  - Search bar (`Ctrl+F` inside Settings) with tokenized case-insensitive `matches_words` matching across category, group, label, description, and registry keywords; grouped results; `"No matching settings"` empty state; clear button; global shortcut suppression while focused.
  - Async refresh hook (`poll_changes`) polled from `EditorState::tick`.
  - Footer with reset affordance, live save status, and `Done` button.
- [x] Extend `--demo-settings [appearance|general|performance|cache|integrations|search]` in `crates/anakot-editor/src/main.rs` (keeping bare `--demo-settings` backwards-compatible).
- [x] Add tests for `ActiveModal` mutual exclusion, input masking, backdrop/Esc dismissal, category switching, scroll clamping, search filtering/clear, and snapshot rendering.
- [x] Verify: `cargo test -p anakot-ui -p anakot-editor settings active_modal`.

> **Phase 3 notes:**
> - `cargo test -p anakot-ui --offline`: **16 passed, 0 failed** (includes scrollbar clamping and toggle disabled guard).
> - `cargo test -p anakot-editor --offline -- settings active_modal project_menu header_menu modal shortcuts mcp`: **26 passed, 0 failed**.
> - `cargo clippy -p anakot-ui -p anakot-editor --offline --all-targets -- -D warnings`: **clean (0 warnings)**.
> - Snapshots captured under isolated `ANAKOT_CONFIG_DIR=/tmp/anakot-phase3-cfg`: `/tmp/anakot-phase3/settings-desktop.png` (1440×900, 335K) and `/tmp/anakot-phase3/settings-search-narrow.png` (900×600, 131K).
> - Existing Lucide icons in `anakot-ui/src/icons.rs` already covered all required icons (no new SVGs needed).
> - Also migrated modal flags in `ui_header.rs`, `ui_hub.rs`, `ui_mcp.rs`, `ui_chat.rs`, and `ui_welcome.rs`, and fixed toggle hit-rect registration + choice-popover footer masking in `ui_settings.rs`.

**Exit criteria:** Two-pane searchable Settings modal opens from both the menu and `Ctrl+,`, passes click-through and keyboard tests, and renders cleanly at desktop and narrow widths.

---

## Phase 4 — Interface Settings & Runtime Theme

- [x] Refactor `crates/anakot-ui/src/theme.rs` to provide a runtime `ThemePalette` (`active_theme()` / `set_active_theme(ThemeSpec)`) while preserving exact default Catppuccin Mocha constants and existing unit tests (`catppuccin_mocha_brand_palette_matches_logo`, `accent_is_purple_not_crimson`).
- [x] Implement `ThemePalette::from_spec(WindowStyle, ColorScheme, accent_rgb)`:
  - `WindowStyle::Studio` (exact current default tokens/radii), `WindowStyle::Compact` (tighter control radius `5.0`, crisp 1px borders, tighter shadows), `WindowStyle::Elevated` (higher surface contrast, deeper shadows `22.0`).
  - `ColorScheme::Dark` (Catppuccin Mocha), `ColorScheme::Light` (Catppuccin Latte-inspired light surfaces with high-contrast dark text), `ColorScheme::System` (OS/XDG/GTK/env heuristic with safe fallback to Dark).
  - Theme Color presets (`Mauve #cba6f7` default, `Lavender #b4befe`, `Pink #f5c2e7`, `Peach #fab387`, `Sky #89dceb`, `Blue #89b4fa`, `Green #a6e3a1`, `Rose #f38ba8`) plus custom `#RRGGBB` input with WCAG contrast-safe `text_on_accent` derivation.
- [x] Migrate `anakot-ui/src/widgets.rs`, `anakot-editor/src/renderer.rs` (`clear_color`), and `anakot-editor/src/ui_*.rs` to read from `active_theme()`.
- [x] Add the **Interface** group (Window Style, Color Scheme, Theme Color) to Appearance in `ui_settings.rs`, persisting immediately and applying at startup before the first frame.
- [x] Add unit tests for `System` fallback, contrast derivation, style token differences, reload persistence, and snapshots across light/dark, window styles, and custom accents.
- [x] Verify: `cargo test -p anakot-ui theme && cargo test -p anakot-editor theme`.

> **Phase 4 notes:**
> - `cargo test -p anakot-settings --offline`: **31 passed, 0 failed** (enabled `WindowStyle`, `ColorScheme`, `ThemeColor` with `implemented: true`).
> - `cargo test -p anakot-ui --offline`: **21 passed, 0 failed** (5 new theme tests covering Mocha defaults, OS detection/fallback, WCAG contrast, window styles, and Latte light mode).
> - `cargo test -p anakot-editor --offline -- theme settings active_modal`: **10 passed, 0 failed**; re-verified `theme` (2/2 passed) after fixing Light-mode timeline clip-label contrast in `ui_timeline.rs`.
> - `cargo clippy -p anakot-settings -p anakot-ui -p anakot-editor --offline --all-targets -- -D warnings`: **clean (0 warnings)**.
> - Migrated all 27 UI/editor source files to `theme::active_theme()`; grep confirmed zero stale static surface/text/accent/radius constants remain outside `theme.rs`.
> - Snapshots visually inspected under isolated `ANAKOT_SETTINGS_PATH`: `/tmp/anakot-phase4/light-studio.png`, `/tmp/anakot-phase4/dark-compact.png`, `/tmp/anakot-phase4/dark-elevated.png`.
> - Live OS appearance updates wired via `window.theme()` on launch and `WindowEvent::ThemeChanged` in `app.rs`.

**Exit criteria:** Interface settings visibly update the entire studio live and survive restarts; default theme matches baseline snapshots.

---

## Phase 5 — Fixed Preference Pages & Runtime Hooks

- [x] Build fixed preference groups from `anakot-settings` metadata (`Appearance > Captions, Text, Preview, Timeline` and `Performance > GPU`).
- [x] Wire each preference to its real runtime target and write a dedicated unit test per hook:
  - [x] `caption_font_size` -> `crates/anakot-editor/src/quick_add.rs` default text/caption font size.
  - [x] `caption_background_color` -> `quick_add.rs` default caption box fill + preview/export text render.
  - [x] `text_font_family` -> `quick_add.rs` + fallback in `renderer.rs` / `ui_text_edit.rs` (`resolve_text_for_clip`).
  - [x] `default_visual_duration_sec` -> `quick_add.rs` new Text/Shape/Paint/Image clip duration.
  - [x] `timeline_snap_radius_px` -> `state.rs` `snap_time()` & `snap_clip_range()` (replacing hardcoded `10.0`).
  - [x] `timeline_selection_follows_playhead` -> `state.rs` playback tick & `user_scrub_to()` top active clip selection.
  - [x] `timeline_scrub_stops_playback` -> `state.rs` `user_scrub_to()` stops playback when enabled.
  - [x] `timeline_playhead_follow` (`Edge | Page | Center | Off`) -> `state.rs` `ensure_time_visible()` & playback scroll follow.
  - [x] `timeline_scroll_speed_pct` -> `ui_timeline.rs` horizontal wheel pan (`40.0 * pct / 100.0`).
  - [x] `default_audio_crossfade_sec` -> default duration when adding audio intro/outro/cut transitions.
  - [x] `preview_controls_visible` -> `ui_preview.rs` toggleable preview chrome/controls visibility.
  - [x] `text_selection_color` -> `ui_text_edit.rs` & `anakot-ui/src/widgets.rs` text selection highlight fill.
  - [x] `preview_padding_px` -> `anakot-ui/src/layout.rs` `compute_studio_layout` / `fit_aspect_rect` padding.
  - [x] `preview_shadow_size_px` -> `ui_preview.rs` preview stage `push_shadow` spread.
  - [x] `gpu_power_preference` -> `crates/anakot-gpu/src/context.rs` `new_for_surface_with_power` / `new_headless_with_power` (UI notes `"Applies on next launch"`).
- [x] Verify invalid numeric/color inputs clamp or revert cleanly without persisting garbage.
- [x] Verify: `cargo test -p anakot-gpu -p anakot-ui -p anakot-editor settings_hook`.

> **Phase 5 notes:**
> - Marked all 15 Phase 5 preferences `implemented: true` (24 total implemented; `FfmpegBinaryPath` remains gated until Phase 6).
> - Split `EditorState::apply_settings()` into `apply_editor_toggles()` and `apply_theme_settings()` so non-theme preference edits never overwrite global `active_theme()` (and eliminated parallel test races).
> - Combined identical `PlayheadFollowMode::Page` branches in `ensure_time_visible()` to satisfy `clippy::if_same_then_else`.
> - Verification: `anakot-settings` **31/31**, `anakot-gpu -- settings_hook` **1/1**, `anakot-ui` **23/23**, `anakot-editor -- settings_hook quick_add theme settings active_modal` **39/39** (and `settings_hook_timeline_playhead_follow_edge_page_center_off` **1/1** re-run after clippy edit).
> - `cargo clippy -p anakot-settings -p anakot-gpu -p anakot-ui -p anakot-editor --offline --all-targets -- -D warnings`: **exit 0, 0 warnings**.
> - Snapshots visually inspected in `/tmp/anakot-phase5/`: `settings-appearance-scroll.png` (Interface/Captions/Text groups + active scrollbar), `settings-performance-gpu.png` (GPU Preference + `"Applies on next launch"`), `preview-controls-hidden.png` (left Preview Rail & Transport Bar hidden, right Tool Rail visible, 48px stage padding, zero shadow).

**Exit criteria:** Every visible fixed preference persists, reloads, and measurably alters its runtime target with automated test coverage.

---

## Phase 6 — Dynamic Pages: Integrations, Cache, Shortcuts & About

- [x] **Integrations — Gemini API Key for TTS (BYOK) (`ui_settings.rs`, `ui_inspector/audio.rs`, `state.rs`):**
  - Read live status from `anakot_tts::gemini_client::api_key_status()` (`Configured via secrets.json` / `Using GEMINI_API_KEY env` / `Not configured — required for Text-to-Speech`) and display only the masked key (`AIza...1234`).
  - Provide BYOK key input (masked/password-style entry, never echoed in logs/snapshots/settings.json) with `Set Key` / `Change Key`, `Save`, `Cancel`, and `Clear` actions calling `anakot_tts::gemini_client::save_api_key(...)` (atomic `0o600` `~/.config/anakot/secrets.json`).
  - Show a clear note when `GEMINI_API_KEY` env var is active (taking precedence over the saved file key).
  - Add a BYOK check in `crates/anakot-editor/src/ui_inspector/audio.rs` (`render_tts_voiceover_card`): when no Gemini API key is configured, show a compact prompt (`"Gemini API key required for TTS"`) with a **`Set API Key…`** button that opens **Settings → Integrations** (`open_settings_at(SettingsCategory::Integrations)`) and focuses the Gemini API key field; refresh cached key status immediately after saving/clearing.
- [x] **Integrations — FFmpeg Tool Path (`anakot-media`, `ui_settings.rs`):**
  - Add thread-safe `set_ffmpeg_binary_override(Option<PathBuf>)` in `crates/anakot-media/src/waveform.rs` checked by `ffmpeg_binary()` and sibling lookup in `probe.rs` (`ffprobe_binary()`).
  - Add path input + `Browse…` (`FileDialogTarget::PickFfmpegBinary`) + `Clear` + background async `-version` check polled in `EditorState::tick`.
- [x] **Integrations — External AI Bridge (MCP):**
  - Migrate existing MCP toggle, live bridge status, and `Configure…` button into Integrations.
- [x] **Cache Page (`crates/anakot-editor/src/cache_manager.rs`):**
  - Async scan of Anakot-owned cache dirs only (`dirs::cache_dir()/anakot/workspaces`, active `<project_root>/.cache/tts`, `dirs::cache_dir()/anakot/tts`).
  - Show per-bucket size/file counts and total; two-step inline confirmation for `Clear Cache`; disable during active export/TTS jobs; enforce canonical path containment check so user/project files can never be deleted.
- [x] **Unified Shortcuts Registry & Panel (`crates/anakot-editor/src/shortcuts.rs`):**
  - Centralize all shortcut definitions (`id`, `keys_display`, `description`, `category`, `binding`, `scope`).
  - Route `dispatch_global_shortcuts` in `crates/anakot-editor/src/app.rs` through `shortcuts.rs`.
  - Replace hardcoded list in `renderer.rs` with a searchable read-only Shortcuts panel reusing Settings search/row primitives.
- [x] **About Anakot Modal (`crates/anakot-editor/src/ui_about.rs`):**
  - Display Anakot brand logo, version, OS/arch, MIT license summary, GPU adapter info, `Check for Updates` action, and `Close`.
- [x] Add unit/integration tests for BYOK Gemini API key states (`0o600` temp file + env precedence, masked rendering, zero secret leakage in `settings.json`/logs, TTS card `Set API Key…` deep-link to Integrations), FFmpeg override & async validation, cache measurement/clear + path-safety guard, shortcut registry/dispatch parity, and snapshots.
- [x] Verify: `cargo test -p anakot-media -p anakot-tts -p anakot-editor integrations cache shortcuts`.

> **Phase 6 notes:**
> - Hardened masked text inputs (`TextEditState::handle_keys_ex`) in `crates/anakot-ui/src/input.rs` + `widgets.rs` so `Ctrl+C`/`Ctrl+X` cannot leak masked secrets to the clipboard while keeping `Ctrl+V` paste and `Ctrl+A` select-all active.
> - Enabled `PreferenceId::FfmpegBinaryPath` (`implemented: true`, bringing all 25/25 settings live) and `MenuCapabilities::CURRENT.about = true`; added `--demo-about` snapshot flag.
> - Created `cache_manager.rs` (symlink/traversal-safe async scanner & cleaner for `workspaces`, project `.cache/tts`, and global `tts`), `shortcuts.rs` (43 unified shortcuts powering `app::dispatch_global_shortcuts` and searchable read-only modal), and `ui_about.rs` (brand logo, version, OS/arch, live `wgpu::AdapterInfo`, MIT license, `Check for Updates`, `Close`).
> - Verification: `anakot-media` **9/9**, `anakot-settings` **31/31**, `anakot-tts` **11/11**, `anakot-ui` **24/24**, `anakot-editor -- integrations cache shortcuts about project_menu header_menu settings active_modal app::tests` **44/44**.
> - `cargo clippy -p anakot-settings -p anakot-ui -p anakot-media -p anakot-tts -p anakot-editor --offline --all-targets -- -D warnings`: **exit 0, 0 warnings**.
> - Snapshots visually inspected in `/tmp/anakot-phase6/` (isolated `ANAKOT_SETTINGS_PATH` & `ANAKOT_CONFIG_DIR`): `settings-integrations.png` (Speech & TTS, Tools/FFmpeg, External AI Bridge all visible without scroll), `settings-cache.png` (summary + 3 bucket cards), `shortcuts-modal.png` (43 searchable shortcuts + mono keycaps + scrollbar), `about-modal.png` (brand logo, `v0.10.0`, `linux (x86_64)`, live `NVIDIA GeForce GTX 1050 (Vulkan, DiscreteGpu)`).

**Exit criteria:** All dynamic pages update asynchronously off the UI thread; every visible action is functional and tested.

---

## Phase 7 — Complete Project Options Menu Actions

- [x] Add dirty tracking (`last_saved_manifest_hash` / `is_dirty()`) in `crates/anakot-editor/src/state.rs`.
- [x] **New Project:** Wire menu action to reusable in-app `NewProject` modal (with `rfd` Browse for location), scaffold via `welcome::create_project_with_options`, switch project, retarget watcher, record recent project.
- [x] **Open Project…:** Wire to non-blocking `FileDialogTarget::OpenStudioProject` (`rfd` folder picker) with in-app path fallback for headless tests and `ConfirmUnsaved` prompt when dirty.
- [x] **Save / Save As…:** Wire `Save` (`Ctrl+S`) for disk-backed projects (delegating to `Save As…` when unsaved) and `Save As…` (`Ctrl+Shift+S`) via destination picker/modal that writes project + motion scenes and retargets `project_root` & `ProjectWatcher`.
- [x] **Find Missing Media…:** Scan manifest `source_path` / `motion_path` references; toast if all present, or open `ActiveModal::MissingMedia` with per-item `Locate…` (`ReplaceClipSource`) and `Remove Clip` actions + live refresh.
- [x] **Import…:** Wire to existing `FileDialogTarget::ImportMediaFiles` and enable in `MenuCapabilities`.
- [x] **Close (`Ctrl+Q`):** Prompt `ActiveModal::ConfirmUnsaved` (`Save & Quit` / `Discard & Quit` / `Cancel`) when dirty; shut down background jobs cleanly and exit event loop.
- [x] Keep `Restart Local Service` capability-hidden (`false`).
- [x] Enable all completed actions in `MenuCapabilities` and add round-trip tests in `tempfile` dirs for create/open/save/save-as, watcher retargeting, missing-media scan/locate/remove, dirty-close prompt, and full menu snapshot.
- [x] Verify: `cargo test -p anakot-project -p anakot-editor project_lifecycle missing_media`.

> **Phase 7 notes:**
> - Added `save_project_as` in `crates/anakot-project/src/workspace.rs` (scaffolds dirs, copies regular files from `motion/` and `assets/` skipping symlinks, preserves external absolute media paths as references, writes in-memory motion scenes, rejects self-subdirectories).
> - Wired dirty tracking (`last_saved_manifest_hash`, `is_dirty()`, header `•` indicator), `PendingUnsavedAction`, `SaveAsModalState`, `MissingMediaEntry` with sibling/exact-path relinking, watcher retargeting, `FileDialogTarget::{OpenStudioProject, PickSaveAsLocation}`, and Studio shortcuts (`Ctrl+N`, `Ctrl+O`, `Ctrl+Shift+S`).
> - Created `crates/anakot-editor/src/ui_project_modals.rs` (`SaveAs`, `MissingMedia`, `ConfirmUnsaved`), enabled all supported actions in `MenuCapabilities::CURRENT` (15 rows; `Restart Local Service` stays hidden), and added `--demo-save-as`, `--demo-missing-media`, `--demo-confirm-unsaved`.
> - Verification: `anakot-project` **13/13**, `anakot-editor -- project_lifecycle missing_media project_menu header_menu shortcuts active_modal app::tests` **20/20**.
> - `cargo clippy -p anakot-project -p anakot-editor --offline --all-targets -- -D warnings`: **exit 0, 0 warnings**.
> - Snapshots visually inspected in `/tmp/anakot-phase7/`: `menu-full.png` (15 rows across 4 sections, `Restart Local Service` hidden), `menu-submenu.png` (left-flipped `New Track` submenu), `modal-save-as.png`, `modal-missing-media.png` (dirty dot, `Media`/`Motion` badges, `Locate…`/`Remove`), `modal-confirm-unsaved.png` (dirty dot, `Cancel`/`Discard & Quit`/`Save & Quit`).

**Exit criteria:** Full Project options menu is live with all Anakot-supported actions tested end-to-end.

---

## Phase 8 — QA, Accessibility, Performance & Documentation

- [x] Run full interaction & click-through test matrix (pointer + keyboard for menu, submenu, Settings categories, search, choice popovers, Shortcuts, About, Missing Media, ConfirmUnsaved; verify focused text inputs block global shortcuts).
- [x] Capture and inspect headless PNG snapshots at `1440x900` and `900x600`:
  ```bash
  cargo run -p anakot-editor -- --snapshot /tmp/anakot-verify/menu.png --demo-project-menu
  cargo run -p anakot-editor -- --snapshot /tmp/anakot-verify/menu-submenu.png --demo-project-submenu
  cargo run -p anakot-editor -- --snapshot /tmp/anakot-verify/settings-appearance.png --demo-settings appearance
  cargo run -p anakot-editor -- --snapshot /tmp/anakot-verify/settings-integrations.png --demo-settings integrations
  cargo run -p anakot-editor -- --snapshot /tmp/anakot-verify/settings-search.png --demo-settings search
  cargo run -p anakot-editor -- --width 900 --height 600 --snapshot /tmp/anakot-verify/settings-narrow.png --demo-settings appearance
  ```
- [x] Verify failure/resilience paths: corrupt `settings.json` -> `.bak`, read-only config dir toast, `secrets.json` `0600`, cache traversal rejection, invalid FFmpeg path handling.
- [x] Verify UI performance: zero blocking subprocess/filesystem scans on the render thread.
- [x] Run full-workspace verification gates before final push:
  ```bash
  cargo test --workspace
  cargo clippy --workspace --all-targets -- -D warnings
  ```
- [x] Update project docs with `settings.json` path, `ANAKOT_SETTINGS_PATH`/`ANAKOT_CONFIG_DIR`, `GEMINI_API_KEY`, FFmpeg override, and `--demo-*` snapshot flags.
- [x] Final clean-room audit of the diff.

> **Phase 8 notes:**
> - Wired corrupt/unreadable `settings.json` recovery warning toast on startup in `crates/anakot-editor/src/state.rs`.
> - Added `qa_interaction_matrix_pointer_keyboard_modals_and_shortcut_blocking` and `qa_resilience_corrupt_backup_readonly_toast_0600_cache_and_ffmpeg` in `crates/anakot-editor/src/main.rs`.
> - Render-thread audit confirmed zero `Command::new` or blocking filesystem scans in `ui_*.rs`, `shortcuts.rs`, `project_menu.rs`, or `renderer.rs` (`ui_preferences.rs` only runs on load/save actions; `renderer.rs::write_rgba8_png` only runs in headless `--snapshot`).
> - Updated `README.md` with Settings/Project options menu/Shortcuts highlights, `settings.json`, `ANAKOT_SETTINGS_PATH`/`ANAKOT_CONFIG_DIR`, `secrets.json`/`GEMINI_API_KEY`, `ffmpeg_binary_path`, cache bucket paths, and all `--demo-*` snapshot CLI flags.
> - Visually inspected all 6 isolated snapshots in `/tmp/anakot-verify/` (`menu.png`, `menu-submenu.png`, `settings-appearance.png`, `settings-integrations.png`, `settings-search.png`, `settings-narrow.png` at `900x600`): zero clipping, overlap, or contrast issues.
> - Full-workspace gates: `cargo clippy --workspace --offline --all-targets -- -D warnings` **exit 0, 0 warnings**; workspace tests **343 passed, 0 failed** across 12/13 crates (`anakot-agents` 9, `anakot-core` 49, `anakot-editor` 137, `anakot-export` 9, `anakot-gpu` 22, `anakot-mcp` 4, `anakot-media` 9, `anakot-project` 13, `anakot-settings` 31, `anakot-tts` 11, `anakot-ui` 24, `anakot-updater` 25). Only `anakot-slang-build` (4/4, untouched) could not find `/home/spiderweb/.local/opt/slang/bin/slangc` through the sandboxed symlink — re-run `cargo test -p anakot-slang-build --lib` outside the sandbox before pushing to `main`.
> - Clean-room audit passed with zero external app/GPL references in new/updated modules; `plan.md` untouched (`Dec 30 15:00`).

---

## Phase 9 (Conditional) — Deferred Modules

Completed real-backend subset (Remote Servers and external tools without backends remain deferred):

- [x] **Trust:** Activate `trusted_sources` store & Trust settings page (opt-in `require_project_trust` gating AI Co-Editor submissions and mutating MCP bridge commands per trusted folder).
- [ ] **Servers:** Add Project/Inference Server discovery & configuration only if remote server backends exist.
- [ ] **External Tool Integrations:** ~~CLI installer~~ implemented in **Settings → Integrations › Tools** (`~/.local/bin/anakot` symlink installer); Blender / Browser / yt-dlp remain deferred until Anakot invokes those tools.
- [x] **Code Theme:** Enable code theme preference (`catppuccin_mocha`, `catppuccin_latte`, `one_dark`, `nord`, `solarized_dark`) with live syntax highlighting in the AI Co-Editor live code preview and Settings → Appearance swatch.

> **Phase 9 notes:**
> - **Schema & Trust Store (`crates/anakot-settings`):** Added `CodeTheme`, `PreferenceCategory::Trust`, `PreferenceGroup::Trust`, `PreferenceId::CodeTheme`, `PreferenceId::RequireProjectTrust` (default `false`), and typed `TrustedSource` helpers (`trusted_source_entries`, `is_path_trusted`, `trust_path`, `untrust_path`, `clear_trusted_sources`) preserving legacy non-path array elements like `{"id": "local"}` verbatim.
> - **Syntax Highlighting (`crates/anakot-editor/src/code_highlight.rs`):** Added 5-palette tokenizer/renderer wired into the AI Co-Editor `Live Code / Manifest Preview` (`ui_chat.rs`) and a live 3-line preview swatch under `Appearance › Text` (`ui_settings.rs`).
> - **Anakot CLI Installer (`crates/anakot-editor/src/cli_installer.rs`):** Added atomic Unix symlink install/update/remove helpers for `~/.local/bin/anakot` that never overwrite or delete non-symlink executables; cached off-render in `EditorState::cli_install_status` and exposed under `Integrations › Tools` while keeping MCP and FFmpeg controls visible without scrolling.
> - **Trust Gate (`state.rs`, `ui_chat.rs`, `ui_settings.rs`):** Gated AI composer/steer submissions and mutating MCP commands (`CommitManifest`, `UpsertMotionScene`, `ControlStudio`) when `require_project_trust` is enabled on an untrusted disk project; added the amber trust bar above the composer (`Trust Folder` / `Trust…`) and **Settings → Trust** management page with `Add Folder…`, `Trust Current`, `Remove`, and `Clear All`.
> - **Deferred (no dead controls):** Remote **Servers** and external tools (**Blender**, **Browser**, **yt-dlp**) remain unimplemented until their backends exist.
> - **Targeted verification:** `cargo test -p anakot-settings --offline` (33/33 passed), targeted `cargo test -p anakot-editor --offline` (34/34 passed across `phase9`, `code_highlight`, `cli_installer`, `settings`, `active_modal`, `qa_interaction`, `chat`), and `cargo clippy -p anakot-settings -p anakot-editor --offline --all-targets -- -D warnings` (exit 0, 0 warnings).
> - **Snapshots visually inspected (`/tmp/anakot-phase9/`):** `settings-trust.png`, `settings-integrations-cli.png`, `ai-code-theme-mocha.png`, `ai-code-theme-latte.png` — crisp contrast, clear token highlighting across Mocha and Latte, and zero clipping or overlap.
