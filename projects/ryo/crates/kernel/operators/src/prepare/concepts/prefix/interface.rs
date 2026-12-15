//! Compile syntax prefixes from a prepared graph.
use super::types::SyntaxPrefixProgram;
use crate::prepare::types::BoundGraph;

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
}
