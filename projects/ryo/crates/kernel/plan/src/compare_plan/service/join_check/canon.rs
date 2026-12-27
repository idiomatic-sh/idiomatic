//! Algebraic expression canonicalization and binding dependency analysis for Stage-2 join checks.

mod fold;

use self::fold::{
    canonicalize_leaf, combine_linear, finish_canon_capture, finish_canon_char_len,
    finish_canon_lower, finish_canon_strip_prefix, finish_canon_strip_suffix, fold_concat,
};
use super::super::super::types::{CompareCellType, CompareExpr};
use std::collections::BTreeSet;
use std::mem;

/// Closed state tracking whether the concatenation scratch buffer holds pending text.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TextRunState {
    /// No pending text literal run in the scratch buffer.
    Empty,
    /// Scratch buffer holds one or more merged text literals.
    Pending,
}

/// Ordered cell-domain discriminant for canonical expression keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum CanonCellType {
    /// Text column.
    Text,
    /// Number column.
    Number,
    /// File column.
    File,
    /// Span column.
    Span,
}

impl From<CompareCellType> for CanonCellType {
    fn from(cell: CompareCellType) -> Self {
        match cell {
            CompareCellType::Text => Self::Text,
            CompareCellType::Number => Self::Number,
            CompareCellType::File => Self::File,
            CompareCellType::Span => Self::Span,
        }
    }
}

/// Canonicalized scalar expression used for algebraic cancellation detection.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum CanonExpr {
    /// Direct column reference `(binding, column, cell_type)`.
    Column(usize, usize, CanonCellType),
    /// Constant UTF-8 text literal.
    Text(Box<str>),
    /// Opaque constant (unmatchable or non-UTF-8 fixed output) carrying zero binding dependency.
    ConstantOpaque,
    /// Constant integer literal.
    Number(i128),
    /// Constant text set.
    TextSet(Vec<Box<str>>),
    /// Constant number set.
    NumberSet(Vec<i64>),
    /// Constant tuple set.
    TupleSet(Vec<Vec<Box<str>>>),
    /// Tuple of canonicalized items.
    Tuple(Vec<Self>),
    /// Flattened concatenation of canonicalized parts.
    Concat(Vec<Self>),
    /// Regex capture over canonicalized input.
    Capture(Box<Self>, Box<str>),
    /// Lowercased canonicalized input.
    Lower(Box<Self>),
    /// Prefix-stripped canonicalized input.
    StripPrefix(Box<Self>, Box<str>),
    /// Suffix-stripped canonicalized input.
    StripSuffix(Box<Self>, Box<str>),
    /// Unicode character length of canonicalized input.
    CharLen(Box<Self>),
    /// Natural sort key of canonicalized input.
    NaturalKey(Box<Self>),
    /// Normalized linear combination `constant + sum(coeff_i * term_i)` with non-zero coefficients.
    Linear {
        /// Folded integer constant term.
        constant: i128,
        /// Sorted non-zero `(term, coefficient)` pairs.
        terms: Vec<(Self, i128)>,
    },
}

/// Iterative worklist driver dismantling recursive [`CanonExpr`] trees safely.
struct CanonDropper {
    /// Pending child canonical expressions awaiting iterative drop.
    stack: Vec<CanonExpr>,
}

impl CanonDropper {
    /// Move child `CanonExpr` nodes out of `node` onto `self.stack`, neutralizing `node`.
    fn drain_node(&mut self, node: &mut CanonExpr) {
        match node {
            CanonExpr::Tuple(items) | CanonExpr::Concat(items) => {
                self.stack.append(items);
            }
            CanonExpr::Capture(inner, _)
            | CanonExpr::Lower(inner)
            | CanonExpr::StripPrefix(inner, _)
            | CanonExpr::StripSuffix(inner, _)
            | CanonExpr::CharLen(inner)
            | CanonExpr::NaturalKey(inner) => {
                self.stack
                    .push(mem::replace(&mut **inner, CanonExpr::ConstantOpaque));
            }
            CanonExpr::Linear { terms, .. } => {
                self.stack.extend(terms.drain(..).map(|(term, _)| term));
            }
            CanonExpr::Column(..)
            | CanonExpr::Text(_)
            | CanonExpr::ConstantOpaque
            | CanonExpr::Number(_)
            | CanonExpr::TextSet(_)
            | CanonExpr::NumberSet(_)
            | CanonExpr::TupleSet(_) => {}
        }
    }
}

