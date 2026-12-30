# Anakot UI Upgrade Plan

> Clean-room, Shrimply-inspired rebuild of the project hub, workspace layout, Effect inspector, and add-content workflow.
>
> **Status:** Planned — implementation deferred until approved.
> **Applies to:** Anakot Native Studio (`crates/anakot-editor`, `crates/anakot-ui`, `crates/anakot-project`, and supporting crates).
> **Existing `PLAN.md`:** Leave untouched; it documents the earlier Phase 5–7 work. This file is the plan for the next UI rebuild.

---

## 1. Goal

Upgrade Anakot's interface so it has the clarity and smooth editing flow of Shrimply while keeping Anakot's own identity and implementation.

The rebuild covers five user-facing areas:

1. A real Projects dashboard instead of launching directly into the demo project.
2. A fully resizable, saved workspace with sensible presets and responsive behavior.
3. A clean `Effect | Source` inspector with consistent collapsible sections, property rows, keyframes, and modifier search.
4. A working timeline `+` menu for adding text, media, audio, and voiceover, plus on-canvas transform handles for selected items.
5. Shape clips as a follow-up phase after the add-content workflow is solid.

The result should feel like a finished editor: open the app, choose or create a project, enter a clean workspace, select a clip, adjust it in the Effect panel, and add new items from the timeline.

---

## 2. Reference Findings

### 2.1 Shrimply installation studied

- Installed Flatpak: `dev.shrimply.Shrimply`
- Displayed version: `tumbleweed-0.3.5-(46aa802)`
- Installed executable: native 64-bit Rust binary, not an Electron/WebView application.
- UI and feature modules visible in the shipped binary include a custom UI toolkit, project hub, inspector core, timeline, preview interaction, keyframe graph, visual modifiers, editing runtime, and project service.
- Projects are stored locally with a project database; per-project editor view state such as playhead and timeline zoom is stored separately.
- The app identifies its license as GPL-3.0.

### 2.2 What to take from Shrimply

Copy the **interaction model and visual hierarchy**, not code or assets:

- Dashboard: quiet sidebar, focused project list, prominent search/create actions, compact project rows.
- Workspace: strong separation between library, preview, timeline, and contextual controls.
- Effect panel: only the needed top-level tabs, collapsible sections with per-section reset, compact rows, stopwatch/FX controls, and searchable modifiers.
- Timeline: compact track controls and a `+` action that adds useful content rather than only adding another empty track.
- Canvas: selected objects have direct move/scale/rotate handles.

### 2.3 Clean-room rule

Shrimply is GPL-3.0. Do not copy or translate its source code, icons, illustrations, fonts, labels, or assets into Anakot.

- Use screenshots and observed behavior to derive requirements and measurements.
- Recreate icons in Anakot's existing icon system.
- Write original Rust and Slang code in Anakot's architecture.
- Keep Anakot's crimson brand accent and visual identity.

### 2.4 Current Anakot gaps

Verified in the current repository:

- `main.rs` opens `EditorState::new_demo(...)` when no `--project` argument is given. There is no project hub.
- No project catalog exists; projects are opened only by passing a folder with `--project`.
- The left panel combines the media bin, idle tabs, track controls, and clip inspector in `ui_inspector.rs`, a roughly 5,700-line file.
- Clip inspector tabs are `Visual | Playback | Info` or `Text | Visual | Playback`, rather than Shrimply's focused `Effect | Source`.
- The left panel, AI panel, and timeline can already be dragged, but the resize ranges are narrow, the splitters are only 4 px thick, and layout sizes are not persisted.
- The AI Co-Editor occupies a permanent right dock by default.
- The timeline `+` button currently adds a track of the same kind; it does not open an add-content menu.
- Media import uses a typed path field rather than a native file picker.
- Preview overlays render selected text, but there is no direct on-canvas move/scale/rotate control box.
- Shape clips do not yet exist as a normal timeline clip type, although the motion-scene renderer already supports rectangles and circles.

