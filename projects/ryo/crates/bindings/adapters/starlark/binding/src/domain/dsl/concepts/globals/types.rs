//! Borrowed branch starter plan type for top-level global functions.

use super::super::args::types::ReservedKwargs;
use super::super::ir_handle::types::StarBranchKey;
use super::super::ir_ids::types::ArgIndex;
use super::super::ops_nav::types::{NavAxisPlan, NavKindReq};

/// Borrowed branch starter plan produced by `GlobalsView` before Phase-2 owned allocation.
pub(crate) struct BranchStarterPlan<'a> {
    /// Borrowed navigation axis of the branch starter.
    pub(crate) axis: NavAxisPlan<'a>,
    /// Root sibling equality key plan.
    pub(crate) root_key: StarBranchKey,
    /// Positional slot for `kind`.
    pub(crate) kind_pos: ArgIndex,
    /// Whether `kind` is required.
    pub(crate) require_kind: NavKindReq,
    /// Reserved keyword set.
    pub(crate) reserved: ReservedKwargs,
}
