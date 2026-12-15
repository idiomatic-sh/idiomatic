//! Expand syntax projections and extend chains.
use crate::operator_catalog::types::ExtendArguments;
use crate::prepare::concepts::prefix::schema::{ChainState, PrefixCompiler, StepResult};
use crate::prepare::concepts::prefix::types::{PrefixNodeBinding, PrefixOutCol};
use crate::prepare::types::BoundNode;
use crate::steps::types::PlanNodeId;
use ryo_symbols::intern::types::Dictionary;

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
        args: &ExtendArguments,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<Vec<PrefixOutCol>>;
    /// Compile one `Extend` step on top of a `Direct` [`ChainState`].
    fn compile_extend(
        &self,
        prev: &ChainState,
        args: &ExtendArguments,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<ChainState>;
    /// Compile one `Extend` step across every branch of a fused `Union`.
    fn compile_union_extend(
        &self,
        branches: &[ChainState],
        args: &ExtendArguments,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<Vec<ChainState>>;
    /// Compile unary single-source post-processing steps (`SourceMatches`, `Project`, `Extend`, `GroupCount`).
    fn compile_unary_step(
        &self,
        bound: &BoundNode,
        src_id: PlanNodeId,
        chains: &[Option<ChainState>],
        unions: &[Option<Vec<ChainState>>],
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<StepResult>;
}