---

## 3. Approved Decisions

These decisions are fixed for the rebuild:

1. **Visual identity:** Keep Anakot's crimson accent on refined neutral graphite surfaces. Do not adopt Shrimply's blue accent.
2. **AI panel:** Hidden by default in the normal **Edit** workspace. It opens on demand from the header and remains resizable.
3. **Shapes:** Do not hold up the first release for shapes. Ship the `+` menu with working Text, Import Media, Import Audio, and Voiceover/TTS actions first. Add Rectangle/Ellipse shapes in a separate follow-up phase.
4. **No dead controls:** A menu entry, button, or tab may only appear when its action is implemented and tested.
5. **Clean room:** No GPL code or assets copied from Shrimply.
6. **Platform behavior:** Keep the normal operating-system window frame. Recreate the application header inside the window; do not draw fake close/minimize/maximize buttons.

---

## 4. Implementation Prerequisites

Before changing code:

- The working tree currently contains many uncommitted modifications. Audit those changes first so no existing user work is overwritten.
- Create a dedicated implementation branch or worktree from the intended baseline.
- Run the existing workspace tests once to establish a baseline.
- Add visual snapshot scenarios before the large inspector refactor so regressions are easier to spot.
- Do not reuse code from the local Shrimply Flatpak. Keep the reference limited to screenshots, measurements, and observed behavior.

---

## 5. Target Experience

### 5.1 Projects dashboard

The app starts on a Projects screen unless launched with `--project <dir>`.

**Layout**

- Left sidebar:
  - Anakot mark, app name, and version.
  - `All` and `Local` navigation.
  - Settings and Check for Updates at the bottom.
- Main area:
  - `Projects` heading.
  - Search field.
  - Primary `+` button for New Project.
  - Secondary folder button for Open Project Folder.
  - Project list centered within a comfortable maximum width.
- Project row:
  - Folder icon.
  - Project name.
  - `Last opened …` or `Missing folder` status.
  - Overflow menu with Open, Rename, Reveal in File Manager, and Remove from List.

**Behavior**

- `All` includes local projects and one built-in Demo Project.
- `Local` shows only projects stored in local folders.
- Search matches project name and path, case-insensitively.
- Opening a project switches to the Studio and sets it as the most recently opened project.
- Creating a project asks for name, location, resolution preset, and FPS, then creates the folder and opens it.
- Opening an existing Anakot project folder adds it to the catalog.
- Removing a project from the list never deletes project files.
- Missing project folders remain visible but marked clearly and offer Remove from List.
- Returning to Projects saves the current project and releases its file watcher.
- Launching with `--project` continues to bypass the dashboard.

**Empty state**

When there are no local projects, show a calm empty state with New Project and Open Project Folder actions instead of an empty list.

### 5.2 Workspace shell

Keep the five-zone structure: header, left dock, center preview, right dock, bottom timeline.

**Header**

- Left: back-to-Projects control and pane toggles.
- Center: project name and saved/saving status.
- Right: AI toggle, workspace/layout menu, Export, and main menu.
- Dropdowns and modals must intercept input before anything underneath, matching the existing popover guard pattern.

**Left dock**

- Top-level view switch:
  - `Media`
  - `Inspector` (or `Effect` when a clip is selected)
- Media is always reachable, even while a clip remains selected.
- Selecting a clip automatically opens its Effect tab.
- Deselecting a clip returns the dock to Media if the user has not explicitly pinned Inspector.

**Right dock**

- AI Co-Editor is closed in the default Edit workspace.
- Header button and `Ctrl+3` toggle it.
- It can be resized while open and its last width is remembered.
- Closing it expands the preview without losing chat state.

**Timeline**

- Remains the bottom dock with a draggable top edge.
- Can be resized over a much wider range and collapsed/restored.
- Double-clicking a splitter resets that pane to the current preset's default size.
- A compact status/control strip keeps timeline tools, snapping, collision mode, and zoom accessible.

