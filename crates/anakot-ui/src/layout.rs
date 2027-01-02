//! Taffy-powered 5-zone Anakot studio layout engine with workspace presets,
//! responsive non-destructive visibility calculation, proportional clamping,
//! split-pane resizer bands, and aspect-fitted preview stage calculation.

use crate::theme::{
    HEADER_HEIGHT, PREVIEW_RAIL_WIDTH, PREVIEW_TOOL_RAIL_WIDTH, RULER_HEIGHT, SPLITTER_THICKNESS,
    STEREO_METER_WIDTH, TIMELINE_ACTION_BAR_HEIGHT, TIMELINE_HSCROLL_HEIGHT, TRACK_HEADER_WIDTH,
    TRANSPORT_HEIGHT,
};
use anakot_gpu::UiRect;
use serde::{Deserialize, Serialize};
use taffy::prelude::*;

pub const MIN_INSPECTOR_WIDTH: f32 = 200.0;
pub const MAX_INSPECTOR_WIDTH: f32 = 640.0;
/// Dragging the left dock below this width explicitly collapses it.
pub const INSPECTOR_COLLAPSE_THRESHOLD: f32 = 120.0;

pub const MIN_AI_WIDTH: f32 = 240.0;
pub const MAX_AI_WIDTH: f32 = 680.0;
/// Dragging the right AI dock below this width explicitly collapses it.
pub const AI_COLLAPSE_THRESHOLD: f32 = 140.0;

pub const MIN_TIMELINE_HEIGHT: f32 = 120.0;
/// Dragging the timeline below this height explicitly collapses it.
pub const TIMELINE_COLLAPSE_THRESHOLD: f32 = 72.0;

pub const MIN_PREVIEW_HEIGHT: f32 = 180.0;
pub const MIN_CENTER_WIDTH_NORMAL: f32 = 340.0;
pub const MIN_CENTER_WIDTH_COMPACT: f32 = 280.0;
/// Minimum width required to display both side docks simultaneously.
pub const DUAL_SIDE_DOCK_MIN_WIDTH: f32 = 760.0;

/// Built-in studio workspace presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WorkspacePreset {
    /// Default balanced workspace: Media/Inspector left, Preview center, Timeline bottom, AI hidden.
    #[default]
    Edit,
    /// Wider Inspector and compact timeline for detailed effects/modifier tuning; AI hidden.
    Effects,
    /// Opens both left Inspector and right AI Co-Editor dock alongside preview and timeline.
    Ai,
    /// Maximized stage preview hiding all side docks and timeline.
    Preview,
}

impl WorkspacePreset {
    pub const ALL: [WorkspacePreset; 4] = [
        WorkspacePreset::Edit,
        WorkspacePreset::Effects,
        WorkspacePreset::Ai,
        WorkspacePreset::Preview,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            WorkspacePreset::Edit => "Edit",
            WorkspacePreset::Effects => "Effects",
            WorkspacePreset::Ai => "AI",
            WorkspacePreset::Preview => "Preview",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            WorkspacePreset::Edit => "Balanced editing workspace (AI hidden)",
            WorkspacePreset::Effects => "Wider inspector for effects and styling",
            WorkspacePreset::Ai => "Inspector + AI Co-Editor side by side",
            WorkspacePreset::Preview => "Maximized preview stage",
        }
    }

    pub fn from_cli_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "edit" => Some(WorkspacePreset::Edit),
            "effects" | "effect" => Some(WorkspacePreset::Effects),
            "ai" | "chat" => Some(WorkspacePreset::Ai),
            "preview" | "fullscreen" => Some(WorkspacePreset::Preview),
            _ => None,
        }
    }

    /// Factory default pane visibility and dimensions for this preset.
    pub const fn default_layout(self) -> LayoutConfig {
        match self {
            WorkspacePreset::Edit => LayoutConfig {
                show_inspector: true,
                show_timeline: true,
                show_ai_panel: false,
                fullscreen_preview: false,
                inspector_width: 316.0,
                ai_panel_width: 344.0,
                timeline_height: 278.0,
            },
            WorkspacePreset::Effects => LayoutConfig {
                show_inspector: true,
                show_timeline: true,
                show_ai_panel: false,
                fullscreen_preview: false,
                inspector_width: 384.0,
                ai_panel_width: 344.0,
                timeline_height: 228.0,
            },
            WorkspacePreset::Ai => LayoutConfig {
                show_inspector: true,
                show_timeline: true,
                show_ai_panel: true,
                fullscreen_preview: false,
                inspector_width: 300.0,
                ai_panel_width: 360.0,
                timeline_height: 264.0,
            },
            WorkspacePreset::Preview => LayoutConfig {
                show_inspector: false,
                show_timeline: false,
                show_ai_panel: false,
                fullscreen_preview: true,
                inspector_width: 316.0,
                ai_panel_width: 344.0,
                timeline_height: 278.0,
            },
        }
    }
}

