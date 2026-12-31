//! State of the building mode.

use geom::Vec2;
use model::{EndRef, PartId};

/// Laying track: where it goes on, and what the mouse holds.
#[derive(Default)]
pub struct BuildUi {
    /// Free end where the next piece goes.
    pub active_end: Option<EndRef>,
    pub last_attach: Option<super::LastAttach>,
    pub drag: Option<super::Drag>,
    /// Piece, and place, the context menu was opened on.
    pub menu_part: Option<PartId>,
    pub menu_at: Option<Vec2>,
}
