//! Iterative Stage-2 `CompareValueExpr` lowering with O(1) shared schema and binding indexing.

use super::super::super::super::errors::QueryBuildError;
use super::super::super::super::schema::CompareValueExpr;
use super::super::super::super::schema::{ColumnName, QueryRelationName};
use super::super::super::super::types::CaptureName;
use super::super::types::{
    BoundCompareTable, BuilderTextSlice, CmpExprLowerWork, CompareCtx, CompareDomain,
    CompareSchemaIndex, IndexedColumn, IndexedSchema, LowerCmpBinaryOp, LowerCmpUnaryOp,
    LowerCmpUnaryTextOp, LoweredCmpVal, PrevBindingSlot, TupleTextShape,
};
use super::verify;
use crate::compare_plan::types::{CompareCellType, CompareColumnRef, CompareExpr, RelationSchema};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;
use std::vec::Drain;

/// Map Stage-2 `CompareCellType` into `CompareDomain`.
pub(super) const fn cell_domain(cell: CompareCellType) -> CompareDomain {
    match cell {
        CompareCellType::Text | CompareCellType::File => CompareDomain::TextLike,
        CompareCellType::Number => CompareDomain::Number,
        CompareCellType::Span => CompareDomain::Span,
        CompareCellType::Witness => CompareDomain::Witness,
    }
}

/// Build an immutable `CompareSchemaIndex` once per `MultiQuerySpec` for O(1) relation and column lookup.
pub(super) fn build_schema_index(schemas: &[RelationSchema]) -> CompareSchemaIndex<'_> {
    let mut schema_index_map = FxHashMap::with_capacity_and_hasher(schemas.len(), FxBuildHasher);
    let indexed_schemas: Vec<IndexedSchema<'_>> = schemas
        .iter()
        .enumerate()
        .map(|(schema_idx, schema)| {
            schema_index_map.extend([(BuilderTextSlice(schema.name.as_ref()), Count(schema_idx))]);
            let columns_map: FxHashMap<BuilderTextSlice<'_>, IndexedColumn> = schema
                .columns
                .iter()
                .enumerate()
                .map(|(col_idx, col)| {
                    (
                        BuilderTextSlice(col.name.as_ref()),
                        IndexedColumn {
                            index: Count(col_idx),
                            cell_type: col.cell_type,
                        },
                    )
                })
                .collect();
            IndexedSchema { columns_map }
        })
        .collect();
    CompareSchemaIndex {
        indexed_schemas,
        schema_index_map,
    }
}

/// Build a per-clause `CompareCtx` borrowing the shared `CompareSchemaIndex`.
pub(super) fn build_compare_ctx<'a, 's>(
    schemas: &'s CompareSchemaIndex<'a>,
    binding_capacity: Count,
) -> CompareCtx<'a, 's> {
    CompareCtx {
        schemas,
        bindings: Vec::with_capacity(binding_capacity.0),
        alias_index_map: FxHashMap::with_capacity_and_hasher(binding_capacity.0, FxBuildHasher),
    }
}

/// Apply a finished unary `CompareValueExpr` operator with O(1) domain validation.
fn finish_cmp_unary(
    op: LowerCmpUnaryOp,
    inner: LoweredCmpVal,
) -> Result<LoweredCmpVal, QueryBuildError> {
    if inner.domain != CompareDomain::TextLike {
        return Err(QueryBuildError::InvalidExpression);
    }
    Ok(match op {
        LowerCmpUnaryOp::Lower => LoweredCmpVal {
            expr: CompareExpr::Lower(Box::new(inner.expr)),
            domain: CompareDomain::TextLike,
        },
        LowerCmpUnaryOp::CharLen => LoweredCmpVal {
            expr: CompareExpr::CharLen(Box::new(inner.expr)),
            domain: CompareDomain::Number,
        },
        LowerCmpUnaryOp::NaturalKey => LoweredCmpVal {
            expr: CompareExpr::NaturalKey(Box::new(inner.expr)),
            domain: CompareDomain::TextLike,
        },
    })
}

