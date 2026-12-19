//! Resolve join inputs before merging their register graphs.
use super::schema::ResolvedInputChain;
use super::schema::{Conjunct, PatternSelection};
use crate::prepare::concepts::prefix::schema::Chains;
use crate::prepare::concepts::prefix::schema::{ChainState, PrefixColMap, PrefixCompiler};
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::types::{BoundGraph, BoundNode};
use ryo_symbols::intern::types::Dictionary;

/// Resolve the sources of a syntax join and bind its predicates to the resulting registers.
pub trait PrefixPatternsServicePort {
    /// Compile a direct single-register selection when its projection and conditions are representable.
    fn compile_single_reg_select(
        &self,
        prev: &ChainState,
        selection: PatternSelection<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<ChainState>;
    /// Decline when either source cannot be lowered to a chain.
    fn resolve_pair_inputs(
        &self,
        graph: &BoundGraph,
        bound: &BoundNode,
        chains: Chains<'_>,
    ) -> Lowering<[ResolvedInputChain; 2]>;
    /// Apply one flattened conjunct onto `chain` using zero-allocation [`PrefixColMap`] resolution.
    fn apply_one_conjunct(
        &self,
        chain: &mut ChainState,
        conjunct: Conjunct<'_>,
        cols: PrefixColMap<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<()>;
    /// Apply all conjuncts of a single-source `Select` condition onto a multi-register [`ChainState`].
    fn compile_multi_reg_select(
        &self,
        prev: &ChainState,
        selection: PatternSelection<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<ChainState>;
}
