//! Clean-room Nori-inspired pure-Rust GPU UI toolkit built on `winit`, `taffy`,
//! `cosmic-text`, and `anakot-gpu` (`UiBatchRenderer`).

pub mod icons;
pub mod input;
pub mod layout;
pub mod text;
pub mod theme;
pub mod widgets;

pub use icons::{draw_icon, Icon};
pub use input::{InputState, KeyAction, Modifiers, TextEditResult, TextEditState};
pub use layout::{
    ai_width_bounds, compute_studio_layout, fit_aspect_rect, inspector_width_bounds,
    timeline_height_bounds, LayoutConfig, StudioLayout, WorkspacePreferences, WorkspacePreset,
    AI_COLLAPSE_THRESHOLD, DUAL_SIDE_DOCK_MIN_WIDTH, INSPECTOR_COLLAPSE_THRESHOLD, MAX_AI_WIDTH,
    MAX_INSPECTOR_WIDTH, MIN_AI_WIDTH, MIN_INSPECTOR_WIDTH, MIN_PREVIEW_HEIGHT,
    MIN_TIMELINE_HEIGHT, TIMELINE_COLLAPSE_THRESHOLD,
};
pub use text::{TextAlign, TextRenderer, TextStyle};
pub use widgets::{
    draw_badge, draw_collapsible_section_header, draw_icon_button, draw_pill_input_row,
    draw_popover_frame, draw_popover_row, draw_segmented_tabs, draw_slider, draw_splitter,
    draw_text_button, draw_text_input, draw_tooltip, ButtonTone, HitEntry, HitMap,
    SectionHeaderResponse, SplitterOrientation, SplitterResponse, WidgetResponse,
};
