//! Compile a two-input syntax selection.
use super::schema::PairSelectCtx;
use crate::prepare::concepts::prefix::schema::{ChainState, PrefixCompiler};
use crate::prepare::concepts::prefix::types::Lowering;
use ryo_symbols::intern::types::Dictionary;

/// Bind an inner join or probed semijoin to a syntax pattern.
pub trait PrefixJoinsServicePort {
    /// Decline when the join needs a general table evaluation.
    fn compile_select_pair(
        &self,
        ctx: &PairSelectCtx<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<ChainState>;
}
