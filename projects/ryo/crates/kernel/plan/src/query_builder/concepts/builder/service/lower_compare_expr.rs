//! Iterative Stage-2 `CompareValueExpr` lowering and Stage-1 extract column lowering with O(1) schema/binding indexing.

use super::super::super::super::errors::QueryBuildError;
use super::super::super::super::types::{
    ColumnName, CompareValueExpr, ExtractCellExpr, ExtractClauseSpec, FactExpr, QueryCaptureName,
    QueryRelationName,
};
use super::super::types::{
    BoundCompareTable, BuilderTextSlice, CmpExprLowerWork, CompareCtx, CompareDomain,
    IndexedColumn, IndexedSchema, LowerCmpBinaryOp, LowerCmpUnaryOp, LowerCmpUnaryTextOp,
    LoweredCmpVal, LoweredExtractCell, PrevBindingSlot, SlotTable,
};
use super::verify;
use crate::compare_plan::types::{
    CompareCellType, CompareColumnRef, CompareExpr, ExtractExpr, RelationSchema,
};
use crate::pattern_lower::types::ScalarDomain;
use crate::pattern_plan::types::{MatchProperty, MatchValue};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::WordText;
use ryo_relations::description::types::{PropertySupport, ProviderCapabilities};
use ryo_relations::table::types::Count;

/// Map Stage-2 `CompareCellType` into `CompareDomain`.
pub(super) const fn cell_domain(cell: CompareCellType) -> CompareDomain {
    match cell {
        CompareCellType::Text | CompareCellType::File => CompareDomain::TextLike,
        CompareCellType::Number => CompareDomain::Number,
        CompareCellType::Span => CompareDomain::Span,
    }
}

/// Build a `CompareCtx` with O(1) relation-name, column-name, and binding-alias lookup tables.
pub(super) fn build_compare_ctx<'a>(
    schemas: &'a [RelationSchema],
    binding_capacity: Count,
) -> CompareCtx<'a> {
    let mut schema_index_map = FxHashMap::with_capacity_and_hasher(schemas.len(), FxBuildHasher);
    let indexed_schemas: Vec<IndexedSchema<'a>> = schemas
        .iter()
        .enumerate()
        .map(|(schema_idx, schema)| {
            schema_index_map.extend([(BuilderTextSlice(schema.name.as_ref()), Count(schema_idx))]);
            let columns_map: FxHashMap<BuilderTextSlice<'a>, IndexedColumn> = schema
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
    CompareCtx {
        indexed_schemas,
        schema_index_map,
        bindings: Vec::with_capacity(binding_capacity.0),
        alias_index_map: FxHashMap::with_capacity_and_hasher(binding_capacity.0, FxBuildHasher),
    }
}

/// Collect all borrowed logical capture slices referenced by one `FactExpr`.
fn collect_expr_captures<'a>(expr: &'a FactExpr) -> Vec<BuilderTextSlice<'a>> {
    let mut out = Vec::with_capacity(4_usize);
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        match cur {
            FactExpr::Read(cap, _)
            | FactExpr::LeadingGap(cap)
            | FactExpr::TrailingGap(cap)
            | FactExpr::AncestorCount(cap, _)
            | FactExpr::ChildCount(cap, _) => out.push(BuilderTextSlice(cap.as_ref())),
            FactExpr::Between(a, b) => {
                out.push(BuilderTextSlice(a.as_ref()));
                out.push(BuilderTextSlice(b.as_ref()));
            }
            FactExpr::Tuple(items) => stack.extend(items.iter().rev()),
            FactExpr::Concat(lhs, rhs) | FactExpr::Add(lhs, rhs) | FactExpr::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            FactExpr::StripPrefix(inner, _)
            | FactExpr::StripSuffix(inner, _)
            | FactExpr::Lower(inner)
            | FactExpr::NaturalKey(inner)
            | FactExpr::CharLen(inner)
            | FactExpr::CountMatches(inner, _)
            | FactExpr::DistinctMatches(inner, _)
            | FactExpr::FirstInFile(inner)
            | FactExpr::PrevInFile(inner)
            | FactExpr::PriorCountInFile(inner)
            | FactExpr::CountInFile(inner) => stack.push(inner),
            FactExpr::Path(_)
            | FactExpr::Text(_)
            | FactExpr::TextSet(_)
            | FactExpr::TupleSet(_)
            | FactExpr::Number(_)
            | FactExpr::Maximum(_)
            | FactExpr::DistinctCount(_) => {}
        }
    }
    out
}

/// Collect all borrowed capture slices referenced by an extract column list.
pub(super) fn collect_extract_column_slots(spec: &ExtractClauseSpec) -> Vec<BuilderTextSlice<'_>> {
    spec.columns
        .iter()
        .flat_map(|col| match &col.expr {
            ExtractCellExpr::Scalar(expr) => collect_expr_captures(expr),
            ExtractCellExpr::SlotSpan(cap) => vec![BuilderTextSlice(cap.as_ref())],
            ExtractCellExpr::HullSpan(a, b) => {
                vec![BuilderTextSlice(a.as_ref()), BuilderTextSlice(b.as_ref())]
            }
        })
        .collect()
}

