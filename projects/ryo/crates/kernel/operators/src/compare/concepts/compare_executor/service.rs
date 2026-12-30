//! Profiled Stage-2 comparison executor service implementation.

use super::super::super::errors::CompareExecError;
use super::super::super::schema::{CompareHitList, CompareProgram, RelationSet};
use super::interface::CompareExecutorServicePort;
#[cfg(test)]
use super::types::ExecutedProgramWithStats;
use instrumentation::{Instruments, PointName};

mod clause;
mod ctx;
mod cycle;
mod eval;
mod eval_frame;
mod eval_step;
mod graph;
mod join;
mod ops;
mod pred;
mod pred_step;
mod program;
mod subquery;
mod tail;

/// Measured implementation of `CompareExecutorServicePort`.
pub(super) struct CompareExecutorService<I> {
    /// Exclusive measurement kit injected at construction.
    instruments: I,
}

impl<I: Instruments> CompareExecutorService<I> {
    /// Bind caller instrumentation into the comparison executor service.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> CompareExecutorServicePort for CompareExecutorService<I> {
    fn execute_program(
        &self,
        program: &CompareProgram,
        tables: &[RelationSet],
    ) -> Result<CompareHitList, CompareExecError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                program::execute_program(program, tables).map(CompareHitList)
            })
    }

    #[cfg(test)]
    fn execute_program_with_stats(
        &self,
        program: &CompareProgram,
        tables: &[RelationSet],
    ) -> Result<ExecutedProgramWithStats, CompareExecError> {
        program::execute_program_with_stats(program, tables)
    }
}
