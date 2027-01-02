//! Pure model for the header **Project options** (hamburger) menu.
//!
//! The menu is described as data (`MenuSection` → `MenuEntry`) and filtered by
//! `MenuCapabilities` (what Anakot currently implements) plus `MenuContext` (what
//! applies to the open project right now). Rendering lives in `ui_header.rs`;
//! action dispatch lives in `EditorState::activate_project_action`. Keeping the
//! model pure lets ordering, filtering, keyboard navigation, and layout clamping
//! be unit tested without a GPU.

use anakot_core::TrackKind;
use anakot_gpu::UiRect;
use anakot_ui::{Icon, KeyAction};

/// Height of one menu row in logical pixels.
pub const ROW_H: f32 = 28.0;
/// Height reserved for a section divider.
pub const DIVIDER_H: f32 = 9.0;
/// Inner padding between the popover frame and its rows.
pub const PAD: f32 = 5.0;
/// Width of the main Project options popover.
pub const MENU_W: f32 = 252.0;
/// Width of the `New Track` submenu popover.
pub const SUBMENU_W: f32 = 184.0;
/// Horizontal gap between the main menu and its submenu.
pub const SUBMENU_GAP: f32 = 2.0;
/// Minimum margin kept between popovers and the window edges.
pub const EDGE_MARGIN: f32 = 8.0;
/// Seconds the pointer may rest on a sibling row inside the hover tunnel before
/// the open submenu yields to that sibling.
pub const TUNNEL_GRACE_SEC: f32 = 0.4;

/// Every action the Project options menu can trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProjectMenuAction {
    NewProject,
    OpenProject,
    NewTrack(TrackKind),
    Import,
    FindMissingMedia,
    Save,
    SaveAs,
    Undo,
    Redo,
    Settings,
    ConnectMcp,
    Shortcuts,
    CheckForUpdates,
    RestartLocalService,
    AboutAnakot,
    Close,
}

/// What a menu row does when activated.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuItem {
    Action(ProjectMenuAction),
    Submenu(Vec<MenuEntry>),
}

/// A single row in the menu (or in a submenu).
#[derive(Debug, Clone, PartialEq)]
pub struct MenuEntry {
    /// Stable hit-target suffix; the rendered hit id is `header_menu:<id>`.
    pub id: &'static str,
    pub label: &'static str,
    pub icon: Option<Icon>,
    pub shortcut: Option<&'static str>,
    pub item: MenuItem,
    /// Disabled rows stay visible (greyed) but can't be activated or focused.
    pub enabled: bool,
}

impl MenuEntry {
    const fn action(
        id: &'static str,
        label: &'static str,
        icon: Icon,
        shortcut: Option<&'static str>,
        action: ProjectMenuAction,
    ) -> Self {
        Self {
            id,
            label,
            icon: Some(icon),
            shortcut,
            item: MenuItem::Action(action),
            enabled: true,
        }
    }

    pub fn is_submenu(&self) -> bool {
        matches!(self.item, MenuItem::Submenu(_))
    }

    pub fn children(&self) -> &[MenuEntry] {
        match &self.item {
            MenuItem::Submenu(children) => children,
            MenuItem::Action(_) => &[],
        }
    }

    pub fn as_action(&self) -> Option<ProjectMenuAction> {
        match self.item {
            MenuItem::Action(action) => Some(action),
            MenuItem::Submenu(_) => None,
        }
    }

    /// Full hit-map id for this row.
    pub fn hit_id(&self) -> String {
        format!("header_menu:{}", self.id)
    }
}

/// A divider-separated group of rows.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuSection {
    pub entries: Vec<MenuEntry>,
}

/// Which menu actions Anakot currently implements end-to-end. Unsupported
/// actions are removed entirely (never rendered as dead controls).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuCapabilities {
    pub new_project: bool,
    pub open_project: bool,
    pub import: bool,
    pub find_missing_media: bool,
    pub save_as: bool,
    pub restart_local_service: bool,
    pub about: bool,
}

impl MenuCapabilities {
    /// Capabilities shipped today (all Anakot-supported Project options actions
    /// enabled; `restart_local_service` stays capability-hidden).
    pub const CURRENT: Self = Self {
        new_project: true,
        open_project: true,
        import: true,
        find_missing_media: true,
        save_as: true,
        restart_local_service: false,
        about: true,
    };

