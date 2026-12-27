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
pub use layout::{compute_studio_layout, fit_aspect_rect, LayoutConfig, StudioLayout};
pub use text::{TextAlign, TextRenderer, TextStyle};
pub use widgets::{
    draw_badge, draw_icon_button, draw_pill_input_row, draw_segmented_tabs, draw_slider,
    draw_text_button, draw_text_input, ButtonTone, HitEntry, HitMap, WidgetResponse,
};
