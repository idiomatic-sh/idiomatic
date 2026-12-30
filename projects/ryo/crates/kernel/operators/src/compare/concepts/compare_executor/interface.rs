//! Internal executor contract running a compiled `CompareProgram` over `RelationSet`s.

use super::super::super::errors::CompareExecError;
use super::super::super::schema::{CompareHitList, CompareProgram, RelationSet};
#[cfg(test)]
use super::types::ExecutedProgramWithStats;

/// Stateless executor contract running Stage-2 comparison programs over relation sets.
pub trait CompareExecutorServicePort: Send + Sync {
    /// Execute a compiled `CompareProgram` over `tables` and emit deterministically sorted hits.
    ///
    /// # Errors
    /// Returns `CompareExecError` on missing/duplicate relations, out-of-bounds columns,
    /// invalid anchor cells, missing SCC indexes, unsupported tuple conversions, or join explosion.
    fn execute_program(
        &self,
        program: &CompareProgram,
        tables: &[RelationSet],
    ) -> Result<CompareHitList, CompareExecError>;

    /// Test-only execution returning hits alongside complexity counters.
    ///
    /// # Errors
    /// Returns `CompareExecError` under the same failure conditions as [`Self::execute_program`].
    #[cfg(test)]
    fn execute_program_with_stats(
        &self,
        program: &CompareProgram,
        tables: &[RelationSet],
    ) -> Result<ExecutedProgramWithStats, CompareExecError>;
}
