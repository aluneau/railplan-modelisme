//! Undo/redo of the last 500 changes, by snapshots. Layouts are small (definitions are shared
//! through `Arc`), so cloning the whole document is cheap and never wrong.

use crate::Layout;

/// Changes that can be undone: enough for days of work, and memory that stays bounded.
const MOST: usize = 500;

#[derive(Debug, Clone)]
struct Step {
    layout: Layout,
    /// Between this layout and the next one the whole document was replaced: it holds its trains too.
    whole: bool,
}

#[derive(Debug, Default, Clone)]
pub struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
}

impl History {
    /// Record the state *before* a change.
    pub fn record(&mut self, before: &Layout) {
        if self.undo.last().is_none_or(|s| s.layout != *before) {
            self.push(before.clone(), false);
        }
        self.redo.clear();
    }

    /// Record the state before the whole document is replaced, `before` with its trains as they stand.
    pub fn record_whole(&mut self, before: Layout) {
        self.push(before, true);
        self.redo.clear();
    }

    fn push(&mut self, layout: Layout, whole: bool) {
        self.undo.push(Step { layout, whole });
        if self.undo.len() > MOST {
            self.undo.remove(0);
        }
    }

    /// The next undo brings back another document: give it the current one with its trains, and start
    /// anew from those of the one that comes back.
    pub fn undo_is_whole(&self) -> bool {
        self.undo.last().is_some_and(|s| s.whole)
    }

    /// The same for redo.
    pub fn redo_is_whole(&self) -> bool {
        self.redo.last().is_some_and(|s| s.whole)
    }

    pub fn undo(&mut self, current: &mut Layout) -> bool {
        match self.undo.pop() {
            Some(Step { layout, whole }) => {
                self.redo.push(Step { layout: std::mem::replace(current, layout), whole });
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self, current: &mut Layout) -> bool {
        match self.redo.pop() {
            Some(Step { layout, whole }) => {
                self.undo.push(Step { layout: std::mem::replace(current, layout), whole });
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
