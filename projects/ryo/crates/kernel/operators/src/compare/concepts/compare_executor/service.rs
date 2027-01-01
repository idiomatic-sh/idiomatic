//! Profiled Stage-2 comparison executor service implementation.

use super::super::super::errors::ExecError;
use super::super::super::schema::{EvalHitList, EvalProgram, RelationSet};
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
        program: &EvalProgram,
        tables: &[RelationSet],
    ) -> Result<EvalHitList, ExecError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                program::execute_program(program, tables).map(EvalHitList)
            })
    }

    #[cfg(test)]
    fn execute_program_with_stats(
        &self,
        program: &EvalProgram,
        tables: &[RelationSet],
    ) -> Result<ExecutedProgramWithStats, ExecError> {
        program::execute_program_with_stats(program, tables)
    }
}