/// Apply a finished unary-with-text `CompareValueExpr` operator with O(1) domain validation.
fn finish_cmp_unary_text(
    op: LowerCmpUnaryTextOp<'_>,
    inner: LoweredCmpVal,
) -> Result<LoweredCmpVal, QueryBuildError> {
    if inner.domain != CompareDomain::TextLike {
        return Err(QueryBuildError::InvalidExpression);
    }
    Ok(LoweredCmpVal {
        expr: match op {
            LowerCmpUnaryTextOp::Capture(pat) => {
                CompareExpr::Capture(Box::new(inner.expr), WordText::from(pat.0))
            }
            LowerCmpUnaryTextOp::StripPrefix(prefix) => {
                CompareExpr::StripPrefix(Box::new(inner.expr), WordText::from(prefix.0))
            }
            LowerCmpUnaryTextOp::StripSuffix(suffix) => {
                CompareExpr::StripSuffix(Box::new(inner.expr), WordText::from(suffix.0))
            }
        },
        domain: CompareDomain::TextLike,
    })
}

/// Apply a finished binary `CompareValueExpr` operator with O(1) domain validation.
fn finish_cmp_binary(
    op: LowerCmpBinaryOp,
    lhs: LoweredCmpVal,
    rhs: LoweredCmpVal,
) -> Result<LoweredCmpVal, QueryBuildError> {
    match op {
        LowerCmpBinaryOp::Concat => {
            if lhs.domain != CompareDomain::TextLike || rhs.domain != CompareDomain::TextLike {
                return Err(QueryBuildError::InvalidExpression);
            }
            Ok(LoweredCmpVal {
                expr: CompareExpr::Concat(Box::new(lhs.expr), Box::new(rhs.expr)),
                domain: CompareDomain::TextLike,
            })
        }
        LowerCmpBinaryOp::Add => {
            if lhs.domain != CompareDomain::Number || rhs.domain != CompareDomain::Number {
                return Err(QueryBuildError::InvalidExpression);
            }
            Ok(LoweredCmpVal {
                expr: CompareExpr::Add(Box::new(lhs.expr), Box::new(rhs.expr)),
                domain: CompareDomain::Number,
            })
        }
        LowerCmpBinaryOp::Subtract => {
            if lhs.domain != CompareDomain::Number || rhs.domain != CompareDomain::Number {
                return Err(QueryBuildError::InvalidExpression);
            }
            Ok(LoweredCmpVal {
                expr: CompareExpr::Subtract(Box::new(lhs.expr), Box::new(rhs.expr)),
                domain: CompareDomain::Number,
            })
        }
    }
}