    /// Every capability enabled (used by tests to inspect the full model).
    #[cfg(test)]
    pub const ALL: Self = Self {
        new_project: true,
        open_project: true,
        import: true,
        find_missing_media: true,
        save_as: true,
        restart_local_service: true,
        about: true,
    };

    pub fn supports(&self, action: ProjectMenuAction) -> bool {
        use ProjectMenuAction as A;
        match action {
            A::NewProject => self.new_project,
            A::OpenProject => self.open_project,
            A::Import => self.import,
            A::FindMissingMedia => self.find_missing_media,
            A::SaveAs => self.save_as,
            A::RestartLocalService => self.restart_local_service,
            A::AboutAnakot => self.about,
            A::NewTrack(_)
            | A::Save
            | A::Undo
            | A::Redo
            | A::Settings
            | A::ConnectMcp
            | A::Shortcuts
            | A::CheckForUpdates
            | A::Close => true,
        }
    }
}

impl Default for MenuCapabilities {
    fn default() -> Self {
        Self::CURRENT
    }
}

/// Live project/editor facts that decide which rows apply right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuContext {
    /// The open project has a folder on disk (not the built-in demo session).
    pub disk_backed: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    /// The host can quit the app (false for embedded/headless hosts).
    pub can_close: bool,
}

/// The complete, unfiltered menu in display order.
pub fn full_model() -> Vec<MenuSection> {
    use ProjectMenuAction as A;
    vec![
        MenuSection {
            entries: vec![
                MenuEntry::action(
                    "new_project",
                    "New Project",
                    Icon::FolderPlus,
                    Some("Ctrl+N"),
                    A::NewProject,
                ),
                MenuEntry::action(
                    "open_project",
                    "Open Project…",
                    Icon::Folder,
                    Some("Ctrl+O"),
                    A::OpenProject,
                ),
                MenuEntry {
                    id: "new_track",
                    label: "New Track",
                    icon: Some(Icon::NewTrack),
                    shortcut: None,
                    item: MenuItem::Submenu(vec![
                        MenuEntry::action(
                            "new_track:comment",
                            "Comment Track",
                            Icon::Edit,
                            None,
                            A::NewTrack(TrackKind::Comment),
                        ),
                        MenuEntry::action(
                            "new_track:caption",
                            "Caption Track",
                            Icon::Caption,
                            None,
                            A::NewTrack(TrackKind::Caption),
                        ),
                        MenuEntry::action(
                            "new_track:video",
                            "Video Track",
                            Icon::Video,
                            None,
                            A::NewTrack(TrackKind::Video),
                        ),
                        MenuEntry::action(
                            "new_track:audio",
                            "Audio Track",
                            Icon::Volume,
                            None,
                            A::NewTrack(TrackKind::Audio),
                        ),
                    ]),
                    enabled: true,
                },
                MenuEntry::action("import", "Import…", Icon::Plus, None, A::Import),
                MenuEntry::action(
                    "find_missing_media",
                    "Find Missing Media…",
                    Icon::Search,
                    None,
                    A::FindMissingMedia,
                ),
                MenuEntry::action("save", "Save", Icon::Check, Some("Ctrl+S"), A::Save),
                MenuEntry::action(
                    "save_as",
                    "Save As…",
                    Icon::Copy,
                    Some("Ctrl+Shift+S"),
                    A::SaveAs,
                ),
            ],
        },
        MenuSection {
            entries: vec![
                MenuEntry::action("undo", "Undo", Icon::Undo, Some("Ctrl+Z"), A::Undo),
                MenuEntry::action("redo", "Redo", Icon::Redo, Some("Ctrl+Shift+Z"), A::Redo),
            ],
        },
        MenuSection {
            entries: vec![
                MenuEntry::action(
                    "settings",
                    "Settings",
                    Icon::Settings,
                    Some("Ctrl+,"),
                    A::Settings,
                ),
                MenuEntry::action(
                    "mcp",
                    "Connect AI App (MCP)",
                    Icon::Link,
                    None,
                    A::ConnectMcp,
                ),
                MenuEntry::action(
                    "shortcuts",
                    "Keyboard Shortcuts",
                    Icon::Bolt,
                    Some("?"),
                    A::Shortcuts,
                ),
                MenuEntry::action(
                    "check_updates",
                    "Check for Updates",
                    Icon::Download,
                    None,
                    A::CheckForUpdates,
                ),
                MenuEntry::action(
                    "restart_local_service",
                    "Restart Local Service",
                    Icon::Reset,
                    None,
                    A::RestartLocalService,
                ),
            ],
        },
        MenuSection {
            entries: vec![
                MenuEntry::action("about", "About Anakot", Icon::Info, None, A::AboutAnakot),
                MenuEntry::action("close", "Close", Icon::Close, Some("Ctrl+Q"), A::Close),
            ],
        },
    ]
}

