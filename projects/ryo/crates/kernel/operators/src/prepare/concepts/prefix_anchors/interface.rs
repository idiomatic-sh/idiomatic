//! Index the compiled matchers for a grammar and associate them with the program graph.
use crate::prepare::concepts::prefix::schema::PrefixCompiler;
use crate::prepare::concepts::prefix::types::{
    PrefixMatcherId, PrefixNodeBinding, SyntaxPrefixProgram,
};
use crate::prepare::types::BoundGraph;
use ryo_table::CellWord;

/// Publish dispatch indexes and the fingerprint of a bound prefix plan.
pub(crate) trait PrefixDispatch {
    /// Finalize dispatch tables and fingerprint for a non-empty [`PrefixCompiler`].
    fn finalize_program(
        &self,
        graph: &BoundGraph,
        kind_words: &[CellWord],
        compiler: PrefixCompiler,
        node_to_binding: Vec<Option<PrefixNodeBinding>>,
        node_to_matcher: Vec<Option<PrefixMatcherId>>,
    ) -> SyntaxPrefixProgram;
}
