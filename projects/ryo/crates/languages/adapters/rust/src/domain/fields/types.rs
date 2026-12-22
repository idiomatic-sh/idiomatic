//! Data for assigning grammar roles across a written file.
use crate::domain::labels::types::{Closing, Following, Precedence};
use ryo_language::FileColumns;
use ryo_language::Position;

/// Borrowed input to the grammar rules for one element. No worker state is copied.
pub(crate) struct WrittenFieldTree<'a> {
    /// Completed file tree structure.
    pub(crate) tree: &'a FileColumns,
    /// Position of the element being classified.
    pub(crate) at: Position,
    /// Relative position when the parent has a grammar separator.
    pub(crate) separator: Option<Following>,
}

/// Context required to assign a role independently of parser storage.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SiblingContext {
    /// Position among non-attribute grammar nodes.
    pub(crate) prior: Precedence,
    /// Position among token trees in a macro definition.
    pub(crate) trees: Precedence,
    /// Position relative to the last grammar child.
    pub(crate) closing: Closing,
    /// Position relative to an operator or branch keyword.
    pub(crate) separator: Option<Following>,
}
