//! Iterative read-only predicate, cycle, and local-filter evaluation over prebuilt Stage-2 indexes.

use super::super::errors::CompareExecError;
use super::super::schema::{
    CompareCell, CompareHit, CompareRow, CompiledCompareClause, CompiledComparePred, CycleId,
    HitSpan,
};
use super::eval::{BoundRow, EvalOutcome, eval_comparison, eval_expr};
use super::exec_budget::JoinBudget;
use super::exec_index::{ClauseIndexes, probe_subquery};
use ryo_language::{ByteSpan, Flag};
use ryo_plan::compare_plan::types::CompareEmitAnchor;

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
    let from_key = from_val.to_key_cell()?;
    let to_key = to_val.to_key_cell()?;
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

/// Project one surviving joined tuple into a `CompareHit` with strict anchor typing and explicit `Absent`.
pub(super) fn project_hit(
    clause: &CompiledCompareClause,
    rows: &[BoundRow<'_>],
) -> Result<CompareHit, CompareExecError> {
    let (file, span) = match clause.anchor {
        CompareEmitAnchor::SpanColumn(col_ref) => {
            let Some(BoundRow::Row(row)) = rows.get(usize::from(col_ref.binding)) else {
                return Err(CompareExecError::ColumnOutOfBounds);
            };
            let Some(cell) = row.cells.get(usize::from(col_ref.column)) else {
                return Err(CompareExecError::ColumnOutOfBounds);
            };
            match cell {
                CompareCell::Span { file, start, end } => (
                    file.clone(),
                    HitSpan::Range(ByteSpan {
                        start: *start,
                        end: *end,
                    }),
                ),
                CompareCell::File(_)
                | CompareCell::Text(_)
                | CompareCell::Number(_)
                | CompareCell::Absent => return Err(CompareExecError::InvalidAnchorCell),
            }
        }
        CompareEmitAnchor::FileColumn(col_ref) => {
            let Some(BoundRow::Row(row)) = rows.get(usize::from(col_ref.binding)) else {
                return Err(CompareExecError::ColumnOutOfBounds);
            };
            let Some(cell) = row.cells.get(usize::from(col_ref.column)) else {
                return Err(CompareExecError::ColumnOutOfBounds);
            };
            match cell {
                CompareCell::File(file) | CompareCell::Text(file) => {
                    (file.clone(), HitSpan::FileOnly)
                }
                CompareCell::Span { .. } | CompareCell::Number(_) | CompareCell::Absent => {
                    return Err(CompareExecError::InvalidAnchorCell);
                }
            }
        }
    };
    let mut cells = Vec::with_capacity(clause.fields.len());
    for field in &clause.fields {
        let cell = match eval_expr(&field.expr, rows)? {
            EvalOutcome::Value(val) => val.to_compare_cell()?,
            EvalOutcome::Absent => CompareCell::Absent,
        };
        cells.push((Box::from(field.name.as_ref()), cell));
    }
    Ok(CompareHit {
        rule: clause.rule,
        file,
        span,
        cells: cells.into_boxed_slice(),
    })
}
