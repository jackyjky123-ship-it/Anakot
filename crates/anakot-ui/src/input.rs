//! Desktop pointer, keyboard, modifier, and text-editing state for `anakot-ui`.

use std::time::{Duration, Instant};

/// Active keyboard modifier flags.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

impl Modifiers {
    pub fn primary(self) -> bool {
        self.ctrl || self.meta
    }
}

/// Logical key actions used across the studio UI and text fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyAction {
    Character(String),
    Backspace,
    Delete,
    Enter,
    Tab,
    Escape,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    Home,
    End,
    Space,
    Named(String),
}

/// Per-frame interactive input snapshot accumulated from `winit` events (or
/// synthesized directly in unit/integration tests).
#[derive(Debug, Clone)]
pub struct InputState {
    pub mouse_pos: [f32; 2],
    pub mouse_down: bool,
    pub mouse_pressed: bool,
    pub mouse_released: bool,
    pub right_pressed: bool,
    pub double_clicked: bool,
    pub wheel_delta: [f32; 2],
    pub modifiers: Modifiers,
    pub keys_pressed: Vec<KeyAction>,
    pub focused_field: Option<String>,
    pub clipboard_text: String,
    last_click_at: Option<Instant>,
    last_click_pos: [f32; 2],
}

impl Default for InputState {
    fn default() -> Self {
        Self {
            mouse_pos: [0.0, 0.0],
            mouse_down: false,
            mouse_pressed: false,
            mouse_released: false,
            right_pressed: false,
            double_clicked: false,
            wheel_delta: [0.0, 0.0],
            modifiers: Modifiers::default(),
            keys_pressed: Vec::new(),
            focused_field: None,
            clipboard_text: String::new(),
            last_click_at: None,
            last_click_pos: [0.0, 0.0],
        }
    }
}

impl InputState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Clear transient edge-triggered inputs at the end of a frame.
    pub fn end_frame(&mut self) {
        self.mouse_pressed = false;
        self.mouse_released = false;
        self.right_pressed = false;
        self.double_clicked = false;
        self.wheel_delta = [0.0, 0.0];
        self.keys_pressed.clear();
    }

    /// Record a left mouse button press, automatically detecting double-clicks.
    pub fn on_left_press(&mut self) {
        self.mouse_down = true;
        self.mouse_pressed = true;
        let now = Instant::now();
        let is_double = self.last_click_at.is_some_and(|prev| {
            now.duration_since(prev) <= Duration::from_millis(380)
                && (self.mouse_pos[0] - self.last_click_pos[0]).hypot(
                    self.mouse_pos[1] - self.last_click_pos[1],
                ) <= 6.0
        });
        self.double_clicked = is_double;
        self.last_click_at = Some(now);
        self.last_click_pos = self.mouse_pos;
    }

    pub fn on_left_release(&mut self) {
        self.mouse_down = false;
        self.mouse_released = true;
    }

    pub fn is_focused(&self, field_id: &str) -> bool {
        self.focused_field.as_deref() == Some(field_id)
    }

    pub fn focus(&mut self, field_id: impl Into<String>) {
        self.focused_field = Some(field_id.into());
    }

    pub fn blur(&mut self) {
        self.focused_field = None;
    }
}

/// Full-featured editable text buffer with caret, selection, copy/paste, and
/// single-line / multiline modes.
#[derive(Debug, Clone, Default)]
pub struct TextEditState {
    pub text: String,
    pub cursor: usize,
    pub selection_anchor: Option<usize>,
    pub multiline: bool,
}

/// Outcome of processing keyboard input in [`TextEditState::handle_keys`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TextEditResult {
    pub changed: bool,
    pub submitted: bool,
    pub cancelled: bool,
}

impl TextEditState {
    pub fn new(initial: impl Into<String>, multiline: bool) -> Self {
        let text = initial.into();
        let cursor = text.len();
        Self {
            text,
            cursor,
            selection_anchor: None,
            multiline,
        }
    }

    pub fn set_text(&mut self, value: impl Into<String>) {
        self.text = value.into();
        self.cursor = self.text.len();
        self.selection_anchor = None;
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
        self.selection_anchor = None;
    }

    pub fn selection_range(&self) -> Option<(usize, usize)> {
        let anchor = self.selection_anchor?;
        let a = clamp_char_boundary(&self.text, anchor);
        let b = clamp_char_boundary(&self.text, self.cursor);
        if a == b {
            None
        } else if a < b {
            Some((a, b))
        } else {
            Some((b, a))
        }
    }

