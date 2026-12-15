//! Resolve join inputs before merging their register graphs.
use super::schema::ResolvedInputChain;
use crate::compare::types::Scalar;
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::prepare::concepts::prefix::schema::{ChainState, PrefixColMap, PrefixCompiler};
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

/// Lower a syntax selection using the literal index bound to the planner.
pub(crate) trait PatternBinding {
    /// Apply one flattened conjunct onto `chain` using zero-allocation [`PrefixColMap`] resolution.
    fn apply_one_conjunct(
        &self,
        chain: &mut ChainState,
        conjunct: &Scalar,
        cols: PrefixColMap<'_>,
        symbols: &ryo_symbols::intern::types::Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<()>;
    /// Apply all conjuncts of a single-source `Select` condition onto a multi-register [`ChainState`].
    fn compile_multi_reg_select(
        &self,
        prev: &ChainState,
        selection: &Selection,
        symbols: &ryo_symbols::intern::types::Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<ChainState>;
}
