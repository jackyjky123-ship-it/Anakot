# Anakot UI, Elements & Animation Runtime Plan

> Clean-room, Shrimply-inspired rebuild of the project hub, workspace layout, Effect inspector, add-content workflow, and a declarative Elements/Animation runtime.
>
> **Status:** Planned — implementation deferred until approved.
> **Applies to:** Anakot Native Studio (`crates/anakot-editor`, `crates/anakot-ui`, `crates/anakot-project`, the new `crates/anakot-elements`, and supporting rendering/export crates).
> **Existing `PLAN.md`:** Leave untouched; it documents the earlier Phase 5–7 work. This file is the plan for the next UI and Elements rebuild.

---

## 1. Goal

Upgrade Anakot's interface so it has the clarity and smooth editing flow of Shrimply while keeping Anakot's own identity and implementation. Extend the same project with a declarative Elements system so editors can author vector shapes, icons, images, video, QR codes, and 2D/3D scenes through functions or XML tags, bind them to signals, and schedule them with animations.

The rebuild covers six user-facing areas:

1. A real Projects dashboard instead of launching directly into the demo project.
2. A fully resizable, saved workspace with sensible presets and responsive behavior.
3. A clean `Effect | Source` inspector with consistent collapsible sections, property rows, keyframes, and modifier search.
4. A working timeline `+` menu for adding text, media, audio, and voiceover, plus on-canvas transform handles for selected items.
5. Shape clips as a follow-up phase after the add-content workflow is solid.
6. A declarative **Elements and Animation** layer covering vector shapes and icons, images/video/SVG/QR codes, signals, animation scheduling, and 2D/3D scenes with cameras and projected labels.

The result should feel like a finished editor: open the app, choose or create a project, enter a clean workspace, select a clip, adjust it in the Effect panel, add new items from the timeline, and build reusable animated elements for the stage.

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
5. **Clean room:** No GPL code or assets copied from Shrimply. The Elements runtime is also written originally; do not copy implementation or assets from Motion Canvas or another animation framework.
6. **Platform behavior:** Keep the normal operating-system window frame. Recreate the application header inside the window; do not draw fake close/minimize/maximize buttons.
7. **Elements scope:** Build the Elements/Animation runtime as a separate engine track after the UI rebuild and basic Shape clips. It uses one element graph for both Rust function calls and whitelisted XML markup; no arbitrary script execution. Each capability gets editor UI only after its engine and export path work.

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

### 5.8 Elements, signals, and Animation

Elements form a declarative content layer inside a project. They are compiled into one element graph that the preview, inspector, and export pipeline all evaluate from the same timeline frame.

**Two authoring surfaces, one graph**

- **Rust function API:** visual elements are callable constructors that return typed element nodes. They can be nested, reused as components/functions, and created by editor actions, tests, or generative tools.
- **XML tags:** a whitelisted markup form such as `<Path>`, `<Icon>`, `<Image>`, `<Video>`, `<QrCode>`, `<Scene2D>`, `<Camera2D>`, `<Scene3D>`, `<Camera3D>`, and `<Label>` compiles into the same element graph as the function API.
- XML parsing must reject unknown tags, external entities, DTD tricks, network references, and inline code/scripts. Markup is data, not executable code.
- Element source is stored as project text and validated before compilation. XML round-trips semantically; byte-for-byte formatting preservation is not required.
- Elements can be saved as reusable local components with stable IDs and exposed properties.

**Signals and Animation**

- Typed signals (`number`, `vec2`, `color`, `bool`, `string`, `asset ref`) live in a scene-level signal store.
- Element properties can use static values, bind directly to a signal, or use a safe expression that resolves to a signal. Changing a signal updates dependent elements live without rebuilding GPU pipelines.
- `Animation` schedules changes to signals or element properties with start time, duration, delay, easing, loop/direction, and fill behavior.
- The existing keyframe system and the new Animation scheduler share deterministic frame evaluation. Preview and export must evaluate the same values for the same frame.
- Signal/animation scopes follow clip and scene boundaries so two instances of the same reusable element do not fight over the same state.

**Shapes and icons**

- Vector paths support move/line/quadratic/cubic/arc/close commands, fills, strokes, caps, joins, dashes, and transforms.
- Partial stroke trails use animatable trim start/end and offset values so a path can draw on or erase progressively.
- `TracedPath` records or samples the motion of a moving anchor over time and renders it as a trail with configurable width, fade, maximum length, and sampling interval.
- A bundled, searchable icon catalog stores open-licensed icons as vector path data with attribution. Users insert icons as editable vector elements, not as pre-rendered bitmaps.