/// Whether an action applies in `ctx` (independent of capability support).
fn applies(action: ProjectMenuAction, caps: MenuCapabilities, ctx: MenuContext) -> bool {
    match action {
        // Save on a non-disk project delegates to Save As…, so it only applies
        // when the project is disk-backed or Save As… is available.
        ProjectMenuAction::Save => ctx.disk_backed || caps.save_as,
        ProjectMenuAction::Close => ctx.can_close,
        _ => true,
    }
}

fn enabled_in(action: ProjectMenuAction, ctx: MenuContext) -> bool {
    match action {
        ProjectMenuAction::Undo => ctx.can_undo,
        ProjectMenuAction::Redo => ctx.can_redo,
        _ => true,
    }
}

fn filter_entry(
    entry: &MenuEntry,
    caps: MenuCapabilities,
    ctx: MenuContext,
) -> Option<MenuEntry> {
    match &entry.item {
        MenuItem::Action(action) => {
            if !caps.supports(*action) || !applies(*action, caps, ctx) {
                return None;
            }
            let mut out = entry.clone();
            out.enabled = entry.enabled && enabled_in(*action, ctx);
            Some(out)
        }
        MenuItem::Submenu(children) => {
            let kept: Vec<MenuEntry> = children
                .iter()
                .filter_map(|child| filter_entry(child, caps, ctx))
                .collect();
            if kept.is_empty() {
                return None;
            }
            let enabled = entry.enabled && kept.iter().any(|c| c.enabled);
            Some(MenuEntry {
                item: MenuItem::Submenu(kept),
                enabled,
                ..entry.clone()
            })
        }
    }
}

/// Remove unsupported/inapplicable rows, gate Undo/Redo, filter submenu
/// children, and drop empty submenus and sections.
pub fn filter(
    sections: &[MenuSection],
    caps: MenuCapabilities,
    ctx: MenuContext,
) -> Vec<MenuSection> {
    sections
        .iter()
        .filter_map(|section| {
            let entries: Vec<MenuEntry> = section
                .entries
                .iter()
                .filter_map(|entry| filter_entry(entry, caps, ctx))
                .collect();
            (!entries.is_empty()).then_some(MenuSection { entries })
        })
        .collect()
}

/// The filtered menu for the given capabilities and context.
pub fn build(caps: MenuCapabilities, ctx: MenuContext) -> Vec<MenuSection> {
    filter(&full_model(), caps, ctx)
}

/// Top-level rows flattened across sections (the keyboard navigation order).
pub fn flat_entries(sections: &[MenuSection]) -> Vec<&MenuEntry> {
    sections.iter().flat_map(|s| s.entries.iter()).collect()
}

/// Result of feeding one key press to the open menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKeyOutcome {
    /// The key moved focus/opened a submenu; keep the menu open.
    Handled,
    /// The key is not meaningful to the menu (still swallowed by the host).
    Ignored,
    /// Run this action and close the menu.
    Activate(ProjectMenuAction),
    /// Close the menu without running anything.
    Close,
}

