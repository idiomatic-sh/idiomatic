//! Data types for per-rule step splitting and reachability traversal.

use crate::expansion::types::Steps;
use crate::lower::types::RuleEmit;

/// Per-rule extracted [`Steps`] paired with its remapped [`RuleEmit`].
#[derive(Debug)]
pub struct SplitRuleSteps {
    /// Steps reachable from the rule's emit, densely renumbered from 0.
    pub steps: Steps,
    /// Emit pointing at the renumbered step.
    pub emit: RuleEmit,
}

/// Visited status during backward reachability traversal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum VisitState {
    /// Step has not been visited yet.
    Unseen,
    /// Step has already been visited.
    Seen,
}