**Images, video, SVG, and QR codes**

- `<Image>` accepts raster bitmaps, project media, GPU textures, and SVG images. Raster images support fit/fill/stretch, crop, tint, and transform.
- SVG supports vector rendering plus selective layer/part inclusion or exclusion by SVG element ID. Included/excluded trees are cached and invalidated when the source changes.
- `<Video>` references project video media with trim, source in/out, playback timing synchronized to the timeline, fit/crop, opacity, and transform.
- `<QrCode>` generates a deterministic QR matrix locally from text/payload data with error-correction level, quiet zone, size, foreground/background colors, and optional embedded center label. It never requires a network service.

**2D and 3D scenes**

- `Scene2D` / `Camera2D`: nested 2D scene with local transforms, clipping bounds, camera pan/zoom/rotation, and coordinate conversion between scene, camera, and stage space.
- `Scene3D` / `Camera3D`: depth-buffered 3D scene with perspective and orthographic cameras, FOV, near/far planes, orbit/aim parameters, and stage-space viewport placement.
- 3D solids include at least Box, Sphere, Cylinder, Cone, and Torus, with basic materials, transforms, and lighting.
- Triangle meshes load from glTF 2.0 and OBJ first, with per-mesh transforms, normals, basic materials, and model-level instancing. Skeletal animation, full PBR authoring, and heavy DCC features are separate future work.
- Screen-space labels attach to a 3D world anchor, project through the active camera, and render as crisp 2D elements with offset, leader-line option, scale/visibility rules, and optional depth occlusion.
- 2D and 3D passes must render in preview and export with the same camera, material, and depth settings.

**Editor integration**

- A dedicated Elements area adds elements from the library, from the timeline `+` menu, or from XML/Rust-backed project components.
- The inspector edits element properties, signal bindings, and Animation tracks through the same shared property-row system used by clips and modifiers.
- Selected elements show canvas selection/transform handles; scene and camera elements show suitable viewport controls rather than meaningless 2D handles.
- UI entries are added only after the matching element type can be created, saved, reopened, previewed, and exported.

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

### New `crates/anakot-elements`

Create an original Rust crate for the declarative element runtime, independent of window/UI code:

- `graph.rs`: typed element nodes, IDs, parent/child transforms, scene scopes, reusable component definitions, and validation.
- `markup.rs`: whitelisted XML parser/compiler into the element graph, source spans, diagnostics, and sanitized serialization.
- `signals.rs`: typed signal store, scoped bindings, dependency tracking, and safe value evaluation.
- `animation.rs`: deterministic schedulers, easing, loops, fill, keyframe bridges, and frame-time evaluation.
- `path.rs`: move/line/quadratic/cubic/arc/close path model, flattening, stroke geometry, dashes, and partial trim.
- `traced_path.rs`: sample buffer, trail generation, fading, and limits.
- `icons.rs` / catalog data: bundled open-licensed icon path set plus search metadata and attribution.
- `svg.rs`: safe SVG subset loading, ID-based include/exclude trees, and cache keys.
- `qr.rs`: deterministic QR matrix generation and styling data.
- `scene2d.rs`: 2D scene tree, camera math, clipping, and coordinate conversion.
- `scene3d.rs`: 3D scene/camera math, solids, mesh ingestion/normalization, materials, lights, and screen-space projection.
- `lib.rs`: public function API and compiled-scene facade shared by editor, preview, tests, and export.

The crate owns model evaluation and geometry generation. GPU resource creation and drawing stay in `anakot-gpu`; frame stepping and encoding stay in `anakot-export`.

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
- `ui_inspector/`: inspector rebuild, including element properties, signals, and Animation tracks in Phase 7.
- `ui_elements.rs` (Phase 7): element library, XML source/validation panel, reusable component browser, and scene/camera controls.
- `ui_timeline.rs`: add-menu trigger, popover anchor integration, and targeted visual polish.
- `ui_preview.rs`: selection box and transform-handle rendering/hit-testing; element picking, scene/camera viewport controls, and projected-label overlays in Phase 7.
- `ui_header.rs`: back-to-projects, save status, AI toggle, workspace menu, export, main menu.

### Supporting crates

