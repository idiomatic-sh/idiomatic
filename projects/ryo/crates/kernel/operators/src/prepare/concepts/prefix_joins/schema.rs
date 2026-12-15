//! Inputs to two-source syntax planning.
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::operator_catalog::types::SelectArguments;
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::prepare::types::{BoundGraph, BoundNode};
use crate::steps::types::RelationInput;
use ryo_table::table::schema::{ColumnNumber, Shape};

/// Source and projection metadata shared by pair compilation and structural joins.
pub(crate) struct PairSelectCtx<'a> {
    /// Owning prepared graph for resolving `Base(Tree)` inputs.
    pub graph: &'a BoundGraph,
    /// Bound 2-source `Select` node.
    pub bound: &'a BoundNode,
    /// Compiled selection recipe.
    pub selection: &'a Selection,
    /// Select operator arguments.
    pub args: &'a SelectArguments,
    /// Previously compiled chains indexed by `plan_index`.
    pub chains: &'a [Option<ChainState>],
    /// Direct `Elements` chain constructor.
    pub tree_source_fn: fn(RelationInput, &[ColumnNumber], &Shape) -> Option<ChainState>,
}

use ryo_tree::tree_read::types::Presence;
/// Bundled resolved inputs for an inner (non-probed) 2-source `Select` join.
pub(crate) struct InnerJoinInputs<'a> {
    /// Left source chain.
    pub left: &'a ChainState,
    /// Right source chain.
    pub right: &'a ChainState,
    /// Whether `left` is a direct tree source.
    pub left_direct: Presence,
    /// Whether `right` is a direct tree source.
    pub right_direct: Presence,
    /// Merged `Elements` relation.
    pub elements_rel: Option<RelationInput>,
    /// Merged `Edges` relation.
    pub edges_rel: Option<RelationInput>,
    /// Bound `Select` recipe.
    pub selection: &'a Selection,
}
