//! Bounded immutable-snapshot Undo/Redo stack (`HistoryStack<T>`).

use std::collections::VecDeque;

pub const DEFAULT_HISTORY_DEPTH: usize = 100;

/// Immutable snapshot history stack supporting undo, redo, and bounded depth.
#[derive(Debug, Clone)]
pub struct HistoryStack<T: Clone> {
    past: VecDeque<T>,
    present: T,
    future: Vec<T>,
    max_depth: usize,
}

impl<T: Clone> HistoryStack<T> {
    pub fn new(initial: T) -> Self {
        Self::with_max_depth(initial, DEFAULT_HISTORY_DEPTH)
    }

    pub fn with_max_depth(initial: T, max_depth: usize) -> Self {
        Self {
            past: VecDeque::new(),
            present: initial,
            future: Vec::new(),
            max_depth: max_depth.max(1),
        }
    }

    pub fn current(&self) -> &T {
        &self.present
    }

    /// Push a new snapshot, clearing the redo stack and trimming oldest entries
    /// beyond `max_depth`.
    pub fn push(&mut self, next: T) {
        let prev = std::mem::replace(&mut self.present, next);
        self.past.push_back(prev);
        while self.past.len() > self.max_depth {
            self.past.pop_front();
        }
        self.future.clear();
    }

    /// Replace the current state in place without altering undo/redo stacks
    /// (useful for non-destructive live preview ticks).
    pub fn replace_current(&mut self, next: T) {
        self.present = next;
    }

    pub fn undo(&mut self) -> Option<&T> {
        let prev = self.past.pop_back()?;
        let cur = std::mem::replace(&mut self.present, prev);
        self.future.push(cur);
        Some(&self.present)
    }

    pub fn redo(&mut self) -> Option<&T> {
        let next = self.future.pop()?;
        let cur = std::mem::replace(&mut self.present, next);
        self.past.push_back(cur);
        Some(&self.present)
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.past.len()
    }

    pub fn redo_len(&self) -> usize {
        self.future.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_and_depth_limit_work() {
        let mut h = HistoryStack::with_max_depth(0_i32, 2);
        assert!(!h.can_undo());
        h.push(1);
        h.push(2);
        h.push(3);
        assert_eq!(*h.current(), 3);
        assert_eq!(h.undo_len(), 2);

        assert_eq!(h.undo(), Some(&2));
        assert_eq!(h.undo(), Some(&1));
        assert_eq!(h.undo(), None);
        assert_eq!(h.redo(), Some(&2));

        // New push truncates redo history.
        h.push(99);
        assert!(!h.can_redo());
        assert_eq!(*h.current(), 99);
    }
}