/// User-adjustable pane sizes and visibility toggles for one workspace preset.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutConfig {
    pub show_inspector: bool,
    pub show_timeline: bool,
    pub show_ai_panel: bool,
    pub fullscreen_preview: bool,
    pub inspector_width: f32,
    pub ai_panel_width: f32,
    pub timeline_height: f32,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        WorkspacePreset::Edit.default_layout()
    }
}

impl LayoutConfig {
    /// Clamp finite bounds and repair NaN/infinite values after deserialization.
    pub fn sanitized(self, preset: WorkspacePreset) -> Self {
        let fallback = preset.default_layout();
        let clean = |v: f32, min: f32, max: f32, def: f32| {
            if v.is_finite() {
                v.clamp(min, max)
            } else {
                def
            }
        };
        Self {
            show_inspector: self.show_inspector,
            show_timeline: self.show_timeline,
            show_ai_panel: self.show_ai_panel,
            fullscreen_preview: matches!(preset, WorkspacePreset::Preview),
            inspector_width: clean(
                self.inspector_width,
                MIN_INSPECTOR_WIDTH,
                MAX_INSPECTOR_WIDTH,
                fallback.inspector_width,
            ),
            ai_panel_width: clean(
                self.ai_panel_width,
                MIN_AI_WIDTH,
                MAX_AI_WIDTH,
                fallback.ai_panel_width,
            ),
            timeline_height: clean(
                self.timeline_height,
                MIN_TIMELINE_HEIGHT,
                1400.0,
                fallback.timeline_height,
            ),
        }
    }
}

/// Persisted workspace preferences storing the active preset and customized sizes
/// for every preset independently.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspacePreferences {
    pub active_preset: WorkspacePreset,
    /// Last non-preview preset so exiting Preview restores the user's prior workspace.
    pub previous_non_preview: WorkspacePreset,
    pub edit: LayoutConfig,
    pub effects: LayoutConfig,
    pub ai: LayoutConfig,
    pub preview: LayoutConfig,
}

impl Default for WorkspacePreferences {
    fn default() -> Self {
        Self {
            active_preset: WorkspacePreset::Edit,
            previous_non_preview: WorkspacePreset::Edit,
            edit: WorkspacePreset::Edit.default_layout(),
            effects: WorkspacePreset::Effects.default_layout(),
            ai: WorkspacePreset::Ai.default_layout(),
            preview: WorkspacePreset::Preview.default_layout(),
        }
    }
}

impl WorkspacePreferences {
    pub fn sanitized(mut self) -> Self {
        if self.previous_non_preview == WorkspacePreset::Preview {
            self.previous_non_preview = WorkspacePreset::Edit;
        }
        self.edit = self.edit.sanitized(WorkspacePreset::Edit);
        self.effects = self.effects.sanitized(WorkspacePreset::Effects);
        self.ai = self.ai.sanitized(WorkspacePreset::Ai);
        self.preview = self.preview.sanitized(WorkspacePreset::Preview);
        self
    }

    pub fn preset_layout(&self, preset: WorkspacePreset) -> LayoutConfig {
        match preset {
            WorkspacePreset::Edit => self.edit,
            WorkspacePreset::Effects => self.effects,
            WorkspacePreset::Ai => self.ai,
            WorkspacePreset::Preview => self.preview,
        }
    }

    pub fn preset_layout_mut(&mut self, preset: WorkspacePreset) -> &mut LayoutConfig {
        match preset {
            WorkspacePreset::Edit => &mut self.edit,
            WorkspacePreset::Effects => &mut self.effects,
            WorkspacePreset::Ai => &mut self.ai,
            WorkspacePreset::Preview => &mut self.preview,
        }
    }

    pub fn active_layout(&self) -> LayoutConfig {
        self.preset_layout(self.active_preset)
    }

