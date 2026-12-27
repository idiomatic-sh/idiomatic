//! Stage-2 program execution entrypoints and deterministic hit sorting/deduplication.

use super::super::errors::CompareExecError;
use super::super::schema::{CompareHit, CompareProgram, RelationTable};
use super::exec_clause::{ProgramExecState, execute_clause};
use super::exec_index::ExecCtx;

/// Execution counters recording upfront index builds and probe counts for complexity verification.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExecStats {
    /// Total number of hoisted subquery indexes constructed during execution.
    pub(crate) subquery_builds: usize,
    /// Total O(1) key-only probes (deduplicated semi-joins, `KeySet`, `DirectCounts`).
    pub(crate) key_probes: usize,
    /// Total multi-row bucket candidate probes (filtered semi-joins, inner joins, residual buckets).
    pub(crate) bucket_probes: usize,
}

/// Execute all clauses in `program` against `tables` and return deterministically sorted & deduplicated hits.
pub(super) fn execute_program(
    program: &CompareProgram,
    tables: &[RelationTable],
) -> Result<Vec<CompareHit>, CompareExecError> {
    let mut state = ProgramExecState {
        ctx: ExecCtx::new(program, tables)?,
        hits: Vec::new(),
        subquery_builds: 0_usize,
        #[cfg(test)]
        key_probes: 0_usize,
        #[cfg(test)]
        bucket_probes: 0_usize,
    };
    for clause in &program.clauses {
        execute_clause(clause, &mut state)?;
    }
    state.hits.sort_unstable();
    state.hits.dedup();
    Ok(state.hits)
}

/// Test-only execution entrypoint returning hits, upfront index build counts, and probe counters.
#[cfg(test)]
pub(crate) fn execute_program_with_stats(
    program: &CompareProgram,
    tables: &[RelationTable],
) -> Result<(Vec<CompareHit>, ExecStats), CompareExecError> {
    let mut state = ProgramExecState {
        ctx: ExecCtx::new(program, tables)?,
        hits: Vec::new(),
        subquery_builds: 0_usize,
        #[cfg(test)]
        key_probes: 0_usize,
        #[cfg(test)]
        bucket_probes: 0_usize,
    };
    for clause in &program.clauses {
        execute_clause(clause, &mut state)?;
    }
    state.hits.sort_unstable();
    state.hits.dedup();
    Ok((
        state.hits,
        ExecStats {
            subquery_builds: state.subquery_builds,
            key_probes: state.key_probes,
            bucket_probes: state.bucket_probes,
        },
    ))
}
