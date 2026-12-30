//! Whole-program Stage-2 comparison execution and complexity-counter reporting.

use super::super::super::super::errors::CompareExecError;
use super::super::super::super::schema::{CompareHit, CompareProgram, RelationSet};
use super::super::super::ir::schema::ProbeCount;
#[cfg(test)]
use super::super::types::ExecutedProgramWithStats;
use super::super::types::ProgramExecState;
use super::{clause, ctx};

/// Execute a compiled `CompareProgram` over `tables` and emit deterministically sorted hits.
pub(super) fn execute_program(
    program: &CompareProgram,
    tables: &[RelationSet],
) -> Result<Vec<CompareHit>, CompareExecError> {
    let mut state = ProgramExecState {
        ctx: ctx::build_exec_ctx(program, tables)?,
        hits: Vec::new(),
        subquery_builds: ProbeCount(0_usize),
        #[cfg(test)]
        key_probes: ProbeCount(0_usize),
        #[cfg(test)]
        bucket_probes: ProbeCount(0_usize),
    };
    for compiled_clause in &program.clauses {
        clause::execute_clause(compiled_clause, &mut state)?;
    }
    state.hits.sort_unstable();
    state.hits.dedup();
    Ok(state.hits)
}

/// Execute a compiled `CompareProgram` and return both hits and complexity counters.
#[cfg(test)]
pub(super) fn execute_program_with_stats(
    program: &CompareProgram,
    tables: &[RelationSet],
) -> Result<ExecutedProgramWithStats, CompareExecError> {
    let mut state = ProgramExecState {
        ctx: ctx::build_exec_ctx(program, tables)?,
        hits: Vec::new(),
        subquery_builds: ProbeCount(0_usize),
        key_probes: ProbeCount(0_usize),
        bucket_probes: ProbeCount(0_usize),
    };
    for compiled_clause in &program.clauses {
        clause::execute_clause(compiled_clause, &mut state)?;
    }
    state.hits.sort_unstable();
    state.hits.dedup();
    Ok(ExecutedProgramWithStats {
        hits: state.hits,
        subquery_builds: state.subquery_builds,
        key_probes: state.key_probes,
        bucket_probes: state.bucket_probes,
    })
}
