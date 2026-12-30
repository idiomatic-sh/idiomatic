//! Iterative stack-safe `Clone`, `Drop`, and zero-copy `Borrow` trait implementations for Stage-2 IR.

use super::super::ir::schema::{
    ArityCount, CompiledCompareExpr, CompiledComparePred, EncodedTuple, RelationName, ScalarInt,
    TextAtom, TextKey,
};
use crate::direct_match::concepts::vm_search::schema::CompiledTextRegex;
use std::borrow::Borrow;
use std::mem;
use std::sync::Arc;

impl Borrow<str> for RelationName {
    fn borrow(&self) -> &str {
        self.0.as_ref()
    }
}

impl Borrow<str> for TextKey {
    fn borrow(&self) -> &str {
        self.0.as_ref()
    }
}

impl Borrow<[u8]> for EncodedTuple {
    fn borrow(&self) -> &[u8] {
        self.0.as_ref()
    }
}

/// Explicit post-order stack frame for iterative `CompiledCompareExpr::clone`.
enum ExprCloneFrame<'a> {
    /// Visit `expr` and push its clone onto `out`.
    Visit(&'a CompiledCompareExpr),
    /// Combine the top `count` cloned items into `CompiledCompareExpr::Tuple`.
    MakeTuple(ArityCount),
    /// Combine the top two cloned items into `CompiledCompareExpr::Concat`.
    MakeConcat,
    /// Wrap the top cloned item in `CompiledCompareExpr::Capture`.
    MakeCapture(Arc<CompiledTextRegex>),
    /// Wrap the top cloned item in `CompiledCompareExpr::Lower`.
    MakeLower,
    /// Wrap the top cloned item in `CompiledCompareExpr::StripPrefix`.
    MakeStripPrefix(TextAtom),
    /// Wrap the top cloned item in `CompiledCompareExpr::StripSuffix`.
    MakeStripSuffix(TextAtom),
    /// Wrap the top cloned item in `CompiledCompareExpr::CharLen`.
    MakeCharLen,
    /// Wrap the top cloned item in `CompiledCompareExpr::NaturalKey`.
    MakeNaturalKey,
    /// Combine the top two cloned items into `CompiledCompareExpr::Add`.
    MakeAdd,
    /// Combine the top two cloned items into `CompiledCompareExpr::Subtract`.
    MakeSubtract,
}

/// Result of expanding one `CompiledCompareExpr` node during iterative cloning.
enum ExprCloneStep<'a> {
    /// Leaf expression cloned directly.
    Leaf(CompiledCompareExpr),
    /// Unary node pushing constructor frame and single child.
    Unary(ExprCloneFrame<'a>, &'a CompiledCompareExpr),
    /// Binary node pushing constructor frame, right child, then left child.
    Binary(
        ExprCloneFrame<'a>,
        &'a CompiledCompareExpr,
        &'a CompiledCompareExpr,
    ),
    /// Tuple node pushing constructor frame and children.
    Tuple(ArityCount, &'a [CompiledCompareExpr]),
}

impl<'a> From<&'a CompiledCompareExpr> for ExprCloneStep<'a> {
    fn from(node: &'a CompiledCompareExpr) -> Self {
        match node {
            CompiledCompareExpr::Column(col) => Self::Leaf(CompiledCompareExpr::Column(*col)),
            CompiledCompareExpr::Text(text) => {
                Self::Leaf(CompiledCompareExpr::Text(TextAtom(Arc::clone(&text.0))))
            }
            CompiledCompareExpr::Number(num) => Self::Leaf(CompiledCompareExpr::Number(*num)),
            CompiledCompareExpr::Tuple(items) => {
                Self::Tuple(ArityCount(items.len()), items.as_slice())
            }
            CompiledCompareExpr::Concat(lhs, rhs) => {
                Self::Binary(ExprCloneFrame::MakeConcat, lhs, rhs)
            }
            CompiledCompareExpr::Capture(inner, regex) => {
                Self::Unary(ExprCloneFrame::MakeCapture(Arc::clone(regex)), inner)
            }
            CompiledCompareExpr::Lower(inner) => Self::Unary(ExprCloneFrame::MakeLower, inner),
            CompiledCompareExpr::StripPrefix(inner, affix) => Self::Unary(
                ExprCloneFrame::MakeStripPrefix(TextAtom(Arc::clone(&affix.0))),
                inner,
            ),
            CompiledCompareExpr::StripSuffix(inner, affix) => Self::Unary(
                ExprCloneFrame::MakeStripSuffix(TextAtom(Arc::clone(&affix.0))),
                inner,
            ),
            CompiledCompareExpr::CharLen(inner) => Self::Unary(ExprCloneFrame::MakeCharLen, inner),
            CompiledCompareExpr::NaturalKey(inner) => {
                Self::Unary(ExprCloneFrame::MakeNaturalKey, inner)
            }
            CompiledCompareExpr::Add(lhs, rhs) => Self::Binary(ExprCloneFrame::MakeAdd, lhs, rhs),
            CompiledCompareExpr::Subtract(lhs, rhs) => {
                Self::Binary(ExprCloneFrame::MakeSubtract, lhs, rhs)
            }
        }
    }
}

