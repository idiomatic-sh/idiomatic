//! Compile a two-input syntax selection.
use super::schema::PairSelectCtx;
use crate::prepare::concepts::prefix::schema::{ChainState, PrefixCompiler};
use ryo_symbols::Lookup;

/// Bind an inner join or probed semijoin to a syntax pattern.
pub(crate) trait PairCompilation {
    /// Decline when the join needs a general table evaluation.
    fn compile_select_pair(
        &self,
        ctx: &PairSelectCtx<'_>,
        symbols: &impl Lookup,
        compiler: &mut PrefixCompiler,
    ) -> Option<ChainState>;
}
