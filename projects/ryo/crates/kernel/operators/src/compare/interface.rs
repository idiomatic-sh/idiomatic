//! Compilation and execution service port for Stage-1 extraction and Stage-2 multi-file comparison.

use super::errors::{ExecError, PlanCompileError};
use super::schema::{
    EvalHitList, EvalProgram, ExtractProgram, ExtractRelationHeader, ExtractedRow, RelationSet,
    RelationSetList,
};
use ryo_language::ProviderCapabilities;
use ryo_language::{Flag, GrammarClosure};
use ryo_plan::compare_plan::types::{ComparePlan, ExtractPlan};
use ryo_relations::table::types::Count;

/// Compile and execute Stage-1 extraction plans and Stage-2 hash-indexed comparison plans.
pub trait CompareServicePort: Send + Sync {
    /// Compile one `ComparePlan` per rule ordinal into a hash-indexed `EvalProgram`.
    ///
    /// # Errors
    /// Rejects unbounded non-equi Cartesian joins (`PlanCompileError::UnboundedJoin`) and invalid regexes.
    fn compile(&self, plans: &[ComparePlan]) -> Result<EvalProgram, PlanCompileError>;

    /// Compile a Stage-1 `ExtractPlan` against `grammar` and `capabilities` into a screened `ExtractProgram`.
    ///
    /// # Errors
    /// Propagates Stage-1 `DirectCompileError` (including capability refusals) or invalid column regexes.
    fn compile_extract_with_capabilities(
        &self,
        grammar: &[GrammarClosure],
        capabilities: ProviderCapabilities,
        plan: &ExtractPlan,
    ) -> Result<ExtractProgram, PlanCompileError>;

    /// Execute `program` against extracted and/or hosted `tables`, emitting deterministically sorted and deduplicated `EvalHit`s.
    ///
    /// # Errors
    /// Returns `ExecError` if a relation row is narrower than expected or an emit anchor cell is invalid.
    fn execute(
        &self,
        program: &EvalProgram,
        tables: &[RelationSet],
    ) -> Result<EvalHitList, ExecError>;

    /// Report whether `program` contains zero Stage-1 extraction specs.
    fn extract_is_empty(&self, program: &ExtractProgram) -> Flag;

    /// Borrow the declared output relation headers of `program` in deterministic order.
    fn extract_relations<'a>(&self, program: &'a ExtractProgram) -> &'a [ExtractRelationHeader];

    /// Partition extracted rows into `RelationSet`s validated against `program`'s declared relation schemas.
    ///
    /// # Errors
    /// Returns `ExecError::InvalidRelationIndex` or `ExecError::ColumnOutOfBounds`.
    fn build_relation_sets(
        &self,
        program: &ExtractProgram,
        rows: &[ExtractedRow],
    ) -> Result<RelationSetList, ExecError>;

    /// Report how many compiled comparison clauses are in `program`.
    fn clause_count(&self, program: &EvalProgram) -> Count;
}
