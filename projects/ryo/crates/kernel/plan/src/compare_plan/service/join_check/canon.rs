//! Algebraic expression canonicalization and binding dependency analysis for Stage-2 join checks.

use super::super::super::types::{CompareCellType, CompareColumnRef, CompareExpr};
use super::super::regex_check::{CaptureConstancy, classify_capture_constancy};
use std::collections::{BTreeMap, BTreeSet};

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
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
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

/// Mutable accumulator for normalizing additive/subtractive integer combinations.
struct LinearAcc {
    /// Folded integer constant term.
    constant: i128,
    /// Map from canonical base term to accumulated signed coefficient.
    terms: BTreeMap<CanonExpr, i128>,
}

impl LinearAcc {
    /// Fold one already-canonicalized operand multiplied by `sign` (`+1` or `-1`).
    fn add_canon(&mut self, canon: CanonExpr, sign: i128) {
        if let CanonExpr::Number(val) = canon {
            self.constant = self.constant.saturating_add(sign * val);
        } else if let CanonExpr::Linear { constant, terms } = canon {
            self.constant = self.constant.saturating_add(sign * constant);
            for (term, coeff) in terms {
                self.add_term(term, sign * coeff);
            }
        } else {
            self.add_term(canon, sign);
        }
    }

    /// Accumulate `delta` into the coefficient for `term`, removing zeroed terms.
    fn add_term(&mut self, term: CanonExpr, delta: i128) {
        let updated = self
            .terms
            .get(&term)
            .copied()
            .unwrap_or(0_i128)
            .saturating_add(delta);
        if updated == 0_i128 {
            if self.terms.remove(&term).is_some() {}
        } else {
            self.terms.extend([(term, updated)]);
        }
    }

    /// Freeze the accumulated linear combination into its simplest `CanonExpr`.
    fn into_canon(self) -> CanonExpr {
        if self.terms.is_empty() {
            return CanonExpr::Number(self.constant);
        }
        if self.constant == 0_i128
            && self.terms.len() == 1_usize
            && let Some((term, 1_i128)) = self.terms.iter().next()
        {
            return term.clone();
        }
        CanonExpr::Linear {
            constant: self.constant,
            terms: self.terms.into_iter().collect(),
        }
    }
}

/// Combine two canonicalized operands into a normalized linear expression (`lhs + sign * rhs`).
fn combine_linear(lhs: CanonExpr, rhs: CanonExpr, sign: i128) -> CanonExpr {
    let mut acc = LinearAcc {
        constant: 0_i128,
        terms: BTreeMap::new(),
    };
    acc.add_canon(lhs, 1_i128);
    acc.add_canon(rhs, sign);
    acc.into_canon()
}

/// Flatten and constant-fold two canonicalized concatenation operands using a single scratch buffer.
fn fold_concat(lhs: CanonExpr, rhs: CanonExpr) -> CanonExpr {
    let mut parts = Vec::new();
    for side in [lhs, rhs] {
        if let CanonExpr::Concat(sub) = side {
            parts.extend(sub);
        } else {
            parts.push(side);
        }
    }
    let mut folded: Vec<CanonExpr> = Vec::with_capacity(parts.len());
    let mut text_buf = String::new();
    let mut text_run = TextRunState::Empty;
    for part in parts {
        if let CanonExpr::Text(text) = part {
            text_buf.push_str(text.as_ref());
            text_run = TextRunState::Pending;
        } else {
            if text_run == TextRunState::Pending {
                folded.push(CanonExpr::Text(Box::from(text_buf.as_str())));
                text_buf.clear();
                text_run = TextRunState::Empty;
            }
            folded.push(part);
        }
    }
    if text_run == TextRunState::Pending {
        folded.push(CanonExpr::Text(Box::from(text_buf.as_str())));
    }
    if folded.len() == 1_usize
        && let Some(single) = folded.pop()
    {
        single
    } else {
        CanonExpr::Concat(folded)
    }
}

