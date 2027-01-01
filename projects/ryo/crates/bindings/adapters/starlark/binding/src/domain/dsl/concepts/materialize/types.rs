//! Private worklist types for iterative persistent `SelectorStep` materialization.

use super::super::ir_handle::types::{SelectorStep, StarBranch};
use ryo::query::select::CountBound;

/// Attachment mode when finalizing a materialized child [`StarBranch`] onto its parent [`Selector`].
#[derive(Clone, Copy)]
pub(super) enum BranchAttachMode {
    /// `.has(branch)`.
    Has,
    /// `.no(branch)`.
    No,
    /// `.count(branch, bound)`.
    Count(CountBound),
}

/// Predecessor step classification while walking a persistent chain backwards to its seed.
#[derive(Clone, Copy)]
pub(super) enum StepLink<'a> {
    /// Chain continues to `prev`.
    Prev(&'a SelectorStep),
    /// Reached the chain root seed.
    Root,
    /// Encountered a drained/empty step slot (broken internal invariant).
    Broken,
}

/// Iterative worklist frame materializing persistent [`SelectorStep`] chains with zero `Selector::clone`.
#[derive(Clone, Copy)]
pub(super) enum MaterializeFrame<'a> {
    /// Walk one link backwards toward the chain root seed.
    EnterSelector(&'a SelectorStep),
    /// Apply one step onto the top `Selector` of `sel_stack`.
    ApplyStep(&'a SelectorStep),
    /// Pop child `Selector`, wrap into `Branch`, and attach onto parent `Selector`.
    FinishBranch(&'a StarBranch, BranchAttachMode),
}
