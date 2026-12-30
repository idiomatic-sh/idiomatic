//! Per-tuple residual predicate, top-level subquery, and cycle check verification.

use super::super::super::super::errors::CompareExecError;
use super::super::super::ir::schema::CompiledCompareClause;
use super::super::types::{BoundRow, ClauseIndexes, JoinBudget};
use super::{cycle, pred};
use ryo_language::Flag;

/// Verify residual predicates, top-level subqueries, and top-level cycles for one joined tuple.
pub(super) fn check_tuple_tail<'a, 'p>(
    clause: &'p CompiledCompareClause,
    tuple: &[BoundRow<'a>],
    indexes: &'p ClauseIndexes<'a, 'p>,
    clause_budget: &mut JoinBudget,
) -> Result<Flag, CompareExecError> {
    if pred::eval_all_preds(
        clause.residual_predicates.as_ref(),
        tuple,
        indexes,
        clause_budget,
    )? == Flag::Lowered
    {
        return Ok(Flag::Lowered);
    }
    for &sub_id in &clause.top_subqueries {
        if pred::probe_subquery(sub_id, tuple, indexes, clause_budget)? == Flag::Lowered {
            return Ok(Flag::Lowered);
        }
    }
    for &cyc_id in &clause.top_cycles {
        if cycle::eval_cycle(cyc_id, tuple, indexes)? == Flag::Lowered {
            return Ok(Flag::Lowered);
        }
    }
    Ok(Flag::Raised)
}
