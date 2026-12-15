//! Expand syntax projections and extend chains.
use crate::prepare::concepts::prefix::schema::{ChainState, PrefixCompiler};

use crate::prepare::concepts::prefix::types::PrefixNodeBinding;
/// Expand and register branches while preserving the projection of each syntax chain.
pub(crate) trait PrefixExpandServicePort {
    /// Reuse an equivalent single-node or anchored multi-register matcher.
    fn register_chain_matcher(
        &self,
        chain: &ChainState,
        compiler: &mut PrefixCompiler,
    ) -> Option<PrefixNodeBinding>;
    /// Register a union after all branches prove directly materializable.
    fn register_union_matcher(
        &self,
        branches: &[ChainState],
        compiler: &mut PrefixCompiler,
    ) -> Option<PrefixNodeBinding>;
    /// Compile the constant columns appended by an `Extend` operator, returning `None` for any fault-prone
    /// constant (preserving `OperatorFault::WrongBinding` parity even on 0-row inputs).
    fn compile_extend_values(
        &self,
        args: &crate::operator_catalog::types::ExtendArguments,
        symbols: &ryo_symbols::intern::types::Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<Vec<crate::prepare::concepts::prefix::types::PrefixOutCol>>;
    /// Compile one `Extend` step on top of a `Direct` [`ChainState`].
    fn compile_extend(
        &self,
        prev: &ChainState,
        args: &crate::operator_catalog::types::ExtendArguments,
        symbols: &ryo_symbols::intern::types::Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<ChainState>;
    /// Compile one `Extend` step across every branch of a fused `Union`.
    fn compile_union_extend(
        &self,
        branches: &[ChainState],
        args: &crate::operator_catalog::types::ExtendArguments,
        symbols: &ryo_symbols::intern::types::Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<Vec<ChainState>>;
    /// Compile unary single-source post-processing steps (`SourceMatches`, `Project`, `Extend`, `GroupCount`).
    fn compile_unary_step(
        &self,
        bound: &crate::prepare::types::BoundNode,
        src_id: crate::steps::types::PlanNodeId,
        chains: &[Option<ChainState>],
        unions: &[Option<Vec<ChainState>>],
        symbols: &ryo_symbols::intern::types::Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<crate::prepare::concepts::prefix::schema::StepResult>;
}