    pub fn active_layout_mut(&mut self) -> &mut LayoutConfig {
        self.preset_layout_mut(self.active_preset)
    }

    /// Switch to `preset`, recording the previous non-preview preset when entering Preview.
    pub fn select_preset(&mut self, preset: WorkspacePreset) -> LayoutConfig {
        if preset == WorkspacePreset::Preview {
            if self.active_preset != WorkspacePreset::Preview {
                self.previous_non_preview = self.active_preset;
            }
        } else {
            self.previous_non_preview = preset;
        }
        self.active_preset = preset;
        let mut cfg = self.active_layout();
        cfg.fullscreen_preview = preset == WorkspacePreset::Preview;
        *self.active_layout_mut() = cfg;
        cfg
    }

    /// Toggle maximized Preview workspace on/off, restoring the previous preset when exiting.
    pub fn toggle_preview_mode(&mut self) -> LayoutConfig {
        if self.active_preset == WorkspacePreset::Preview {
            let restore = if self.previous_non_preview == WorkspacePreset::Preview {
                WorkspacePreset::Edit
            } else {
                self.previous_non_preview
            };
            self.select_preset(restore)
        } else {
            self.select_preset(WorkspacePreset::Preview)
        }
    }

    /// Restore the active preset back to its factory default dimensions and visibility.
    pub fn reset_active_preset(&mut self) -> LayoutConfig {
        let defaults = self.active_preset.default_layout();
        *self.active_layout_mut() = defaults;
        defaults
    }

    /// Reset only the left dock width for the active preset.
    pub fn reset_inspector_width(&mut self) -> LayoutConfig {
        let def = self.active_preset.default_layout().inspector_width;
        let cfg = self.active_layout_mut();
        cfg.inspector_width = def;
        *cfg
    }

    /// Reset only the right AI dock width for the active preset.
    pub fn reset_ai_width(&mut self) -> LayoutConfig {
        let def = self.active_preset.default_layout().ai_panel_width;
        let cfg = self.active_layout_mut();
        cfg.ai_panel_width = def;
        *cfg
    }

    /// Reset only the bottom timeline height for the active preset.
    pub fn reset_timeline_height(&mut self) -> LayoutConfig {
        let def = self.active_preset.default_layout().timeline_height;
        let cfg = self.active_layout_mut();
        cfg.timeline_height = def;
        *cfg
    }

    /// Write back customized `LayoutConfig` values to the currently active preset.
    pub fn sync_from_layout(&mut self, mut cfg: LayoutConfig) {
        if cfg.fullscreen_preview && self.active_preset != WorkspacePreset::Preview {
            self.previous_non_preview = self.active_preset;
            self.active_preset = WorkspacePreset::Preview;
        } else if !cfg.fullscreen_preview && self.active_preset == WorkspacePreset::Preview {
            self.active_preset = if self.previous_non_preview == WorkspacePreset::Preview {
                WorkspacePreset::Edit
            } else {
                self.previous_non_preview
            };
        }
        cfg = cfg.sanitized(self.active_preset);
        *self.active_layout_mut() = cfg;
    }
}

/// Effective minimum center preview width for a given window width.
pub fn min_center_width(window_w: f32) -> f32 {
    if window_w >= 960.0 {
        MIN_CENTER_WIDTH_NORMAL
    } else {
        MIN_CENTER_WIDTH_COMPACT
    }
}

/// Legal `(min, max)` width bounds for dragging the left dock given current window & AI widths.
pub fn inspector_width_bounds(window_w: f32, active_ai_w: f32) -> (f32, f32) {
    let min_c = min_center_width(window_w);
    let max_w = (window_w - min_c - active_ai_w).clamp(MIN_INSPECTOR_WIDTH, MAX_INSPECTOR_WIDTH);
    (MIN_INSPECTOR_WIDTH, max_w)
}

/// Legal `(min, max)` width bounds for dragging the right AI dock given current window & left widths.
pub fn ai_width_bounds(window_w: f32, active_inspector_w: f32) -> (f32, f32) {
    let min_c = min_center_width(window_w);
    let max_w = (window_w - min_c - active_inspector_w).clamp(MIN_AI_WIDTH, MAX_AI_WIDTH);
    (MIN_AI_WIDTH, max_w)
}

