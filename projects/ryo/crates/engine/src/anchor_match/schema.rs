//! State scoped to currently open grammar nodes.
use crate::pack_compile::schema::{Capture, ContinuationId};
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxNode;
use ryo_plan::pattern_plan::types::Wrapper;
use ryo_table::table::types::Count;

/// A reduction scoped to one edge of a continuation.
#[derive(Default)]
pub(super) struct Witnesses {
    /// Matched elements, including witnesses without projected slots.
    pub(super) count: usize,
    /// Candidate slots carried through this edge.
    pub(super) slots: Vec<Capture>,
    /// The nearest enclosing production has closed.
    pub(super) closed: bool,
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
    /// Inherited subscriptions through matching wrappers and descendant axes.
    pub(super) inherited: Vec<Subscription>,
    /// Viable continuations.
    pub(super) live: Vec<LiveMatch>,
    /// Only preceding siblings requested by an after edge.
    pub(super) previous: Vec<MatchedSibling>,
    /// Descendant terminals awaiting this closing event.
    pub(super) pending: Vec<WaitingMatch>,
}

/// Only siblings selected by an explicit backward edge.
pub(super) struct MatchedSibling {
    /// Matching continuation.
    pub(super) state: ContinuationId,
    /// Source position.
    pub(super) node: SyntaxNode,
    /// Projected ranges.
    pub(super) bindings: Vec<Capture>,
}

/// A locally successful terminal whose enclosing scope has yet to close.
pub(super) struct WaitingMatch {
    /// Original element.
    pub(super) node: SyntaxNode,
    /// Immediate parent identity for following-sibling evidence.
    pub(super) parent: u32,
    /// Deferred edge counters.
    pub(super) active: LiveMatch,
    /// Local captures.
    pub(super) bindings: Vec<Capture>,
}

/// Address of a reduction on the open stack. Live entries stay ordered until leave.
#[derive(Clone, Copy)]
pub(super) struct Subscription {
    /// Depth of the owning frame.
    pub(super) depth: usize,
    /// Owner's active state slot.
    pub(super) active: usize,
    /// Reduction slot.
    pub(super) edge: usize,
    /// Requested target.
    pub(super) state: ContinuationId,
    /// Repeated wrapper, absent for descendants.
    pub(super) wrapper: Option<Wrapper>,
}
