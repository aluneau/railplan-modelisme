//! Undo/redo of the last 500 changes, by snapshots. Layouts are small (definitions are shared
//! through `Arc`), so cloning the whole document is cheap and never wrong.

use crate::Layout;

/// Changes that can be undone: enough for days of work, and memory that stays bounded.
const MOST: usize = 500;

#[derive(Debug, Default, Clone)]
pub struct History {
    undo: Vec<Layout>,
    redo: Vec<Layout>,
}

impl History {
    /// Record the state *before* a change.
    pub fn record(&mut self, before: &Layout) {
        if self.undo.last() != Some(before) {
            self.undo.push(before.clone());
            if self.undo.len() > MOST {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
    }

    pub fn undo(&mut self, current: &mut Layout) -> bool {
        match self.undo.pop() {
            Some(prev) => {
                self.redo.push(std::mem::replace(current, prev));
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self, current: &mut Layout) -> bool {
        match self.redo.pop() {
            Some(next) => {
                self.undo.push(std::mem::replace(current, next));
                true
            }
            None => false,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}
