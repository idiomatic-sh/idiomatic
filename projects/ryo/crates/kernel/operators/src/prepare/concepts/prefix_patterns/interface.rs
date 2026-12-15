//! Resolve join inputs before merging their register graphs.
use super::schema::ResolvedInputChain;
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::prepare::types::{BoundGraph, BoundNode};
use crate::steps::types::RelationInput;
use ryo_table::table::schema::{ColumnNumber, Shape};

/// Resolve both sides of a syntax join with their direct-source flags.
pub(crate) trait PatternSources {
    /// Decline when either source cannot be lowered to a chain.
    fn resolve_pair_inputs(
        &self,
        graph: &BoundGraph,
        bound: &BoundNode,
        chains: &[Option<ChainState>],
        tree_source_fn: fn(RelationInput, &[ColumnNumber], &Shape) -> Option<ChainState>,
    ) -> Option<[ResolvedInputChain; 2]>;
}
