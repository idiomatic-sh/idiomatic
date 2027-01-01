//! O(1) hoisted cycle-membership probes and surviving-tuple `EvalHit` projection.

use super::super::super::super::errors::ExecError;
use super::super::super::super::schema::{EvalCell, EvalHit, HitSpan, HitWitness};
use super::super::super::ir::schema::{
    ColumnIndex, CompiledCompareClause, CompiledCycleSpec, CycleId,
};
use super::super::schema::EvalValue;
use super::super::types::{BoundRow, ClauseIndexes, EvalOutcome, SccCacheKey};
use super::{ctx, eval, eval_frame, eval_step};
use crate::direct_match::schema::RuleOrdinal;
use ryo_language::{ByteSpan, Flag};
use ryo_plan::compare_plan::types::{CompareEmitAnchor, CompareEmitWitness};

/// Probe one prebuilt hoisted SCC cycle or reachability count check by `CycleId`.
pub(super) fn eval_cycle(
    id: CycleId,
    rows: &[BoundRow<'_>],
    indexes: &ClauseIndexes<'_, '_>,
) -> Result<Flag, ExecError> {
    let Some(spec) = indexes.cycles.get(id.0) else {
        return Err(ExecError::MissingSccIndex);
    };
    match spec {
        CompiledCycleSpec::Cyclic {
            edge_relation,
            src_column,
            dst_column,
            from_expr,
            to_expr,
        } => {
            let EvalOutcome::Value(from_val) = eval_step::eval_expr(from_expr, rows)? else {
                return Ok(Flag::Lowered);
            };
            let EvalOutcome::Value(to_val) = eval_step::eval_expr(to_expr, rows)? else {
                return Ok(Flag::Lowered);
            };
            let from_key = eval_frame::eval_value_to_key_cell(&from_val)?;
            let to_key = eval_frame::eval_value_to_key_cell(&to_val)?;
            let key = SccCacheKey {
                edge_relation: *edge_relation,
                src_column: ColumnIndex(usize::from(*src_column)),
                dst_column: ColumnIndex(usize::from(*dst_column)),
            };
            ctx::check_cyclic(indexes.ctx, key, &from_key, &to_key)
        }
        CompiledCycleSpec::ReachableCount {
            edge_relation,
            src_column,
            dst_column,
            from_expr,
            comparison,
            rhs,
        } => {
            let EvalOutcome::Value(from_val) = eval_step::eval_expr(from_expr, rows)? else {
                return Ok(Flag::Lowered);
            };
            let EvalOutcome::Value(rhs_val) = eval_step::eval_expr(rhs, rows)? else {
                return Ok(Flag::Lowered);
            };
            let EvalValue::Num(rhs_num) = rhs_val else {
                return Ok(Flag::Lowered);
            };
            let from_key = eval_frame::eval_value_to_key_cell(&from_val)?;
            let key = SccCacheKey {
                edge_relation: *edge_relation,
                src_column: ColumnIndex(usize::from(*src_column)),
                dst_column: ColumnIndex(usize::from(*dst_column)),
            };
            let count = ctx::query_reachable_count(indexes.ctx, key, &from_key)?;
            Ok(eval::apply_ordering(*comparison, count.cmp(&rhs_num)))
        }
    }
}

/// Project one surviving joined tuple into a `EvalHit`.
pub(super) fn project_compare_hit(
    clause: &CompiledCompareClause,
    rows: &[BoundRow<'_>],
) -> Result<EvalHit, ExecError> {
    let (file, span) = match clause.anchor {
        CompareEmitAnchor::SpanColumn(col_ref) => {
            let Some(BoundRow::Row(row)) = rows.get(usize::from(col_ref.binding)) else {
                return Err(ExecError::ColumnOutOfBounds);
            };
            let Some(cell) = row.cells.get(usize::from(col_ref.column)) else {
                return Err(ExecError::ColumnOutOfBounds);
            };
            match cell {
                EvalCell::Span { file, start, end } => (
                    file.clone(),
                    HitSpan::Range(ByteSpan {
                        start: *start,
                        end: *end,
                    }),
                ),
                EvalCell::File(_)
                | EvalCell::Text(_)
                | EvalCell::Number(_)
                | EvalCell::Witness(_)
                | EvalCell::Absent => {
                    return Err(ExecError::InvalidAnchorCell);
                }
            }
        }
        CompareEmitAnchor::FileColumn(col_ref) => {
            let Some(BoundRow::Row(row)) = rows.get(usize::from(col_ref.binding)) else {
                return Err(ExecError::ColumnOutOfBounds);
            };
            let Some(cell) = row.cells.get(usize::from(col_ref.column)) else {
                return Err(ExecError::ColumnOutOfBounds);
            };
            match cell {
                EvalCell::File(file) | EvalCell::Text(file) => (file.clone(), HitSpan::FileOnly),
                EvalCell::Span { .. }
                | EvalCell::Number(_)
                | EvalCell::Witness(_)
                | EvalCell::Absent => {
                    return Err(ExecError::InvalidAnchorCell);
                }
            }
        }
    };
    let witness = match clause.witness {
        CompareEmitWitness::Absent => HitWitness::None,
        CompareEmitWitness::WitnessColumn(col_ref) => {
            let Some(BoundRow::Row(row)) = rows.get(usize::from(col_ref.binding)) else {
                return Err(ExecError::ColumnOutOfBounds);
            };
            let Some(cell) = row.cells.get(usize::from(col_ref.column)) else {
                return Err(ExecError::ColumnOutOfBounds);
            };
            match cell {
                EvalCell::Witness(id) => HitWitness::Identity(*id),
                EvalCell::Absent
                | EvalCell::Text(_)
                | EvalCell::Number(_)
                | EvalCell::File(_)
                | EvalCell::Span { .. } => return Err(ExecError::InvalidAnchorCell),
            }
        }
    };
    let mut cells = Vec::with_capacity(clause.fields.len());
    for field in &clause.fields {
        let cell = match eval_step::eval_expr(&field.expr, rows)? {
            EvalOutcome::Value(val) => eval_frame::eval_value_to_compare_cell(&val)?,
            EvalOutcome::Absent => EvalCell::Absent,
        };
        cells.push((Box::from(field.name.0.as_ref()), cell));
    }
    Ok(EvalHit {
        rule: RuleOrdinal(clause.rule.0),
        file,
        span,
        cells: cells.into_boxed_slice(),
        witness,
    })
}
