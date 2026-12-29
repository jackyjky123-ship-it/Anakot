//! Taffy-powered 5-zone Anakot studio layout engine with collapsible panes,
//! split-pane resizers, and aspect-fitted preview stage calculation.

use crate::theme::{
    HEADER_HEIGHT, PREVIEW_RAIL_WIDTH, PREVIEW_TOOL_RAIL_WIDTH, RULER_HEIGHT, SPLITTER_THICKNESS,
    STEREO_METER_WIDTH, TIMELINE_ACTION_BAR_HEIGHT, TIMELINE_HSCROLL_HEIGHT, TRACK_HEADER_WIDTH,
    TRANSPORT_HEIGHT,
};
use anakot_gpu::UiRect;
use taffy::prelude::*;

/// User-adjustable pane sizes and visibility toggles.
#[derive(Debug, Clone, Copy, PartialEq)]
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
        Self {
            show_inspector: true,
            show_timeline: true,
            show_ai_panel: true,
            fullscreen_preview: false,
            inspector_width: 316.0,
            ai_panel_width: 344.0,
            timeline_height: 278.0,
        }
    }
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
pub fn compute_studio_layout(
    width: f32,
    height: f32,
    cfg: &LayoutConfig,
    stage_aspect: f32,
) -> StudioLayout {
    let w = width.max(320.0);
    let h = height.max(240.0);
    let window = UiRect::new(0.0, 0.0, w, h);

    // Clamp pane sizes cleanly on narrow/small windows so nothing ever clips or overlaps.
    let show_inspector = cfg.show_inspector && !cfg.fullscreen_preview && w >= 640.0;
    let show_ai = cfg.show_ai_panel && !cfg.fullscreen_preview && w >= 720.0;
    let show_timeline = cfg.show_timeline && !cfg.fullscreen_preview && h >= 420.0;

    let min_center_w = 280.0_f32;
    let max_side_budget = (w - min_center_w).max(0.0);
    let mut insp_w = if show_inspector {
        cfg.inspector_width.clamp(210.0, 420.0)
    } else {
        0.0
    };
    let mut ai_w = if show_ai {
        cfg.ai_panel_width.clamp(260.0, 480.0)
    } else {
        0.0
    };
    if insp_w + ai_w > max_side_budget && (insp_w + ai_w) > 0.0 {
        let ratio = max_side_budget / (insp_w + ai_w);
        insp_w = (insp_w * ratio).floor();
        ai_w = (ai_w * ratio).floor();
    }

    let timeline_h = if show_timeline {
        cfg.timeline_height
            .clamp(160.0, (h - HEADER_HEIGHT - 190.0).max(160.0))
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

    let timeline_node = show_timeline.then(|| {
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
        UiRect::new(ox + l.location.x, oy + l.location.y, l.size.width, l.size.height)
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
    // (the relocated 7-tool strip) + bottom transport bar.
    let rail_w = if cfg.fullscreen_preview {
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
    let transport_h = TRANSPORT_HEIGHT.min(center_zone.h * 0.3);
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
    let preview_stage = fit_aspect_rect(preview_canvas, stage_aspect, 18.0);

    // Bottom timeline sub-layout: action bar + (track headers | ruler+lanes+hscroll) | stereo dB meter.
    // The tool strip now lives at the right edge of the preview center zone, so the
    // timeline reclaims the full left edge for track headers.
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
        let header_w = TRACK_HEADER_WIDTH.min((middle_w * 0.28).clamp(160.0, TRACK_HEADER_WIDTH));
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
            Some(UiRect::new(tl.x, tl.y, middle_w, action_h)),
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

    #[test]
    fn five_zone_layout_partitions_1080p_without_overlap() {
        let cfg = LayoutConfig::default();
        let l = compute_studio_layout(1440.0, 900.0, &cfg, 16.0 / 9.0);

        assert_eq!(l.header.h, HEADER_HEIGHT);
        let insp = l.inspector.unwrap();
        let ai = l.ai_panel.unwrap();
        let tl = l.timeline.unwrap();

        // Horizontal contiguity in upper band
        assert!((insp.x + insp.w - l.center_zone.x).abs() < 0.5);
        assert!((l.center_zone.x + l.center_zone.w - ai.x).abs() < 0.5);
        assert!((ai.x + ai.w - 1440.0).abs() < 0.5);

        // Vertical contiguity
        assert!((l.header.y + l.header.h - l.center_zone.y).abs() < 0.5);
        assert!((l.center_zone.y + l.center_zone.h - tl.y).abs() < 0.5);
        assert!((tl.y + tl.h - 900.0).abs() < 0.5);

        // Aspect-fitted preview stage stays strictly inside preview_canvas
        assert!(l.preview_stage.x >= l.preview_canvas.x);
        assert!(l.preview_stage.y >= l.preview_canvas.y);
        assert!(l.preview_stage.x + l.preview_stage.w <= l.preview_canvas.x + l.preview_canvas.w + 0.5);
        assert!(l.preview_stage.y + l.preview_stage.h <= l.preview_canvas.y + l.preview_canvas.h + 0.5);
        let actual_aspect = l.preview_stage.w / l.preview_stage.h;
        assert!((actual_aspect - 16.0 / 9.0).abs() < 0.03);
    }

    #[test]
    fn collapsible_panes_and_small_screens_degrade_gracefully() {
        let cfg = LayoutConfig {
            show_inspector: false,
            show_ai_panel: false,
            ..Default::default()
        };
        let wide = compute_studio_layout(1280.0, 720.0, &cfg, 16.0 / 9.0);
        assert!(wide.inspector.is_none());
        assert!(wide.ai_panel.is_none());
        assert!((wide.center_zone.w - 1280.0).abs() < 0.5);

        // Narrow screen auto-hides side panels rather than producing negative widths
        let small = compute_studio_layout(580.0, 500.0, &LayoutConfig::default(), 16.0 / 9.0);
        assert!(small.inspector.is_none());
        assert!(small.ai_panel.is_none());
        assert!(small.center_zone.w >= 500.0);
    }
}