**Responsive behavior**

- Compute effective panel visibility from the current window size without overwriting the user's saved preferences.
- Respect a minimum usable center preview size.
- If the window is too narrow for both side docks, hide the AI dock first, then reduce/collapse the left dock according to available width.
- Restore panels automatically when the window grows again.
- Validate layouts at `960×600`, `1280×720`, `1440×900`, `1920×1080`, and `2560×1440`.
- The existing minimum window size of `720×480` may remain, with a small-window fallback that keeps preview, transport, and timeline usable.

### 5.3 Saved layouts and workspace presets

Replace the loose resize fields with a persisted workspace model:

- Active preset: `Edit`, `Effects`, `AI`, or `Preview`.
- Each preset stores visibility, left width, right width, and timeline height.
- `Preview` maximizes the stage and hides side docks and timeline; exiting restores the previous layout.
- `Edit` opens Media/Inspector left, preview center, timeline bottom, AI hidden.
- `Effects` gives the left inspector more width and slightly less timeline height, AI hidden.
- `AI` opens both the left dock and right AI dock.
- Users can customize the current workspace; a Reset Layout action restores preset defaults.
- Persist UI preferences under the user's Anakot configuration directory, for example `~/.config/anakot/ui.json`.
- Keep per-project editor state such as playhead, timeline zoom/scroll, and selection out of global UI preferences.

**Splitter behavior**

- Visible 1 px line inside a 7–8 px hit area.
- Accent highlight on hover and drag.
- Correct horizontal or vertical resize cursor over each splitter.
- Smooth clamped dragging constrained by the remaining space, not only fixed hard-coded pixel limits.
- Double-click resets the splitter.
- Dragging a pane below its minimum size may collapse it, but this must be explicit and reversible.

### 5.4 Left dock: Media

The Media view should feel like a clean asset library:

- Header with search and a `+` import button.
- Native file picker through an XDG-portal-compatible dialog crate, with a typed path fallback if a dialog cannot open.
- List rows with media type icon, filename, duration, and quick actions.
- Existing media folders remain supported: create, rename, delete, move items, and collapse.
- Importing via the picker queues the same import path as the current media importer.
- While importing, show progress/status in place without blocking the editor.
- Dragging files onto the window is a useful optional extension if `winit` file-drop handling fits cleanly; it is not required for the first pass.

### 5.5 Left dock: Inspector and Effect tab

The inspector becomes the main visual rebuild.

**Top-level tabs**

- `Effect | Source` only.
- Info and Playback cease to be competing top-level tabs.
- Playback controls become a collapsible section in Effect.
- Source shows source path, filename, media dimensions/duration, relink/replace controls, and relevant clip metadata.

**Section behavior**

- Every section has:
  - Collapse/expand chevron.
  - Section title.
  - Section-reset control when the section has resettable values.
  - Stopwatch/keyframe state when the section contains animatable properties.
- Expanded/collapsed state persists during the session and resets sensibly when switching clip types.
- Sections scroll inside the left dock; top tabs and the selected-item header stay pinned.
- Wheel scrolling never lets clipped controls capture clicks outside the viewport.

**Contextual section order**

- Text clip:
  1. Text — content, font, size, weight, color, alignment, vertical alignment, direction.
  2. Appearance — fill, stroke/outline, shadow, background box, spacing, line height.
  3. Compositing — opacity, blend mode.
  4. Transform — position, scale, rotation, anchor.
  5. Playback — start/duration/source timing, speed, fade in/out.
  6. Effects — visual modifier stack.
- Video/image clip:
  1. Playback.
  2. Transform.
  3. Compositing.
  4. Transitions.
  5. Effects.
- Audio clip:
  1. Playback.
  2. Audio Mix.
  3. Audio Effects.
- Track selection:
  - Track name, visibility/mute, lock, solo, and audio controls where supported.