- `anakot-core`: text-clip insertion helper, shape-clip model in Phase 6, element-backed clip/scene references, project serialization, and transform/keyframe helpers if missing.
- `anakot-gpu`: shape rendering/export parity in Phase 6; then vector/path tessellation buffers, partial-stroke batches, SVG/texture caches, depth-buffered 3D passes, camera uniforms, and projected-label rendering in Phase 7.
- `anakot-export`: deterministic evaluation and export parity for shapes and all Phase 7 Elements, including 2D/3D scenes and labels.
- `Cargo.toml`: add a native file-dialog dependency if needed, using an XDG desktop portal backend with a path-entry fallback; add `anakot-elements` as a workspace member in Phase 7 with only original, permissively licensed dependencies.
- Asset dependencies: any bundled icon set, mesh loader, SVG parser, or QR encoder must have a compatible license, recorded attribution, and no network/telemetry requirement.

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
- Keep the Phase 6 shape primitive isolated so Phase 7 can promote it to the shared element-backed vector path without breaking existing projects.

**Acceptance**

- Rectangle and Ellipse clips insert at the playhead, render live, export correctly, and survive save/reopen.
- Shape properties edit live and reset independently.
- Existing text/motion/video/audio behavior is unaffected.
- Headless render tests verify visible shape output and export parity.
- No placeholder shape buttons ship before this phase is complete.

### Phase 7 — Elements, signals, Animation, and 2D/3D scenes

Phase 7 is a multi-stage engine track that starts after Phases 1–6 are stable. Each subphase is independently testable and must not expose UI for unfinished capabilities. All geometry, SVG, QR, mesh, and icon additions must be original integration code with compatible third-party licenses tracked in the repository.

#### Phase 7A — Element graph, authoring surfaces, signals, and Animation

**Scope**

- Create `crates/anakot-elements` and the workspace wiring.
- Define the element graph, stable IDs, scene scopes, reusable element/component definitions, and project serialization.
- Implement the typed Rust function/builder API.
- Implement the whitelisted XML parser/compiler with diagnostics and the same graph output as the function API.
- Reject unknown tags, external entities, DTDs, network URLs used as executable input, inline scripts, and oversized or deeply nested documents.
- Implement typed signal storage, property bindings, dependency propagation, and scoped signal evaluation.
- Implement the deterministic `Animation` scheduler: start, duration, delay, easing, loop/direction, fill, and timeline-frame evaluation.
- Share frame evaluation between preview and export and bridge existing property keyframes where a property is element-backed.
- Add project save/reopen, undo/redo, and validation hooks.

**Acceptance**

- The same scene authored through Rust functions and XML produces equivalent element graphs and rendered output.
- Changing a signal updates all bound properties live.
- Animation values are identical for the same frame in preview and export, including loops and non-integer frame times.
- Malformed or unsafe XML fails with a clear location and never executes code or accesses the network.
- Saving, reopening, undo, and redo preserve element definitions, signal bindings, and schedules.
- Two instances of a reusable element evaluate independently.

#### Phase 7B — Vector shapes, icons, partial strokes, and TracedPath

**Scope**

- Implement the vector path model and commands: move, line, quadratic, cubic, arc, close.
- Implement fill, stroke, caps, joins, dashes, transforms, and stroke geometry compatible with preview and export.
- Implement animatable trim start/end and offset for partial stroke trails.
- Implement `TracedPath` sampling from a moving element/anchor with width, fade, maximum length, and sampling interval controls.
- Promote Phase 6 Rectangle/Ellipse shapes to element-backed shape nodes while preserving old project files.
- Bundle an open-licensed, attributed, searchable icon catalog as vector paths.
- Add a vector/stroke batch in the GPU renderer and matching export path.

**Acceptance**

- Lines, curves, arcs, closed shapes, fills, strokes, caps, joins, and dashes render consistently in preview/export and remain crisp when scaled.
- Trim animation draws and erases strokes smoothly and deterministically.
- `TracedPath` follows the source element over time and respects fade/length limits.
- Icons insert as editable vector elements, search by name/tag, carry attribution, and scale without raster blur.
- Existing Phase 6 shape clips reopen and render without user action.
- Vector tessellation caches are keyed correctly and do not leak GPU memory when elements change.

#### Phase 7C — Images, video, SVG layers, and QR codes

**Scope**