/// Legal `(min, max)` height bounds for dragging the bottom timeline given current window height.
pub fn timeline_height_bounds(window_h: f32) -> (f32, f32) {
    let max_h = (window_h - HEADER_HEIGHT - MIN_PREVIEW_HEIGHT).max(MIN_TIMELINE_HEIGHT);
    (MIN_TIMELINE_HEIGHT, max_h)
}

/// Complete resolved rectangle tree for one studio frame (in logical pixels).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StudioLayout {
    pub window: UiRect,
    pub header: UiRect,
    pub inspector: Option<UiRect>,
    pub left_splitter: Option<UiRect>,
    pub center_zone: UiRect,
    pub preview_rail: UiRect,
    pub preview_tool_rail: UiRect,
    pub preview_canvas: UiRect,
    pub preview_stage: UiRect,
    pub transport_bar: UiRect,
    pub right_splitter: Option<UiRect>,
    pub ai_panel: Option<UiRect>,
    pub timeline_splitter: Option<UiRect>,
    pub timeline: Option<UiRect>,
    pub timeline_action_bar: Option<UiRect>,
    pub timeline_headers: Option<UiRect>,
    pub timeline_ruler: Option<UiRect>,
    pub timeline_tracks: Option<UiRect>,
    pub timeline_hscroll: Option<UiRect>,
    pub stereo_meter: Option<UiRect>,
}

/// Compute exact non-overlapping rectangles for all 5 studio zones using `taffy`.
///
/// Effective panel visibility is computed from `(width, height)` without mutating
/// the user's saved `LayoutConfig`: on narrow windows, the right AI dock hides
/// first, then the left dock reduces and collapses only when there is not enough
/// width left for a usable center preview.
/// User-configurable layout options for the preview center zone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreviewLayoutOptions {
    /// When `false`, hides the left Preview Rail and bottom Transport Bar
    /// while keeping the right Tool Rail accessible.
    pub controls_visible: bool,
    /// Padding (logical px) around the aspect-fitted preview stage.
    pub padding_px: f32,
}

impl Default for PreviewLayoutOptions {
    fn default() -> Self {
        Self {
            controls_visible: true,
            padding_px: 16.0,
        }
    }
}

/// Compute the full 5-zone studio layout using default preview options.
pub fn compute_studio_layout(
    width: f32,
    height: f32,
    cfg: &LayoutConfig,
    stage_aspect: f32,
) -> StudioLayout {
    compute_studio_layout_with_options(
        width,
        height,
        cfg,
        stage_aspect,
        PreviewLayoutOptions::default(),
    )
}