/// Canonicalize a non-compound leaf `CompareExpr`.
fn canonicalize_leaf(expr: &CompareExpr) -> CanonExpr {
    match expr {
        CompareExpr::Column(CompareColumnRef {
            binding,
            column,
            cell_type,
        }) => CanonExpr::Column(
            usize::from(*binding),
            usize::from(*column),
            CanonCellType::from(*cell_type),
        ),
        CompareExpr::Text(word) => CanonExpr::Text(Box::from(word.as_ref())),
        CompareExpr::Number(num) => CanonExpr::Number(i128::from(i64::from(*num))),
        CompareExpr::TextSet(items) => {
            CanonExpr::TextSet(items.iter().map(|item| Box::from(item.as_ref())).collect())
        }
        CompareExpr::NumberSet(items) => {
            CanonExpr::NumberSet(items.iter().map(|item| i64::from(*item)).collect())
        }
        CompareExpr::TupleSet(rows) => CanonExpr::TupleSet(
            rows.iter()
                .map(|row| row.iter().map(|item| Box::from(item.as_ref())).collect())
                .collect(),
        ),
        CompareExpr::Tuple(_)
        | CompareExpr::Concat(..)
        | CompareExpr::Capture(..)
        | CompareExpr::Lower(_)
        | CompareExpr::StripPrefix(..)
        | CompareExpr::StripSuffix(..)
        | CompareExpr::CharLen(_)
        | CompareExpr::NaturalKey(_)
        | CompareExpr::Add(..)
        | CompareExpr::Subtract(..) => CanonExpr::ConstantOpaque,
    }
}

/// Pop the last `count` canonicalized items and push a `CanonExpr::Tuple`.
fn finish_canon_tuple(values: &mut Vec<CanonExpr>, count: usize) {
    let start = values.len().saturating_sub(count);
    let items = values.drain(start..).collect();
    values.push(CanonExpr::Tuple(items));
}

/// Fold a `Capture` operation over its canonicalized input.
fn finish_canon_capture(inner_canon: CanonExpr, pattern: &str) -> CanonExpr {
    match classify_capture_constancy(pattern) {
        CaptureConstancy::ConstantText(text) => CanonExpr::Text(text),
        CaptureConstancy::ConstantOpaque => CanonExpr::ConstantOpaque,
        CaptureConstancy::Dynamic => {
            if matches!(inner_canon, CanonExpr::Text(_) | CanonExpr::ConstantOpaque) {
                CanonExpr::ConstantOpaque
            } else {
                CanonExpr::Capture(Box::new(inner_canon), Box::from(pattern))
            }
        }
    }
}

/// Fold a `Lower` operation over its canonicalized input.
fn finish_canon_lower(inner_canon: CanonExpr) -> CanonExpr {
    if let CanonExpr::Text(text) = inner_canon {
        if text.is_ascii() {
            let mut folded = String::from(text);
            folded.make_ascii_lowercase();
            CanonExpr::Text(folded.into_boxed_str())
        } else {
            let mut folded = String::with_capacity(text.len());
            for ch in text.chars() {
                folded.extend(ch.to_lowercase());
            }
            CanonExpr::Text(folded.into_boxed_str())
        }
    } else {
        CanonExpr::Lower(Box::new(inner_canon))
    }
}

/// Fold a `StripPrefix` operation over its canonicalized input.
fn finish_canon_strip_prefix(inner_canon: CanonExpr, prefix: &str) -> CanonExpr {
    if let CanonExpr::Text(text) = &inner_canon
        && let Some(rest) = text.as_ref().strip_prefix(prefix)
    {
        CanonExpr::Text(Box::from(rest))
    } else {
        CanonExpr::StripPrefix(Box::new(inner_canon), Box::from(prefix))
    }
}

/// Fold a `StripSuffix` operation over its canonicalized input.
fn finish_canon_strip_suffix(inner_canon: CanonExpr, suffix: &str) -> CanonExpr {
    if let CanonExpr::Text(text) = &inner_canon
        && let Some(rest) = text.as_ref().strip_suffix(suffix)
    {
        CanonExpr::Text(Box::from(rest))
    } else {
        CanonExpr::StripSuffix(Box::new(inner_canon), Box::from(suffix))
    }
}