**Property rows**

Use shared components so every property looks and behaves the same:

- Label on the left.
- Numeric field on the right, with unit and drag-to-adjust where useful.
- Slider underneath or inline depending on available width.
- Stopwatch, previous/next keyframe, and current-keyframe diamond for animatable values.
- Modified indicator and per-property reset where applicable.
- Stable focus, hover, disabled, and keyframed states.
- Tabular numerals for numeric values.

**Modifier stack**

- Section header with `+ Add Modifier`, Copy, and Paste/Replace actions.
- `+ Add Modifier` opens a searchable popover grouped by category.
- Search matches display name and common keywords/slug names.
- Results are keyboard selectable and never create dead-end entries.
- Modifier card:
  - Enable toggle.
  - Collapse chevron.
  - Name and modified/FX state.
  - Move up/down or drag reorder.
  - Reset and Delete.
  - Parameters generated from the existing modifier parameter specifications where possible, with custom controls for colors, enums, toggles, and vectors.
- Collapsing, reordering, resetting, and deleting must remain responsive and must not disturb keyframes unexpectedly.

**Code shape**

Do not extend the current monolithic `ui_inspector.rs` further. Replace it with a directory module, for example:

```text
crates/anakot-editor/src/ui_inspector/
  mod.rs
  types.rs
  controls.rs
  effect.rs
  source.rs
  media.rs
  modifiers.rs
  text.rs
  audio.rs
  track.rs
```

Existing core mutation functions stay authoritative; the inspector renders and edits state through them.

### 5.6 Timeline `+` menu

The `+` button on every track opens a context-aware popover anchored to the button and clamped inside the window.

**Video track**

- `Import Media…`
- `Text`
- `Shape…` only after Phase 6 ships

**Audio track**

- `Import Audio…`
- `Voiceover / Text to Speech…`

**Caption/text track**

- `Text`
- `Add Caption` only if backed by a working caption insertion flow

**Behavior**

- Import opens the native picker, then inserts the selected file at the playhead on a compatible track.
- Text inserts a default styled text clip at the playhead, creating a compatible track when necessary.
- Voiceover opens the existing TTS flow and inserts at the playhead when generation completes.
- If the chosen track is locked or incompatible, show a clear toast and do not silently change another track.
- Reuse existing insertion, snapping, collision, history, and persistence logic.
- The Media bin `+` button uses the same import workflow, without clip-specific insertion options.
- Keyboard: `Escape` closes the popover; focus returns to the trigger.

**Timeline visual cleanup**

Targeted polish only, not an editing-engine rewrite:

- Harmonize track-header colors, chips, icon buttons, and borders with the new graphite surfaces.
- Make the selected track and selected clip states clearer.
- Keep track badges compact and consistent.
- Ensure transport, ruler, playhead, and meter remain readable at narrow widths.

### 5.7 Canvas transform controls

When a text or motion item is selected and the playhead is over it, show a direct-manipulation box in the preview:

- Thin selection outline.
- Four corner handles for proportional scaling.
- Edge handles where non-proportional scaling is supported.
- Rotation handle above the box.
- Center/anchor indicator.
- Drag inside the box to move.
- Drag handles to scale/rotate.
- Update the existing transform values live and commit one undo-history entry at drag end.
- Snapping to canvas center/edges with optional guides.
- Hide handles when the clip is locked, the preview is too small, or a modal/popover is open.
- Do not add a second transform model; the gizmo edits the same clip transform shown in the inspector.

---

## 6. Architecture and File Ownership

### `crates/anakot-project`

Add a project catalog module, for example `src/catalog.rs`:

- `ProjectCatalogEntry`
  - stable project id
  - display name
  - folder path
  - created timestamp
  - last-opened timestamp
  - optional missing flag derived from path existence
