//! Profiled Stage-2 comparison executor service implementation.

use super::super::super::errors::ExecError;
use super::super::super::schema::{EvalHitList, EvalProgram, RelationSet};
#[cfg(test)]
use super::super::ir::schema::{CompiledCompareClause, CompiledJoinStep};
use super::interface::CompareExecutorServicePort;
#[cfg(test)]
use super::types::{CursorPos, ExecutedProgramWithStats, TupleBatch};
use instrumentation::{Instruments, PointName};
#[cfg(test)]
use ryo_relations::table::types::Count;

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

/// Execute seed-row scanning in isolation for allocation-bound regression tests.
#[cfg(test)]
pub(super) fn scan_seed_rows_for_test<'a>(
    program: &EvalProgram,
    clause: &CompiledCompareClause,
    tables: &'a [RelationSet],
) -> Result<TupleBatch<'a>, ExecError> {
    clause::scan_seed_rows_for_test(program, clause, tables)
}

/// Execute a single join step in isolation for dense-join in-place regression tests.
#[cfg(test)]
pub(super) fn execute_join_step_for_test<'a>(
    program: &EvalProgram,
    step: &CompiledJoinStep,
    current: TupleBatch<'a>,
    tables: &'a [RelationSet],
) -> Result<TupleBatch<'a>, ExecError> {
    join::execute_join_step_for_test(program, step, current, tables)
}

/// Invoke `TupleBatch::clear_row_dead_slots` directly for bounds-guard regression tests.
#[cfg(test)]
pub(super) fn clear_row_dead_slots_for_test(
    batch: &mut TupleBatch<'_>,
    row_start: CursorPos,
    clear_after: &[Count],
) {
    join::clear_row_dead_slots_for_test(batch, row_start, clear_after);
}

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