/// Fold a `CharLen` operation over its canonicalized input.
fn finish_canon_char_len(inner_canon: CanonExpr) -> CanonExpr {
    if let CanonExpr::Text(text) = inner_canon {
        let len = if text.is_ascii() {
            text.len()
        } else {
            text.bytes()
                .filter(|&byte| (byte & 0b1100_0000) != 0b1000_0000)
                .count()
        };
        CanonExpr::Number(i128::try_from(len).unwrap_or(i128::MAX))
    } else {
        CanonExpr::CharLen(Box::new(inner_canon))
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

/// Enqueue children or evaluate a leaf `CompareExpr` during iterative canonicalization.
fn visit_canon_expr<'a>(
    cur: &'a CompareExpr,
    work: &mut Vec<CanonWork<'a>>,
    values: &mut Vec<CanonExpr>,
) {
    match cur {
        CompareExpr::Tuple(items) => {
            work.push(CanonWork::BuildTuple(items.len()));
            work.extend(items.iter().rev().map(CanonWork::Visit));
        }
        CompareExpr::Concat(lhs, rhs) => {
            work.push(CanonWork::BuildConcat);
            work.push(CanonWork::Visit(rhs));
            work.push(CanonWork::Visit(lhs));
        }
        CompareExpr::Capture(inner, pattern) => {
            work.push(CanonWork::BuildCapture(pattern.as_ref()));
            work.push(CanonWork::Visit(inner));
        }
        CompareExpr::Lower(inner) => {
            work.push(CanonWork::BuildLower);
            work.push(CanonWork::Visit(inner));
        }
        CompareExpr::StripPrefix(inner, prefix) => {
            work.push(CanonWork::BuildStripPrefix(prefix.as_ref()));
            work.push(CanonWork::Visit(inner));
        }
        CompareExpr::StripSuffix(inner, suffix) => {
            work.push(CanonWork::BuildStripSuffix(suffix.as_ref()));
            work.push(CanonWork::Visit(inner));
        }
        CompareExpr::CharLen(inner) => {
            work.push(CanonWork::BuildCharLen);
            work.push(CanonWork::Visit(inner));
        }
        CompareExpr::NaturalKey(inner) => {
            work.push(CanonWork::BuildNaturalKey);
            work.push(CanonWork::Visit(inner));
        }
        CompareExpr::Add(lhs, rhs) => {
            work.push(CanonWork::BuildLinear(1_i128));
            work.push(CanonWork::Visit(rhs));
            work.push(CanonWork::Visit(lhs));
        }
        CompareExpr::Subtract(lhs, rhs) => {
            work.push(CanonWork::BuildLinear(-1_i128));
            work.push(CanonWork::Visit(rhs));
            work.push(CanonWork::Visit(lhs));
        }
        CompareExpr::Column(_)
        | CompareExpr::Text(_)
        | CompareExpr::Number(_)
        | CompareExpr::TextSet(_)
        | CompareExpr::NumberSet(_)
        | CompareExpr::TupleSet(_) => values.push(canonicalize_leaf(cur)),
    }
}

/// Canonicalize `expr` iteratively, folding constants and cancelling additive/subtractive identities.
fn canonicalize(expr: &CompareExpr) -> CanonExpr {
    let mut work = vec![CanonWork::Visit(expr)];
    let mut values = Vec::new();
    while let Some(step) = work.pop() {
        match step {
            CanonWork::Visit(cur) => visit_canon_expr(cur, &mut work, &mut values),
            CanonWork::BuildTuple(count) => finish_canon_tuple(&mut values, count),
            CanonWork::BuildConcat => {
                if let (Some(rhs), Some(lhs)) = (values.pop(), values.pop()) {
                    values.push(fold_concat(lhs, rhs));
                }
            }
            CanonWork::BuildCapture(pattern) => {
                if let Some(inner) = values.pop() {
                    values.push(finish_canon_capture(inner, pattern));
                }
            }
            CanonWork::BuildLower => {
                if let Some(inner) = values.pop() {
                    values.push(finish_canon_lower(inner));
                }
            }
            CanonWork::BuildStripPrefix(prefix) => {
                if let Some(inner) = values.pop() {
                    values.push(finish_canon_strip_prefix(inner, prefix));
                }
            }
            CanonWork::BuildStripSuffix(suffix) => {
                if let Some(inner) = values.pop() {
                    values.push(finish_canon_strip_suffix(inner, suffix));
                }
            }
            CanonWork::BuildCharLen => {
                if let Some(inner) = values.pop() {
                    values.push(finish_canon_char_len(inner));
                }
            }
            CanonWork::BuildNaturalKey => {
                if let Some(inner) = values.pop() {
                    values.push(CanonExpr::NaturalKey(Box::new(inner)));
                }
            }
            CanonWork::BuildLinear(sign) => {
                if let (Some(rhs), Some(lhs)) = (values.pop(), values.pop()) {
                    values.push(combine_linear(lhs, rhs, sign));
                }
            }
        }
    }
    values.pop().unwrap_or(CanonExpr::ConstantOpaque)
}

/// Collect all binding indices that genuinely survive algebraic normalization in `canon`.
fn collect_canon_bindings(canon: &CanonExpr, out: &mut BTreeSet<usize>) {
    let mut stack = vec![canon];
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

/// Collect all binding indices that `expr` genuinely depends on after algebraic normalization.
pub(super) fn effective_expr_bindings_impl(expr: &CompareExpr, out: &mut BTreeSet<usize>) {
    let canon = canonicalize(expr);
    collect_canon_bindings(&canon, out);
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
