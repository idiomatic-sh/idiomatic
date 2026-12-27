//! Iterative read-only predicate, cycle, and local-filter evaluation over prebuilt Stage-2 indexes.

use super::super::errors::CompareExecError;
use super::super::schema::{CompareRow, CompiledComparePred, CycleId};
use super::eval::{BoundRow, EvalOutcome, eval_comparison, eval_expr};
use super::exec_budget::JoinBudget;
use super::exec_index::{ClauseIndexes, probe_subquery};
use ryo_language::Flag;

/// Probe one prebuilt SCC cycle check by `CycleId`.
pub(super) fn eval_cycle(
    id: CycleId,
    rows: &[BoundRow<'_>],
    indexes: &ClauseIndexes<'_, '_>,
) -> Result<Flag, CompareExecError> {
    let Some(spec) = indexes.cycles.get(id.0) else {
        return Err(CompareExecError::MissingSccIndex);
    };
    let EvalOutcome::Value(from_val) = eval_expr(&spec.from_expr, rows)? else {
        return Ok(Flag::Lowered);
    };
    let EvalOutcome::Value(to_val) = eval_expr(&spec.to_expr, rows)? else {
        return Ok(Flag::Lowered);
    };
    let from_key = from_val.into_key_cell()?;
    let to_key = to_val.into_key_cell()?;
    indexes.ctx.is_cyclic(
        spec.edge_relation,
        usize::from(spec.src_column),
        usize::from(spec.dst_column),
        &from_key,
        &to_key,
    )
}

/// Evaluate a list of local filters on a single binding slot `binding_idx`.
pub(super) fn eval_local_filters(
    filters: &[CompiledComparePred],
    binding_idx: usize,
    row: &CompareRow,
    indexes: &ClauseIndexes<'_, '_>,
    budget: &mut JoinBudget,
) -> Result<Flag, CompareExecError> {
    if filters.is_empty() {
        return Ok(Flag::Raised);
    }
    let mut slots = Vec::with_capacity(binding_idx + 1_usize);
    for _ in 0_usize..binding_idx {
        slots.push(BoundRow::Empty);
    }
    slots.push(BoundRow::Row(row));
    for pred in filters {
        if eval_pred(pred, &slots, indexes, budget)? == Flag::Lowered {
            return Ok(Flag::Lowered);
        }
    }
    Ok(Flag::Raised)
}

/// Evaluate a slice of conjunctive predicates against bound rows using only prebuilt indexes.
pub(super) fn all_preds_hold(
    preds: &[CompiledComparePred],
    rows: &[BoundRow<'_>],
    indexes: &ClauseIndexes<'_, '_>,
    budget: &mut JoinBudget,
) -> Result<Flag, CompareExecError> {
    for pred in preds {
        if eval_pred(pred, rows, indexes, budget)? == Flag::Lowered {
            return Ok(Flag::Lowered);
        }
    }
    Ok(Flag::Raised)
}

/// Explicit stack frame for short-circuiting iterative `eval_pred` (zero call-stack recursion).
enum EvalPredFrame<'p> {
    /// Evaluate `pred` and produce its `Flag`.
    Eval(&'p CompiledComparePred),
    /// Short-circuit `And`: if top result is `Flag::Raised`, evaluate `rhs`; else keep `Flag::Lowered`.
    AndRhs(&'p CompiledComparePred),
    /// Short-circuit `Or`: if top result is `Flag::Lowered`, evaluate `rhs`; else keep `Flag::Raised`.
    OrRhs(&'p CompiledComparePred),
}

/// Evaluate one `CompiledComparePred` strictly by probing immutable prebuilt indexes (iterative).
pub(super) fn eval_pred(
    pred: &CompiledComparePred,
    rows: &[BoundRow<'_>],
    indexes: &ClauseIndexes<'_, '_>,
    budget: &mut JoinBudget,
) -> Result<Flag, CompareExecError> {
    match pred {
        CompiledComparePred::True => return Ok(Flag::Raised),
        CompiledComparePred::Compare(comp) => return eval_comparison(comp, rows),
        CompiledComparePred::Subquery(id) => return probe_subquery(*id, rows, indexes, budget),
        CompiledComparePred::Cycle(id) => return eval_cycle(*id, rows, indexes),
        CompiledComparePred::And(..) | CompiledComparePred::Or(..) => {}
    }
    let mut stack = vec![EvalPredFrame::Eval(pred)];
    let mut cur_val = Flag::Lowered;
    while let Some(frame) = stack.pop() {
        match frame {
            EvalPredFrame::Eval(node) => match node {
                CompiledComparePred::True => cur_val = Flag::Raised,
                CompiledComparePred::Compare(comp) => cur_val = eval_comparison(comp, rows)?,
                CompiledComparePred::Subquery(id) => {
                    cur_val = probe_subquery(*id, rows, indexes, budget)?;
                }
                CompiledComparePred::Cycle(id) => cur_val = eval_cycle(*id, rows, indexes)?,
                CompiledComparePred::And(lhs, rhs) => {
                    stack.push(EvalPredFrame::AndRhs(rhs));
                    stack.push(EvalPredFrame::Eval(lhs));
                }
                CompiledComparePred::Or(lhs, rhs) => {
                    stack.push(EvalPredFrame::OrRhs(rhs));
                    stack.push(EvalPredFrame::Eval(lhs));
                }
            },
            EvalPredFrame::AndRhs(rhs) => {
                if cur_val == Flag::Raised {
                    stack.push(EvalPredFrame::Eval(rhs));
                }
            }
            EvalPredFrame::OrRhs(rhs) => {
                if cur_val == Flag::Lowered {
                    stack.push(EvalPredFrame::Eval(rhs));
                }
            }
        }
    }
    Ok(cur_val)
}
