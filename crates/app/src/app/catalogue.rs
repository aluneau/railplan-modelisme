//! State of the catalogue panel.

use crate::library::Library;
use catalog::{PartDef, PartKind};
use std::sync::Arc;

/// The catalogues and what the panel shows of them.
pub struct CatalogPanel {
    pub lib: Library,
    pub idx: Option<usize>,
    pub query: String,
    pub search: String,
    pub kind: Option<PartKind>,
    pub hovered: Option<Arc<PartDef>>,
}

impl CatalogPanel {
    pub fn new(lib: Library, idx: Option<usize>) -> Self {
        CatalogPanel { lib, idx, query: String::new(), search: String::new(), kind: None, hovered: None }
    }
}
