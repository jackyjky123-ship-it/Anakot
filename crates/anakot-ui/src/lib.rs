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
    ai_width_bounds, compute_studio_layout, compute_studio_layout_with_options, fit_aspect_rect,
    inspector_width_bounds, timeline_height_bounds, LayoutConfig, PreviewLayoutOptions,
    StudioLayout, WorkspacePreferences, WorkspacePreset, AI_COLLAPSE_THRESHOLD,
    DUAL_SIDE_DOCK_MIN_WIDTH, INSPECTOR_COLLAPSE_THRESHOLD, MAX_AI_WIDTH, MAX_INSPECTOR_WIDTH,
    MIN_AI_WIDTH, MIN_INSPECTOR_WIDTH, MIN_PREVIEW_HEIGHT, MIN_TIMELINE_HEIGHT,
    TIMELINE_COLLAPSE_THRESHOLD,
};
pub use text::{TextAlign, TextRenderer, TextStyle};
pub use theme::{
    active_theme, active_theme_spec, contrast_ratio, contrast_text_on, reset_active_theme,
    set_active_theme, ThemeColorPreset, ThemePalette, ThemeSpec, THEME_COLOR_PRESETS,
};
pub use widgets::{
    compute_scrollbar_metrics, draw_badge, draw_choice_popover, draw_choice_row,
    draw_collapsible_section_header, draw_color_field, draw_icon_button, draw_modal_frame,
    draw_numeric_spinner, draw_path_row, draw_pill_input_row, draw_popover_frame, draw_popover_row,
    draw_scrollbar, draw_segmented_tabs, draw_settings_section_header, draw_slider, draw_splitter,
    draw_status_row, draw_text_button, draw_text_input, draw_text_input_ex, draw_toggle_switch,
    draw_tooltip, ButtonTone, ChoiceRowResponse, ColorFieldResponse, HitEntry, HitMap,
    ModalFrameResponse, NumericSpinnerResponse, PathRowResponse, ScrollbarMetrics,
    ScrollbarResponse, SectionHeaderResponse, SplitterOrientation, SplitterResponse,
    StatusRowResponse, StatusTone, WidgetResponse,
};
