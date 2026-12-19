//! Compile syntax prefixes from a prepared graph.
use crate::prepare::concepts::prefix::schema::Unions;
use crate::prepare::concepts::prefix::schema::{PrefixCompiler, StepResult};
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::SyntaxPrefixProgram;
use crate::prepare::concepts::prefix_joins::schema::PairSelectCtx;
use crate::prepare::types::BoundGraph;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::CellWord;

/// Compile prefix plans using the planner's observation policy.
pub trait PrefixCompilationServicePort {
    /// Build the program for the current grammar and bound nodes.
    fn compile_program(
        &self,
        graph: &BoundGraph,
        kind_words: &[CellWord],
        symbols: &Dictionary,
    ) -> SyntaxPrefixProgram;
    /// Compile a `Select` bound node (single-source, union-backed, or two-source pair).
    fn compile_select_step(
        &self,
        context: &PairSelectCtx<'_>,
        unions: Unions<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<StepResult>;
}
