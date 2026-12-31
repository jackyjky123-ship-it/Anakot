# Anakot Studio — Settings & Project Options Menu Tasks

> **Status:** Planned — ready for phased implementation.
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

- [ ] Create `crates/anakot-editor/src/project_menu.rs` with a pure menu model (`ProjectMenuAction`, `MenuEntry`, `MenuSection`, `MenuCapabilities`, `MenuContext`, `ProjectMenuUiState`):
  - Section 1: New Project, Open Project…, New Track submenu (`Comment Track`, `Caption Track`, `Video Track`, `Audio Track`), Import, Find Missing Media…, Save, Save As…
  - Section 2: Undo, Redo (gated by history availability)
  - Section 3: Settings, Connect AI App (MCP), Shortcuts, Check for Updates, Restart Local Service (capability-hidden)
  - Section 4: About Anakot, Close
  - Pure `filter()` that removes unimplemented actions, hides Close/Save when inapplicable, filters submenu children, and drops empty sections.
- [ ] Upgrade `crates/anakot-editor/src/ui_header.rs`:
  - Set `header:menu` tooltip/accessible label to `"Project options"` with active highlight when open.
  - Render sectioned dropdown and `New Track` submenu on `ui_popover` (Pass F) before panels, right-aligned and clamped to window bounds, with dividers, chevrons, disabled styling, and hover-tunnel stability.
  - Implement pointer interaction (select action, outside-click dismissal with zero click-through) and keyboard navigation (`Up`/`Down`, `Right`/`Left` for submenu, `Enter`/`Space`, `Esc`).
- [ ] Wire `EditorState::activate_project_action` in `crates/anakot-editor/src/state.rs` and `request_exit` handling in `crates/anakot-editor/src/app.rs` for immediately backed actions (`NewTrack`, `Save` when disk-backed, `Undo`, `Redo`, `Settings`, `ConnectMcp`, `Shortcuts`, `CheckForUpdates`, `AboutAnakot`, `Close`). Keep Phase 7 actions capability-hidden until implemented.
- [ ] Update existing header-menu tests and add unit/simulated-UI tests for section ordering, filtering, New Track submenu navigation, keyboard activation, and zero click-through.
- [ ] Add `--demo-project-menu` and `--demo-project-submenu` CLI flags in `crates/anakot-editor/src/main.rs`.
- [ ] Verify: `cargo test -p anakot-editor project_menu header_menu`.

**Exit criteria:** Hamburger button opens the sectioned menu; every visible entry executes a tested action with zero click-through.

---

## Phase 3 — Modal State Machine, Reusable Controls & Settings Panel Shell

- [ ] Introduce `ActiveModal` enum (`None`, `Settings`, `Shortcuts`, `Export`, `Mcp`, `Updater`, `About`, `NewProject`, `OpenProjectPath`, `SaveAs`, `MissingMedia`, `ConfirmUnsaved`) in `crates/anakot-editor/src/state.rs`.
- [ ] Migrate `crates/anakot-editor/src/renderer.rs` (both Hub and Studio modes) and `app.rs` to drive modal masking, popover dismissal, Esc close, and fresh-modal click suppression from `ActiveModal`.
- [ ] Add reusable original settings controls in `crates/anakot-ui/src/widgets.rs` and any needed vector icons in `crates/anakot-ui/src/icons.rs`:
  - `draw_toggle_switch`, `draw_choice_row` (with anchored popover), `draw_numeric_spinner` (clamped + stepper buttons + commit/revert), `draw_color_field` (swatch + hex/RGBA input), `draw_path_row` (input + Browse/Clear + status badge), `draw_settings_section_header`, `draw_status_row`, `draw_modal_frame`, `draw_scrollbar`.
  - Support hover, active, focus, disabled, and error states.
- [ ] Rebuild `crates/anakot-editor/src/ui_settings.rs` with `SettingsUiState`:
  - Two-pane layout: left category rail (`Appearance`, `General`, `Performance`, `Cache`, `Integrations`) + scrollable right content pane, collapsing cleanly to a top strip on narrow viewports (`< 640px`).
  - Search bar (`Ctrl+F` inside Settings) with tokenized case-insensitive `matches_words` matching across category, group, label, description, and registry keywords; grouped results; `"No matching settings"` empty state; clear button; global shortcut suppression while focused.
  - Async refresh hook (`poll_changes`) polled from `EditorState::tick`.
  - Footer with reset affordance, live save status, and `Done` button.
