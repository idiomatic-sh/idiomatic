//! Index the compiled matchers for a grammar and associate them with the program graph.
use crate::prepare::concepts::prefix::schema::NodeBindings;
use crate::prepare::concepts::prefix::schema::{BuiltPattern, ChainState, PrefixCompiler};
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::SyntaxPrefixProgram;
use crate::prepare::types::BoundGraph;
use ryo_table::table::types::CellWord;

/// Publish dispatch indexes and the fingerprint of a bound prefix plan.
pub trait PrefixAnchorsServicePort {
    /// Lower a multi-register chain when a kind-constrained anchor reaches every register.
    fn build_tree_pattern(&self, chain: &ChainState) -> Lowering<BuiltPattern>;
    /// Finalize dispatch tables and fingerprint for a non-empty [`PrefixCompiler`].
    fn finalize_program(
        &self,
        graph: &BoundGraph,
        kind_words: &[CellWord],
        compiler: PrefixCompiler,
        bindings: NodeBindings,
    ) -> SyntaxPrefixProgram;
}