- Catalog load/save with atomic writes and corruption fallback.
- Add/register, remove from list, rename display name, touch last-opened, search, and sort helpers.
- Default project location helper and safe project-folder naming.
- Unit tests using temporary directories.

Project creation and opening continue to use the existing `create_project`, `open_project`, `write_project_file`, and watcher code.

### `crates/anakot-ui`

- `theme.rs`: refine neutral graphite surfaces, borders, spacing, radii, and crimson selection/primary states; preserve sufficient contrast.
- `layout.rs`: workspace presets, effective visibility calculations, proportional clamping, splitter hit bands, and reset geometry.
- `widgets.rs`: reusable collapsible section header, property row, numeric field, dropdown, context menu, hover tooltip, splitter highlight, and focus treatment.
- `icons.rs`: add only the original icons needed for Projects, Media, Inspector, workspace presets, Add actions, and canvas handles.

### `crates/anakot-editor`

- `main.rs`: CLI flags for default hub, direct `--project`, and demo/snapshot states.
- `app.rs`: top-level app mode, cursor updates for splitter hover, window title updates, hub shortcuts, file-drop handling if added.
- `state.rs`: `AppMode`, project lifecycle state, catalog UI state, left-dock mode, workspace preferences, add-menu state, and canvas drag state.
- `renderer.rs`: route rendering to Hub or Studio; update splitter handling; render hub, new-project modal, and add-menu popovers with proper input interception.
- New `ui_hub.rs`: dashboard rendering and interactions.
- New `ui_preferences.rs` or a small preferences module for loading/saving workspace UI state.
- `ui_inspector/`: inspector rebuild.
- `ui_timeline.rs`: add-menu trigger, popover anchor integration, and targeted visual polish.
- `ui_preview.rs`: selection box and transform-handle rendering/hit-testing.
- `ui_header.rs`: back-to-projects, save status, AI toggle, workspace menu, export, main menu.

### Supporting crates

Touch only when required for a promised UI action:

- `anakot-core`: text-clip insertion helper, shape-clip model in Phase 6, transform/keyframe helpers if missing.
- `anakot-gpu` / `anakot-export`: shape rendering/export parity in Phase 6.
- `Cargo.toml`: add a native file-dialog dependency if needed, using an XDG desktop portal backend with a path-entry fallback.

---

## 7. Phased Delivery

Each phase should be independently testable and reviewable. Do not begin a later phase by adding UI that depends on unfinished backend work.

### Phase 1 — Foundation, workspace shell, and saved layout

**Scope**

- Add workspace presets and persisted UI preferences.
- Rework layout clamping, responsive visibility, and splitter hit areas.
- Add resize cursor handling, hover highlight, double-click reset, and collapse/restore behavior.
- Restructure the header with back-to-Projects, save status, AI toggle, and workspace menu.
- Keep AI hidden in the default Edit preset.
- Add design tokens and reusable controls needed by later phases.
- Add snapshot scenarios for default Edit, Effects, AI, and Preview layouts.

**Acceptance**

- Panels resize smoothly and remember their sizes after restart.
- Resetting a layout restores preset defaults.
- No panel overlaps or traps input at any supported window size.
- AI panel starts hidden, opens with the header button and `Ctrl+3`, and remembers its width.
- Existing editing shortcuts still work.
- Layout tests and headless visual snapshots pass.

### Phase 2 — Project hub and catalog

**Scope**

- Add the project catalog and persistence tests.
- Implement `AppMode::Hub` and make it the default startup screen.
- Build the hub sidebar, search, project rows, overflow actions, empty state, and Demo Project row.
- Add New Project and Open Project modal/folder picker flows.
- Wire project creation/opening to the existing workspace loader and watcher.
- Add native folder picker support with typed-path fallback.
- Save and release the current project when returning to the hub.
- Add CLI/snapshot support for the hub.

**Acceptance**

