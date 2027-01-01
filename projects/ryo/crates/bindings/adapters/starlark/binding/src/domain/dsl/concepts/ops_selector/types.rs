//! Helper enums and endpoint structs for `Selector` and `Branch` method execution.

use super::super::ir_ids::types::TickCount;
use ryo::query::select::MatchKeySide;

/// Whether `.has(...)` allows `FactExpr::Path` arguments directly alongside branches and conditions.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum HasPathExprPolicy {
    /// Allowed on `Selector::has`.
    AllowPathExpr,
    /// Disallowed on `Branch::has`.
    BranchOrCondOnly,
}

/// Graph traversal method variant (`.cycles` vs `.reachable`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GraphOpKind {
    /// `.cycles(from_ = ..., to = ...)`.
    Cycles,
    /// `.reachable(from_ = ..., to = ...)`.
    Reachable,
}

/// Parsed `(from_, to)` graph endpoints for `.cycles` and `.reachable`.
pub(crate) struct GraphEndpoints {
    /// Source node key side.
    pub(crate) from: MatchKeySide,
    /// Target node key side.
    pub(crate) to: MatchKeySide,
    /// Proportional native byte footprint of both endpoint expressions.
    pub(crate) payload_bytes: TickCount,
}
