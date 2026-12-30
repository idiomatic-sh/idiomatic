//! O(1) hoisted cycle-membership probes and surviving-tuple `CompareHit` projection.

use super::super::super::super::errors::CompareExecError;
use super::super::super::super::schema::{CompareCell, CompareHit, HitSpan};
use super::super::super::ir::schema::{ColumnIndex, CompiledCompareClause, CycleId};
use super::super::types::{BoundRow, ClauseIndexes, EvalOutcome, SccCacheKey};
use super::{ctx, eval_frame, eval_step};
use crate::direct_match::schema::RuleOrdinal;
use ryo_language::{ByteSpan, Flag};
use ryo_plan::compare_plan::types::CompareEmitAnchor;

/// Probe one prebuilt hoisted SCC cycle check by `CycleId`.
pub(super) fn eval_cycle(
    id: CycleId,
    rows: &[BoundRow<'_>],
    indexes: &ClauseIndexes<'_, '_>,
) -> Result<Flag, CompareExecError> {
    let Some(spec) = indexes.cycles.get(id.0) else {
        return Err(CompareExecError::MissingSccIndex);
    };
    let EvalOutcome::Value(from_val) = eval_step::eval_expr(&spec.from_expr, rows)? else {
        return Ok(Flag::Lowered);
    };
    let EvalOutcome::Value(to_val) = eval_step::eval_expr(&spec.to_expr, rows)? else {
        return Ok(Flag::Lowered);
    };
    let from_key = eval_frame::eval_value_to_key_cell(&from_val)?;
    let to_key = eval_frame::eval_value_to_key_cell(&to_val)?;
    let key = SccCacheKey {
        edge_relation: spec.edge_relation,
        src_column: ColumnIndex(usize::from(spec.src_column)),
        dst_column: ColumnIndex(usize::from(spec.dst_column)),
    };
    ctx::check_cyclic(indexes.ctx, key, &from_key, &to_key)
}

/// Project one surviving joined tuple into a `CompareHit`.
pub(super) fn project_compare_hit(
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
        let cell = match eval_step::eval_expr(&field.expr, rows)? {
            EvalOutcome::Value(val) => eval_frame::eval_value_to_compare_cell(&val)?,
            EvalOutcome::Absent => CompareCell::Absent,
        };
        cells.push((Box::from(field.name.0.as_ref()), cell));
    }
    Ok(CompareHit {
        rule: RuleOrdinal(clause.rule.0),
        file,
        span,
        cells: cells.into_boxed_slice(),
    })
}