/// Compute the full 5-zone studio layout with explicit preview chrome options.
pub fn compute_studio_layout_with_options(
    width: f32,
    height: f32,
    cfg: &LayoutConfig,
    stage_aspect: f32,
    preview: PreviewLayoutOptions,
) -> StudioLayout {
    let w = width.max(320.0);
    let h = height.max(240.0);
    let window = UiRect::new(0.0, 0.0, w, h);

    let min_center_w = min_center_width(w);
    let want_inspector = cfg.show_inspector && !cfg.fullscreen_preview;
    let want_ai = cfg.show_ai_panel && !cfg.fullscreen_preview;
    let want_timeline = cfg.show_timeline
        && !cfg.fullscreen_preview
        && h >= HEADER_HEIGHT + MIN_PREVIEW_HEIGHT + MIN_TIMELINE_HEIGHT;

    // Responsive priority: hide AI dock first when too narrow for both side docks,
    // then hide left dock only when even one side dock would starve the preview.
    let (show_inspector, show_ai) = if want_inspector && want_ai {
        if w >= DUAL_SIDE_DOCK_MIN_WIDTH.max(MIN_INSPECTOR_WIDTH + MIN_AI_WIDTH + min_center_w) {
            (true, true)
        } else if w >= MIN_INSPECTOR_WIDTH + min_center_w {
            (true, false)
        } else {
            (false, false)
        }
    } else if want_inspector {
        (w >= MIN_INSPECTOR_WIDTH + min_center_w, false)
    } else if want_ai {
        (false, w >= MIN_AI_WIDTH + min_center_w)
    } else {
        (false, false)
    };

    let max_side_budget = (w - min_center_w).max(0.0);
    let mut insp_w = if show_inspector {
        cfg.inspector_width
            .clamp(MIN_INSPECTOR_WIDTH, MAX_INSPECTOR_WIDTH)
    } else {
        0.0
    };
    let mut ai_w = if show_ai {
        cfg.ai_panel_width.clamp(MIN_AI_WIDTH, MAX_AI_WIDTH)
    } else {
        0.0
    };

    if show_inspector && show_ai {
        if insp_w + ai_w > max_side_budget {
            let min_sum = MIN_INSPECTOR_WIDTH + MIN_AI_WIDTH;
            let extra_budget = (max_side_budget - min_sum).max(0.0);
            let insp_extra = (insp_w - MIN_INSPECTOR_WIDTH).max(0.0);
            let ai_extra = (ai_w - MIN_AI_WIDTH).max(0.0);
            let extra_sum = insp_extra + ai_extra;
            if extra_sum > 0.0 {
                let scale = extra_budget / extra_sum;
                insp_w = (MIN_INSPECTOR_WIDTH + insp_extra * scale).floor();
                ai_w = (MIN_AI_WIDTH + ai_extra * scale).floor();
            } else {
                insp_w = MIN_INSPECTOR_WIDTH;
                ai_w = MIN_AI_WIDTH;
            }
        }
    } else if show_inspector {
        insp_w = insp_w.min(max_side_budget).max(MIN_INSPECTOR_WIDTH);
    } else if show_ai {
        ai_w = ai_w.min(max_side_budget).max(MIN_AI_WIDTH);
    }

    let (min_tl_h, max_tl_h) = timeline_height_bounds(h);
    let timeline_h = if want_timeline {
        cfg.timeline_height.clamp(min_tl_h, max_tl_h)
    } else {
        0.0
    };

    // Build Taffy flexbox hierarchy.
    let mut tree: TaffyTree<()> = TaffyTree::new();

    let header_node = tree
        .new_leaf(Style {
            size: Size {
                width: percent(1.0_f32),
                height: length(HEADER_HEIGHT),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .expect("taffy header leaf");

    let insp_node = show_inspector.then(|| {
        tree.new_leaf(Style {
            size: Size {
                width: length(insp_w),
                height: percent(1.0_f32),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .expect("taffy inspector leaf")
    });

    let center_node = tree
        .new_leaf(Style {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            size: Size {
                width: auto(),
                height: percent(1.0_f32),
            },
            ..Default::default()
        })
        .expect("taffy center leaf");

    let ai_node = show_ai.then(|| {
        tree.new_leaf(Style {
            size: Size {
                width: length(ai_w),
                height: percent(1.0_f32),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .expect("taffy ai leaf")
    });

    let mut upper_children = Vec::with_capacity(3);
    if let Some(n) = insp_node {
        upper_children.push(n);
    }
    upper_children.push(center_node);
    if let Some(n) = ai_node {
        upper_children.push(n);
    }

    let upper_row = tree
        .new_with_children(
            Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                flex_grow: 1.0,
                flex_shrink: 1.0,
                size: Size {
                    width: percent(1.0_f32),
                    height: auto(),
                },
                ..Default::default()
            },
            &upper_children,
        )
        .expect("taffy upper row");

    let timeline_node = want_timeline.then(|| {
        tree.new_leaf(Style {
            size: Size {
                width: percent(1.0_f32),
                height: length(timeline_h),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .expect("taffy timeline leaf")
    });

    let mut root_children = vec![header_node, upper_row];
    if let Some(t) = timeline_node {
        root_children.push(t);
    }

    let root = tree
        .new_with_children(
            Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                size: Size {
                    width: length(w),
                    height: length(h),
                },
                ..Default::default()
            },
            &root_children,
        )
        .expect("taffy root");

    tree.compute_layout(
        root,
        Size {
            width: AvailableSpace::Definite(w),
            height: AvailableSpace::Definite(h),
        },
    )
    .expect("taffy compute layout");

    let rect_of = |node: NodeId, ox: f32, oy: f32| -> UiRect {
        let l = tree.layout(node).expect("layout node");
        UiRect::new(
            ox + l.location.x,
            oy + l.location.y,
            l.size.width,
            l.size.height,
        )
    };

    let header = rect_of(header_node, 0.0, 0.0);
    let upper = rect_of(upper_row, 0.0, 0.0);
    let inspector = insp_node.map(|n| rect_of(n, upper.x, upper.y));
    let center_zone = rect_of(center_node, upper.x, upper.y);
    let ai_panel = ai_node.map(|n| rect_of(n, upper.x, upper.y));
    let timeline = timeline_node.map(|n| rect_of(n, 0.0, 0.0));

    let left_splitter = inspector.map(|r| {
        UiRect::new(
            r.x + r.w - SPLITTER_THICKNESS * 0.5,
            r.y,
            SPLITTER_THICKNESS,
            r.h,
        )
    });
    let right_splitter = ai_panel.map(|r| {
        UiRect::new(
            r.x - SPLITTER_THICKNESS * 0.5,
            r.y,
            SPLITTER_THICKNESS,
            r.h,
        )
    });
    let timeline_splitter = timeline.map(|r| {
        UiRect::new(
            r.x,
            r.y - SPLITTER_THICKNESS * 0.5,
            r.w,
            SPLITTER_THICKNESS,
        )
    });

    // Center preview sub-layout: left preview rail + main canvas + right preview tool rail
    // + bottom transport bar.
    let rail_w = if cfg.fullscreen_preview || !preview.controls_visible {
        0.0
    } else {
        PREVIEW_RAIL_WIDTH.min((center_zone.w * 0.16).max(36.0))
    };
    let tool_w = if cfg.fullscreen_preview {
        0.0
    } else {
        PREVIEW_TOOL_RAIL_WIDTH.min((center_zone.w * 0.16).max(36.0))
    };
    let preview_rail = UiRect::new(center_zone.x, center_zone.y, rail_w, center_zone.h);
    let preview_tool_rail = UiRect::new(
        center_zone.x + center_zone.w - tool_w,
        center_zone.y,
        tool_w,
        center_zone.h,
    );
    let preview_inner_x = center_zone.x + rail_w;
    let preview_inner_w = (center_zone.w - rail_w - tool_w).max(1.0);
    let transport_h = if !preview.controls_visible {
        0.0
    } else {
        TRANSPORT_HEIGHT.min(center_zone.h * 0.3)
    };
    let transport_bar = UiRect::new(
        preview_inner_x,
        center_zone.y + center_zone.h - transport_h,
        preview_inner_w,
        transport_h,
    );
    let preview_canvas = UiRect::new(
        preview_inner_x,
        center_zone.y,
        preview_inner_w,
        (center_zone.h - transport_h).max(1.0),
    );
    let preview_stage =
        fit_aspect_rect(preview_canvas, stage_aspect, preview.padding_px.clamp(0.0, 200.0));

    // Bottom timeline sub-layout: action bar + (track headers | ruler+lanes+hscroll) | stereo dB meter.
    let (
        timeline_action_bar,
        timeline_headers,
        timeline_ruler,
        timeline_tracks,
        timeline_hscroll,
        stereo_meter,
    ) = if let Some(tl) = timeline {
        let meter_w = STEREO_METER_WIDTH;
        let middle_w = (tl.w - meter_w).max(160.0);
        let header_w = TRACK_HEADER_WIDTH.min((middle_w * 0.28).clamp(132.0, TRACK_HEADER_WIDTH));
        let lanes_x = tl.x + header_w;
        let lanes_w = (middle_w - header_w).max(60.0);
        let action_h = TIMELINE_ACTION_BAR_HEIGHT;
        let ruler_h = RULER_HEIGHT;
        let hscroll_h = TIMELINE_HSCROLL_HEIGHT;
        let ruler_y = tl.y + action_h;
        let tracks_y = ruler_y + ruler_h;
        let tracks_h = (tl.h - action_h - ruler_h - hscroll_h).max(24.0);
        let hscroll_y = tracks_y + tracks_h;

        (
            (action_h > 0.5).then(|| UiRect::new(tl.x, tl.y, middle_w, action_h)),
            Some(UiRect::new(tl.x, tracks_y, header_w, tracks_h + hscroll_h)),
            Some(UiRect::new(lanes_x, ruler_y, lanes_w, ruler_h)),
            Some(UiRect::new(lanes_x, tracks_y, lanes_w, tracks_h)),
            Some(UiRect::new(lanes_x, hscroll_y, lanes_w, hscroll_h)),
            Some(UiRect::new(tl.x + tl.w - meter_w, tl.y, meter_w, tl.h)),
        )
    } else {
        (None, None, None, None, None, None)
    };

    StudioLayout {
        window,
        header,
        inspector,
        left_splitter,
        center_zone,
        preview_rail,
        preview_tool_rail,
        preview_canvas,
        preview_stage,
        transport_bar,
        right_splitter,
        ai_panel,
        timeline_splitter,
        timeline,
        timeline_action_bar,
        timeline_headers,
        timeline_ruler,
        timeline_tracks,
        timeline_hscroll,
        stereo_meter,
    }
}

/// Aspect-fit a `stage_aspect` (`w / h`) stage viewport centered inside `bounds`
/// with uniform `padding`.
pub fn fit_aspect_rect(bounds: UiRect, aspect: f32, padding: f32) -> UiRect {
    let safe_aspect = if aspect.is_finite() && aspect > 0.05 {
        aspect
    } else {
        16.0 / 9.0
    };
    let avail_w = (bounds.w - padding * 2.0).max(16.0);
    let avail_h = (bounds.h - padding * 2.0).max(16.0);
    let (w, h) = if avail_w / avail_h > safe_aspect {
        (avail_h * safe_aspect, avail_h)
    } else {
        (avail_w, avail_w / safe_aspect)
    };
    UiRect::new(
        bounds.x + (bounds.w - w) * 0.5,
        bounds.y + (bounds.h - h) * 0.5,
        w.floor().max(1.0),
        h.floor().max(1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_no_overlap_and_exact_partition(w: f32, h: f32, cfg: &LayoutConfig) {
        let l = compute_studio_layout(w, h, cfg, 16.0 / 9.0);
        assert_eq!(l.header.h, HEADER_HEIGHT);
        assert_eq!(l.header.w, w);

        let mut upper_w = l.center_zone.w;
        if let Some(insp) = l.inspector {
            assert!((insp.x).abs() < 0.5);
            assert!((insp.x + insp.w - l.center_zone.x).abs() < 0.5);
            assert!(insp.w >= MIN_INSPECTOR_WIDTH - 0.5);
            upper_w += insp.w;
            let sp = l.left_splitter.expect("left splitter");
            assert!((sp.w - SPLITTER_THICKNESS).abs() < 0.01);
        }
        if let Some(ai) = l.ai_panel {
            assert!((l.center_zone.x + l.center_zone.w - ai.x).abs() < 0.5);
            assert!((ai.x + ai.w - w).abs() < 0.5);
            assert!(ai.w >= MIN_AI_WIDTH - 0.5);
            upper_w += ai.w;
            let sp = l.right_splitter.expect("right splitter");
            assert!((sp.w - SPLITTER_THICKNESS).abs() < 0.01);
        }
        assert!((upper_w - w).abs() < 1.0, "upper width mismatch at {w}x{h}");
        assert!(l.center_zone.w >= MIN_CENTER_WIDTH_COMPACT - 1.0);

        assert!((l.header.y + l.header.h - l.center_zone.y).abs() < 0.5);
        if let Some(tl) = l.timeline {
            assert!((l.center_zone.y + l.center_zone.h - tl.y).abs() < 0.5);
            assert!((tl.y + tl.h - h).abs() < 0.5);
            assert!(tl.h >= MIN_TIMELINE_HEIGHT - 0.5);
            let sp = l.timeline_splitter.expect("timeline splitter");
            assert!((sp.h - SPLITTER_THICKNESS).abs() < 0.01);
        } else {
            assert!((l.center_zone.y + l.center_zone.h - h).abs() < 0.5);
        }

        // Preview stage stays strictly inside preview_canvas
        assert!(l.preview_stage.x >= l.preview_canvas.x - 0.5);
        assert!(l.preview_stage.y >= l.preview_canvas.y - 0.5);
        assert!(l.preview_stage.x + l.preview_stage.w <= l.preview_canvas.x + l.preview_canvas.w + 0.5);
        assert!(l.preview_stage.y + l.preview_stage.h <= l.preview_canvas.y + l.preview_canvas.h + 0.5);
    }

    #[test]
    fn default_edit_preset_hides_ai_and_partitions_cleanly() {
        let cfg = LayoutConfig::default();
        assert!(!cfg.show_ai_panel, "Edit default must hide AI panel");
        let l = compute_studio_layout(1440.0, 900.0, &cfg, 16.0 / 9.0);
        assert!(l.inspector.is_some());
        assert!(l.ai_panel.is_none());
        assert!(l.timeline.is_some());
        assert_no_overlap_and_exact_partition(1440.0, 900.0, &cfg);
    }

    #[test]
    fn all_presets_validate_across_supported_window_sizes() {
        let sizes = [
            (720.0, 480.0),
            (960.0, 600.0),
            (1280.0, 720.0),
            (1440.0, 900.0),
            (1920.0, 1080.0),
            (2560.0, 1440.0),
        ];
        for preset in WorkspacePreset::ALL {
            let cfg = preset.default_layout();
            for &(w, h) in &sizes {
                assert_no_overlap_and_exact_partition(w, h, &cfg);
            }
        }
    }

    #[test]
    fn narrow_windows_hide_ai_first_without_mutating_preferences() {
        let cfg = WorkspacePreset::Ai.default_layout();
        assert!(cfg.show_inspector && cfg.show_ai_panel);

        // At 1440px both side docks fit.
        let wide = compute_studio_layout(1440.0, 900.0, &cfg, 16.0 / 9.0);
        assert!(wide.inspector.is_some());
        assert!(wide.ai_panel.is_some());

        // At 720px (too narrow for both docks), AI hides first while Inspector remains.
        let narrow = compute_studio_layout(720.0, 480.0, &cfg, 16.0 / 9.0);
        assert!(narrow.inspector.is_some());
        assert!(narrow.ai_panel.is_none());
        assert!(narrow.timeline.is_some());

        // At 450px even the left dock hides to preserve preview.
        let tiny = compute_studio_layout(450.0, 480.0, &cfg, 16.0 / 9.0);
        assert!(tiny.inspector.is_none());
        assert!(tiny.ai_panel.is_none());

        // Growing back to 1440px automatically restores both docks from unchanged cfg.
        let restored = compute_studio_layout(1440.0, 900.0, &cfg, 16.0 / 9.0);
        assert!(restored.inspector.is_some());
        assert!(restored.ai_panel.is_some());
    }

    #[test]
    fn workspace_preferences_preview_toggle_and_reset_work() {
        let mut prefs = WorkspacePreferences::default();
        assert_eq!(prefs.active_preset, WorkspacePreset::Edit);
        assert!(!prefs.active_layout().show_ai_panel);

        // Switch to Effects and customize inspector width
        let eff = prefs.select_preset(WorkspacePreset::Effects);
        assert!(eff.inspector_width > WorkspacePreset::Edit.default_layout().inspector_width);
        let mut custom = eff;
        custom.inspector_width = 460.0;
        prefs.sync_from_layout(custom);
        assert_eq!(prefs.effects.inspector_width, 460.0);

        // Enter Preview mode and exit -> restores Effects with customized width
        let prev = prefs.toggle_preview_mode();
        assert_eq!(prefs.active_preset, WorkspacePreset::Preview);
        assert!(prev.fullscreen_preview);
        let back = prefs.toggle_preview_mode();
        assert_eq!(prefs.active_preset, WorkspacePreset::Effects);
        assert!(!back.fullscreen_preview);
        assert_eq!(back.inspector_width, 460.0);

        // Reset restores Effects defaults
        let reset = prefs.reset_active_preset();
        assert_eq!(reset, WorkspacePreset::Effects.default_layout());
    }

    #[test]
    fn settings_hook_preview_layout_controls_visible_and_padding() {
        let cfg = WorkspacePreset::Edit.default_layout();
        let shown = compute_studio_layout_with_options(
            1440.0,
            900.0,
            &cfg,
            16.0 / 9.0,
            PreviewLayoutOptions {
                controls_visible: true,
                padding_px: 16.0,
            },
        );
        let hidden = compute_studio_layout_with_options(
            1440.0,
            900.0,
            &cfg,
            16.0 / 9.0,
            PreviewLayoutOptions {
                controls_visible: false,
                padding_px: 16.0,
            },
        );
        assert!(shown.preview_rail.w > 0.0);
        assert!(shown.transport_bar.h > 0.0);
        assert_eq!(hidden.preview_rail.w, 0.0);
        assert_eq!(hidden.transport_bar.h, 0.0);
        assert!(hidden.preview_tool_rail.w >= 36.0, "right tool rail stays accessible");
        assert!(hidden.preview_stage.w > shown.preview_stage.w);

        let padded = compute_studio_layout_with_options(
            1440.0,
            900.0,
            &cfg,
            16.0 / 9.0,
            PreviewLayoutOptions {
                controls_visible: true,
                padding_px: 64.0,
            },
        );
        assert!(padded.preview_stage.w < shown.preview_stage.w);
    }
}