- [ ] Extend `--demo-settings [appearance|general|performance|cache|integrations|search]` in `crates/anakot-editor/src/main.rs` (keeping bare `--demo-settings` backwards-compatible).
- [ ] Add tests for `ActiveModal` mutual exclusion, input masking, backdrop/Esc dismissal, category switching, scroll clamping, search filtering/clear, and snapshot rendering.
- [ ] Verify: `cargo test -p anakot-ui -p anakot-editor settings active_modal`.

**Exit criteria:** Two-pane searchable Settings modal opens from both the menu and `Ctrl+,`, passes click-through and keyboard tests, and renders cleanly at desktop and narrow widths.

---

## Phase 4 — Interface Settings & Runtime Theme

- [ ] Refactor `crates/anakot-ui/src/theme.rs` to provide a runtime `ThemePalette` (`active_theme()` / `set_active_theme(ThemeSpec)`) while preserving exact default Catppuccin Mocha constants and existing unit tests (`catppuccin_mocha_brand_palette_matches_logo`, `accent_is_purple_not_crimson`).
- [ ] Implement `ThemePalette::from_spec(WindowStyle, ColorScheme, accent_rgb)`:
  - `WindowStyle::Studio` (exact current default tokens/radii), `WindowStyle::Compact` (tighter control radius `5.0`, crisp 1px borders, tighter shadows), `WindowStyle::Elevated` (higher surface contrast, deeper shadows `22.0`).
  - `ColorScheme::Dark` (Catppuccin Mocha), `ColorScheme::Light` (Catppuccin Latte-inspired light surfaces with high-contrast dark text), `ColorScheme::System` (OS/XDG/GTK/env heuristic with safe fallback to Dark).
  - Theme Color presets (`Mauve #cba6f7` default, `Lavender #b4befe`, `Pink #f5c2e7`, `Peach #fab387`, `Sky #89dceb`, `Blue #89b4fa`, `Green #a6e3a1`, `Rose #f38ba8`) plus custom `#RRGGBB` input with WCAG contrast-safe `text_on_accent` derivation.
- [ ] Migrate `anakot-ui/src/widgets.rs`, `anakot-editor/src/renderer.rs` (`clear_color`), and `anakot-editor/src/ui_*.rs` to read from `active_theme()`.
- [ ] Add the **Interface** group (Window Style, Color Scheme, Theme Color) to Appearance in `ui_settings.rs`, persisting immediately and applying at startup before the first frame.
- [ ] Add unit tests for `System` fallback, contrast derivation, style token differences, reload persistence, and snapshots across light/dark, window styles, and custom accents.
- [ ] Verify: `cargo test -p anakot-ui theme && cargo test -p anakot-editor theme`.

**Exit criteria:** Interface settings visibly update the entire studio live and survive restarts; default theme matches baseline snapshots.

---

## Phase 5 — Fixed Preference Pages & Runtime Hooks

- [ ] Build fixed preference groups from `anakot-settings` metadata (`Appearance > Captions, Text, Preview, Timeline` and `Performance > GPU`).
- [ ] Wire each preference to its real runtime target and write a dedicated unit test per hook:
  - [ ] `caption_font_size` -> `crates/anakot-editor/src/quick_add.rs` default text/caption font size.
  - [ ] `caption_background_color` -> `quick_add.rs` default caption box fill + preview/export text render.
  - [ ] `text_font_family` -> `quick_add.rs` + fallback in `renderer.rs` / `ui_text_edit.rs` (`resolve_text_for_clip`).
  - [ ] `default_visual_duration_sec` -> `quick_add.rs` new Text/Shape/Paint/Image clip duration.
  - [ ] `timeline_snap_radius_px` -> `state.rs` `snap_time()` & `snap_clip_range()` (replacing hardcoded `10.0`).
  - [ ] `timeline_selection_follows_playhead` -> `state.rs` playback tick & `user_scrub_to()` top active clip selection.
  - [ ] `timeline_scrub_stops_playback` -> `state.rs` `user_scrub_to()` stops playback when enabled.
  - [ ] `timeline_playhead_follow` (`Edge | Page | Center | Off`) -> `state.rs` `ensure_time_visible()` & playback scroll follow.
  - [ ] `timeline_scroll_speed_pct` -> `ui_timeline.rs` horizontal wheel pan (`40.0 * pct / 100.0`).
  - [ ] `default_audio_crossfade_sec` -> default duration when adding audio intro/outro/cut transitions.
  - [ ] `preview_controls_visible` -> `ui_preview.rs` toggleable preview chrome/controls visibility.
  - [ ] `text_selection_color` -> `ui_text_edit.rs` & `anakot-ui/src/widgets.rs` text selection highlight fill.
  - [ ] `preview_padding_px` -> `anakot-ui/src/layout.rs` `compute_studio_layout` / `fit_aspect_rect` padding.
  - [ ] `preview_shadow_size_px` -> `ui_preview.rs` preview stage `push_shadow` spread.
  - [ ] `gpu_power_preference` -> `crates/anakot-gpu/src/context.rs` `new_for_surface_with_power` / `new_headless_with_power` (UI notes `"Applies on next launch"`).
