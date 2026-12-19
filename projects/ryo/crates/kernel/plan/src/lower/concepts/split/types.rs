//! Data types for per-rule step splitting and reachability traversal.

/// Visited status during backward reachability traversal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum VisitState {
    /// Step has not been visited yet.
    Unseen,
    /// Step has already been visited.
    Seen,
}
