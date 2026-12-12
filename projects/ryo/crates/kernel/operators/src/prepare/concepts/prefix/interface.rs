//! Compile syntax prefixes from a prepared graph.
use super::types::SyntaxPrefixProgram;
use crate::prepare::types::BoundGraph;
use ryo_symbols::Lookup;
use ryo_table::CellWord;

/// Compile prefix plans using the planner's observation policy.
pub(crate) trait PrefixCompilation {
    /// Build the program for the current grammar and bound nodes.
    fn compile_program(
        &self,
        graph: &BoundGraph,
        kind_words: &[CellWord],
        symbols: &impl Lookup,
    ) -> SyntaxPrefixProgram;
}
