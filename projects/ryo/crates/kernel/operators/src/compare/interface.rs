//! Compilation and execution service port for Stage-1 extraction and Stage-2 multi-file comparison.

use super::errors::{CompareCompileError, CompareExecError};
use super::schema::{CompareHit, CompareProgram, ExtractProgram, RelationTable};
use ryo_language::GrammarClosure;
use ryo_language::walk::concepts::syntax_tree_provider::interface::ProviderCapabilities;
use ryo_plan::compare_plan::types::{ComparePlan, ExtractPlan};

/// Compile and execute Stage-1 extraction plans and Stage-2 hash-indexed comparison plans.
pub trait CompareServicePort: Send + Sync {
    /// Compile one `ComparePlan` per rule ordinal into a hash-indexed `CompareProgram`.
    ///
    /// # Errors
    /// Rejects unbounded non-equi Cartesian joins (`CompareCompileError::UnboundedJoin`) and invalid regexes.
    fn compile(&self, plans: &[ComparePlan]) -> Result<CompareProgram, CompareCompileError>;

    /// Compile a Stage-1 `ExtractPlan` against `grammar` and `capabilities` into a screened `ExtractProgram`.
    ///
    /// # Errors
    /// Propagates Stage-1 `DirectCompileError` (including capability refusals) or invalid column regexes.
    fn compile_extract_with_capabilities(
        &self,
        grammar: &[GrammarClosure],
        capabilities: ProviderCapabilities,
        plan: &ExtractPlan,
    ) -> Result<ExtractProgram, CompareCompileError>;

    /// Compile a Stage-1 `ExtractPlan` against `grammar` with default capabilities into a screened `ExtractProgram`.
    ///
    /// # Errors
    /// Propagates Stage-1 `DirectCompileError` or invalid column regexes.
    fn compile_extract(
        &self,
        grammar: &[GrammarClosure],
        plan: &ExtractPlan,
    ) -> Result<ExtractProgram, CompareCompileError>;

    /// Execute `program` against extracted and/or hosted `tables`, emitting deterministically sorted and deduplicated `CompareHit`s.
    ///
    /// # Errors
    /// Returns `CompareExecError` if a relation row is narrower than expected or an emit anchor cell is invalid.
    fn execute(
        &self,
        program: &CompareProgram,
        tables: &[RelationTable],
    ) -> Result<Vec<CompareHit>, CompareExecError>;
}
