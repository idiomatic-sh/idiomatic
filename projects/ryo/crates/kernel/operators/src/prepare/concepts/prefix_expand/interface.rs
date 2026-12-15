//! Register syntax unions made up of direct branches.
use crate::prepare::concepts::prefix::schema::{ChainState, PrefixCompiler};
use crate::prepare::concepts::prefix::types::PrefixNodeBinding;

/// Bind a deduplicated matcher to a group of compiled syntax branches.
pub(crate) trait UnionRegistration {
    /// Intern a deduplicated `MatcherPlan::Union` over already-registerable `Direct` branch chains.
    fn register_union_matcher(
        &self,
        branches: &[ChainState],
        compiler: &mut PrefixCompiler,
        register_chain: impl Fn(&ChainState, &mut PrefixCompiler) -> Option<PrefixNodeBinding>,
    ) -> Option<PrefixNodeBinding>;
}

/// Resolve literal columns when extending a compiled syntax branch.
pub(crate) trait PrefixExpansion {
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