impl Drop for CanonExpr {
    fn drop(&mut self) {
        if matches!(
            self,
            Self::Column(..)
                | Self::Text(_)
                | Self::ConstantOpaque
                | Self::Number(_)
                | Self::TextSet(_)
                | Self::NumberSet(_)
                | Self::TupleSet(_)
        ) {
            return;
        }
        let mut dropper = CanonDropper {
            stack: Vec::with_capacity(8),
        };
        dropper.drain_node(self);
        while let Some(mut cur) = dropper.stack.pop() {
            dropper.drain_node(&mut cur);
        }
    }
}

/// Worklist step for iterative post-order expression canonicalization.
enum CanonWork<'a> {
    /// Descend into a `CompareExpr`.
    Visit(&'a CompareExpr),
    /// Combine the last `usize` canonicalized items into a `Tuple`.
    BuildTuple(usize),
    /// Fold the top two canonicalized operands into `Concat`.
    BuildConcat,
    /// Fold a `Capture` over the top canonicalized operand.
    BuildCapture(&'a str),
    /// Fold a `Lower` over the top canonicalized operand.
    BuildLower,
    /// Fold a `StripPrefix` over the top canonicalized operand.
    BuildStripPrefix(&'a str),
    /// Fold a `StripSuffix` over the top canonicalized operand.
    BuildStripSuffix(&'a str),
    /// Fold a `CharLen` over the top canonicalized operand.
    BuildCharLen,
    /// Wrap the top canonicalized operand in `NaturalKey`.
    BuildNaturalKey,
    /// Combine the top two canonicalized operands as `lhs + sign * rhs`.
    BuildLinear(i128),
}

/// Cohesive iterative worklist builder for post-order expression canonicalization.
struct CanonBuilder<'a> {
    /// Pending work items.
    work: Vec<CanonWork<'a>>,
    /// Evaluated operand stack.
    values: Vec<CanonExpr>,
}

impl<'a> CanonBuilder<'a> {
    /// Enqueue children or evaluate a leaf `CompareExpr`.
    fn visit(&mut self, cur: &'a CompareExpr) {
        match cur {
            CompareExpr::Tuple(items) => {
                self.work.push(CanonWork::BuildTuple(items.len()));
                self.work.extend(items.iter().rev().map(CanonWork::Visit));
            }
            CompareExpr::Concat(lhs, rhs) => {
                self.work.push(CanonWork::BuildConcat);
                self.work.push(CanonWork::Visit(rhs));
                self.work.push(CanonWork::Visit(lhs));
            }
            CompareExpr::Capture(inner, pattern) => {
                self.work.push(CanonWork::BuildCapture(pattern.as_ref()));
                self.work.push(CanonWork::Visit(inner));
            }
            CompareExpr::Lower(inner) => {
                self.work.push(CanonWork::BuildLower);
                self.work.push(CanonWork::Visit(inner));
            }
            CompareExpr::StripPrefix(inner, prefix) => {
                self.work.push(CanonWork::BuildStripPrefix(prefix.as_ref()));
                self.work.push(CanonWork::Visit(inner));
            }
            CompareExpr::StripSuffix(inner, suffix) => {
                self.work.push(CanonWork::BuildStripSuffix(suffix.as_ref()));
                self.work.push(CanonWork::Visit(inner));
            }
            CompareExpr::CharLen(inner) => {
                self.work.push(CanonWork::BuildCharLen);
                self.work.push(CanonWork::Visit(inner));
            }
            CompareExpr::NaturalKey(inner) => {
                self.work.push(CanonWork::BuildNaturalKey);
                self.work.push(CanonWork::Visit(inner));
            }
            CompareExpr::Add(lhs, rhs) => {
                self.work.push(CanonWork::BuildLinear(1_i128));
                self.work.push(CanonWork::Visit(rhs));
                self.work.push(CanonWork::Visit(lhs));
            }
            CompareExpr::Subtract(lhs, rhs) => {
                self.work.push(CanonWork::BuildLinear(-1_i128));
                self.work.push(CanonWork::Visit(rhs));
                self.work.push(CanonWork::Visit(lhs));
            }
            CompareExpr::Column(_)
            | CompareExpr::Text(_)
            | CompareExpr::Number(_)
            | CompareExpr::TextSet(_)
            | CompareExpr::NumberSet(_)
            | CompareExpr::TupleSet(_) => self.values.push(canonicalize_leaf(cur)),
        }
    }

    /// Pop the last `count` canonicalized items and push a `CanonExpr::Tuple`.
    fn finish_tuple(&mut self, count: usize) {
        let start = self.values.len().saturating_sub(count);
        let items = self.values.drain(start..).collect();
        self.values.push(CanonExpr::Tuple(items));
    }

    /// Drive canonicalization to completion for `expr`.
    fn run(expr: &'a CompareExpr) -> CanonExpr {
        let mut builder = Self {
            work: Vec::with_capacity(8),
            values: Vec::with_capacity(8),
        };
        builder.work.push(CanonWork::Visit(expr));
        while let Some(step) = builder.work.pop() {
            match step {
                CanonWork::Visit(cur) => builder.visit(cur),
                CanonWork::BuildTuple(count) => builder.finish_tuple(count),
                CanonWork::BuildConcat => {
                    if let (Some(rhs), Some(lhs)) = (builder.values.pop(), builder.values.pop()) {
                        builder.values.push(fold_concat(lhs, rhs));
                    }
                }
                CanonWork::BuildCapture(pattern) => {
                    if let Some(inner) = builder.values.pop() {
                        builder.values.push(finish_canon_capture(inner, pattern));
                    }
                }
                CanonWork::BuildLower => {
                    if let Some(inner) = builder.values.pop() {
                        builder.values.push(finish_canon_lower(inner));
                    }
                }
                CanonWork::BuildStripPrefix(prefix) => {
                    if let Some(inner) = builder.values.pop() {
                        builder
                            .values
                            .push(finish_canon_strip_prefix(inner, prefix));
                    }
                }
                CanonWork::BuildStripSuffix(suffix) => {
                    if let Some(inner) = builder.values.pop() {
                        builder
                            .values
                            .push(finish_canon_strip_suffix(inner, suffix));
                    }
                }
                CanonWork::BuildCharLen => {
                    if let Some(inner) = builder.values.pop() {
                        builder.values.push(finish_canon_char_len(inner));
                    }
                }
                CanonWork::BuildNaturalKey => {
                    if let Some(inner) = builder.values.pop() {
                        builder.values.push(CanonExpr::NaturalKey(Box::new(inner)));
                    }
                }
                CanonWork::BuildLinear(sign) => {
                    if let (Some(rhs), Some(lhs)) = (builder.values.pop(), builder.values.pop()) {
                        builder.values.push(combine_linear(lhs, rhs, sign));
                    }
                }
            }
        }
        builder.values.pop().unwrap_or(CanonExpr::ConstantOpaque)
    }
}

/// Collect all binding indices that `expr` genuinely depends on after algebraic normalization.
pub(super) fn effective_expr_bindings_impl(expr: &CompareExpr, out: &mut BTreeSet<usize>) {
    let canon = CanonBuilder::run(expr);
    let mut stack = vec![&canon];
    while let Some(cur) = stack.pop() {
        match cur {
            CanonExpr::Column(binding, _, _) => {
                out.extend([*binding]);
            }
            CanonExpr::Tuple(items) | CanonExpr::Concat(items) => {
                stack.extend(items.iter());
            }
            CanonExpr::Capture(inner, _)
            | CanonExpr::Lower(inner)
            | CanonExpr::StripPrefix(inner, _)
            | CanonExpr::StripSuffix(inner, _)
            | CanonExpr::CharLen(inner)
            | CanonExpr::NaturalKey(inner) => stack.push(inner),
            CanonExpr::Linear { terms, .. } => {
                stack.extend(
                    terms
                        .iter()
                        .filter(|(_, coeff)| *coeff != 0_i128)
                        .map(|(term, _)| term),
                );
            }
            CanonExpr::Text(_)
            | CanonExpr::ConstantOpaque
            | CanonExpr::Number(_)
            | CanonExpr::TextSet(_)
            | CanonExpr::NumberSet(_)
            | CanonExpr::TupleSet(_) => {}
        }
    }
}

/// Collect all syntactic binding indices strictly less than `limit` referenced anywhere inside `expr`.
pub(super) fn syntactic_expr_bindings_bounded(
    expr: &CompareExpr,
    limit: usize,
    out: &mut BTreeSet<usize>,
) {
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        match cur {
            CompareExpr::Column(col_ref) => {
                let idx = usize::from(col_ref.binding);
                if idx < limit {
                    out.extend([idx]);
                }
            }
            CompareExpr::Tuple(items) => {
                stack.extend(items.iter());
            }
            CompareExpr::Concat(lhs, rhs)
            | CompareExpr::Add(lhs, rhs)
            | CompareExpr::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            CompareExpr::Capture(inner, _)
            | CompareExpr::Lower(inner)
            | CompareExpr::StripPrefix(inner, _)
            | CompareExpr::StripSuffix(inner, _)
            | CompareExpr::CharLen(inner)
            | CompareExpr::NaturalKey(inner) => stack.push(inner),
            CompareExpr::Text(_)
            | CompareExpr::Number(_)
            | CompareExpr::TextSet(_)
            | CompareExpr::NumberSet(_)
            | CompareExpr::TupleSet(_) => {}
        }
    }
}