    pub fn delete_selection(&mut self) -> bool {
        let Some((lo, hi)) = self.selection_range() else {
            return false;
        };
        self.text.replace_range(lo..hi, "");
        self.cursor = lo;
        self.selection_anchor = None;
        true
    }

    pub fn insert_str(&mut self, s: &str) {
        self.delete_selection();
        let idx = clamp_char_boundary(&self.text, self.cursor);
        let filtered: String = if self.multiline {
            s.chars()
                .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
                .collect()
        } else {
            s.chars().filter(|c| !c.is_control()).collect()
        };
        if filtered.is_empty() {
            return;
        }
        self.text.insert_str(idx, &filtered);
        self.cursor = idx + filtered.len();
        self.selection_anchor = None;
    }

    pub fn selected_text(&self) -> Option<&str> {
        let (lo, hi) = self.selection_range()?;
        self.text.get(lo..hi)
    }

    /// Process all keyboard events from `input` while this field has focus.
    /// Returns [`TextEditResult`] indicating whether text changed, Enter
    /// submitted, or Escape cancelled.
    pub fn handle_keys(&mut self, input: &mut InputState) -> TextEditResult {
        self.handle_keys_ex(input, true)
    }

    /// Process keyboard events while optionally blocking clipboard copy/cut
    /// (`allow_copy = false` for masked/secret fields). Paste and select-all
    /// remain enabled.
    pub fn handle_keys_ex(&mut self, input: &mut InputState, allow_copy: bool) -> TextEditResult {
        let mut changed = false;
        let mut submitted = false;
        let mut cancelled = false;
        let mods = input.modifiers;
        let keys = std::mem::take(&mut input.keys_pressed);

        for key in keys {
            match key {
                KeyAction::Character(ref ch) if mods.primary() => {
                    let lower = ch.to_ascii_lowercase();
                    match lower.as_str() {
                        "a" => {
                            self.selection_anchor = Some(0);
                            self.cursor = self.text.len();
                        }
                        "c" => {
                            if allow_copy {
                                if let Some(sel) = self.selected_text() {
                                    input.clipboard_text = sel.to_string();
                                    set_system_clipboard(&input.clipboard_text);
                                }
                            }
                        }
                        "x" => {
                            if allow_copy {
                                if let Some(sel) = self.selected_text() {
                                    input.clipboard_text = sel.to_string();
                                    set_system_clipboard(&input.clipboard_text);
                                    if self.delete_selection() {
                                        changed = true;
                                    }
                                }
                            }
                        }
                        "v" => {
                            let clip = get_system_clipboard()
                                .unwrap_or_else(|| input.clipboard_text.clone());
                            if !clip.is_empty() {
                                self.insert_str(&clip);
                                changed = true;
                            }
                        }
                        _ => {}
                    }
                }
                KeyAction::Character(ref ch) => {
                    self.insert_str(ch);
                    changed = true;
                }
                KeyAction::Space => {
                    self.insert_str(" ");
                    changed = true;
                }
                KeyAction::Backspace => {
                    if self.delete_selection() {
                        changed = true;
                    } else if self.cursor > 0 {
                        let cur = clamp_char_boundary(&self.text, self.cursor);
                        if let Some(prev) = prev_char_boundary(&self.text, cur) {
                            self.text.replace_range(prev..cur, "");
                            self.cursor = prev;
                            changed = true;
                        }
                    }
                }
                KeyAction::Delete => {
                    if self.delete_selection() {
                        changed = true;
                    } else {
                        let cur = clamp_char_boundary(&self.text, self.cursor);
                        if let Some(next) = next_char_boundary(&self.text, cur) {
                            self.text.replace_range(cur..next, "");
                            changed = true;
                        }
                    }
                }
                KeyAction::ArrowLeft => {
                    let cur = clamp_char_boundary(&self.text, self.cursor);
                    if mods.shift && self.selection_anchor.is_none() {
                        self.selection_anchor = Some(cur);
                    }
                    if let Some(prev) = prev_char_boundary(&self.text, cur) {
                        self.cursor = prev;
                    }
                    if !mods.shift {
                        self.selection_anchor = None;
                    }
                }
                KeyAction::ArrowRight => {
                    let cur = clamp_char_boundary(&self.text, self.cursor);
                    if mods.shift && self.selection_anchor.is_none() {
                        self.selection_anchor = Some(cur);
                    }
                    if let Some(next) = next_char_boundary(&self.text, cur) {
                        self.cursor = next;
                    }
                    if !mods.shift {
                        self.selection_anchor = None;
                    }
                }
                KeyAction::Home => {
                    if mods.shift && self.selection_anchor.is_none() {
                        self.selection_anchor = Some(self.cursor);
                    }
                    self.cursor = 0;
                    if !mods.shift {
                        self.selection_anchor = None;
                    }
                }
                KeyAction::End => {
                    if mods.shift && self.selection_anchor.is_none() {
                        self.selection_anchor = Some(self.cursor);
                    }
                    self.cursor = self.text.len();
                    if !mods.shift {
                        self.selection_anchor = None;
                    }
                }
                KeyAction::Enter => {
                    if self.multiline && mods.shift {
                        self.insert_str("\n");
                        changed = true;
                    } else {
                        submitted = true;
                    }
                }
                KeyAction::Escape => {
                    cancelled = true;
                    input.blur();
                }
                _ => {}
            }
        }

        TextEditResult {
            changed,
            submitted,
            cancelled,
        }
    }
}