- Implement the `<Image>` element for project images, bitmaps, textures, and SVG.
- Add fit/fill/stretch, crop, tint, opacity, and transform controls.
- Implement SVG vector rendering plus selective include/exclude of SVG parts/layers by element ID, with cache invalidation on source change.
- Implement the `<Video>` element with trim, source in/out, timeline-synchronized playback, fit/crop, opacity, and transform.
- Implement offline `<QrCode>` generation from payload text/data with error-correction level, quiet zone, size, colors, and optional center label.
- Ensure SVG assets are sanitized and external resource loads are blocked by default.

**Acceptance**

- Bitmap image, SVG, and texture elements render identically in preview and export.
- SVG include/exclude selections change only the chosen IDs and survive save/reopen.
- Video elements stay in sync with timeline seeking and playback, including after trimming and rate changes.
- QR codes match a known-good reference matrix for test payloads, render sharply at any size, and work fully offline.
- External SVG resources, scripts, and unsafe references are rejected or blocked.
- Media caches release resources when clips are removed.

#### Phase 7D — Scene2D, Scene3D, cameras, meshes, and screen-space labels

**Scope**

- Implement `Scene2D` and `Camera2D` with nested transforms, clipping viewports, pan/zoom/rotation, and coordinate conversion.
- Implement `Scene3D` and `Camera3D` with perspective/orthographic cameras, FOV, near/far planes, aim/orbit controls, and viewport placement.
- Add depth buffering and basic materials/lighting in the GPU backend.
- Implement solids: Box, Sphere, Cylinder, Cone, and Torus.
- Implement glTF 2.0 and OBJ mesh loading with normals, transforms, basic materials, and instancing.
- Implement screen-space labels anchored to 3D world points, projected through the active camera with offset, leader-line option, scale/visibility rules, and optional depth occlusion.
- Add export rendering parity for all 2D/3D scenes, cameras, meshes, and projected labels.
- Define explicit limits for mesh size, texture size, subdivision, and scene depth so malformed assets cannot exhaust memory.

**Acceptance**

- 2D camera pan/zoom/rotation and clipping match between preview, export, and hit-testing.
- 3D solids and imported glTF/OBJ meshes render with correct depth, camera motion, basic lighting, and transforms.
- Camera projection and label anchoring match at different aspect ratios and viewport sizes.
- Labels remain crisp 2D text, do not jitter while the camera moves, and optionally hide when occluded.
- Unsupported mesh features fail with a clear diagnostic instead of rendering incorrectly.
- Preview/export pixel comparisons meet the documented tolerance, and large scenes stay within the agreed frame-time and memory budgets.

#### Phase 7E — Elements editor UI, compatibility, and release gate

**Scope**

- Add the Elements library/panel, XML source editor with diagnostics, reusable component browser, and insertion flow.
- Add element property sections to the inspector, plus signal and Animation track controls using the shared property-row system.
- Add element picking and selection on the canvas; hide 2D handles for elements where they are not meaningful and show scene/camera viewport controls instead.
- Add timeline `+` and Elements menu entries only for capabilities that pass their engine acceptance tests.
- Migrate existing text/motion/shape content onto shared element references where safe, keeping old project files readable.
- Document the XML schema, Rust API, supported SVG/glTF/OBJ subsets, icon licenses, and performance limits.
- Add snapshot/demo projects covering all element categories and export examples.

**Acceptance**

- A user can create, insert, edit, animate, save, reopen, undo/redo, preview, and export every supported element category without touching code.
- XML diagnostics point to the offending tag/attribute without crashing or losing the user's source.
- Inspector edits, signal changes, and Animation schedules update the canvas live and export identically.
- Phase 6 projects and all existing clip types remain compatible.
- The full automated test, clippy, snapshot, live-window, and export regression gate passes.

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
- Function API and XML markup compile to equivalent element graphs.
- XML/DTD/entity/script/network rejection, depth/size limits, and diagnostic locations.
- Signal propagation, scoped instances, Animation easing/loop/fill, and deterministic frame evaluation across preview/export.
- Vector path flattening, arcs, strokes, trim trails, TracedPath sampling, icon catalog search/attribution, and cache invalidation.
- SVG include/exclude by ID, blocked external resources, image/texture caching, video element sync, and QR reference matrices.
- 2D camera coordinate conversion and clipping; 3D camera matrices, depth, solid generation, glTF/OBJ ingestion, materials/lights, projected-label math, and occlusion.
- Mesh/asset limits and graceful failure on unsupported or corrupt files.
- Element project save/reopen/undo/redo and compatibility with Phase 6 shape projects.

