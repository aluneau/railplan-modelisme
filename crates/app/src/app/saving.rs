//! The file of the layout, the draft kept aside, and what waits for an answer about unsaved work.

use std::path::PathBuf;

/// What stands between the work and its file.
#[derive(Default)]
pub struct Saving {
    /// Revision of the layout last written.
    pub rev: u64,
    pub file: Option<PathBuf>,
    pub leaving: Option<super::Leave>,
    /// File named when the program was started, while unsaved work waits for an answer.
    pub named: Option<PathBuf>,
    /// The user agreed to close: do not ask again, keep no draft.
    pub quit_ok: bool,
    /// Revision last kept aside as a draft.
    pub draft_rev: u64,
    /// A speed or a decoder was changed since the last save.
    pub trains_touched: bool,
}
