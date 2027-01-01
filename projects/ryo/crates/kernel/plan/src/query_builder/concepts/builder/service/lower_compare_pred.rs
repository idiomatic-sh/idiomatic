//! Iterative Stage-2 `ComparePredSpec` lowering into canonical `ComparePredicate`.

use super::super::super::super::errors::QueryBuildError;
use super::super::super::super::schema::{CompareDistinctSpec, ComparePredSpec};
use super::super::types::{
    BuilderTextSlice, CmpPredLowerWork, CompareCtx, CompareDomain, LoweredCmpVal, TupleTextShape,
};
use super::{lower_compare_expr, lower_filters};
use crate::compare_plan::types::{
    CompareComparison, CompareDistinct, CompareExpr, ComparePredicate,
};
use crate::pattern_plan::types::Comparison;
use ryo_relations::description::types::WordText;

/// Validate one lowered Stage-2 scalar comparison pair and build `CompareComparison`.
fn check_cmp_comparison(
    left: LoweredCmpVal,
    operator: Comparison,
    right: LoweredCmpVal,
) -> Result<CompareComparison, QueryBuildError> {
    let legal = match operator {
        Comparison::Equal | Comparison::Unequal => match (left.domain, right.domain) {
            (CompareDomain::TextLike, CompareDomain::TextLike)
            | (CompareDomain::Number, CompareDomain::Number)
            | (CompareDomain::Span, CompareDomain::Span)
            | (CompareDomain::Witness, CompareDomain::Witness) => true,
            (
                CompareDomain::Tuple {
                    arity: lhs_arity, ..
                },
                CompareDomain::Tuple {
                    arity: rhs_arity, ..
                },
            ) => lhs_arity == rhs_arity,
            (
                CompareDomain::TextLike
                | CompareDomain::Number
                | CompareDomain::Span
                | CompareDomain::Witness
                | CompareDomain::Tuple { .. }
                | CompareDomain::TextSet
                | CompareDomain::NumberSet
                | CompareDomain::TupleSet(_),
                _,
            ) => false,
        },
        Comparison::Less | Comparison::AtMost | Comparison::Greater | Comparison::AtLeast => {
            match (left.domain, right.domain) {
                (CompareDomain::TextLike, CompareDomain::TextLike)
                | (CompareDomain::Number, CompareDomain::Number) => true,
                (
                    CompareDomain::Tuple {
                        arity: lhs_arity, ..
                    },
                    CompareDomain::Tuple {
                        arity: rhs_arity, ..
                    },
                ) => lhs_arity == rhs_arity,
                (
                    CompareDomain::TextLike
                    | CompareDomain::Number
                    | CompareDomain::Span
                    | CompareDomain::Witness
                    | CompareDomain::Tuple { .. }
                    | CompareDomain::TextSet
                    | CompareDomain::NumberSet
                    | CompareDomain::TupleSet(_),
                    _,
                ) => false,
            }
        }
        Comparison::Matches | Comparison::Excludes => {
            left.domain == CompareDomain::TextLike
                && right.domain == CompareDomain::TextLike
                && matches!(right.expr, CompareExpr::Text(_))
        }
        Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith => {
            left.domain == CompareDomain::TextLike && right.domain == CompareDomain::TextLike
        }
        Comparison::Glob | Comparison::NotGlob => {
            left.domain == CompareDomain::TextLike
                && ((right.domain == CompareDomain::TextLike
                    && matches!(right.expr, CompareExpr::Text(_)))
                    || right.domain == CompareDomain::TextSet)
        }
        Comparison::In | Comparison::NotIn => match (left.domain, right.domain) {
            (CompareDomain::TextLike, CompareDomain::TextSet)
            | (CompareDomain::Number, CompareDomain::NumberSet) => true,
            (
                CompareDomain::Tuple {
                    arity: lhs_arity,
                    text_shape: TupleTextShape::AllText,
                },
                CompareDomain::TupleSet(rhs_arity),
            ) => lhs_arity == rhs_arity,
            (
                CompareDomain::TextLike
                | CompareDomain::Number
                | CompareDomain::Span
                | CompareDomain::Witness
                | CompareDomain::Tuple { .. }
                | CompareDomain::TextSet
                | CompareDomain::NumberSet
                | CompareDomain::TupleSet(_),
                _,
            ) => false,
        },
    };
    if !legal {
        return Err(QueryBuildError::InvalidExpression);
    }
    Ok(CompareComparison {
        left_expr: left.expr,
        operator,
        right_expr: right.expr,
    })
}

