//! State scoped to currently open grammar nodes.
use crate::pack_compile::schema::{BoundCandidate, ContinuationId};
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxNode;
use ryo_table::table::types::Count;

/// A reduction scoped to one edge of a continuation.
#[derive(Default)]
pub(super) struct Witnesses {
    /// Matched elements, including witnesses without projected slots.
    pub(super) count: usize,
    /// Candidate slots carried through this edge.
    pub(super) slots: Vec<BoundCandidate>,
    /// Earliest matched preorder id.
    pub(super) first: Option<u32>,
    /// Latest matched preorder id.
    pub(super) last: Option<u32>,
}

/// Active continuation and its local counters.
pub(super) struct LiveMatch {
    /// Compiled program counter.
    pub(super) state: ContinuationId,
    /// One reduction per nested pattern.
    pub(super) edges: Vec<Witnesses>,
}

/// Stack frame for an open production.
pub(super) struct AnchorFrame {
    /// Source position, field and grammar decisions.
    pub(super) node: SyntaxNode,
    /// Line at entry.
    pub(super) line: Count,
    /// Viable continuations.
    pub(super) live: Vec<LiveMatch>,
    /// Only preceding siblings requested by an after edge.
    pub(super) previous: Vec<(ContinuationId, usize)>,
}
