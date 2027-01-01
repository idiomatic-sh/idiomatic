//! Internal contract grafting a fluent `Branch` onto a `Selector` arena.

use crate::query_builder::types::BranchCount;
use crate::select::types::{Branch, Selector};

/// Graft a side branch onto a selector's active cursor node.
pub trait BranchServicePort {
    /// Attach `branch` to `selector`'s active cursor using quantifier `seal`.
    fn graft(&self, selector: Selector, branch: Branch, seal: BranchCount) -> Selector;
}
