//! Iterative compound Stage-2 scalar expression evaluator backed by reusable scratch buffers.

use super::super::super::super::errors::CompareExecError;
use super::super::super::ir::schema::CompiledCompareExpr;
use super::super::constants::EVAL_WORK_RETAIN_CAP;
use super::super::types::{BoundRow, EvalExprFrame, EvalOutcome, EvalScratch, EvalValStack};
use super::eval_frame;
use ryo_language::Flag;

/// Evaluate one `CompiledCompareExpr` iteratively using caller-owned reusable `scratch` buffers.
pub(super) fn eval_expr_with_scratch<'e, 'a>(
    expr: &'e CompiledCompareExpr,
    rows: &[BoundRow<'a>],
    scratch: &mut EvalScratch<'e, 'a>,
) -> Result<EvalOutcome<'a>, CompareExecError> {
    if matches!(
        expr,
        CompiledCompareExpr::Column(_)
            | CompiledCompareExpr::Text(_)
            | CompiledCompareExpr::Number(_)
    ) {
        return eval_frame::eval_leaf(expr, rows);
    }
    scratch.work.clear();
    if scratch.work.capacity() > EVAL_WORK_RETAIN_CAP {
        scratch.work.shrink_to(EVAL_WORK_RETAIN_CAP);
    }
    scratch.vals.0.clear();
    if scratch.vals.0.capacity() > EVAL_WORK_RETAIN_CAP {
        scratch.vals.0.shrink_to(EVAL_WORK_RETAIN_CAP);
    }
    scratch.work.push(EvalExprFrame::Eval(expr));
    while let Some(frame) = scratch.work.pop() {
        let EvalExprFrame::Eval(cur) = frame else {
            if eval_frame::apply_eval_frame(&frame, &mut scratch.vals) == Flag::Lowered {
                return Ok(EvalOutcome::Absent);
            }
            continue;
        };
        if matches!(
            cur,
            CompiledCompareExpr::Column(_)
                | CompiledCompareExpr::Text(_)
                | CompiledCompareExpr::Number(_)
        ) {
            match eval_frame::eval_leaf(cur, rows)? {
                EvalOutcome::Value(val) => scratch.vals.0.push(val),
                EvalOutcome::Absent => return Ok(EvalOutcome::Absent),
            }
        } else {
            eval_frame::push_compound_expr(cur, &mut scratch.work);
        }
    }
    match scratch.vals.0.pop() {
        Some(val) => Ok(EvalOutcome::Value(val)),
        None => Ok(EvalOutcome::Absent),
    }
}

/// Evaluate one `CompiledCompareExpr` against `rows` (zero-allocation fast path for leaves).
pub(super) fn eval_expr<'a>(
    expr: &CompiledCompareExpr,
    rows: &[BoundRow<'a>],
) -> Result<EvalOutcome<'a>, CompareExecError> {
    if matches!(
        expr,
        CompiledCompareExpr::Column(_)
            | CompiledCompareExpr::Text(_)
            | CompiledCompareExpr::Number(_)
    ) {
        return eval_frame::eval_leaf(expr, rows);
    }
    let mut scratch = EvalScratch {
        work: Vec::with_capacity(8_usize),
        vals: EvalValStack(Vec::with_capacity(4_usize)),
    };
    eval_expr_with_scratch(expr, rows, &mut scratch)
}