- Launching without arguments shows the hub.
- Creating a project creates its folder and opens it in Studio.
- Opening an existing project adds it to the catalog.
- Search, All/Local filters, rename, reveal, remove-from-list, and missing-folder handling work.
- Last-opened ordering survives restart.
- Catalog tests cover atomic writes, corrupt files, duplicate paths, missing folders, and removal without deletion.
- `--project <dir>` still opens directly in Studio.

### Phase 3 — Left dock, Media view, and Effect/Source inspector

**Scope**

- Replace the monolith with modular inspector files.
- Add the top-level left-dock switch between Media and Inspector.
- Rebuild Media with native import, search, list rows, and existing folder support.
- Implement `Effect | Source` tabs.
- Implement shared property rows and collapsible section headers with per-section reset.
- Convert Playback and Info into sections rather than top-level competing tabs.
- Apply contextual section order for text, video/image, audio, and track selection.
- Rebuild the modifier stack with search, reorder, reset, delete, enable, and collapse.
- Preserve keyframing, expressions, copy/paste properties, and live preview updates.

**Acceptance**

- Selecting a text clip shows Text, Appearance, Compositing, Transform, Playback, and Effects in the Effect tab.
- Selecting video shows Playback, Transform, Compositing, Transitions, and Effects.
- Selecting audio shows Playback, Audio Mix, and Audio Effects.
- Media remains reachable while a clip is selected.
- All section reset buttons affect only their own section.
- Stopwatch and previous/next keyframe controls update the existing keyframe data correctly.
- Add Modifier search is fast, categorized, keyboard-accessible, and contains no unsupported entries.
- Scrolling, popovers, color pickers, dropdowns, and focus handling do not click through.
- Existing modifier and text editing behavior has no regressions in tests or live preview.

### Phase 4 — Add menu, working insert actions, and timeline polish

**Scope**

- Replace the track `+` action with the context-aware add popover.
- Implement Text insertion at playhead via a tested core helper.
- Implement Import Media / Import Audio and insert at playhead through the normal import pipeline.
- Connect Voiceover/TTS so completed audio inserts at the playhead.
- Add locked/incompatible-track error handling.
- Apply targeted timeline chrome polish.
- Add snapshots for open add menus and timeline states.

**Acceptance**

- Video, audio, and caption tracks show only supported add actions.
- Text and imported media create a valid clip at the intended time and appear immediately on the timeline and preview.
- Operations create one undo entry and persist to disk.
- Locked tracks are never modified silently.
- Escape and outside-click close the menu; a second click on `+` toggles it closed.
- `Shape` is not shown yet because Phase 6 has not shipped.

### Phase 5 — On-canvas transform controls

**Scope**

- Draw selection outline and handles for selected text/motion clips.
- Implement move, corner scale, rotation, and anchor behavior against the existing transform model.
- Commit one history entry on drag end.
- Add center/edge snapping guides.
- Hide controls for locked/hidden clips and modal states.

**Acceptance**

- Dragging on the canvas updates inspector values live.
- Inspector edits update the canvas box immediately.
- Undo/redo restores the item's transform in one step per completed drag.
- Export uses the same transform values.
- Hit-testing works correctly at different window sizes and zoom levels.
- Popovers and modals block canvas interaction.

### Phase 6 — Shape clips

This phase starts only after Phases 1–5 are stable.

**Scope**

- Add a minimal shape clip model for Rectangle and Ellipse built on the existing motion-scene layer/rendering pipeline where practical.
- Support simple creation at the playhead from the Video-track `+` menu.
- Add a Shape section in the Effect inspector for fill, stroke, width, height, corner radius, position, scale, rotation, and opacity.
- Support keyframing through the same property-row system.
- Update GPU preview and export so shape appearance matches.
- Add the `Shape` entry to the add menu only when creation and editing work end to end.

**Acceptance**

- Rectangle and Ellipse clips insert at the playhead, render live, export correctly, and survive save/reopen.
- Shape properties edit live and reset independently.
- Existing text/motion/video/audio behavior is unaffected.
- Headless render tests verify visible shape output and export parity.
- No placeholder shape buttons ship before this phase is complete.

