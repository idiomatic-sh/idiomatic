//! Compile syntax semijoins for a retained and a probed source.
use super::schema::ProbedJoinSpec;
use crate::operator_catalog::types::AntijoinArguments;
use crate::prepare::concepts::prefix::schema::Chains;
use crate::prepare::concepts::prefix::schema::RegState;
use crate::prepare::concepts::prefix::schema::{ChainState, PrefixCompiler};
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::PrefixReg;
use crate::prepare::types::{BoundGraph, BoundNode};
use ryo_symbols::intern::types::Dictionary;
use ryo_tree::tree_read::types::Presence;

/// Merge a probed input directly or lower a structural witness.
pub trait PrefixSemijoinsServicePort {
    /// Compile a probe while retaining just the requested output columns.
    fn compile_probed_semijoin(
        &self,
        spec: &ProbedJoinSpec<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<ChainState>;
    /// Unify the single probed register with the retained host.
    fn unify_single_reg_probed(
        &self,
        next: &mut ChainState,
        probed_copy: &ChainState,
        host_reg: PrefixReg,
        probed_direct: Presence,
    ) -> Lowering<()>;
    /// Update `unfiltered_text_source` on a register after its predicate expression is finalized.
    fn refresh_unfiltered_text(&self, reg: &mut RegState);
    /// Compile an `Antijoin` whose right-hand input is a fused `Union` by attaching one `NotExists`
    /// check per branch onto `left` (`NOT EXISTS (B1 OR ... OR Bk)` == `AND_i NOT EXISTS Bi`).
    fn compile_antijoin_union(
        &self,
        graph: &BoundGraph,
        bound: &BoundNode,
        args: &AntijoinArguments,
        chains: Chains<'_>,
        right_branches: &[ChainState],
    ) -> Lowering<ChainState>;
}
