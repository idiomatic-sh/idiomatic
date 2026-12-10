//! Pre-bound zero-recursion inner-loop check and projection instructions.
use crate::compare::types::{Comparator, Scalar, SymbolSet, WholeNumber};
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use ryo_table::CellWord;

/// Outcome of evaluating a flat compiled check slice against a row tuple.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FlatVerdict {
    /// Every check held.
    Holds,
    /// At least one check failed.
    Fails,
}

/// Pre-bound, zero-recursion check compiled from one flattened `Scalar` conjunct.
pub(crate) enum FlatCheck<'a, C> {
    /// Two columns of identical `CellKind`: `lhs != MAX && lhs == rhs`.
    EqCC {
        /// Left input ordinal.
        left_src: SourceOrdinal,
        /// Borrowed left column cursor.
        left_col: &'a C,
        /// Right input ordinal.
        right_src: SourceOrdinal,
        /// Borrowed right column cursor.
        right_col: &'a C,
    },
    /// Two columns of identical `CellKind`: `lhs != rhs || lhs == MAX` (exact `compare_cells` semantics).
    NeCC {
        /// Left input ordinal.
        left_src: SourceOrdinal,
        /// Borrowed left column cursor.
        left_col: &'a C,
        /// Right input ordinal.
        right_src: SourceOrdinal,
        /// Borrowed right column cursor.
        right_col: &'a C,
    },
    /// Column compared for equality to a present constant word of matching domain.
    EqCK {
        /// Input ordinal.
        src: SourceOrdinal,
        /// Borrowed column cursor.
        col: &'a C,
        /// Present (`!= u64::MAX`) constant word.
        val: CellWord,
    },
    /// Column compared for inequality to a present constant word of matching domain.
    NeCK {
        /// Input ordinal.
        src: SourceOrdinal,
        /// Borrowed column cursor.
        col: &'a C,
        /// Present (`!= u64::MAX`) constant word.
        val: CellWord,
    },
    /// Positive `Scalar::MemberSet` (`Membership::Inside`) on matching domain.
    InSet {
        /// Input ordinal.
        src: SourceOrdinal,
        /// Borrowed column cursor.
        col: &'a C,
        /// Sparse 64-bit word bitset.
        set: &'a SymbolSet,
    },
    /// Negative `Scalar::MemberSet` (`Membership::Outside`, admitting absent cells) on matching domain.
    NotInSet {
        /// Input ordinal.
        src: SourceOrdinal,
        /// Borrowed column cursor.
        col: &'a C,
        /// Sparse 64-bit word bitset.
        set: &'a SymbolSet,
    },
    /// Negative `Scalar::MemberSet` (`Membership::OutsidePresent`, rejecting absent cells) on matching domain.
    NotEqSet {
        /// Input ordinal.
        src: SourceOrdinal,
        /// Borrowed column cursor.
        col: &'a C,
        /// Sparse 64-bit word bitset.
        set: &'a SymbolSet,
    },
    /// Signed integer ordering (`CellKind::Number`) between two columns.
    SignedCC {
        /// Ordering comparator (`<`, `<=`, `>`, `>=`).
        op: Comparator,
        /// Left input ordinal.
        left_src: SourceOrdinal,
        /// Borrowed left column cursor.
        left_col: &'a C,
        /// Right input ordinal.
        right_src: SourceOrdinal,
        /// Borrowed right column cursor.
        right_col: &'a C,
    },
    /// Signed integer ordering (`CellKind::Number`) between a column and a present constant.
    SignedCK {
        /// Ordering comparator (`<`, `<=`, `>`, `>=`).
        op: Comparator,
        /// Input ordinal.
        src: SourceOrdinal,
        /// Borrowed column cursor.
        col: &'a C,
        /// Present signed constant.
        val: WholeNumber,
    },
    /// Unsigned ordering (`CellKind::Node | CellKind::Span`) between two columns.
    UnsignedCC {
        /// Ordering comparator (`<`, `<=`, `>`, `>=`).
        op: Comparator,
        /// Left input ordinal.
        left_src: SourceOrdinal,
        /// Borrowed left column cursor.
        left_col: &'a C,
        /// Right input ordinal.
        right_src: SourceOrdinal,
        /// Borrowed right column cursor.
        right_col: &'a C,
    },
    /// Unsigned ordering (`CellKind::Node | CellKind::Span`) between a column and a present constant.
    UnsignedCK {
        /// Ordering comparator (`<`, `<=`, `>`, `>=`).
        op: Comparator,
        /// Input ordinal.
        src: SourceOrdinal,
        /// Borrowed column cursor.
        col: &'a C,
        /// Present unsigned constant.
        val: CellWord,
    },
    /// Constant boolean verdict that always fails (constant true conjuncts are elided).
    AlwaysFails,
    /// Arbitrary scalar conjunct evaluated by the caller's general evaluator.
    Fallback(&'a Scalar),
}

/// Pre-bound output column projection avoiding recursive `Scalar` dispatch for direct columns.
pub(crate) enum FlatProj<'a, C> {
    /// Direct column copy from `src` via pre-bound cursor `col`.
    Column {
        /// Input ordinal.
        src: SourceOrdinal,
        /// Borrowed column cursor.
        col: &'a C,
    },
    /// Constant cell word.
    Value(CellWord),
    /// Computed projection expression evaluated via the caller's general evaluator.
    Fallback(&'a Scalar),
}
