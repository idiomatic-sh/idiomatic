//! Compile a two-input syntax selection.
use super::schema::{InnerJoinInputs, PairSelectCtx};
use crate::prepare::concepts::prefix::schema::{ChainState, PrefixCompiler};
use crate::prepare::concepts::prefix_patterns::schema::ResolvedInputChain;

/// Bind an inner join or probed semijoin to a syntax pattern.
pub(crate) trait PrefixJoinsServicePort:
    crate::prepare::concepts::prefix_patterns::interface::PrefixPatternsServicePort
{
    /// Finish compiling an inner 2-source `Select` join via register unification.
    fn compile_inner_join_pair(
        &self,
        inputs: &InnerJoinInputs<'_>,
        symbols: &ryo_symbols::intern::types::Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<ChainState>;
    /// Merge already-resolved chains and lower the requested join.
    fn compile_pair(
        &self,
        ctx: &PairSelectCtx<'_>,
        sources: [ResolvedInputChain; 2],
        symbols: &ryo_symbols::intern::types::Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<ChainState>;
    /// Decline when the join needs a general table evaluation.
    fn compile_select_pair(
        &self,
        ctx: &PairSelectCtx<'_>,
        symbols: &ryo_symbols::intern::types::Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<ChainState>;
}