/// Verify that a Stage-1 extract scalar expression is supported and uses only provider-supported properties.
fn verify_extract_scalar(
    val: &MatchValue,
    capabilities: ProviderCapabilities,
) -> Result<(), QueryBuildError> {
    let mut stack = vec![val];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::Read(_, MatchProperty::Fact(prop)) => {
                if capabilities.supported_properties[*prop] == PropertySupport::Unsupported {
                    return Err(QueryBuildError::UnsupportedProperty(*prop));
                }
            }
            MatchValue::Path(_)
            | MatchValue::ByteSet(_)
            | MatchValue::Tuple(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_)
            | MatchValue::FirstInFile(_)
            | MatchValue::PrevInFile(_)
            | MatchValue::PriorCountInFile(_)
            | MatchValue::CountInFile(_) => return Err(QueryBuildError::InvalidExpression),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::CountMatches(inner, _)
            | MatchValue::DistinctMatches(inner, _) => stack.push(inner),
            MatchValue::Bytes(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..) => {}
        }
    }
    Ok(())
}

impl<'a> SlotTable<'a> {
    /// Lower one Stage-1 extract column expression into `LoweredExtractCell`.
    pub(super) fn lower_extract_column(
        &mut self,
        expr: &'a ExtractCellExpr,
        initial_slots: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<LoweredExtractCell, QueryBuildError> {
        match expr {
            ExtractCellExpr::SlotSpan(cap) => {
                let Some(&slot) = self.index_by_name.get(&BuilderTextSlice(cap.as_ref())) else {
                    return Err(QueryBuildError::UnboundCapture(QueryCaptureName::from(
                        cap.as_ref(),
                    )));
                };
                Ok(LoweredExtractCell {
                    cell_type: CompareCellType::Span,
                    expr: ExtractExpr::SlotSpan(slot),
                })
            }
            ExtractCellExpr::HullSpan(a, b) => {
                let Some(&sa) = self.index_by_name.get(&BuilderTextSlice(a.as_ref())) else {
                    return Err(QueryBuildError::UnboundCapture(QueryCaptureName::from(
                        a.as_ref(),
                    )));
                };
                let Some(&sb) = self.index_by_name.get(&BuilderTextSlice(b.as_ref())) else {
                    return Err(QueryBuildError::UnboundCapture(QueryCaptureName::from(
                        b.as_ref(),
                    )));
                };
                Ok(LoweredExtractCell {
                    cell_type: CompareCellType::Span,
                    expr: ExtractExpr::HullSpan(sa, sb),
                })
            }
            ExtractCellExpr::Scalar(scalar) => {
                let lowered = self.lower_fact_expr(scalar)?;
                if self.names.len() != initial_slots.0 {
                    return Err(QueryBuildError::InvalidExpression);
                }
                verify_extract_scalar(&lowered.value, capabilities)?;
                let cell_type = match lowered.domain {
                    ScalarDomain::Number => CompareCellType::Number,
                    ScalarDomain::Text => {
                        if matches!(lowered.value, MatchValue::Read(_, MatchProperty::File)) {
                            CompareCellType::File
                        } else {
                            CompareCellType::Text
                        }
                    }
                    ScalarDomain::Expression | ScalarDomain::Tuple(_) => {
                        return Err(QueryBuildError::InvalidExpression);
                    }
                };
                Ok(LoweredExtractCell {
                    cell_type,
                    expr: ExtractExpr::Scalar(lowered.value),
                })
            }
        }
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

impl<'a> CompareCtx<'a> {
    /// Resolve a relation schema index by name slice in O(1) time.
    pub(super) fn resolve_schema_index(
        &self,
        name: BuilderTextSlice<'_>,
    ) -> Result<Count, QueryBuildError> {
        match self.schema_index_map.get(&name) {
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
        let Some(indexed) = self.indexed_schemas.get(schema_idx.0) else {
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
                    debug_assert!(removed.is_some());
                }
            }
        }
    }

    /// Resolve `(alias, column)` into a `CompareColumnRef` in O(1) time using pre-indexed maps.
    pub(super) fn resolve_column_ref(
        &self,
        alias: &QueryCaptureName,
        column: &ColumnName,
    ) -> Result<CompareColumnRef, QueryBuildError> {
        let alias_key = BuilderTextSlice(alias.as_ref());
        let Some(&binding_idx) = self.alias_index_map.get(&alias_key) else {
            return Err(QueryBuildError::UnboundCapture(QueryCaptureName::from(
                alias.as_ref(),
            )));
        };
        let Some(bound) = self.bindings.get(binding_idx.0) else {
            return Err(QueryBuildError::UnboundCapture(QueryCaptureName::from(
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
                        if items.is_empty() {
                            return Err(QueryBuildError::InvalidExpression);
                        }
                        out.push(LoweredCmpVal {
                            expr: CompareExpr::TextSet(
                                items.iter().map(|s| WordText::from(s.as_ref())).collect(),
                            ),
                            domain: CompareDomain::TextLike,
                        });
                    }
                    CompareValueExpr::NumberSet(items) => {
                        if items.is_empty() {
                            return Err(QueryBuildError::InvalidExpression);
                        }
                        out.push(LoweredCmpVal {
                            expr: CompareExpr::NumberSet(
                                items.iter().map(|n| Integer::from(i64::from(*n))).collect(),
                            ),
                            domain: CompareDomain::Number,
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
                                    .map(|r| r.iter().map(|s| WordText::from(s.as_ref())).collect())
                                    .collect(),
                            ),
                            domain: CompareDomain::Tuple(arity),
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
                    let base = out.len().saturating_sub(count.0);
                    let items: Vec<CompareExpr> = out.drain(base..).map(|v| v.expr).collect();
                    out.push(LoweredCmpVal {
                        expr: CompareExpr::Tuple(items),
                        domain: CompareDomain::Tuple(count),
                    });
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
