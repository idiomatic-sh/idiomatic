//! Stack-independent iterative `Clone` and `Drop` drivers for `CompareExpr` and `ComparePredicate`.

use crate::compare_plan::concepts::tree_frames::schema::{
    PlanCompareBinaryExprOp, PlanCompareCountHeader, PlanCompareExprStep, PlanComparePredStep,
    PlanCompareUnaryOp, PlanCompareUnaryWordOp,
};
use crate::compare_plan::types::{CompareExpr, ComparePredicate};
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::WordText;
use std::mem;

/// Explicit post-order frame for iterative `CompareExpr::clone`.
enum PlanCompareExprCloneFrame<'a> {
    /// Visit `expr` and push its clone onto `out`.
    Visit(&'a CompareExpr),
    /// Combine the top `usize` cloned items into `CompareExpr::Tuple`.
    MakeTuple(usize),
    /// Wrap the top cloned item in a unary `CompareExpr`.
    MakeUnary(PlanCompareUnaryOp),
    /// Wrap the top cloned item in a unary `CompareExpr` carrying a `WordText`.
    MakeUnaryWord(PlanCompareUnaryWordOp, WordText),
    /// Combine the top two cloned items into a binary `CompareExpr`.
    MakeBinary(PlanCompareBinaryExprOp),
}

/// Explicit post-order frame for iterative `ComparePredicate::clone`.
enum PlanComparePredCloneFrame<'a> {
    /// Visit `pred` and push its clone onto `out`.
    Visit(&'a ComparePredicate),
    /// Combine the top two cloned predicates into `And`.
    MakeAnd,
    /// Combine the top two cloned predicates into `Or`.
    MakeOr,
    /// Wrap the top cloned predicate in `NotExists`.
    MakeNotExists(WordText),
    /// Wrap the top cloned predicate in `Exists`.
    MakeExists(WordText),
    /// Wrap the top cloned predicate in `Count`.
    MakeCount(Box<PlanCompareCountHeader>),
}

impl Clone for CompareExpr {
    fn clone(&self) -> Self {
        let mut frames = Vec::with_capacity(8_usize);
        let mut out: Vec<Self> = Vec::with_capacity(8_usize);
        frames.push(PlanCompareExprCloneFrame::Visit(self));
        while let Some(frame) = frames.pop() {
            match frame {
                PlanCompareExprCloneFrame::Visit(node) => match PlanCompareExprStep::from(node) {
                    PlanCompareExprStep::Leaf(built) => out.push(built),
                    PlanCompareExprStep::Tuple(items) => {
                        frames.push(PlanCompareExprCloneFrame::MakeTuple(items.len()));
                        frames.extend(items.iter().rev().map(PlanCompareExprCloneFrame::Visit));
                    }
                    PlanCompareExprStep::Unary(op, inner) => {
                        frames.push(PlanCompareExprCloneFrame::MakeUnary(op));
                        frames.push(PlanCompareExprCloneFrame::Visit(inner));
                    }
                    PlanCompareExprStep::UnaryWord(op, arg_text, inner) => {
                        frames.push(PlanCompareExprCloneFrame::MakeUnaryWord(op, arg_text));
                        frames.push(PlanCompareExprCloneFrame::Visit(inner));
                    }
                    PlanCompareExprStep::Binary(op, lhs, rhs) => {
                        frames.push(PlanCompareExprCloneFrame::MakeBinary(op));
                        frames.push(PlanCompareExprCloneFrame::Visit(rhs));
                        frames.push(PlanCompareExprCloneFrame::Visit(lhs));
                    }
                },
                PlanCompareExprCloneFrame::MakeTuple(count) => {
                    let base = out.len().saturating_sub(count);
                    let items = out.split_off(base);
                    out.push(Self::Tuple(items));
                }
                PlanCompareExprCloneFrame::MakeUnary(op) => {
                    if let Some(inner) = out.pop() {
                        out.push(match op {
                            PlanCompareUnaryOp::Lower => Self::Lower(Box::new(inner)),
                            PlanCompareUnaryOp::CharLen => Self::CharLen(Box::new(inner)),
                            PlanCompareUnaryOp::NaturalKey => Self::NaturalKey(Box::new(inner)),
                        });
                    }
                }
                PlanCompareExprCloneFrame::MakeUnaryWord(op, arg_text) => {
                    if let Some(inner) = out.pop() {
                        out.push(match op {
                            PlanCompareUnaryWordOp::Capture => {
                                Self::Capture(Box::new(inner), arg_text)
                            }
                            PlanCompareUnaryWordOp::StripPrefix => {
                                Self::StripPrefix(Box::new(inner), arg_text)
                            }
                            PlanCompareUnaryWordOp::StripSuffix => {
                                Self::StripSuffix(Box::new(inner), arg_text)
                            }
                        });
                    }
                }
                PlanCompareExprCloneFrame::MakeBinary(op) => {
                    if let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) {
                        out.push(match op {
                            PlanCompareBinaryExprOp::Concat => {
                                Self::Concat(Box::new(lhs), Box::new(rhs))
                            }
                            PlanCompareBinaryExprOp::Add => Self::Add(Box::new(lhs), Box::new(rhs)),
                            PlanCompareBinaryExprOp::Subtract => {
                                Self::Subtract(Box::new(lhs), Box::new(rhs))
                            }
                        });
                    }
                }
            }
        }
        out.pop()
            .unwrap_or_else(|| Self::Number(Integer::from(0_i64)))
    }
}