/// Interactive (pointer + keyboard) state of the open Project options menu.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectMenuUiState {
    /// Highlighted top-level row (index into `flat_entries`).
    pub highlighted: Option<usize>,
    /// Whether the highlighted row's submenu is open.
    pub submenu_open: bool,
    /// Highlighted submenu row; `Some` means keyboard focus is inside the submenu.
    pub submenu_highlighted: Option<usize>,
    /// Last pointer position over the submenu's parent row (hover-tunnel apex).
    pub tunnel_origin: Option<[f32; 2]>,
    /// When the pointer entered a sibling row while inside the hover tunnel.
    pub tunnel_entered_at: Option<f32>,
    /// Last pointer position seen while the menu was open (prevents stationary
    /// mouse hover from fighting keyboard navigation).
    pub last_mouse_pos: Option<[f32; 2]>,
}

fn step_enabled(entries: &[&MenuEntry], from: Option<usize>, forward: bool) -> Option<usize> {
    let n = entries.len();
    if n == 0 {
        return None;
    }
    let start = match (from, forward) {
        (Some(i), true) => i + 1,
        (Some(i), false) => i + n - 1,
        (None, true) => 0,
        (None, false) => n - 1,
    };
    (0..n)
        .map(|k| {
            if forward {
                (start + k) % n
            } else {
                (start + n - k) % n
            }
        })
        .find(|&i| entries[i].enabled)
}

impl ProjectMenuUiState {
    /// Reset to the closed/pristine state (call whenever the menu opens or closes).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn close_submenu(&mut self) {
        self.submenu_open = false;
        self.submenu_highlighted = None;
        self.tunnel_origin = None;
        self.tunnel_entered_at = None;
    }

    /// Highlight a top-level row and open its submenu (keyboard focus inside).
    pub fn open_submenu_at(&mut self, sections: &[MenuSection], index: usize) {
        let flat = flat_entries(sections);
        let Some(entry) = flat.get(index) else {
            return;
        };
        if !entry.is_submenu() || !entry.enabled {
            return;
        }
        let children: Vec<&MenuEntry> = entry.children().iter().collect();
        self.highlighted = Some(index);
        self.submenu_open = true;
        self.submenu_highlighted = step_enabled(&children, None, true);
    }

    /// Feed one key press; see `MenuKeyOutcome`.
    pub fn handle_key(&mut self, sections: &[MenuSection], key: &KeyAction) -> MenuKeyOutcome {
        let flat = flat_entries(sections);
        if flat.is_empty() {
            return MenuKeyOutcome::Close;
        }
        if self.highlighted.is_some_and(|i| i >= flat.len()) {
            self.reset();
        }
        let parent = self.highlighted.map(|i| flat[i]);
        let in_submenu = self.submenu_open
            && self.submenu_highlighted.is_some()
            && parent.is_some_and(|p| p.is_submenu());

        match key {
            KeyAction::ArrowDown | KeyAction::ArrowUp => {
                let forward = matches!(key, KeyAction::ArrowDown);
                if in_submenu {
                    let children: Vec<&MenuEntry> =
                        parent.map(|p| p.children().iter().collect()).unwrap_or_default();
                    self.submenu_highlighted =
                        step_enabled(&children, self.submenu_highlighted, forward)
                            .or(self.submenu_highlighted);
                } else {
                    self.close_submenu();
                    self.highlighted = step_enabled(&flat, self.highlighted, forward);
                }
                MenuKeyOutcome::Handled
            }
            KeyAction::Home | KeyAction::End => {
                let forward = matches!(key, KeyAction::Home);
                if in_submenu {
                    let children: Vec<&MenuEntry> =
                        parent.map(|p| p.children().iter().collect()).unwrap_or_default();
                    self.submenu_highlighted = step_enabled(&children, None, forward);
                } else {
                    self.close_submenu();
                    self.highlighted = step_enabled(&flat, None, forward);
                }
                MenuKeyOutcome::Handled
            }
            KeyAction::ArrowRight => {
                if !in_submenu {
                    if let Some(i) = self.highlighted {
                        self.open_submenu_at(sections, i);
                    }
                }
                MenuKeyOutcome::Handled
            }
            KeyAction::ArrowLeft => {
                if self.submenu_open {
                    self.close_submenu();
                }
                MenuKeyOutcome::Handled
            }
            KeyAction::Enter | KeyAction::Space => {
                if in_submenu {
                    let child = parent
                        .zip(self.submenu_highlighted)
                        .and_then(|(p, ci)| p.children().get(ci));
                    return match child {
                        Some(c) if c.enabled => c
                            .as_action()
                            .map(MenuKeyOutcome::Activate)
                            .unwrap_or(MenuKeyOutcome::Handled),
                        _ => MenuKeyOutcome::Handled,
                    };
                }
                match parent {
                    Some(p) if p.enabled => match p.as_action() {
                        Some(action) => MenuKeyOutcome::Activate(action),
                        None => {
                            if let Some(i) = self.highlighted {
                                self.open_submenu_at(sections, i);
                            }
                            MenuKeyOutcome::Handled
                        }
                    },
                    _ => MenuKeyOutcome::Ignored,
                }
            }
            KeyAction::Escape => {
                if self.submenu_open {
                    self.close_submenu();
                    MenuKeyOutcome::Handled
                } else {
                    MenuKeyOutcome::Close
                }
            }
            _ => MenuKeyOutcome::Ignored,
        }
    }
}