---

## 8. Testing and QA

### Automated tests

Run throughout implementation:

- `cargo test --workspace`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo fmt --check`

Add or extend tests for:

- Catalog load/save, search, sorting, missing directories, removal without deletion, corrupt catalog recovery.
- Project lifecycle: create, open from hub, return to hub, reopen.
- Layout computation at narrow, normal, and wide window sizes.
- Splitter clamping, collapse thresholds, reset, and persistence.
- Responsive visibility never mutating saved user preferences.
- Inspector tab/section state, section reset scope, keyframe navigation, modifier search/catalog coverage.
- Add-menu action mapping by track kind and locked-track guards.
- Text insertion timing, collision handling, undo, and persistence.
- Canvas transform drag math and single-history-entry commit.
- Shape preview/export parity in Phase 6.

### Visual verification

Maintain repeatable snapshot scenarios for at least:

- Hub: populated, empty, missing folder, overflow menu, New Project modal.
- Studio: Edit, Effects, AI, and Preview layouts.
- Inspector: text clip, video clip, audio clip, collapsed sections, modifier search.
- Timeline: open track `+` menu, selected locked track.
- Canvas: selected item with transform handles.
- Sizes: `1440×900`, `1920×1080`, and `960×600`; add `2560×1440` for responsive layout checks.

Snapshots alone are not visual acceptance. Perform a live-window pass for:

- Resizing every splitter and the whole window.
- Hover/resize cursor behavior.
- Creating a project, reopening it, and confirming last-opened order.
- Editing text and modifier values while watching the preview.
- Opening/closing popovers and modals with correct click-through protection.
- Adding text, media, audio, and voiceover from the timeline `+` menu.

---

## 9. Risks and Guardrails

- **GPL contamination:** Never copy Shrimply implementation, assets, or distinctive artwork. Use original Anakot code and icons.
- **Monolithic inspector rewrite risk:** Introduce shared section/property components and migrate section by section; keep core state mutation functions stable and covered by tests.
- **Input click-through:** Every new popover/modal must render and handle input before panels underneath, matching the existing overlay guard pattern.
- **Responsive layout regressions:** Separate “effective visibility” from saved user preferences so shrinking a window does not permanently collapse panels.
- **Headless UI testing limits:** Use snapshots for geometry/visual regression, plus live-window tests for cursor, hover, drag, focus, and popover behavior.
- **Project safety:** Removing from the catalog must not delete files. Rename must not move folders unless explicitly designed and confirmed. Catalog writes must be atomic.
- **File picker portability:** If no desktop portal is available, fall back to the existing typed-path input instead of failing or blocking.
- **Scope discipline:** Do not add fake Shape, caption, or cloud features. The dashboard sidebar must represent real capabilities only.
- **Dirty working tree:** Do not reset or overwrite existing uncommitted changes; isolate this work in a clean branch/worktree.

---

## 10. Definition of Done

The UI rebuild is complete when:

- Anakot opens to a polished project hub, and creating/opening/reopening projects works reliably.
- The Edit workspace uses the new neutral graphite surfaces with Anakot crimson accents.
- The AI panel is hidden by default and opens on demand.
- Left, right, and bottom docks resize smoothly, persist, reset, and behave responsively at small and large window sizes.
- Media is always accessible, and the Effect inspector uses clean `Effect | Source` tabs with collapsible sections, shared property rows, keyframes, section reset, and searchable modifiers.
- Timeline `+` opens a working context-aware add menu for Text, Media, Audio, and Voiceover.
- Selected text/motion items have working on-canvas move/scale/rotate controls.
- Phase 6 adds functioning Rectangle/Ellipse shapes with preview/export parity.
- All automated tests, clippy, formatting, snapshot scenarios, and live-window checks pass without regressions.