impl Drop for CompareExpr {
    fn drop(&mut self) {
        let mut stack = match self {
            Self::Tuple(items) if !items.is_empty() => mem::take(items),
            Self::Concat(lhs, rhs) | Self::Add(lhs, rhs) | Self::Subtract(lhs, rhs)
                if !matches!(**lhs, Self::Number(_)) || !matches!(**rhs, Self::Number(_)) =>
            {
                let mut out = Vec::with_capacity(8_usize);
                out.push(mem::replace(&mut **lhs, Self::Number(Integer::from(0_i64))));
                out.push(mem::replace(&mut **rhs, Self::Number(Integer::from(0_i64))));
                out
            }
            Self::Capture(inner, _)
            | Self::Lower(inner)
            | Self::StripPrefix(inner, _)
            | Self::StripSuffix(inner, _)
            | Self::CharLen(inner)
            | Self::NaturalKey(inner)
                if !matches!(**inner, Self::Number(_)) =>
            {
                let mut out = Vec::with_capacity(8_usize);
                out.push(mem::replace(
                    &mut **inner,
                    Self::Number(Integer::from(0_i64)),
                ));
                out
            }
            Self::Column(_)
            | Self::Text(_)
            | Self::Number(_)
            | Self::TextSet(_)
            | Self::NumberSet(_)
            | Self::TupleSet(_)
            | Self::Tuple(_)
            | Self::Concat(..)
            | Self::Add(..)
            | Self::Subtract(..)
            | Self::Capture(..)
            | Self::Lower(_)
            | Self::StripPrefix(..)
            | Self::StripSuffix(..)
            | Self::CharLen(_)
            | Self::NaturalKey(_) => return,
        };
        while let Some(mut cur) = stack.pop() {
            match &mut cur {
                Self::Tuple(items) => stack.append(items),
                Self::Concat(lhs, rhs) | Self::Add(lhs, rhs) | Self::Subtract(lhs, rhs) => {
                    stack.push(mem::replace(&mut **lhs, Self::Number(Integer::from(0_i64))));
                    stack.push(mem::replace(&mut **rhs, Self::Number(Integer::from(0_i64))));
                }
                Self::Capture(inner, _)
                | Self::Lower(inner)
                | Self::StripPrefix(inner, _)
                | Self::StripSuffix(inner, _)
                | Self::CharLen(inner)
                | Self::NaturalKey(inner) => {
                    stack.push(mem::replace(
                        &mut **inner,
                        Self::Number(Integer::from(0_i64)),
                    ));
                }
                Self::Column(_)
                | Self::Text(_)
                | Self::Number(_)
                | Self::TextSet(_)
                | Self::NumberSet(_)
                | Self::TupleSet(_) => {}
            }
        }
    }
}