/// Geometry of the open menu (main popover; submenu computed separately).
#[derive(Debug, Clone, PartialEq)]
pub struct MenuLayout {
    pub frame: UiRect,
    /// One rect per `flat_entries` row, in order.
    pub rows: Vec<UiRect>,
    /// Y coordinates of section dividers.
    pub dividers: Vec<f32>,
}

/// Total height of a menu with these sections.
pub fn menu_height(sections: &[MenuSection]) -> f32 {
    let rows: usize = sections.iter().map(|s| s.entries.len()).sum();
    let dividers = sections.len().saturating_sub(1);
    PAD * 2.0 + rows as f32 * ROW_H + dividers as f32 * DIVIDER_H
}

/// Lay out the main popover right-aligned to `anchor_right`, starting at `top`,
/// clamped inside `window`.
pub fn layout_menu(
    sections: &[MenuSection],
    anchor_right: f32,
    top: f32,
    window: UiRect,
) -> MenuLayout {
    let w = MENU_W.min((window.w - EDGE_MARGIN * 2.0).max(120.0));
    let h = menu_height(sections);
    let min_x = window.x + EDGE_MARGIN;
    let max_x = (window.x + window.w - w - EDGE_MARGIN).max(min_x);
    let x = (anchor_right - w).clamp(min_x, max_x);
    let min_y = window.y + EDGE_MARGIN;
    let max_y = (window.y + window.h - h - EDGE_MARGIN).max(min_y);
    let y = top.clamp(min_y, max_y);
    let frame = UiRect::new(x, y, w, h);

    let mut rows = Vec::new();
    let mut dividers = Vec::new();
    let mut ry = y + PAD;
    for (si, section) in sections.iter().enumerate() {
        if si > 0 {
            dividers.push(ry + DIVIDER_H * 0.5);
            ry += DIVIDER_H;
        }
        for _ in &section.entries {
            rows.push(UiRect::new(x + PAD, ry, w - PAD * 2.0, ROW_H));
            ry += ROW_H;
        }
    }
    MenuLayout {
        frame,
        rows,
        dividers,
    }
}

/// Geometry of an open submenu.
#[derive(Debug, Clone, PartialEq)]
pub struct SubmenuLayout {
    pub frame: UiRect,
    pub rows: Vec<UiRect>,
    /// The submenu opens to the left of the main menu (not enough room on the right).
    pub opens_left: bool,
}

/// Place a submenu beside `parent_row`, preferring the right side of `menu_frame`,
/// flipping left when it would overflow, and clamping vertically inside `window`.
pub fn layout_submenu(
    parent_row: UiRect,
    menu_frame: UiRect,
    child_count: usize,
    window: UiRect,
) -> SubmenuLayout {
    let w = SUBMENU_W;
    let h = PAD * 2.0 + child_count as f32 * ROW_H;
    let right_x = menu_frame.x + menu_frame.w + SUBMENU_GAP;
    let opens_left = right_x + w > window.x + window.w - EDGE_MARGIN;
    let x = if opens_left {
        (menu_frame.x - SUBMENU_GAP - w).max(window.x + EDGE_MARGIN)
    } else {
        right_x
    };
    let min_y = window.y + EDGE_MARGIN;
    let max_y = (window.y + window.h - h - EDGE_MARGIN).max(min_y);
    let y = (parent_row.y - PAD).clamp(min_y, max_y);
    let frame = UiRect::new(x, y, w, h);
    let rows = (0..child_count)
        .map(|i| UiRect::new(x + PAD, y + PAD + i as f32 * ROW_H, w - PAD * 2.0, ROW_H))
        .collect();
    SubmenuLayout {
        frame,
        rows,
        opens_left,
    }
}

