//! Primitive domain newtypes and iterative-`Drop` canonical expression schema for `compare_lowerer`.

use ryo_relations::cells::types::Integer;
use ryo_relations::table::types::Count;
use std::borrow::Borrow;
use std::mem;

/// Borrowed UTF-8 slice wrapper used inside `compare_lowerer` maps, worklists, and helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub(super) struct PlanTextSlice<'a>(pub(super) &'a str);

/// Owned UTF-8 scratch buffer wrapper for concatenation folding and glob translation.
#[derive(Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct PlanTextBuf(pub(super) String);

/// Owned immutable UTF-8 text atom stored inside canonical expressions and HIR constancy results.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub(super) struct PlanCanonText(pub(super) Box<str>);

impl Borrow<str> for PlanCanonText {
    fn borrow(&self) -> &str {
        self.0.as_ref()
    }
}

/// Signed 128-bit coefficient or folded constant inside normalized linear combinations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub(super) struct LinearCoeff(pub(super) i128);

/// Shared byte arena storing exact constant byte sequences during HIR constancy analysis.
#[derive(Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct HirBytePool(pub(super) Vec<u8>);

/// Borrowed byte slice wrapper passed into HIR constancy byte-pool interning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct HirByteSlice<'a>(pub(super) &'a [u8]);

/// Dense index of one directed hyperedge inside `JoinGraph`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub(super) struct JoinEdgeId(pub(super) usize);

/// Slice range into [`HirBytePool`] holding one exact byte sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HirPoolSpan {
    /// Start byte offset into `pool`.
    pub(super) start: Count,
    /// Byte length (guaranteed `<= MAX_CONST_EXPAND_BYTES`).
    pub(super) len: Count,
}

/// Ordered cell-domain discriminant for canonical expression keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum CanonCellType {
    /// Text column.
    Text,
    /// Number column.
    Number,
    /// File column.
    File,
    /// Span column.
    Span,
    /// Witness identity column.
    Witness,
}

/// One non-zero `(term, coeff)` pair inside `CanonExpr::Linear`.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct LinearTerm {
    /// Canonicalized base sub-expression.
    pub(super) term: CanonExpr,
    /// Non-zero signed linear coefficient.
    pub(super) coeff: LinearCoeff,
}

impl Drop for LinearTerm {
    fn drop(&mut self) {
        if !matches!(self.term, CanonExpr::ConstantOpaque) {
            let owned = mem::replace(&mut self.term, CanonExpr::ConstantOpaque);
            drop(owned);
        }
    }
}

/// Canonicalized scalar expression used for algebraic cancellation detection.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum CanonExpr {
    /// Direct column reference `(binding, column, cell_type)`.
    Column(Count, Count, CanonCellType),
    /// Constant UTF-8 text literal.
    Text(PlanCanonText),
    /// Opaque constant (unmatchable or non-UTF-8 fixed output) carrying zero binding dependency.
    ConstantOpaque,
    /// Constant integer literal.
    Number(LinearCoeff),
    /// Constant text set.
    TextSet(Vec<PlanCanonText>),
    /// Constant number set.
    NumberSet(Vec<Integer>),
    /// Constant tuple set.
    TupleSet(Vec<Vec<PlanCanonText>>),
    /// Tuple of canonicalized items.
    Tuple(Vec<Self>),
    /// Flattened concatenation of canonicalized parts.
    Concat(Vec<Self>),
    /// Regex capture over canonicalized input.
    Capture(Box<Self>, PlanCanonText),
    /// Lowercased canonicalized input.
    Lower(Box<Self>),
    /// Prefix-stripped canonicalized input.
    StripPrefix(Box<Self>, PlanCanonText),
    /// Suffix-stripped canonicalized input.
    StripSuffix(Box<Self>, PlanCanonText),
    /// Unicode character length of canonicalized input.
    CharLen(Box<Self>),
    /// Natural sort key of canonicalized input.
    NaturalKey(Box<Self>),
    /// Normalized linear combination `constant + sum(coeff_i * term_i)` with non-zero coefficients.
    Linear {
        /// Folded integer constant term.
        constant: LinearCoeff,
        /// Sorted non-zero linear terms.
        terms: Vec<LinearTerm>,
    },
}

impl Drop for CanonExpr {
    fn drop(&mut self) {
        let mut stack = match self {
            Self::Tuple(items) | Self::Concat(items) if !items.is_empty() => mem::take(items),
            Self::Capture(inner, _)
            | Self::Lower(inner)
            | Self::StripPrefix(inner, _)
            | Self::StripSuffix(inner, _)
            | Self::CharLen(inner)
            | Self::NaturalKey(inner)
                if !matches!(**inner, Self::ConstantOpaque) =>
            {
                let mut out = Vec::with_capacity(8_usize);
                out.push(mem::replace(&mut **inner, Self::ConstantOpaque));
                out
            }
            Self::Linear { terms, .. } if !terms.is_empty() => {
                let mut out = Vec::with_capacity(terms.len());
                out.extend(
                    terms
                        .drain(..)
                        .map(|mut entry| mem::replace(&mut entry.term, Self::ConstantOpaque)),
                );
                out
            }
            Self::Column(..)
            | Self::Text(_)
            | Self::ConstantOpaque
            | Self::Number(_)
            | Self::TextSet(_)
            | Self::NumberSet(_)
            | Self::TupleSet(_)
            | Self::Tuple(_)
            | Self::Concat(_)
            | Self::Capture(..)
            | Self::Lower(_)
            | Self::StripPrefix(..)
            | Self::StripSuffix(..)
            | Self::CharLen(_)
            | Self::NaturalKey(_)
            | Self::Linear { .. } => return,
        };
        while let Some(mut node) = stack.pop() {
            match &mut node {
                Self::Tuple(items) | Self::Concat(items) => stack.append(items),
                Self::Capture(inner, _)
                | Self::Lower(inner)
                | Self::StripPrefix(inner, _)
                | Self::StripSuffix(inner, _)
                | Self::CharLen(inner)
                | Self::NaturalKey(inner) => {
                    stack.push(mem::replace(&mut **inner, Self::ConstantOpaque));
                }
                Self::Linear { terms, .. } => {
                    stack.extend(
                        terms
                            .drain(..)
                            .map(|mut entry| mem::replace(&mut entry.term, Self::ConstantOpaque)),
                    );
                }
                Self::Column(..)
                | Self::Text(_)
                | Self::ConstantOpaque
                | Self::Number(_)
                | Self::TextSet(_)
                | Self::NumberSet(_)
                | Self::TupleSet(_) => {}
            }
        }
    }
}
