//! Resolve join inputs before merging their register graphs.
use super::schema::ResolvedInputChain;
use crate::compare::types::Scalar;
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::prepare::concepts::prefix::schema::{ChainState, PrefixColMap, PrefixCompiler};
use crate::prepare::types::{BoundGraph, BoundNode};

/// Resolve the sources of a syntax join and bind its predicates to the resulting registers.
pub(crate) trait PrefixPatternsServicePort {
    /// Decline when either source cannot be lowered to a chain.
    fn resolve_pair_inputs(
        &self,
        graph: &BoundGraph,
        bound: &BoundNode,
        chains: &[Option<ChainState>],
    ) -> Option<[ResolvedInputChain; 2]>;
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