impl Clone for CompiledCompareExpr {
    fn clone(&self) -> Self {
        let mut work = Vec::with_capacity(8_usize);
        let mut out = Vec::with_capacity(8_usize);
        work.push(ExprCloneFrame::Visit(self));
        while let Some(frame) = work.pop() {
            match frame {
                ExprCloneFrame::Visit(node) => match ExprCloneStep::from(node) {
                    ExprCloneStep::Leaf(expr) => out.push(expr),
                    ExprCloneStep::Unary(make, child) => {
                        work.push(make);
                        work.push(ExprCloneFrame::Visit(child));
                    }
                    ExprCloneStep::Binary(make, lhs, rhs) => {
                        work.push(make);
                        work.push(ExprCloneFrame::Visit(rhs));
                        work.push(ExprCloneFrame::Visit(lhs));
                    }
                    ExprCloneStep::Tuple(count, items) => {
                        work.push(ExprCloneFrame::MakeTuple(count));
                        work.extend(items.iter().rev().map(ExprCloneFrame::Visit));
                    }
                },
                ExprCloneFrame::MakeTuple(count) => {
                    let base = out.len().saturating_sub(count.0);
                    let items = out.split_off(base);
                    out.push(Self::Tuple(items));
                }
                ExprCloneFrame::MakeConcat => {
                    if let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) {
                        out.push(Self::Concat(Box::new(lhs), Box::new(rhs)));
                    }
                }
                ExprCloneFrame::MakeCapture(regex) => {
                    if let Some(inner) = out.pop() {
                        out.push(Self::Capture(Box::new(inner), regex));
                    }
                }
                ExprCloneFrame::MakeLower => {
                    if let Some(inner) = out.pop() {
                        out.push(Self::Lower(Box::new(inner)));
                    }
                }
                ExprCloneFrame::MakeStripPrefix(affix) => {
                    if let Some(inner) = out.pop() {
                        out.push(Self::StripPrefix(Box::new(inner), affix));
                    }
                }
                ExprCloneFrame::MakeStripSuffix(affix) => {
                    if let Some(inner) = out.pop() {
                        out.push(Self::StripSuffix(Box::new(inner), affix));
                    }
                }
                ExprCloneFrame::MakeCharLen => {
                    if let Some(inner) = out.pop() {
                        out.push(Self::CharLen(Box::new(inner)));
                    }
                }
                ExprCloneFrame::MakeNaturalKey => {
                    if let Some(inner) = out.pop() {
                        out.push(Self::NaturalKey(Box::new(inner)));
                    }
                }
                ExprCloneFrame::MakeAdd => {
                    if let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) {
                        out.push(Self::Add(Box::new(lhs), Box::new(rhs)));
                    }
                }
                ExprCloneFrame::MakeSubtract => {
                    if let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) {
                        out.push(Self::Subtract(Box::new(lhs), Box::new(rhs)));
                    }
                }
            }
        }
        match out.pop() {
            Some(expr) => expr,
            None => Self::Number(ScalarInt(0_i64)),
        }
    }
}

