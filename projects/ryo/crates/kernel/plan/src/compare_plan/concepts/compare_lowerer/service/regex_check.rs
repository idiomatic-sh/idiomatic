//! Stage-1 `MatchClause` regex and glob validation.

use super::super::super::super::errors::ComparePlanError;
use super::super::super::super::types::{CompareClause, CompareExpr, ComparePredicate};
use super::super::schema::PlanTextSlice;
use super::super::types::{CompareRegexWork, PatternValidationCache, RegexShapeWork};
use crate::pattern_plan::types::{Comparison, EdgePath, EmissionPolicy, MatchClause};

impl PatternValidationCache {
    /// Verify that every regex and glob literal inside a lowered Stage-1 `MatchClause` compiles cleanly.
    pub(super) fn validate_match_clause_regexes(
        &mut self,
        clause: &MatchClause,
    ) -> Result<(), ComparePlanError> {
        let mut stack = vec![RegexShapeWork::Shape(&clause.root)];
        while let Some(item) = stack.pop() {
            match item {
                RegexShapeWork::Test(test) => self.validate_structural_test_regex(test)?,
                RegexShapeWork::Shape(cur) => {
                    stack.extend(cur.tests.iter().rev().map(RegexShapeWork::Test));
                    stack.extend(cur.edges.iter().rev().flat_map(|edge| {
                        let branch_iter = match &edge.through {
                            EdgePath::ThroughAny(branches) => branches.as_slice(),
                            EdgePath::Direct | EdgePath::Outside(_) | EdgePath::Through(_) => &[],
                        };
                        std::iter::once(RegexShapeWork::Shape(&edge.target)).chain(
                            branch_iter
                                .iter()
                                .flat_map(|branch| branch.tests.iter().map(RegexShapeWork::Test)),
                        )
                    }));
                }
            }
        }
        for cond in clause.conditions.iter().chain(
            clause
                .or_groups
                .iter()
                .flat_map(|group| &group.0)
                .flat_map(|branch| branch.iter()),
        ) {
            self.validate_match_condition_regexes(cond)?;
        }
        match &clause.suppression {
            EmissionPolicy::Comments {
                directive, entry, ..
            }
            | EmissionPolicy::AuditComments {
                directive, entry, ..
            } => {
                self.validate_byte_regex(PlanTextSlice(directive.as_ref()))?;
                self.validate_byte_regex(PlanTextSlice(entry.as_ref()))?;
            }
            EmissionPolicy::Unconditional | EmissionPolicy::Suppress(_) => {}
        }
        Ok(())
    }