impl<'a> CompareCtx<'a, '_> {
    /// Iteratively lower one Stage-2 `ComparePredSpec` into canonical `ComparePredicate`.
    pub(super) fn lower_compare_pred(
        &mut self,
        root: &'a ComparePredSpec,
    ) -> Result<ComparePredicate, QueryBuildError> {
        let mut work = Vec::with_capacity(8_usize);
        let mut out: Vec<ComparePredicate> = Vec::with_capacity(8_usize);
        work.push(CmpPredLowerWork::Visit(root));
        while let Some(step) = work.pop() {
            match step {
                CmpPredLowerWork::Visit(pred) => match pred {
                    ComparePredSpec::True => out.push(ComparePredicate::True),
                    ComparePredSpec::And(lhs, rhs) => {
                        work.push(CmpPredLowerWork::FinishAnd);
                        work.push(CmpPredLowerWork::Visit(rhs));
                        work.push(CmpPredLowerWork::Visit(lhs));
                    }
                    ComparePredSpec::Or(lhs, rhs) => {
                        work.push(CmpPredLowerWork::FinishOr);
                        work.push(CmpPredLowerWork::Visit(rhs));
                        work.push(CmpPredLowerWork::Visit(lhs));
                    }
                    ComparePredSpec::Compare {
                        left,
                        comparison,
                        right,
                    } => {
                        let l = self.lower_compare_expr(left)?;
                        let r = self.lower_compare_expr(right)?;
                        let cmp =
                            check_cmp_comparison(l, lower_filters::lower_fact_cmp(*comparison), r)?;
                        out.push(ComparePredicate::Compare(cmp));
                    }
                    ComparePredSpec::NotExists { binding, predicate } => {
                        work.push(CmpPredLowerWork::FinishNotExists(BuilderTextSlice(
                            binding.relation.as_ref(),
                        )));
                        work.push(CmpPredLowerWork::Visit(predicate));
                        work.push(CmpPredLowerWork::PushSubqueryBinding(binding));
                    }
                    ComparePredSpec::Exists { binding, predicate } => {
                        work.push(CmpPredLowerWork::FinishExists(BuilderTextSlice(
                            binding.relation.as_ref(),
                        )));
                        work.push(CmpPredLowerWork::Visit(predicate));
                        work.push(CmpPredLowerWork::PushSubqueryBinding(binding));
                    }
                    ComparePredSpec::Count {
                        binding,
                        distinct,
                        predicate,
                        comparison,
                        rhs,
                    } => {
                        let schema_idx =
                            self.resolve_schema_index(BuilderTextSlice(binding.relation.as_ref()))?;
                        let lowered_distinct = match distinct {
                            CompareDistinctSpec::AllRows => CompareDistinct::AllRows,
                            CompareDistinctSpec::DistinctColumn(col) => {
                                let found = self.resolve_schema_column(schema_idx, col)?;
                                CompareDistinct::Column(found.index)
                            }
                        };
                        let lowered_rhs = self.lower_compare_expr(rhs)?;
                        if lowered_rhs.domain != CompareDomain::Number {
                            return Err(QueryBuildError::InvalidExpression);
                        }
                        work.push(CmpPredLowerWork::FinishCount {
                            relation: BuilderTextSlice(binding.relation.as_ref()),
                            distinct: lowered_distinct,
                            comparison: *comparison,
                            rhs: lowered_rhs.expr,
                        });
                        work.push(CmpPredLowerWork::Visit(predicate));
                        work.push(CmpPredLowerWork::PushSubqueryBinding(binding));
                    }
                    ComparePredSpec::Cyclic {
                        edge_relation,
                        src_column,
                        dst_column,
                        from_expr,
                        to_expr,
                    } => {
                        let schema_idx =
                            self.resolve_schema_index(BuilderTextSlice(edge_relation.as_ref()))?;
                        let src_col = self.resolve_schema_column(schema_idx, src_column)?;
                        let dst_col = self.resolve_schema_column(schema_idx, dst_column)?;
                        let from_lowered = self.lower_compare_expr(from_expr)?;
                        let to_lowered = self.lower_compare_expr(to_expr)?;
                        let dom = lower_compare_expr::cell_domain(src_col.cell_type);
                        if dom != lower_compare_expr::cell_domain(dst_col.cell_type)
                            || from_lowered.domain != dom
                            || to_lowered.domain != dom
                        {
                            return Err(QueryBuildError::InvalidExpression);
                        }
                        out.push(ComparePredicate::Cyclic {
                            edge_relation: WordText::from(edge_relation.as_ref()),
                            src_column: src_col.index,
                            dst_column: dst_col.index,
                            from_expr: from_lowered.expr,
                            to_expr: to_lowered.expr,
                        });
                    }
                    ComparePredSpec::ReachableCount {
                        edge_relation,
                        src_column,
                        dst_column,
                        from_expr,
                        comparison,
                        rhs,
                    } => {
                        let schema_idx =
                            self.resolve_schema_index(BuilderTextSlice(edge_relation.as_ref()))?;
                        let src_col = self.resolve_schema_column(schema_idx, src_column)?;
                        let dst_col = self.resolve_schema_column(schema_idx, dst_column)?;
                        let from_lowered = self.lower_compare_expr(from_expr)?;
                        let rhs_lowered = self.lower_compare_expr(rhs)?;
                        let dom = lower_compare_expr::cell_domain(src_col.cell_type);
                        if dom != lower_compare_expr::cell_domain(dst_col.cell_type)
                            || from_lowered.domain != dom
                            || rhs_lowered.domain != CompareDomain::Number
                        {
                            return Err(QueryBuildError::InvalidExpression);
                        }
                        out.push(ComparePredicate::ReachableCount {
                            edge_relation: WordText::from(edge_relation.as_ref()),
                            src_column: src_col.index,
                            dst_column: dst_col.index,
                            from_expr: from_lowered.expr,
                            comparison: lower_filters::lower_order_cmp(*comparison),
                            rhs: rhs_lowered.expr,
                        });
                    }
                },
                CmpPredLowerWork::PushSubqueryBinding(binding) => {
                    let schema_idx =
                        self.resolve_schema_index(BuilderTextSlice(binding.relation.as_ref()))?;
                    self.push_binding(BuilderTextSlice(binding.alias.as_ref()), schema_idx);
                }
                CmpPredLowerWork::FinishAnd => {
                    let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) else {
                        return Err(QueryBuildError::InvalidExpression);
                    };
                    out.push(ComparePredicate::And(Box::new(lhs), Box::new(rhs)));
                }
                CmpPredLowerWork::FinishOr => {
                    let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) else {
                        return Err(QueryBuildError::InvalidExpression);
                    };
                    out.push(ComparePredicate::Or(Box::new(lhs), Box::new(rhs)));
                }
                CmpPredLowerWork::FinishNotExists(relation) => {
                    self.pop_binding();
                    let Some(inner) = out.pop() else {
                        return Err(QueryBuildError::InvalidExpression);
                    };
                    out.push(ComparePredicate::NotExists {
                        relation: WordText::from(relation.0),
                        predicate: Box::new(inner),
                    });
                }
                CmpPredLowerWork::FinishExists(relation) => {
                    self.pop_binding();
                    let Some(inner) = out.pop() else {
                        return Err(QueryBuildError::InvalidExpression);
                    };
                    out.push(ComparePredicate::Exists {
                        relation: WordText::from(relation.0),
                        predicate: Box::new(inner),
                    });
                }
                CmpPredLowerWork::FinishCount {
                    relation,
                    distinct,
                    comparison,
                    rhs,
                } => {
                    self.pop_binding();
                    let Some(inner) = out.pop() else {
                        return Err(QueryBuildError::InvalidExpression);
                    };
                    out.push(ComparePredicate::Count {
                        relation: WordText::from(relation.0),
                        distinct,
                        predicate: Box::new(inner),
                        comparison: lower_filters::lower_order_cmp(comparison),
                        rhs,
                    });
                }
            }
        }
        match out.pop() {
            Some(built) => Ok(built),
            None => Err(QueryBuildError::InvalidExpression),
        }
    }
}