impl Drop for CompiledCompareExpr {
    fn drop(&mut self) {
        let is_trivial = match self {
            Self::Column(_) | Self::Text(_) | Self::Number(_) => true,
            Self::Tuple(items) => items.is_empty(),
            Self::Concat(lhs, rhs) | Self::Add(lhs, rhs) | Self::Subtract(lhs, rhs) => {
                matches!(
                    lhs.as_ref(),
                    Self::Column(_) | Self::Text(_) | Self::Number(_)
                ) && matches!(
                    rhs.as_ref(),
                    Self::Column(_) | Self::Text(_) | Self::Number(_)
                )
            }
            Self::Capture(inner, _)
            | Self::Lower(inner)
            | Self::StripPrefix(inner, _)
            | Self::StripSuffix(inner, _)
            | Self::CharLen(inner)
            | Self::NaturalKey(inner) => matches!(
                inner.as_ref(),
                Self::Column(_) | Self::Text(_) | Self::Number(_)
            ),
        };
        if is_trivial {
            return;
        }
        let root = mem::replace(self, Self::Number(ScalarInt(0_i64)));
        let mut stack = Vec::with_capacity(8_usize);
        stack.push(root);
        while let Some(mut node) = stack.pop() {
            match &mut node {
                Self::Column(_) | Self::Text(_) | Self::Number(_) => {}
                Self::Tuple(items) => {
                    let taken = mem::take(items);
                    stack.extend(taken);
                }
                Self::Concat(lhs, rhs) | Self::Add(lhs, rhs) | Self::Subtract(lhs, rhs) => {
                    stack.push(mem::replace(lhs.as_mut(), Self::Number(ScalarInt(0_i64))));
                    stack.push(mem::replace(rhs.as_mut(), Self::Number(ScalarInt(0_i64))));
                }
                Self::Capture(inner, _)
                | Self::Lower(inner)
                | Self::StripPrefix(inner, _)
                | Self::StripSuffix(inner, _)
                | Self::CharLen(inner)
                | Self::NaturalKey(inner) => {
                    stack.push(mem::replace(inner.as_mut(), Self::Number(ScalarInt(0_i64))));
                }
            }
        }
    }
}

/// Explicit post-order stack frame for iterative `CompiledComparePred::clone`.
enum PredCloneFrame<'a> {
    /// Visit `pred` and push its clone onto `out`.
    Visit(&'a CompiledComparePred),
    /// Combine the top two cloned predicates into `CompiledComparePred::And`.
    MakeAnd,
    /// Combine the top two cloned predicates into `CompiledComparePred::Or`.
    MakeOr,
}

impl Clone for CompiledComparePred {
    fn clone(&self) -> Self {
        let mut work = Vec::with_capacity(8_usize);
        work.push(PredCloneFrame::Visit(self));
        let mut out: Vec<Self> = Vec::with_capacity(8_usize);
        while let Some(frame) = work.pop() {
            match frame {
                PredCloneFrame::Visit(node) => match node {
                    Self::True => out.push(Self::True),
                    Self::Compare(comp) => out.push(Self::Compare(Arc::clone(comp))),
                    Self::Subquery(id) => out.push(Self::Subquery(*id)),
                    Self::Cycle(id) => out.push(Self::Cycle(*id)),
                    Self::And(lhs, rhs) => {
                        work.push(PredCloneFrame::MakeAnd);
                        work.push(PredCloneFrame::Visit(rhs));
                        work.push(PredCloneFrame::Visit(lhs));
                    }
                    Self::Or(lhs, rhs) => {
                        work.push(PredCloneFrame::MakeOr);
                        work.push(PredCloneFrame::Visit(rhs));
                        work.push(PredCloneFrame::Visit(lhs));
                    }
                },
                PredCloneFrame::MakeAnd => {
                    if let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) {
                        out.push(Self::And(Box::new(lhs), Box::new(rhs)));
                    }
                }
                PredCloneFrame::MakeOr => {
                    if let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) {
                        out.push(Self::Or(Box::new(lhs), Box::new(rhs)));
                    }
                }
            }
        }
        match out.pop() {
            Some(pred) => pred,
            None => Self::True,
        }
    }
}

impl Drop for CompiledComparePred {
    fn drop(&mut self) {
        let is_trivial = match self {
            Self::True | Self::Compare(_) | Self::Subquery(_) | Self::Cycle(_) => true,
            Self::And(lhs, rhs) | Self::Or(lhs, rhs) => {
                matches!(lhs.as_ref(), Self::True) && matches!(rhs.as_ref(), Self::True)
            }
        };
        if is_trivial {
            return;
        }
        let mut stack: Vec<Self> = Vec::with_capacity(8_usize);
        match self {
            Self::True | Self::Compare(_) | Self::Subquery(_) | Self::Cycle(_) => {}
            Self::And(lhs, rhs) | Self::Or(lhs, rhs) => {
                stack.push(mem::replace(lhs.as_mut(), Self::True));
                stack.push(mem::replace(rhs.as_mut(), Self::True));
            }
        }
        while let Some(mut node) = stack.pop() {
            if let Self::And(lhs, rhs) | Self::Or(lhs, rhs) = &mut node {
                stack.push(mem::replace(lhs.as_mut(), Self::True));
                stack.push(mem::replace(rhs.as_mut(), Self::True));
            }
        }
    }
}