- [ ] Verify invalid numeric/color inputs clamp or revert cleanly without persisting garbage.
- [ ] Verify: `cargo test -p anakot-gpu -p anakot-ui -p anakot-editor settings_hook`.

**Exit criteria:** Every visible fixed preference persists, reloads, and measurably alters its runtime target with automated test coverage.

---

## Phase 6 — Dynamic Pages: Integrations, Cache, Shortcuts & About

- [ ] **Integrations — Gemini API Key for TTS (BYOK) (`ui_settings.rs`, `ui_inspector/audio.rs`, `state.rs`):**
  - Read live status from `anakot_tts::gemini_client::api_key_status()` (`Configured via secrets.json` / `Using GEMINI_API_KEY env` / `Not configured — required for Text-to-Speech`) and display only the masked key (`AIza...1234`).
  - Provide BYOK key input (masked/password-style entry, never echoed in logs/snapshots/settings.json) with `Set Key` / `Change Key`, `Save`, `Cancel`, and `Clear` actions calling `anakot_tts::gemini_client::save_api_key(...)` (atomic `0o600` `~/.config/anakot/secrets.json`).
  - Show a clear note when `GEMINI_API_KEY` env var is active (taking precedence over the saved file key).
  - Add a BYOK check in `crates/anakot-editor/src/ui_inspector/audio.rs` (`render_tts_voiceover_card`): when no Gemini API key is configured, show a compact prompt (`"Gemini API key required for TTS"`) with a **`Set API Key…`** button that opens **Settings → Integrations** (`open_settings_at(SettingsCategory::Integrations)`) and focuses the Gemini API key field; refresh cached key status immediately after saving/clearing.
- [ ] **Integrations — FFmpeg Tool Path (`anakot-media`, `ui_settings.rs`):**
  - Add thread-safe `set_ffmpeg_binary_override(Option<PathBuf>)` in `crates/anakot-media/src/waveform.rs` checked by `ffmpeg_binary()` and sibling lookup in `probe.rs` (`ffprobe_binary()`).
  - Add path input + `Browse…` (`FileDialogTarget::PickFfmpegBinary`) + `Clear` + background async `-version` check polled in `EditorState::tick`.
- [ ] **Integrations — External AI Bridge (MCP):**
  - Migrate existing MCP toggle, live bridge status, and `Configure…` button into Integrations.
- [ ] **Cache Page (`crates/anakot-editor/src/cache_manager.rs`):**
  - Async scan of Anakot-owned cache dirs only (`dirs::cache_dir()/anakot/workspaces`, active `<project_root>/.cache/tts`, `dirs::cache_dir()/anakot/tts`).
  - Show per-bucket size/file counts and total; two-step inline confirmation for `Clear Cache`; disable during active export/TTS jobs; enforce canonical path containment check so user/project files can never be deleted.
- [ ] **Unified Shortcuts Registry & Panel (`crates/anakot-editor/src/shortcuts.rs`):**
  - Centralize all shortcut definitions (`id`, `keys_display`, `description`, `category`, `binding`, `scope`).
  - Route `dispatch_global_shortcuts` in `crates/anakot-editor/src/app.rs` through `shortcuts.rs`.
  - Replace hardcoded list in `renderer.rs` with a searchable read-only Shortcuts panel reusing Settings search/row primitives.
- [ ] **About Anakot Modal (`crates/anakot-editor/src/ui_about.rs`):**
  - Display Anakot brand logo, version, OS/arch, MIT license summary, GPU adapter info, `Check for Updates` action, and `Close`.
- [ ] Add unit/integration tests for BYOK Gemini API key states (`0o600` temp file + env precedence, masked rendering, zero secret leakage in `settings.json`/logs, TTS card `Set API Key…` deep-link to Integrations), FFmpeg override & async validation, cache measurement/clear + path-safety guard, shortcut registry/dispatch parity, and snapshots.
- [ ] Verify: `cargo test -p anakot-media -p anakot-tts -p anakot-editor integrations cache shortcuts`.

**Exit criteria:** All dynamic pages update asynchronously off the UI thread; every visible action is functional and tested.

