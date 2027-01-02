//! Passive iteration frame types for iterative flat-tree and auxiliary-span validation.

use ryo_parser::tree::schema::{NodeIndex, SourceOffset};
use ryo_parser::tree::types::{NodeCount, SourceSpan};

/// Preceding direct sibling summary tracked inside an active ancestor frame during validation.
#[derive(Clone, Copy)]
pub(super) enum PreviousSibling {
    /// No direct child has been observed under this ancestor yet.
    None,
    /// Last direct child observed under this ancestor.
    Seen {
        /// Preorder index of the previous direct child.
        index: NodeIndex,
        /// Exclusive end offset of the previous direct child.
        end: SourceOffset,
    },
}

/// Active ancestor frame maintained during iterative flat-tree invariant validation.
#[derive(Clone, Copy)]
pub(super) struct ValidationFrame {
    /// Preorder index of the ancestor node.
    pub(super) index: NodeIndex,
    /// Exclusive preorder `subtree_end` index of the ancestor.
    pub(super) subtree_end: NodeIndex,
    /// Exclusive preorder `subtree_end` count widened for O(1) comparison.
    pub(super) subtree_end_count: NodeCount,
    /// Source span of the ancestor.
    pub(super) span: SourceSpan,
    /// Most recent direct child observed under this ancestor.
    pub(super) prev_child: PreviousSibling,
}

/// Preceding span start tracked during monotonic auxiliary-span verification.
#[derive(Clone, Copy)]
pub(super) enum PreviousSpanStart {
    /// No auxiliary span has been inspected yet.
    None,
    /// Start offset of the immediately preceding span.
    Seen(SourceOffset),
}
