//! Compile syntax prefixes from a prepared graph.
use super::schema::{ChainState, PrefixCompiler, StepResult};
use super::types::SyntaxPrefixProgram;
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::prepare::concepts::prefix_joins::schema::PairSelectCtx;
use crate::prepare::types::{BoundGraph, BoundNode};

use ryo_table::table::types::CellWord;

/// Compile prefix plans using the planner's observation policy.
pub(crate) trait PrefixServicePort {
    /// Build the program for the current grammar and bound nodes.
    fn compile_program(
        &self,
        graph: &BoundGraph,
        kind_words: &[CellWord],
        symbols: &ryo_symbols::intern::types::Dictionary,
    ) -> SyntaxPrefixProgram;
    /// Resolve the input chain for a single-source `Select` step and compile it.
    fn compile_select_bound(
        &self,
        bound: &BoundNode,
        selection: &Selection,
        chains: &[Option<ChainState>],
        symbols: &ryo_symbols::intern::types::Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<ChainState>;
    /// Compile a single-source `Select` on an existing [`ChainState`].
    fn compile_select_chain(
        &self,
        prev: &ChainState,
        selection: &Selection,
        symbols: &ryo_symbols::intern::types::Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<ChainState>;
    /// Compile a `Select` bound node (single-source, union-backed, or two-source pair).
    fn compile_select_step(
        &self,
        context: &PairSelectCtx<'_>,
        unions: &[Option<Vec<ChainState>>],
        symbols: &ryo_symbols::intern::types::Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<StepResult>;
    /// Attempt to advance a prefix [`ChainState`] or fused `Union` across `bound`.
    fn compile_bound_step(
        &self,
        graph: &BoundGraph,
        bound: &BoundNode,
        chains: &[Option<ChainState>],
        unions: &[Option<Vec<ChainState>>],
        symbols: &ryo_symbols::intern::types::Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<StepResult>;
    /// Compile all eligible per-file single-node, multi-hop, and union syntax prefix DAGs in `graph`.
    fn build_program(
        &self,
        graph: &BoundGraph,
        kind_words: &[CellWord],
        symbols: &ryo_symbols::intern::types::Dictionary,
    ) -> SyntaxPrefixProgram;
}
