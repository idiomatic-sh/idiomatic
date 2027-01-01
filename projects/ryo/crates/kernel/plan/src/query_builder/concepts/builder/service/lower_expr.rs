//! Iterative Stage-1 `FactExpr`, `FactSeries`, `FactCondition`, and `FactDisjunction` lowering.

use super::super::super::super::errors::QueryBuildError;
use super::super::super::super::types::CaptureName;
use super::super::super::super::types::{FactCondition, FactExpr};
use super::super::super::super::types::{FactDisjunction, FactSeries};
use super::super::types::{
    BuilderTextSlice, FactDomain, FactLowerWork, LowerBinaryFactOp, LowerBinarySeriesOp,
    LowerSeriesWrapOp, LowerUnaryFactOp, LoweredFactSeries, LoweredFactVal, SlotTable,
    TupleTextShape,
};
use super::{lower_filters, verify};
use crate::pattern_lower::types::ScalarDomain;
use crate::pattern_plan::types::{
    Comparison, MatchCondition, MatchElement, MatchValue, OrBranches, Series,
};
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;
use std::vec::Drain;

/// Convert a property `ScalarDomain` into a Stage-1 `FactDomain`.
const fn scalar_to_fact_domain(domain: ScalarDomain) -> FactDomain {
    match domain {
        ScalarDomain::Expression => FactDomain::Expression,
        ScalarDomain::Text => FactDomain::Text,
        ScalarDomain::Number => FactDomain::Number,
        ScalarDomain::Tuple(arity) => FactDomain::Tuple {
            arity,
            text_shape: TupleTextShape::Mixed,
        },
    }
}