fn cross(o: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// Whether `p` lies inside (or on the edge of) triangle `a`,`b`,`c`.
pub fn point_in_triangle(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let d1 = cross(p, a, b);
    let d2 = cross(p, b, c);
    let d3 = cross(p, c, a);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

/// Hover tunnel: the pointer is travelling from `origin` (last point over the
/// parent row) toward the submenu when it stays inside the triangle spanned by
/// `origin` and the submenu's near edge.
pub fn in_hover_tunnel(origin: [f32; 2], mouse: [f32; 2], submenu: &SubmenuLayout) -> bool {
    let f = submenu.frame;
    let edge_x = if submenu.opens_left { f.x + f.w } else { f.x };
    point_in_triangle(mouse, origin, [edge_x, f.y], [edge_x, f.y + f.h])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(disk_backed: bool, can_undo: bool, can_redo: bool) -> MenuContext {
        MenuContext {
            disk_backed,
            can_undo,
            can_redo,
            can_close: true,
        }
    }

    fn ids(sections: &[MenuSection]) -> Vec<Vec<&'static str>> {
        sections
            .iter()
            .map(|s| s.entries.iter().map(|e| e.id).collect())
            .collect()
    }

    #[test]
    fn project_menu_full_model_section_order() {
        let all = build(MenuCapabilities::ALL, ctx(true, true, true));
        assert_eq!(
            ids(&all),
            vec![
                vec![
                    "new_project",
                    "open_project",
                    "new_track",
                    "import",
                    "find_missing_media",
                    "save",
                    "save_as"
                ],
                vec!["undo", "redo"],
                vec![
                    "settings",
                    "mcp",
                    "shortcuts",
                    "check_updates",
                    "restart_local_service"
                ],
                vec!["about", "close"],
            ]
        );
        let sub: Vec<&str> = all[0].entries[2].children().iter().map(|c| c.id).collect();
        assert_eq!(
            sub,
            vec![
                "new_track:comment",
                "new_track:caption",
                "new_track:video",
                "new_track:audio"
            ]
        );
    }

    #[test]
    fn project_menu_current_caps_hide_unimplemented_actions() {
        let menu = build(MenuCapabilities::CURRENT, ctx(true, false, false));
        assert_eq!(
            ids(&menu),
            vec![
                vec![
                    "new_project",
                    "open_project",
                    "new_track",
                    "import",
                    "find_missing_media",
                    "save",
                    "save_as"
                ],
                vec!["undo", "redo"],
                vec!["settings", "mcp", "shortcuts", "check_updates"],
                vec!["about", "close"],
            ]
        );
        // Restart Local Service stays capability-hidden by default.
        assert!(!MenuCapabilities::default().restart_local_service);
    }

    #[test]
    fn project_menu_save_and_close_hidden_when_inapplicable() {
        let mut c = ctx(false, true, true);
        c.can_close = false;
        // With Save As enabled (CURRENT), Save applies to demo projects too (delegates).
        let menu = build(MenuCapabilities::CURRENT, c);
        let flat: Vec<&str> = flat_entries(&menu).iter().map(|e| e.id).collect();
        assert!(flat.contains(&"save") && flat.contains(&"save_as"));
        assert!(!flat.contains(&"close"));
        assert!(flat.contains(&"about"));
        assert_eq!(menu.len(), 4);

        // When Save As is disabled, Save is hidden on non-disk projects.
        let no_save_as = MenuCapabilities {
            save_as: false,
            ..MenuCapabilities::CURRENT
        };
        let flat2: Vec<&str> = flat_entries(&build(no_save_as, c))
            .iter()
            .map(|e| e.id)
            .collect();
        assert!(!flat2.contains(&"save"), "demo project without Save As hides Save");

        // When section 4 has neither About nor Close, empty section is dropped entirely.
        let no_about = MenuCapabilities {
            about: false,
            ..MenuCapabilities::CURRENT
        };
        assert_eq!(build(no_about, c).len(), 3);
    }

    #[test]
    fn project_menu_undo_redo_gated_by_history() {
        let menu = build(MenuCapabilities::CURRENT, ctx(true, true, false));
        let flat = flat_entries(&menu);
        let undo = flat.iter().find(|e| e.id == "undo").unwrap();
        let redo = flat.iter().find(|e| e.id == "redo").unwrap();
        assert!(undo.enabled);
        assert!(!redo.enabled, "redo disabled without redo history");
    }

    #[test]
    fn project_menu_filter_drops_empty_submenu_and_sections() {
        let sections = vec![
            MenuSection {
                entries: vec![MenuEntry {
                    id: "only_sub",
                    label: "Sub",
                    icon: None,
                    shortcut: None,
                    item: MenuItem::Submenu(vec![MenuEntry::action(
                        "x",
                        "Restart Local Service",
                        Icon::Reset,
                        None,
                        ProjectMenuAction::RestartLocalService,
                    )]),
                    enabled: true,
                }],
            },
            MenuSection {
                entries: vec![MenuEntry::action(
                    "settings",
                    "Settings",
                    Icon::Settings,
                    None,
                    ProjectMenuAction::Settings,
                )],
            },
        ];
        let out = filter(&sections, MenuCapabilities::CURRENT, ctx(true, true, true));
        assert_eq!(ids(&out), vec![vec!["settings"]]);
    }

    #[test]
    fn project_menu_keyboard_navigation_skips_disabled_and_wraps() {
        let menu = build(MenuCapabilities::CURRENT, ctx(true, false, false));
        // flat: new_project(0), open_project(1), new_track(2), import(3), find_missing_media(4),
        //       save(5), save_as(6), undo(7,x), redo(8,x), settings(9), mcp(10), shortcuts(11),
        //       check_updates(12), about(13), close(14)
        let mut ui = ProjectMenuUiState::default();
        assert_eq!(ui.handle_key(&menu, &KeyAction::ArrowDown), MenuKeyOutcome::Handled);
        assert_eq!(ui.highlighted, Some(0));
        for expected in 1..=6 {
            ui.handle_key(&menu, &KeyAction::ArrowDown);
            assert_eq!(ui.highlighted, Some(expected));
        }
        ui.handle_key(&menu, &KeyAction::ArrowDown);
        assert_eq!(ui.highlighted, Some(9), "disabled Undo/Redo are skipped");
        ui.handle_key(&menu, &KeyAction::ArrowUp);
        assert_eq!(ui.highlighted, Some(6));
        ui.handle_key(&menu, &KeyAction::End);
        assert_eq!(ui.highlighted, Some(14));
        ui.handle_key(&menu, &KeyAction::ArrowDown);
        assert_eq!(ui.highlighted, Some(0), "wraps to the top");
        ui.handle_key(&menu, &KeyAction::ArrowUp);
        assert_eq!(ui.highlighted, Some(14), "wraps to the bottom");
        assert_eq!(
            ui.handle_key(&menu, &KeyAction::Enter),
            MenuKeyOutcome::Activate(ProjectMenuAction::Close)
        );
        assert_eq!(
            ui.handle_key(&menu, &KeyAction::Character("x".into())),
            MenuKeyOutcome::Ignored
        );
    }

    #[test]
    fn project_menu_keyboard_submenu_open_navigate_activate_and_back() {
        let menu = build(MenuCapabilities::CURRENT, ctx(true, true, true));
        let mut ui = ProjectMenuUiState::default();
        ui.handle_key(&menu, &KeyAction::ArrowDown); // New Project
        ui.handle_key(&menu, &KeyAction::ArrowDown); // Open Project
        ui.handle_key(&menu, &KeyAction::ArrowDown); // New Track
        assert_eq!(ui.handle_key(&menu, &KeyAction::ArrowRight), MenuKeyOutcome::Handled);
        assert!(ui.submenu_open);
        assert_eq!(ui.submenu_highlighted, Some(0));
        ui.handle_key(&menu, &KeyAction::ArrowDown);
        ui.handle_key(&menu, &KeyAction::ArrowDown);
        assert_eq!(ui.submenu_highlighted, Some(2));
        assert_eq!(ui.highlighted, Some(2), "parent stays highlighted");
        assert_eq!(
            ui.handle_key(&menu, &KeyAction::Space),
            MenuKeyOutcome::Activate(ProjectMenuAction::NewTrack(TrackKind::Video))
        );

        // Left closes the submenu, Escape then closes the whole menu.
        ui.handle_key(&menu, &KeyAction::ArrowLeft);
        assert!(!ui.submenu_open);
        assert_eq!(ui.submenu_highlighted, None);
        assert_eq!(ui.highlighted, Some(2));
        // Enter on the submenu parent opens it (focus on first child).
        ui.handle_key(&menu, &KeyAction::Enter);
        assert!(ui.submenu_open);
        assert_eq!(ui.handle_key(&menu, &KeyAction::Escape), MenuKeyOutcome::Handled);
        assert!(!ui.submenu_open);
        assert_eq!(ui.handle_key(&menu, &KeyAction::Escape), MenuKeyOutcome::Close);
    }

    #[test]
    fn project_menu_layout_right_aligned_and_clamped() {
        let menu = build(MenuCapabilities::CURRENT, ctx(true, true, true));
        let window = UiRect::new(0.0, 0.0, 1440.0, 900.0);
        let layout = layout_menu(&menu, 1430.0, 44.0, window);
        assert!((layout.frame.x + layout.frame.w - 1430.0).abs() < 0.01);
        assert_eq!(layout.rows.len(), flat_entries(&menu).len());
        assert_eq!(layout.dividers.len(), menu.len() - 1);
        assert!((layout.frame.h - menu_height(&menu)).abs() < 0.01);
        // Rows never overlap and stay inside the frame.
        for pair in layout.rows.windows(2) {
            assert!(pair[1].y >= pair[0].y + ROW_H - 0.01);
        }
        let last = layout.rows.last().unwrap();
        assert!(last.y + last.h <= layout.frame.y + layout.frame.h + 0.01);

        // Short window: menu is pulled up to stay inside.
        let short = UiRect::new(0.0, 0.0, 720.0, 260.0);
        let l2 = layout_menu(&menu, 2000.0, 44.0, short);
        assert!(l2.frame.x + l2.frame.w <= 720.0 - EDGE_MARGIN + 0.01);
        assert!(l2.frame.y >= EDGE_MARGIN - 0.01);
    }

    #[test]
    fn project_menu_submenu_flips_left_at_window_edge_and_tunnel_geometry() {
        let window = UiRect::new(0.0, 0.0, 1440.0, 900.0);
        let frame = UiRect::new(1178.0, 44.0, MENU_W, 300.0);
        let parent = UiRect::new(frame.x + PAD, 49.0, MENU_W - 2.0 * PAD, ROW_H);
        let sub = layout_submenu(parent, frame, 4, window);
        assert!(sub.opens_left, "no room on the right of a right-aligned menu");
        assert!(sub.frame.x + sub.frame.w <= frame.x);
        assert_eq!(sub.rows.len(), 4);

        let roomy = layout_submenu(
            UiRect::new(105.0, 49.0, MENU_W - 10.0, ROW_H),
            UiRect::new(100.0, 44.0, MENU_W, 300.0),
            4,
            window,
        );
        assert!(!roomy.opens_left);
        assert!(roomy.frame.x >= 100.0 + MENU_W);

        // Tunnel: moving diagonally toward the (left-opening) submenu stays inside.
        let origin = [parent.x + 60.0, parent.y + 14.0];
        let toward = [parent.x + 20.0, parent.y + 40.0];
        assert!(in_hover_tunnel(origin, toward, &sub));
        let away = [parent.x + 120.0, parent.y + 60.0];
        assert!(!in_hover_tunnel(origin, away, &sub));
        assert!(point_in_triangle([1.0, 1.0], [0.0, 0.0], [4.0, 0.0], [0.0, 4.0]));
        assert!(!point_in_triangle([5.0, 5.0], [0.0, 0.0], [4.0, 0.0], [0.0, 4.0]));
    }
}