### Visual verification

Maintain repeatable snapshot scenarios for at least:

- Hub: populated, empty, missing folder, overflow menu, New Project modal.
- Studio: Edit, Effects, AI, and Preview layouts.
- Inspector: text clip, video clip, audio clip, collapsed sections, modifier search, element properties, signals, and Animation tracks.
- Timeline: open track `+` menu, selected locked track.
- Canvas: selected item with transform handles.
- Elements: vector paths with partial stroke, TracedPath trail, icon catalog, SVG partial/excluded layers, QR code, 2D camera view, 3D solid/mesh scene, and screen-space labels.
- Sizes: `1440×900`, `1920×1080`, and `960×600`; add `2560×1440` for responsive layout checks.

Snapshots alone are not visual acceptance. Perform a live-window pass for:

- Resizing every splitter and the whole window.
- Hover/resize cursor behavior.
- Creating a project, reopening it, and confirming last-opened order.
- Editing text and modifier values while watching the preview.
- Opening/closing popovers and modals with correct click-through protection.
- Adding text, media, audio, and voiceover from the timeline `+` menu.
- Editing XML with an error, correcting it, and seeing the element update.
- Scrubbing an Animation, changing a bound signal, and comparing preview playback with an exported frame.
- Orbiting a 3D camera, moving a projected label with the camera, and verifying occlusion behavior.
- Loading large SVG/mesh assets and confirming the UI remains responsive.

---

## 9. Risks and Guardrails

- **GPL contamination:** Never copy Shrimply implementation, assets, or distinctive artwork. Use original Anakot code and icons.
- **Monolithic inspector rewrite risk:** Introduce shared section/property components and migrate section by section; keep core state mutation functions stable and covered by tests.
- **Input click-through:** Every new popover/modal must render and handle input before panels underneath, matching the existing overlay guard pattern.
- **Responsive layout regressions:** Separate “effective visibility” from saved user preferences so shrinking a window does not permanently collapse panels.
- **Headless UI testing limits:** Use snapshots for geometry/visual regression, plus live-window tests for cursor, hover, drag, focus, and popover behavior.
- **Project safety:** Removing from the catalog must not delete files. Rename must not move folders unless explicitly designed and confirmed. Catalog writes must be atomic.
- **File picker portability:** If no desktop portal is available, fall back to the existing typed-path input instead of failing or blocking.
- **Scope discipline:** Do not add fake Shape, Element, caption, or cloud features. The dashboard sidebar and add menus must represent real capabilities only.
- **Dirty working tree:** Do not reset or overwrite existing uncommitted changes; isolate this work in a clean branch/worktree.
- **Elements scope explosion:** Phase 7 is large. Keep 7A–7E independently shippable through internal/public capability gates; do not let 3D, SVG, or export work block the UI phases.
- **XML and asset safety:** Treat XML, SVG, glTF, OBJ, and image metadata as untrusted input. Use whitelisted parsing, size/depth limits, no external resource fetching, no script execution, and clear diagnostics.
- **Preview/export drift:** Signals, animations, vector strokes, cameras, and 3D rendering must use the same frame-time evaluation and scene data in both paths. Add parity tests before exposing controls.
- **GPU resource growth:** Cache compiled paths, SVGs, textures, meshes, and label atlases with explicit eviction and scene-removal cleanup; measure frame time and VRAM on large element scenes.
- **Third-party licensing:** Icon catalogs, SVG/QR/mesh parsers, fonts, and example assets must be compatible with Anakot's distribution and recorded in attribution files. No GPL assets or code from Shrimply or other references.
- **3D feature creep:** Phase 7D targets basic solids, meshes, materials, lighting, cameras, and labels. Skinned animation, advanced PBR, physics, and full DCC import remain separate future plans.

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
- Phase 7 adds callable/XML Elements, signals, Animation scheduling, vector paths and icons, partial/TracedPath strokes, image/video/SVG/QR elements, Scene2D/Camera2D, Scene3D/Camera3D, solids and glTF/OBJ meshes, and screen-space projected labels.
- Every Phase 7 capability can be created, edited, animated, saved, reopened, previewed, and exported from the editor, with matching output between preview and export.
- All automated tests, clippy, formatting, snapshot scenarios, and live-window checks pass without regressions.