/// Validate and assemble a Stage-1 `MatchValue::Tuple` from drained child expressions.
fn collect_fact_tuple(
    drained: Drain<'_, LoweredFactVal>,
) -> Result<LoweredFactVal, QueryBuildError> {
    let mut text_shape = TupleTextShape::AllText;
    let items: Vec<MatchValue> = drained
        .map(|item| {
            match item.domain {
                FactDomain::Text => {}
                FactDomain::Number | FactDomain::Tuple { .. } => {
                    text_shape = TupleTextShape::Mixed;
                }
                FactDomain::Expression | FactDomain::TextSet | FactDomain::TupleSet(_) => {
                    return Err(QueryBuildError::InvalidExpression);
                }
            }
            Ok(item.value)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let arity = Count(items.len());
    Ok(LoweredFactVal {
        value: MatchValue::Tuple(items),
        domain: FactDomain::Tuple { arity, text_shape },
    })
}

/// Apply a finished unary `FactExpr` operator with O(1) compile-time domain validation.
fn finish_unary_fact(
    op: &LowerUnaryFactOp<'_>,
    inner: LoweredFactVal,
) -> Result<LoweredFactVal, QueryBuildError> {
    let is_set = matches!(inner.domain, FactDomain::TextSet | FactDomain::TupleSet(_));
    match op {
        LowerUnaryFactOp::StripPrefix(prefix) if inner.domain == FactDomain::Text => {
            Ok(LoweredFactVal {
                value: MatchValue::StripPrefix(Box::new(inner.value), WordText::from(prefix.0)),
                domain: FactDomain::Text,
            })
        }
        LowerUnaryFactOp::StripSuffix(suffix) if inner.domain == FactDomain::Text => {
            Ok(LoweredFactVal {
                value: MatchValue::StripSuffix(Box::new(inner.value), WordText::from(suffix.0)),
                domain: FactDomain::Text,
            })
        }
        LowerUnaryFactOp::Lower if inner.domain == FactDomain::Text => Ok(LoweredFactVal {
            value: MatchValue::Lower(Box::new(inner.value)),
            domain: FactDomain::Text,
        }),
        LowerUnaryFactOp::NaturalKey if inner.domain == FactDomain::Text => Ok(LoweredFactVal {
            value: MatchValue::NaturalKey(Box::new(inner.value)),
            domain: FactDomain::Text,
        }),
        LowerUnaryFactOp::CharLen if inner.domain == FactDomain::Text => Ok(LoweredFactVal {
            value: MatchValue::CharLen(Box::new(inner.value)),
            domain: FactDomain::Number,
        }),
        LowerUnaryFactOp::CountMatches(pat) if inner.domain == FactDomain::Text => {
            Ok(LoweredFactVal {
                value: MatchValue::CountMatches(Box::new(inner.value), WordText::from(pat.0)),
                domain: FactDomain::Number,
            })
        }
        LowerUnaryFactOp::DistinctMatches(pat) if inner.domain == FactDomain::Text => {
            Ok(LoweredFactVal {
                value: MatchValue::DistinctMatches(Box::new(inner.value), WordText::from(pat.0)),
                domain: FactDomain::Number,
            })
        }
        LowerUnaryFactOp::FirstInFile if !is_set => Ok(LoweredFactVal {
            value: MatchValue::FirstInFile(Box::new(inner.value)),
            domain: inner.domain,
        }),
        LowerUnaryFactOp::PrevInFile if !is_set => Ok(LoweredFactVal {
            value: MatchValue::PrevInFile(Box::new(inner.value)),
            domain: inner.domain,
        }),
        LowerUnaryFactOp::PriorCountInFile if !is_set => Ok(LoweredFactVal {
            value: MatchValue::PriorCountInFile(Box::new(inner.value)),
            domain: FactDomain::Number,
        }),
        LowerUnaryFactOp::CountInFile if !is_set => Ok(LoweredFactVal {
            value: MatchValue::CountInFile(Box::new(inner.value)),
            domain: FactDomain::Number,
        }),
        LowerUnaryFactOp::StripPrefix(_)
        | LowerUnaryFactOp::StripSuffix(_)
        | LowerUnaryFactOp::Lower
        | LowerUnaryFactOp::NaturalKey
        | LowerUnaryFactOp::CharLen
        | LowerUnaryFactOp::CountMatches(_)
        | LowerUnaryFactOp::DistinctMatches(_)
        | LowerUnaryFactOp::FirstInFile
        | LowerUnaryFactOp::PrevInFile
        | LowerUnaryFactOp::PriorCountInFile
        | LowerUnaryFactOp::CountInFile => Err(QueryBuildError::InvalidExpression),
    }
}

/// Apply a finished binary `FactExpr` operator with O(1) compile-time domain validation.
fn finish_binary_fact(
    op: LowerBinaryFactOp,
    lhs: LoweredFactVal,
    rhs: LoweredFactVal,
) -> Result<LoweredFactVal, QueryBuildError> {
    match op {
        LowerBinaryFactOp::Concat => {
            if lhs.domain != FactDomain::Text || rhs.domain != FactDomain::Text {
                return Err(QueryBuildError::InvalidExpression);
            }
            Ok(LoweredFactVal {
                value: MatchValue::Concat(Box::new(lhs.value), Box::new(rhs.value)),
                domain: FactDomain::Text,
            })
        }
        LowerBinaryFactOp::Add => {
            if lhs.domain != FactDomain::Number || rhs.domain != FactDomain::Number {
                return Err(QueryBuildError::InvalidExpression);
            }
            Ok(LoweredFactVal {
                value: MatchValue::Add(Box::new(lhs.value), Box::new(rhs.value)),
                domain: FactDomain::Number,
            })
        }
        LowerBinaryFactOp::Subtract => {
            if lhs.domain != FactDomain::Number || rhs.domain != FactDomain::Number {
                return Err(QueryBuildError::InvalidExpression);
            }
            Ok(LoweredFactVal {
                value: MatchValue::Subtract(Box::new(lhs.value), Box::new(rhs.value)),
                domain: FactDomain::Number,
            })
        }
    }
}

impl<'a> SlotTable<'a> {
    /// Allocate or fetch the dense slot index for a logical capture name.
    pub(super) fn alloc_slot(&mut self, name: &'a CaptureName) -> Count {
        let key = BuilderTextSlice(name.as_ref());
        if let Some(&existing) = self.index_by_name.get(&key) {
            return existing;
        }
        let idx = Count(self.names.len());
        self.names.push(WordText::from(name.as_ref()));
        self.index_by_name.extend([(key, idx)]);
        idx
    }

    /// Ensure a logical capture name slice has a dense slot allocated.
    pub(super) fn record_slot(&mut self, key: BuilderTextSlice<'a>) {
        if !self.index_by_name.contains_key(&key) {
            let idx = Count(self.names.len());
            self.names.push(WordText::from(key.0));
            self.index_by_name.extend([(key, idx)]);
        }
    }

    /// Pop scoped visible captures back to `mark`.
    pub(super) fn pop_visible_to(&mut self, mark: Count) {
        for key in self.visible_undo.drain(mark.0..) {
            let removed = self.visible.remove(&key);
            debug_assert!(removed.is_some(), "undo entry must exist in visible map");
        }
    }

    /// Iteratively lower one typed `FactExpr` into `LoweredFactVal` with O(1) domain propagation.
    pub(super) fn lower_fact_expr(
        &mut self,
        root: &'a FactExpr,
    ) -> Result<LoweredFactVal, QueryBuildError> {
        let mut work = Vec::with_capacity(8_usize);
        let mut vals: Vec<LoweredFactVal> = Vec::with_capacity(8_usize);
        let mut series_out: Vec<LoweredFactSeries> = Vec::with_capacity(4_usize);
        work.push(FactLowerWork::VisitExpr(root));
        while let Some(step) = work.pop() {
            match step {
                FactLowerWork::VisitExpr(expr) => match expr {
                    FactExpr::Path(spec) => {
                        let bound = verify::lower_path_query(spec, self.vocab_index)?;
                        vals.push(LoweredFactVal {
                            value: MatchValue::Path(bound),
                            domain: FactDomain::Number,
                        });
                    }
                    FactExpr::Text(text) => vals.push(LoweredFactVal {
                        value: MatchValue::Bytes(WordText::from(text.as_ref())),
                        domain: FactDomain::Text,
                    }),
                    FactExpr::TextSet(items) => {
                        if items.is_empty() {
                            return Err(QueryBuildError::InvalidExpression);
                        }
                        vals.push(LoweredFactVal {
                            value: MatchValue::ByteSet(
                                items.iter().map(|s| WordText::from(s.as_ref())).collect(),
                            ),
                            domain: FactDomain::TextSet,
                        });
                    }
                    FactExpr::Tuple(items) => {
                        if items.len() < 2_usize {
                            return Err(QueryBuildError::InvalidExpression);
                        }
                        work.push(FactLowerWork::FinishTuple(Count(items.len())));
                        work.extend(items.iter().rev().map(FactLowerWork::VisitExpr));
                    }
                    FactExpr::TupleSet(rows) => {
                        let arity = verify::validate_tuple_rows(rows)?;
                        vals.push(LoweredFactVal {
                            value: MatchValue::TupleSet(
                                rows.iter()
                                    .map(|row| {
                                        row.iter().map(|s| WordText::from(s.as_ref())).collect()
                                    })
                                    .collect(),
                            ),
                            domain: FactDomain::TupleSet(arity),
                        });
                    }
                    FactExpr::Number(num) => vals.push(LoweredFactVal {
                        value: MatchValue::Number(Integer::from(i64::from(*num))),
                        domain: FactDomain::Number,
                    }),
                    FactExpr::Read(cap, prop) => {
                        let slot = self.alloc_slot(cap);
                        vals.push(LoweredFactVal {
                            value: MatchValue::Read(slot, lower_filters::lower_property(*prop)),
                            domain: scalar_to_fact_domain(lower_filters::fact_property_domain(
                                *prop,
                            )),
                        });
                    }
                    FactExpr::Between(a, b) => {
                        let sa = self.alloc_slot(a);
                        let sb = self.alloc_slot(b);
                        vals.push(LoweredFactVal {
                            value: MatchValue::Between(sa, sb),
                            domain: FactDomain::Text,
                        });
                    }
                    FactExpr::LeadingGap(cap) => {
                        let slot = self.alloc_slot(cap);
                        vals.push(LoweredFactVal {
                            value: MatchValue::LeadingGap(slot),
                            domain: FactDomain::Text,
                        });
                    }
                    FactExpr::TrailingGap(cap) => {
                        let slot = self.alloc_slot(cap);
                        vals.push(LoweredFactVal {
                            value: MatchValue::TrailingGap(slot),
                            domain: FactDomain::Text,
                        });
                    }
                    FactExpr::AncestorCount(cap, kinds) => {
                        let slot = self.alloc_slot(cap);
                        let resolved = verify::resolve_kind_list_sorted(
                            self.vocab_index,
                            MatchElement::Node,
                            kinds,
                        )?;
                        vals.push(LoweredFactVal {
                            value: MatchValue::AncestorCount(slot, resolved),
                            domain: FactDomain::Number,
                        });
                    }
                    FactExpr::ChildCount(cap, kinds) => {
                        let slot = self.alloc_slot(cap);
                        let resolved = verify::resolve_kind_list_sorted(
                            self.vocab_index,
                            MatchElement::Node,
                            kinds,
                        )?;
                        vals.push(LoweredFactVal {
                            value: MatchValue::ChildCount(slot, resolved),
                            domain: FactDomain::Number,
                        });
                    }
                    FactExpr::StripPrefix(inner, prefix) => {
                        work.push(FactLowerWork::FinishUnary(LowerUnaryFactOp::StripPrefix(
                            BuilderTextSlice(prefix.as_ref()),
                        )));
                        work.push(FactLowerWork::VisitExpr(inner));
                    }
                    FactExpr::StripSuffix(inner, suffix) => {
                        work.push(FactLowerWork::FinishUnary(LowerUnaryFactOp::StripSuffix(
                            BuilderTextSlice(suffix.as_ref()),
                        )));
                        work.push(FactLowerWork::VisitExpr(inner));
                    }
                    FactExpr::Lower(inner) => {
                        work.push(FactLowerWork::FinishUnary(LowerUnaryFactOp::Lower));
                        work.push(FactLowerWork::VisitExpr(inner));
                    }
                    FactExpr::NaturalKey(inner) => {
                        work.push(FactLowerWork::FinishUnary(LowerUnaryFactOp::NaturalKey));
                        work.push(FactLowerWork::VisitExpr(inner));
                    }
                    FactExpr::CharLen(inner) => {
                        work.push(FactLowerWork::FinishUnary(LowerUnaryFactOp::CharLen));
                        work.push(FactLowerWork::VisitExpr(inner));
                    }
                    FactExpr::CountMatches(inner, pat) => {
                        work.push(FactLowerWork::FinishUnary(LowerUnaryFactOp::CountMatches(
                            BuilderTextSlice(pat.as_ref()),
                        )));
                        work.push(FactLowerWork::VisitExpr(inner));
                    }
                    FactExpr::DistinctMatches(inner, pat) => {
                        work.push(FactLowerWork::FinishUnary(
                            LowerUnaryFactOp::DistinctMatches(BuilderTextSlice(pat.as_ref())),
                        ));
                        work.push(FactLowerWork::VisitExpr(inner));
                    }
                    FactExpr::FirstInFile(inner) => {
                        work.push(FactLowerWork::FinishUnary(LowerUnaryFactOp::FirstInFile));
                        work.push(FactLowerWork::VisitExpr(inner));
                    }
                    FactExpr::PrevInFile(inner) => {
                        work.push(FactLowerWork::FinishUnary(LowerUnaryFactOp::PrevInFile));
                        work.push(FactLowerWork::VisitExpr(inner));
                    }
                    FactExpr::PriorCountInFile(inner) => {
                        work.push(FactLowerWork::FinishUnary(
                            LowerUnaryFactOp::PriorCountInFile,
                        ));
                        work.push(FactLowerWork::VisitExpr(inner));
                    }
                    FactExpr::CountInFile(inner) => {
                        work.push(FactLowerWork::FinishUnary(LowerUnaryFactOp::CountInFile));
                        work.push(FactLowerWork::VisitExpr(inner));
                    }
                    FactExpr::Concat(lhs, rhs) => {
                        work.push(FactLowerWork::FinishBinary(LowerBinaryFactOp::Concat));
                        work.push(FactLowerWork::VisitExpr(rhs));
                        work.push(FactLowerWork::VisitExpr(lhs));
                    }
                    FactExpr::Add(lhs, rhs) => {
                        work.push(FactLowerWork::FinishBinary(LowerBinaryFactOp::Add));
                        work.push(FactLowerWork::VisitExpr(rhs));
                        work.push(FactLowerWork::VisitExpr(lhs));
                    }
                    FactExpr::Subtract(lhs, rhs) => {
                        work.push(FactLowerWork::FinishBinary(LowerBinaryFactOp::Subtract));
                        work.push(FactLowerWork::VisitExpr(rhs));
                        work.push(FactLowerWork::VisitExpr(lhs));
                    }
                    FactExpr::Maximum(series) => {
                        work.push(FactLowerWork::FinishSeriesWrap(LowerSeriesWrapOp::Maximum));
                        work.push(FactLowerWork::VisitSeries(series));
                    }
                    FactExpr::DistinctCount(series) => {
                        work.push(FactLowerWork::FinishSeriesWrap(
                            LowerSeriesWrapOp::DistinctCount,
                        ));
                        work.push(FactLowerWork::VisitSeries(series));
                    }
                },
                FactLowerWork::VisitSeries(series) => match series {
                    FactSeries::Start(cap) => {
                        let slot = self.alloc_slot(cap);
                        series_out.push(LoweredFactSeries {
                            series: Series::Start(slot),
                            max_domain: FactDomain::Number,
                        });
                    }
                    FactSeries::Column(cap, prop) => {
                        if lower_filters::syntax_property_domain(*prop) != ScalarDomain::Number {
                            return Err(QueryBuildError::InvalidExpression);
                        }
                        let slot = self.alloc_slot(cap);
                        series_out.push(LoweredFactSeries {
                            series: Series::Column(slot, *prop),
                            max_domain: FactDomain::Number,
                        });
                    }
                    FactSeries::Difference(lhs, rhs) => {
                        work.push(FactLowerWork::FinishBinarySeries(
                            LowerBinarySeriesOp::Difference,
                        ));
                        work.push(FactLowerWork::VisitSeries(rhs));
                        work.push(FactLowerWork::VisitSeries(lhs));
                    }
                    FactSeries::PriorMax(lhs, rhs) => {
                        work.push(FactLowerWork::FinishBinarySeries(
                            LowerBinarySeriesOp::PriorMax,
                        ));
                        work.push(FactLowerWork::VisitSeries(rhs));
                        work.push(FactLowerWork::VisitSeries(lhs));
                    }
                    FactSeries::Value(inner) => {
                        work.push(FactLowerWork::FinishSeriesValue);
                        work.push(FactLowerWork::VisitExpr(inner));
                    }
                },
                FactLowerWork::FinishUnary(op) => {
                    let Some(inner) = vals.pop() else {
                        return Err(QueryBuildError::InvalidExpression);
                    };
                    vals.push(finish_unary_fact(&op, inner)?);
                }
                FactLowerWork::FinishBinary(op) => {
                    let (Some(rhs), Some(lhs)) = (vals.pop(), vals.pop()) else {
                        return Err(QueryBuildError::InvalidExpression);
                    };
                    vals.push(finish_binary_fact(op, lhs, rhs)?);
                }
                FactLowerWork::FinishTuple(count) => {
                    let Some(base) = vals.len().checked_sub(count.0) else {
                        return Err(QueryBuildError::InvalidExpression);
                    };
                    let built = collect_fact_tuple(vals.drain(base..))?;
                    vals.push(built);
                }
                FactLowerWork::FinishSeriesWrap(op) => {
                    let Some(inner) = series_out.pop() else {
                        return Err(QueryBuildError::InvalidExpression);
                    };
                    vals.push(match op {
                        LowerSeriesWrapOp::Maximum => LoweredFactVal {
                            value: MatchValue::Maximum(inner.series),
                            domain: inner.max_domain,
                        },
                        LowerSeriesWrapOp::DistinctCount => LoweredFactVal {
                            value: MatchValue::DistinctCount(inner.series),
                            domain: FactDomain::Number,
                        },
                    });
                }
                FactLowerWork::FinishBinarySeries(op) => {
                    let (Some(rhs), Some(lhs)) = (series_out.pop(), series_out.pop()) else {
                        return Err(QueryBuildError::InvalidExpression);
                    };
                    if lhs.max_domain != FactDomain::Number || rhs.max_domain != FactDomain::Number
                    {
                        return Err(QueryBuildError::InvalidExpression);
                    }
                    series_out.push(LoweredFactSeries {
                        series: match op {
                            LowerBinarySeriesOp::Difference => {
                                Series::Difference(Box::new(lhs.series), Box::new(rhs.series))
                            }
                            LowerBinarySeriesOp::PriorMax => {
                                Series::PriorMax(Box::new(lhs.series), Box::new(rhs.series))
                            }
                        },
                        max_domain: FactDomain::Number,
                    });
                }
                FactLowerWork::FinishSeriesValue => {
                    let Some(inner) = vals.pop() else {
                        return Err(QueryBuildError::InvalidExpression);
                    };
                    if matches!(inner.domain, FactDomain::TextSet | FactDomain::TupleSet(_)) {
                        return Err(QueryBuildError::InvalidExpression);
                    }
                    series_out.push(LoweredFactSeries {
                        series: Series::Value(Box::new(inner.value)),
                        max_domain: inner.domain,
                    });
                }
            }
        }
        match vals.pop() {
            Some(built) => Ok(built),
            None => Err(QueryBuildError::InvalidExpression),
        }
    }

    /// Lower and domain-check one Stage-1 `FactCondition`.
    pub(super) fn lower_fact_condition(
        &mut self,
        cond: &'a FactCondition,
    ) -> Result<MatchCondition, QueryBuildError> {
        let left = self.lower_fact_expr(&cond.lhs)?;
        let right = self.lower_fact_expr(&cond.rhs)?;
        let comparison = lower_filters::lower_fact_cmp(cond.op);
        let legal = match comparison {
            Comparison::Equal | Comparison::Unequal => match (left.domain, right.domain) {
                (FactDomain::Text, FactDomain::Text)
                | (FactDomain::Number, FactDomain::Number)
                | (FactDomain::Expression, FactDomain::Expression) => true,
                (
                    FactDomain::Tuple {
                        arity: lhs_arity, ..
                    },
                    FactDomain::Tuple {
                        arity: rhs_arity, ..
                    },
                ) => lhs_arity == rhs_arity,
                _ => false,
            },
            Comparison::Less | Comparison::AtMost | Comparison::Greater | Comparison::AtLeast => {
                matches!(
                    (left.domain, right.domain),
                    (FactDomain::Number, FactDomain::Number) | (FactDomain::Text, FactDomain::Text)
                )
            }
            Comparison::Matches | Comparison::Excludes => {
                left.domain == FactDomain::Text
                    && right.domain == FactDomain::Text
                    && matches!(right.value, MatchValue::Bytes(_))
            }
            Comparison::StartsWith
            | Comparison::NotStartsWith
            | Comparison::EndsWith
            | Comparison::NotEndsWith => {
                left.domain == FactDomain::Text && right.domain == FactDomain::Text
            }
            Comparison::Glob | Comparison::NotGlob => {
                left.domain == FactDomain::Text
                    && ((right.domain == FactDomain::Text
                        && matches!(right.value, MatchValue::Bytes(_)))
                        || right.domain == FactDomain::TextSet)
            }
            Comparison::In | Comparison::NotIn => match (left.domain, right.domain) {
                (FactDomain::Text, FactDomain::TextSet) => true,
                (
                    FactDomain::Tuple {
                        arity: lhs_arity,
                        text_shape: TupleTextShape::AllText,
                    },
                    FactDomain::TupleSet(rhs_arity),
                ) => lhs_arity == rhs_arity,
                _ => false,
            },
        };
        if !legal {
            return Err(QueryBuildError::InvalidExpression);
        }
        Ok(MatchCondition {
            left: left.value,
            comparison,
            right: right.value,
        })
    }

    /// Lower all disjunctive `FactDisjunction` groups.
    pub(super) fn lower_disjunctions(
        &mut self,
        groups: &'a [FactDisjunction],
    ) -> Result<Vec<OrBranches>, QueryBuildError> {
        groups
            .iter()
            .map(|group| {
                if group.branches.is_empty() {
                    return Err(QueryBuildError::InvalidExpression);
                }
                let branches = group
                    .branches
                    .iter()
                    .map(|branch| {
                        if branch.is_empty() {
                            return Err(QueryBuildError::InvalidExpression);
                        }
                        branch
                            .iter()
                            .map(|cond| self.lower_fact_condition(cond))
                            .collect::<Result<Vec<_>, _>>()
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(OrBranches(branches))
            })
            .collect()
    }
}