---

## Phase 7 — Complete Project Options Menu Actions

- [ ] Add dirty tracking (`last_saved_manifest_hash` / `is_dirty()`) in `crates/anakot-editor/src/state.rs`.
- [ ] **New Project:** Wire menu action to reusable in-app `NewProject` modal (with `rfd` Browse for location), scaffold via `welcome::create_project_with_options`, switch project, retarget watcher, record recent project.
- [ ] **Open Project…:** Wire to non-blocking `FileDialogTarget::OpenStudioProject` (`rfd` folder picker) with in-app path fallback for headless tests and `ConfirmUnsaved` prompt when dirty.
- [ ] **Save / Save As…:** Wire `Save` (`Ctrl+S`) for disk-backed projects (delegating to `Save As…` when unsaved) and `Save As…` (`Ctrl+Shift+S`) via destination picker/modal that writes project + motion scenes and retargets `project_root` & `ProjectWatcher`.
- [ ] **Find Missing Media…:** Scan manifest `source_path` / `motion_path` references; toast if all present, or open `ActiveModal::MissingMedia` with per-item `Locate…` (`ReplaceClipSource`) and `Remove Clip` actions + live refresh.
- [ ] **Import…:** Wire to existing `FileDialogTarget::ImportMediaFiles` and enable in `MenuCapabilities`.
- [ ] **Close (`Ctrl+Q`):** Prompt `ActiveModal::ConfirmUnsaved` (`Save & Quit` / `Discard & Quit` / `Cancel`) when dirty; shut down background jobs cleanly and exit event loop.
- [ ] Keep `Restart Local Service` capability-hidden (`false`).
- [ ] Enable all completed actions in `MenuCapabilities` and add round-trip tests in `tempfile` dirs for create/open/save/save-as, watcher retargeting, missing-media scan/locate/remove, dirty-close prompt, and full menu snapshot.
- [ ] Verify: `cargo test -p anakot-project -p anakot-editor project_lifecycle missing_media`.

**Exit criteria:** Full Project options menu is live with all Anakot-supported actions tested end-to-end.

---

## Phase 8 — QA, Accessibility, Performance & Documentation

- [ ] Run full interaction & click-through test matrix (pointer + keyboard for menu, submenu, Settings categories, search, choice popovers, Shortcuts, About, Missing Media, ConfirmUnsaved; verify focused text inputs block global shortcuts).
- [ ] Capture and inspect headless PNG snapshots at `1440x900` and `900x600`:
  ```bash
  cargo run -p anakot-editor -- --snapshot /tmp/anakot-verify/menu.png --demo-project-menu
  cargo run -p anakot-editor -- --snapshot /tmp/anakot-verify/menu-submenu.png --demo-project-submenu
  cargo run -p anakot-editor -- --snapshot /tmp/anakot-verify/settings-appearance.png --demo-settings appearance
  cargo run -p anakot-editor -- --snapshot /tmp/anakot-verify/settings-integrations.png --demo-settings integrations
  cargo run -p anakot-editor -- --snapshot /tmp/anakot-verify/settings-search.png --demo-settings search
  cargo run -p anakot-editor -- --width 900 --height 600 --snapshot /tmp/anakot-verify/settings-narrow.png --demo-settings appearance
  ```
- [ ] Verify failure/resilience paths: corrupt `settings.json` -> `.bak`, read-only config dir toast, `secrets.json` `0600`, cache traversal rejection, invalid FFmpeg path handling.
- [ ] Verify UI performance: zero blocking subprocess/filesystem scans on the render thread.
- [ ] Run full-workspace verification gates before final push:
  ```bash
  cargo test --workspace
  cargo clippy --workspace --all-targets -- -D warnings
  ```
- [ ] Update project docs with `settings.json` path, `ANAKOT_SETTINGS_PATH`/`ANAKOT_CONFIG_DIR`, `GEMINI_API_KEY`, FFmpeg override, and `--demo-*` snapshot flags.
- [ ] Final clean-room audit of the diff.

---

## Phase 9 (Conditional) — Deferred Modules

Do **not** start until Anakot implements the corresponding backend subsystems:

- [ ] **Trust:** Activate `trusted_sources` store & Trust settings page only if Anakot executes untrusted user scripts/plugins.
- [ ] **Servers:** Add Project/Inference Server discovery & configuration only if remote server backends exist.
- [ ] **External Tool Integrations:** Add Blender / Browser / yt-dlp / CLI installer rows only when Anakot invokes those tools.
- [ ] **Code Theme:** Enable code theme preference only when a syntax-highlighted code surface exists.