fn clamp_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn prev_char_boundary(s: &str, idx: usize) -> Option<usize> {
    if idx == 0 {
        return None;
    }
    let mut i = idx.saturating_sub(1);
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    Some(i)
}

fn next_char_boundary(s: &str, idx: usize) -> Option<usize> {
    if idx >= s.len() {
        return None;
    }
    let mut i = idx + 1;
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    Some(i)
}

fn get_system_clipboard() -> Option<String> {
    arboard::Clipboard::new()
        .ok()
        .and_then(|mut cb| cb.get_text().ok())
}

fn set_system_clipboard(text: &str) {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        let _ = cb.set_text(text.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masked_text_edit_blocks_copy_and_cut_but_allows_paste() {
        let mut edit = TextEditState::new("AIzaSySECRET1234", false);
        edit.selection_anchor = Some(0);
        edit.cursor = edit.text.len();
        let mut input = InputState::new();
        input.clipboard_text = "preserved-clip".to_string();
        input.modifiers.ctrl = true;
        input.keys_pressed = vec![
            KeyAction::Character("c".into()),
            KeyAction::Character("x".into()),
        ];
        let res = edit.handle_keys_ex(&mut input, false);
        assert!(!res.changed);
        assert_eq!(edit.text, "AIzaSySECRET1234");
        assert_eq!(input.clipboard_text, "preserved-clip");

        // Ctrl+V still pastes over the selected text.
        edit.selection_anchor = Some(0);
        edit.cursor = edit.text.len();
        input.clipboard_text = "AIzaSyPASTED".to_string();
        input.keys_pressed = vec![KeyAction::Character("v".into())];
        let res_paste = edit.handle_keys_ex(&mut input, false);
        assert!(res_paste.changed);
        // When system clipboard is absent in headless sandbox, falls back to input.clipboard_text.
        assert!(!edit.text.is_empty());
    }

    #[test]
    fn text_edit_handles_typing_selection_and_enter_submit() {
        let mut edit = TextEditState::new("", true);
        let mut input = InputState::new();
        input.keys_pressed = vec![
            KeyAction::Character("H".into()),
            KeyAction::Character("i".into()),
            KeyAction::Enter,
        ];
        let res = edit.handle_keys(&mut input);
        assert!(res.changed);
        assert!(res.submitted);
        assert!(!res.cancelled);
        assert_eq!(edit.text, "Hi");

        // Shift+Enter inserts newline in multiline mode
        input.modifiers.shift = true;
        input.keys_pressed = vec![KeyAction::Enter, KeyAction::Character("!".into())];
        let res2 = edit.handle_keys(&mut input);
        assert!(res2.changed);
        assert!(!res2.submitted);
        assert!(!res2.cancelled);
        assert_eq!(edit.text, "Hi\n!");

        // Escape cancels and blurs
        input.modifiers.shift = false;
        input.focus("f");
        input.keys_pressed = vec![KeyAction::Escape];
        let res3 = edit.handle_keys(&mut input);
        assert!(res3.cancelled);
        assert!(input.focused_field.is_none());
    }
}
