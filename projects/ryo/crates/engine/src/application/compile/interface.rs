//! Service contract for compiling Stage-1 rule packs and 2-stage multi-file queries.

use super::errors::CompileError;
use super::types::{
    CompileMultiBuiltInput, CompileMultiPlansInput, CompileQueryPlanInput,
    CompileStageOneBuiltInput, CompileStageOnePlansInput, CompiledMultiFileData,
    CompiledStageOneData, DigestBytes,
};

/// Compile typed query specifications or lowered plans against the bound provider's grammar and capabilities.
pub(crate) trait CompileServicePort: Send + Sync {
    /// Return the deterministic provider contract digest bound to this service at construction.
    fn provider_contract(&self) -> DigestBytes;

    /// Lower, verify, and physically compile typed Stage-1 [`ryo_plan::query_builder::types::QuerySpec`]s.
    ///
    /// # Errors
    /// Returns [`CompileError`] on invalid specs, builder faults, or compilation errors.
    fn compile_stage_one(
        &self,
        input: CompileStageOneBuiltInput,
    ) -> Result<CompiledStageOneData, CompileError>;

    /// Physically compile pre-lowered Stage-1 [`ryo_plan::pattern_plan::types::MatchPlan`]s.
    ///
    /// # Errors
    /// Returns [`CompileError`] on empty provider identity or direct-match compilation errors.
    fn compile_stage_one_plans(
        &self,
        input: CompileStageOnePlansInput,
    ) -> Result<CompiledStageOneData, CompileError>;

    /// Lower, verify, and physically compile typed 2-stage [`ryo_plan::query_builder::types::MultiQuerySpec`]s.
    ///
    /// # Errors
    /// Returns [`CompileError`] on invalid specs, schema collisions, builder faults, or compilation errors.
    fn compile_multi(
        &self,
        input: CompileMultiBuiltInput,
    ) -> Result<CompiledMultiFileData, CompileError>;

    /// Physically compile pre-lowered 2-stage multi-file plans.
    ///
    /// # Errors
    /// Returns [`CompileError`] on empty provider identity or direct/compare compilation errors.
    fn compile_multi_plans(
        &self,
        input: CompileMultiPlansInput,
    ) -> Result<CompiledMultiFileData, CompileError>;

    /// Physically compile one pre-lowered [`ryo_plan::compare_plan::types::QueryPlan`].
    ///
    /// # Errors
    /// Returns [`CompileError`] on empty provider identity or direct/compare compilation errors.
    fn compile_query_plan(
        &self,
        input: CompileQueryPlanInput,
    ) -> Result<CompiledMultiFileData, CompileError>;
}