/// Validate and assemble a Stage-2 `CompareExpr::Tuple` from drained child expressions.
fn collect_cmp_tuple(drained: Drain<'_, LoweredCmpVal>) -> Result<LoweredCmpVal, QueryBuildError> {
    let mut text_shape = TupleTextShape::AllText;
    let items: Vec<CompareExpr> = drained
        .map(|item| {
            match item.domain {
                CompareDomain::TextLike => {}
                CompareDomain::Number
                | CompareDomain::Span
                | CompareDomain::Witness
                | CompareDomain::Tuple { .. } => {
                    text_shape = TupleTextShape::Mixed;
                }
                CompareDomain::TextSet | CompareDomain::NumberSet | CompareDomain::TupleSet(_) => {
                    return Err(QueryBuildError::InvalidExpression);
                }
            }
            Ok(item.expr)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let arity = Count(items.len());
    Ok(LoweredCmpVal {
        expr: CompareExpr::Tuple(items),
        domain: CompareDomain::Tuple { arity, text_shape },
    })
}

impl<'a> CompareCtx<'a, '_> {
    /// Resolve a relation schema index by name slice in O(1) time.
    pub(super) fn resolve_schema_index(
        &self,
        name: BuilderTextSlice<'_>,
    ) -> Result<Count, QueryBuildError> {
        match self.schemas.schema_index_map.get(&name) {
            Some(&idx) => Ok(idx),
            None => Err(QueryBuildError::InvalidRelation(QueryRelationName::from(
                name.0,
            ))),
        }
    }

    /// Resolve a column in a pre-indexed relation schema in O(1) time.
    pub(super) fn resolve_schema_column(
        &self,
        schema_idx: Count,
        column: &ColumnName,
    ) -> Result<IndexedColumn, QueryBuildError> {
        let Some(indexed) = self.schemas.indexed_schemas.get(schema_idx.0) else {
            return Err(QueryBuildError::InvalidColumn(ColumnName::from(
                column.as_ref(),
            )));
        };
        match indexed.columns_map.get(&BuilderTextSlice(column.as_ref())) {
            Some(&col) => Ok(col),
            None => Err(QueryBuildError::InvalidColumn(ColumnName::from(
                column.as_ref(),
            ))),
        }
    }

    /// Push a bound relation alias onto `self` updating the O(1) alias index.
    pub(super) fn push_binding(&mut self, alias: BuilderTextSlice<'a>, schema_idx: Count) {
        let binding_idx = Count(self.bindings.len());
        let prev_alias_slot = match self.alias_index_map.insert(alias, binding_idx) {
            Some(old) => PrevBindingSlot::Index(old),
            None => PrevBindingSlot::None,
        };
        self.bindings.push(BoundCompareTable {
            alias,
            schema_idx,
            prev_alias_slot,
        });
    }

    /// Pop the innermost bound relation alias from `self` updating the O(1) alias index.
    pub(super) fn pop_binding(&mut self) {
        if let Some(popped) = self.bindings.pop() {
            match popped.prev_alias_slot {
                PrevBindingSlot::Index(old) => {
                    self.alias_index_map.extend([(popped.alias, old)]);
                }
                PrevBindingSlot::None => {
                    let removed = self.alias_index_map.remove(&popped.alias);
                    debug_assert!(removed.is_some(), "popped alias must exist in alias map");
                }
            }
        }
    }

    /// Resolve `(alias, column)` into a `CompareColumnRef` in O(1) time using pre-indexed maps.
    pub(super) fn resolve_column_ref(
        &self,
        alias: &CaptureName,
        column: &ColumnName,
    ) -> Result<CompareColumnRef, QueryBuildError> {
        let alias_key = BuilderTextSlice(alias.as_ref());
        let Some(&binding_idx) = self.alias_index_map.get(&alias_key) else {
            return Err(QueryBuildError::UnboundCapture(CaptureName::from(
                alias.as_ref(),
            )));
        };
        let Some(bound) = self.bindings.get(binding_idx.0) else {
            return Err(QueryBuildError::UnboundCapture(CaptureName::from(
                alias.as_ref(),
            )));
        };
        let col = self.resolve_schema_column(bound.schema_idx, column)?;
        Ok(CompareColumnRef {
            binding: binding_idx,
            column: col.index,
            cell_type: col.cell_type,
        })
    }

    /// Iteratively lower one Stage-2 `CompareValueExpr` into `LoweredCmpVal`.
    pub(super) fn lower_compare_expr(
        &self,
        root: &CompareValueExpr,
    ) -> Result<LoweredCmpVal, QueryBuildError> {
        let mut work = Vec::with_capacity(8_usize);
        let mut out: Vec<LoweredCmpVal> = Vec::with_capacity(8_usize);
        work.push(CmpExprLowerWork::Visit(root));
        while let Some(step) = work.pop() {
            match step {
                CmpExprLowerWork::Visit(expr) => match expr {
                    CompareValueExpr::Column { alias, column } => {
                        let col = self.resolve_column_ref(alias, column)?;
                        out.push(LoweredCmpVal {
                            domain: cell_domain(col.cell_type),
                            expr: CompareExpr::Column(col),
                        });
                    }
                    CompareValueExpr::Text(lit) => out.push(LoweredCmpVal {
                        expr: CompareExpr::Text(WordText::from(lit.as_ref())),
                        domain: CompareDomain::TextLike,
                    }),
                    CompareValueExpr::Number(num) => out.push(LoweredCmpVal {
                        expr: CompareExpr::Number(Integer::from(i64::from(*num))),
                        domain: CompareDomain::Number,
                    }),
                    CompareValueExpr::TextSet(items) => {
                        out.push(LoweredCmpVal {
                            expr: CompareExpr::TextSet(
                                items.iter().map(|s| WordText::from(s.as_ref())).collect(),
                            ),
                            domain: CompareDomain::TextSet,
                        });
                    }
                    CompareValueExpr::NumberSet(items) => {
                        out.push(LoweredCmpVal {
                            expr: CompareExpr::NumberSet(
                                items.iter().map(|n| Integer::from(i64::from(*n))).collect(),
                            ),
                            domain: CompareDomain::NumberSet,
                        });
                    }
                    CompareValueExpr::Tuple(items) => {
                        if items.len() < 2_usize {
                            return Err(QueryBuildError::InvalidExpression);
                        }
                        work.push(CmpExprLowerWork::FinishTuple(Count(items.len())));
                        work.extend(items.iter().rev().map(CmpExprLowerWork::Visit));
                    }
                    CompareValueExpr::TupleSet(rows) => {
                        let arity = verify::validate_tuple_rows(rows)?;
                        out.push(LoweredCmpVal {
                            expr: CompareExpr::TupleSet(
                                rows.iter()
                                    .map(|row| {
                                        row.iter().map(|s| WordText::from(s.as_ref())).collect()
                                    })
                                    .collect(),
                            ),
                            domain: CompareDomain::TupleSet(arity),
                        });
                    }
                    CompareValueExpr::Lower(inner) => {
                        work.push(CmpExprLowerWork::FinishUnary(LowerCmpUnaryOp::Lower));
                        work.push(CmpExprLowerWork::Visit(inner));
                    }
                    CompareValueExpr::CharLen(inner) => {
                        work.push(CmpExprLowerWork::FinishUnary(LowerCmpUnaryOp::CharLen));
                        work.push(CmpExprLowerWork::Visit(inner));
                    }
                    CompareValueExpr::NaturalKey(inner) => {
                        work.push(CmpExprLowerWork::FinishUnary(LowerCmpUnaryOp::NaturalKey));
                        work.push(CmpExprLowerWork::Visit(inner));
                    }
                    CompareValueExpr::Capture(inner, pat) => {
                        work.push(CmpExprLowerWork::FinishUnaryText(
                            LowerCmpUnaryTextOp::Capture(BuilderTextSlice(pat.as_ref())),
                        ));
                        work.push(CmpExprLowerWork::Visit(inner));
                    }
                    CompareValueExpr::StripPrefix(inner, prefix) => {
                        work.push(CmpExprLowerWork::FinishUnaryText(
                            LowerCmpUnaryTextOp::StripPrefix(BuilderTextSlice(prefix.as_ref())),
                        ));
                        work.push(CmpExprLowerWork::Visit(inner));
                    }
                    CompareValueExpr::StripSuffix(inner, suffix) => {
                        work.push(CmpExprLowerWork::FinishUnaryText(
                            LowerCmpUnaryTextOp::StripSuffix(BuilderTextSlice(suffix.as_ref())),
                        ));
                        work.push(CmpExprLowerWork::Visit(inner));
                    }
                    CompareValueExpr::Concat(lhs, rhs) => {
                        work.push(CmpExprLowerWork::FinishBinary(LowerCmpBinaryOp::Concat));
                        work.push(CmpExprLowerWork::Visit(rhs));
                        work.push(CmpExprLowerWork::Visit(lhs));
                    }
                    CompareValueExpr::Add(lhs, rhs) => {
                        work.push(CmpExprLowerWork::FinishBinary(LowerCmpBinaryOp::Add));
                        work.push(CmpExprLowerWork::Visit(rhs));
                        work.push(CmpExprLowerWork::Visit(lhs));
                    }
                    CompareValueExpr::Subtract(lhs, rhs) => {
                        work.push(CmpExprLowerWork::FinishBinary(LowerCmpBinaryOp::Subtract));
                        work.push(CmpExprLowerWork::Visit(rhs));
                        work.push(CmpExprLowerWork::Visit(lhs));
                    }
                },
                CmpExprLowerWork::FinishTuple(count) => {
                    let Some(base) = out.len().checked_sub(count.0) else {
                        return Err(QueryBuildError::InvalidExpression);
                    };
                    let built = collect_cmp_tuple(out.drain(base..))?;
                    out.push(built);
                }
                CmpExprLowerWork::FinishUnary(op) => {
                    let Some(inner) = out.pop() else {
                        return Err(QueryBuildError::InvalidExpression);
                    };
                    out.push(finish_cmp_unary(op, inner)?);
                }
                CmpExprLowerWork::FinishUnaryText(op) => {
                    let Some(inner) = out.pop() else {
                        return Err(QueryBuildError::InvalidExpression);
                    };
                    out.push(finish_cmp_unary_text(op, inner)?);
                }
                CmpExprLowerWork::FinishBinary(op) => {
                    let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) else {
                        return Err(QueryBuildError::InvalidExpression);
                    };
                    out.push(finish_cmp_binary(op, lhs, rhs)?);
                }
            }
        }
        match out.pop() {
            Some(built) => Ok(built),
            None => Err(QueryBuildError::InvalidExpression),
        }
    }
}