impl Clone for ComparePredicate {
    fn clone(&self) -> Self {
        let mut frames = Vec::with_capacity(8_usize);
        let mut out: Vec<Self> = Vec::with_capacity(8_usize);
        frames.push(PlanComparePredCloneFrame::Visit(self));
        while let Some(frame) = frames.pop() {
            match frame {
                PlanComparePredCloneFrame::Visit(node) => match PlanComparePredStep::from(node) {
                    PlanComparePredStep::Leaf(built) => out.push(built),
                    PlanComparePredStep::And(lhs, rhs) => {
                        frames.extend([
                            PlanComparePredCloneFrame::MakeAnd,
                            PlanComparePredCloneFrame::Visit(rhs),
                            PlanComparePredCloneFrame::Visit(lhs),
                        ]);
                    }
                    PlanComparePredStep::Or(lhs, rhs) => {
                        frames.extend([
                            PlanComparePredCloneFrame::MakeOr,
                            PlanComparePredCloneFrame::Visit(rhs),
                            PlanComparePredCloneFrame::Visit(lhs),
                        ]);
                    }
                    PlanComparePredStep::NotExists(rel, pred) => {
                        frames.extend([
                            PlanComparePredCloneFrame::MakeNotExists(rel),
                            PlanComparePredCloneFrame::Visit(pred),
                        ]);
                    }
                    PlanComparePredStep::Exists(rel, pred) => {
                        frames.extend([
                            PlanComparePredCloneFrame::MakeExists(rel),
                            PlanComparePredCloneFrame::Visit(pred),
                        ]);
                    }
                    PlanComparePredStep::Count(hdr, pred) => {
                        frames.extend([
                            PlanComparePredCloneFrame::MakeCount(hdr),
                            PlanComparePredCloneFrame::Visit(pred),
                        ]);
                    }
                },
                PlanComparePredCloneFrame::MakeAnd => {
                    if let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) {
                        out.push(Self::And(Box::new(lhs), Box::new(rhs)));
                    }
                }
                PlanComparePredCloneFrame::MakeOr => {
                    if let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) {
                        out.push(Self::Or(Box::new(lhs), Box::new(rhs)));
                    }
                }
                PlanComparePredCloneFrame::MakeNotExists(relation) => {
                    if let Some(predicate) = out.pop() {
                        out.push(Self::NotExists {
                            relation,
                            predicate: Box::new(predicate),
                        });
                    }
                }
                PlanComparePredCloneFrame::MakeExists(relation) => {
                    if let Some(predicate) = out.pop() {
                        out.push(Self::Exists {
                            relation,
                            predicate: Box::new(predicate),
                        });
                    }
                }
                PlanComparePredCloneFrame::MakeCount(hdr) => {
                    if let Some(predicate) = out.pop() {
                        out.push(Self::Count {
                            relation: hdr.0,
                            distinct: hdr.1,
                            predicate: Box::new(predicate),
                            comparison: hdr.2,
                            rhs: hdr.3,
                        });
                    }
                }
            }
        }
        out.pop().unwrap_or(Self::True)
    }
}

impl Drop for ComparePredicate {
    fn drop(&mut self) {
        let mut stack = match self {
            Self::And(lhs, rhs) | Self::Or(lhs, rhs)
                if !matches!(**lhs, Self::True) || !matches!(**rhs, Self::True) =>
            {
                let mut out = Vec::with_capacity(8_usize);
                out.push(mem::replace(&mut **lhs, Self::True));
                out.push(mem::replace(&mut **rhs, Self::True));
                out
            }
            Self::NotExists { predicate, .. }
            | Self::Exists { predicate, .. }
            | Self::Count { predicate, .. }
                if !matches!(**predicate, Self::True) =>
            {
                let mut out = Vec::with_capacity(8_usize);
                out.push(mem::replace(&mut **predicate, Self::True));
                out
            }
            Self::True
            | Self::Compare(_)
            | Self::Cyclic { .. }
            | Self::ReachableCount { .. }
            | Self::And(..)
            | Self::Or(..)
            | Self::NotExists { .. }
            | Self::Exists { .. }
            | Self::Count { .. } => return,
        };
        while let Some(mut cur) = stack.pop() {
            match &mut cur {
                Self::And(lhs, rhs) | Self::Or(lhs, rhs) => {
                    stack.push(mem::replace(&mut **lhs, Self::True));
                    stack.push(mem::replace(&mut **rhs, Self::True));
                }
                Self::NotExists { predicate, .. }
                | Self::Exists { predicate, .. }
                | Self::Count { predicate, .. } => {
                    stack.push(mem::replace(&mut **predicate, Self::True));
                }
                Self::True
                | Self::Compare(_)
                | Self::Cyclic { .. }
                | Self::ReachableCount { .. } => {}
            }
        }
    }
}
