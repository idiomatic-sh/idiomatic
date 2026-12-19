//! Expand syntax projections and extend chains.
use crate::operator_catalog::types::ExtendArguments;
use crate::prepare::concepts::prefix::schema::{ChainState, PrefixCompiler, StepResult};
use crate::prepare::concepts::prefix::schema::{Chains, Unions};
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::{PrefixNodeBinding, PrefixOutCol};
use crate::prepare::types::BoundNode;
use crate::steps::types::PlanNodeId;
use ryo_symbols::intern::types::Dictionary;

/// Expand and register branches while preserving the projection of each syntax chain.
pub trait PrefixExpandServicePort {
    /// Reuse an equivalent single-node or anchored multi-register matcher.
    fn register_chain_matcher(
        &self,
        chain: &ChainState,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<PrefixNodeBinding>;
    /// Register a union after all branches prove directly materializable.
    fn register_union_matcher(
        &self,
        branches: &[ChainState],
        compiler: &mut PrefixCompiler,
    ) -> Lowering<PrefixNodeBinding>;
    /// Compile the constant columns appended by an `Extend` operator, returning `Lowering::Declined` for any fault-prone
    /// constant (preserving `OperatorFault::WrongBinding` parity even on 0-row inputs).
    fn compile_extend_values(
        &self,
        args: &ExtendArguments,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<Vec<PrefixOutCol>>;
    /// Compile unary single-source post-processing steps (`SourceMatches`, `Project`, `Extend`, `GroupCount`).
    fn compile_unary_step(
        &self,
        bound: &BoundNode,
        src_id: PlanNodeId,
        chains: Chains<'_>,
        unions: Unions<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<StepResult>;
}
