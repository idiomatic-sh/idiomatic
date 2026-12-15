//! Compile syntax semijoins for a retained and a probed source.
use super::schema::ProbedJoinSpec;
use crate::prepare::concepts::prefix::schema::{ChainState, PrefixCompiler};
use crate::prepare::concepts::prefix::types::PrefixReg;
use ryo_symbols::intern::types::Dictionary;
use ryo_tree::tree_read::types::Presence;

/// Merge a probed input directly or lower a structural witness.
pub(crate) trait PrefixSemijoinsServicePort {
    /// Compile a probe while retaining just the requested output columns.
    fn compile_probed_semijoin(
        &self,
        spec: &ProbedJoinSpec<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<ChainState>;
    /// Unify the single probed register with the retained host.
    fn unify_single_reg_probed(
        &self,
        next: &mut ChainState,
        probed_copy: &ChainState,
        host_reg: PrefixReg,
        probed_direct: Presence,
    ) -> Option<()>;
}