    /// Verify that every regex and glob literal inside a lowered Stage-2 `CompareClause` compiles cleanly.
    pub(super) fn validate_compare_clause_regexes(
        &mut self,
        clause: &CompareClause,
    ) -> Result<(), ComparePlanError> {
        let mut stack = Vec::with_capacity(clause.fields.len().saturating_add(1_usize));
        stack.extend(
            clause
                .fields
                .iter()
                .rev()
                .map(|field| CompareRegexWork::Expr(&field.expr)),
        );
        stack.push(CompareRegexWork::Pred(&clause.predicate));
        while let Some(item) = stack.pop() {
            match item {
                CompareRegexWork::Expr(cur) => match cur {
                    CompareExpr::Capture(inner, pattern) => {
                        self.validate_text_regex(PlanTextSlice(pattern.as_ref()))?;
                        stack.push(CompareRegexWork::Expr(inner));
                    }
                    CompareExpr::Tuple(items) => {
                        stack.extend(items.iter().rev().map(CompareRegexWork::Expr));
                    }
                    CompareExpr::Concat(lhs, rhs)
                    | CompareExpr::Add(lhs, rhs)
                    | CompareExpr::Subtract(lhs, rhs) => {
                        stack.push(CompareRegexWork::Expr(rhs));
                        stack.push(CompareRegexWork::Expr(lhs));
                    }
                    CompareExpr::Lower(inner)
                    | CompareExpr::StripPrefix(inner, _)
                    | CompareExpr::StripSuffix(inner, _)
                    | CompareExpr::CharLen(inner)
                    | CompareExpr::NaturalKey(inner) => stack.push(CompareRegexWork::Expr(inner)),
                    CompareExpr::Column(_)
                    | CompareExpr::Text(_)
                    | CompareExpr::Number(_)
                    | CompareExpr::TextSet(_)
                    | CompareExpr::NumberSet(_)
                    | CompareExpr::TupleSet(_) => {}
                },
                CompareRegexWork::Pred(pred) => match pred {
                    ComparePredicate::True => {}
                    ComparePredicate::And(lhs, rhs) | ComparePredicate::Or(lhs, rhs) => {
                        stack.push(CompareRegexWork::Pred(rhs));
                        stack.push(CompareRegexWork::Pred(lhs));
                    }
                    ComparePredicate::Compare(comp) => {
                        stack.push(CompareRegexWork::Expr(&comp.right_expr));
                        stack.push(CompareRegexWork::Expr(&comp.left_expr));
                        match comp.operator {
                            Comparison::Matches | Comparison::Excludes => {
                                let CompareExpr::Text(pattern) = &comp.right_expr else {
                                    return Err(ComparePlanError::InvalidExpression);
                                };
                                self.validate_text_regex(PlanTextSlice(pattern.as_ref()))?;
                            }
                            Comparison::Glob | Comparison::NotGlob => match &comp.right_expr {
                                CompareExpr::Text(glob) => {
                                    self.validate_glob_pattern(PlanTextSlice(glob.as_ref()))?;
                                }
                                CompareExpr::TextSet(globs) => {
                                    self.validate_glob_set(globs.as_slice())?;
                                }
                                CompareExpr::Column(_)
                                | CompareExpr::Number(_)
                                | CompareExpr::NumberSet(_)
                                | CompareExpr::Tuple(_)
                                | CompareExpr::TupleSet(_)
                                | CompareExpr::Concat(..)
                                | CompareExpr::Capture(..)
                                | CompareExpr::Lower(_)
                                | CompareExpr::StripPrefix(..)
                                | CompareExpr::StripSuffix(..)
                                | CompareExpr::CharLen(_)
                                | CompareExpr::NaturalKey(_)
                                | CompareExpr::Add(..)
                                | CompareExpr::Subtract(..) => {
                                    return Err(ComparePlanError::InvalidExpression);
                                }
                            },
                            Comparison::Equal
                            | Comparison::Unequal
                            | Comparison::Less
                            | Comparison::AtMost
                            | Comparison::Greater
                            | Comparison::AtLeast
                            | Comparison::In
                            | Comparison::NotIn
                            | Comparison::StartsWith
                            | Comparison::NotStartsWith
                            | Comparison::EndsWith
                            | Comparison::NotEndsWith => {}
                        }
                    }
                    ComparePredicate::NotExists { predicate, .. }
                    | ComparePredicate::Exists { predicate, .. } => {
                        stack.push(CompareRegexWork::Pred(predicate));
                    }
                    ComparePredicate::Count { predicate, rhs, .. } => {
                        stack.push(CompareRegexWork::Expr(rhs));
                        stack.push(CompareRegexWork::Pred(predicate));
                    }
                    ComparePredicate::Cyclic {
                        from_expr, to_expr, ..
                    } => {
                        stack.push(CompareRegexWork::Expr(to_expr));
                        stack.push(CompareRegexWork::Expr(from_expr));
                    }
                    ComparePredicate::ReachableCount { from_expr, rhs, .. } => {
                        stack.push(CompareRegexWork::Expr(rhs));
                        stack.push(CompareRegexWork::Expr(from_expr));
                    }
                },
            }
        }
        Ok(())
    }
}
