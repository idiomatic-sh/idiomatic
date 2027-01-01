//! Internal executor contract running a compiled `EvalProgram` over `RelationSet`s.

use super::super::super::errors::ExecError;
use super::super::super::schema::{EvalHitList, EvalProgram, RelationSet};
#[cfg(test)]
use super::types::ExecutedProgramWithStats;

/// Stateless executor contract running Stage-2 comparison programs over relation sets.
pub trait CompareExecutorServicePort: Send + Sync {
    /// Execute a compiled `EvalProgram` over `tables` and emit deterministically sorted hits.
    ///
    /// # Errors
    /// Returns `ExecError` on missing/duplicate relations, out-of-bounds columns,
    /// invalid anchor cells, missing SCC indexes, unsupported tuple conversions, or join explosion.
    fn execute_program(
        &self,
        program: &EvalProgram,
        tables: &[RelationSet],
    ) -> Result<EvalHitList, ExecError>;

    /// Test-only execution returning hits alongside complexity counters.
    ///
    /// # Errors
    /// Returns `ExecError` under the same failure conditions as [`Self::execute_program`].
    #[cfg(test)]
    fn execute_program_with_stats(
        &self,
        program: &EvalProgram,
        tables: &[RelationSet],
    ) -> Result<ExecutedProgramWithStats, ExecError>;
}
