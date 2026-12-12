//! Pre-bound zero-recursion inner-loop check and projection instructions.
use crate::compare::types::{Comparator, Scalar, SymbolSet, WholeNumber};
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use ryo_table::{CellWord, Count};

/// Outcome of evaluating a flat compiled check slice against a row tuple.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FlatVerdict {
    /// Every check held.
    Holds,
    /// At least one check failed.
    Fails,
}

/// Pre-resolved column accessor hoisting direct contiguous slices outside hot row loops.
#[derive(Clone, Copy)]
pub(crate) enum FlatCol<'a, C> {
    /// Contiguous cell slice requiring no per-cell cursor dispatch.
    Slice(&'a [CellWord]),
    /// General column cursor fallback (translated, packed, or empty).
    Cursor(&'a C),
}

/// Source ordinal paired with its pre-bound column accessor.
#[derive(Clone, Copy)]
pub(crate) struct FlatRead<'a, C> {
    /// Input ordinal.
    pub src: SourceOrdinal,
    /// Borrowed column accessor.
    pub col: FlatCol<'a, C>,
}

/// Pre-bound, zero-recursion check compiled from one flattened `Scalar` conjunct.
#[derive(Clone, Copy)]
pub(crate) enum FlatCheck<'a, C> {
    /// Two columns of identical `CellKind`: `lhs != MAX && lhs == rhs`.
    EqCC(FlatRead<'a, C>, FlatRead<'a, C>),
    /// Two columns of identical `CellKind`: `lhs != rhs || lhs == MAX` (exact `compare_cells` semantics).
    NeCC(FlatRead<'a, C>, FlatRead<'a, C>),
    /// Column compared for equality to a present constant word of matching domain.
    EqCK(FlatRead<'a, C>, CellWord),
    /// Column compared for inequality to a present constant word of matching domain.
    NeCK(FlatRead<'a, C>, CellWord),
    /// Positive `Scalar::MemberSet` (`Membership::Inside`) on matching domain.
    InSet(FlatRead<'a, C>, &'a SymbolSet),
    /// Negative `Scalar::MemberSet` (`Membership::Outside`, admitting absent cells) on matching domain.
    NotInSet(FlatRead<'a, C>, &'a SymbolSet),
    /// Negative `Scalar::MemberSet` (`Membership::OutsidePresent`, rejecting absent cells) on matching domain.
    NotEqSet(FlatRead<'a, C>, &'a SymbolSet),
    /// Signed integer ordering (`CellKind::Number`) between two columns.
    SignedCC(Comparator, FlatRead<'a, C>, FlatRead<'a, C>),
    /// Signed integer ordering (`CellKind::Number`) between a column and a present constant.
    SignedCK(Comparator, FlatRead<'a, C>, WholeNumber),
    /// Unsigned ordering (`CellKind::Node | CellKind::Span`) between two columns.
    UnsignedCC(Comparator, FlatRead<'a, C>, FlatRead<'a, C>),
    /// Unsigned ordering (`CellKind::Node | CellKind::Span`) between a column and a present constant.
    UnsignedCK(Comparator, FlatRead<'a, C>, CellWord),
    /// Constant boolean verdict that always fails (constant true conjuncts are elided).
    AlwaysFails,
    /// Arbitrary scalar conjunct evaluated by the caller's general evaluator.
    Fallback(&'a Scalar),
}

/// Pre-bound output column projection avoiding recursive `Scalar` dispatch for direct columns.
#[derive(Clone, Copy)]
pub(crate) enum FlatProj<'a, C> {
    /// Direct column copy from `src` via pre-bound accessor `col`.
    Column {
        /// Input ordinal.
        src: SourceOrdinal,
        /// Borrowed column accessor.
        col: FlatCol<'a, C>,
    },
    /// Constant cell word.
    Value(CellWord),
    /// Computed projection expression evaluated via the caller's general evaluator.
    Fallback(&'a Scalar),
}

/// Inline capacity for stack-resident compiled checks and projections before spilling to `Vec`.
pub(crate) const INLINE_FLAT: usize = 8;

/// Stack-inline cursor capacity covering common input table widths with zero heap allocation.
pub(crate) const INLINE_TABLE_CURSORS: usize = 8;

/// All opened physical column cursors of one input table, stack-inline up to `INLINE_TABLE_CURSORS`.
pub(crate) enum TableCursors<C> {
    /// Zero-width input table.
    Empty,
    /// Up to `INLINE_TABLE_CURSORS` opened cursors stored inline on the stack.
    Inline {
        /// Fixed-capacity cursor array.
        slots: [C; INLINE_TABLE_CURSORS],
        /// Number of populated leading entries (`1..=INLINE_TABLE_CURSORS`).
        len: Count,
    },
    /// Heap fallback for input tables wider than `INLINE_TABLE_CURSORS`.
    Wide(Vec<C>),
}

/// Stack-inline list of compiled `FlatCheck`s avoiding heap allocation for `<= INLINE_FLAT` checks.
pub(crate) struct FlatChecks<'a, C> {
    /// Fixed-capacity inline check slots (active when `wide` is empty).
    pub(super) slots: [FlatCheck<'a, C>; INLINE_FLAT],
    /// Number of populated leading entries in `slots` (`0..=INLINE_FLAT`).
    pub(super) len: Count,
    /// Heap spill buffer used only when more than `INLINE_FLAT` checks are present or wrapped.
    pub(super) wide: Vec<FlatCheck<'a, C>>,
}

/// Stack-inline list of compiled `FlatProj`s avoiding heap allocation for `<= INLINE_FLAT` outputs.
pub(crate) struct FlatProjs<'a, C> {
    /// Fixed-capacity inline projection slots (active when `wide` is empty).
    pub(super) slots: [FlatProj<'a, C>; INLINE_FLAT],
    /// Number of populated leading entries in `slots` (`0..=INLINE_FLAT`).
    pub(super) len: Count,
    /// Heap spill buffer used only when more than `INLINE_FLAT` outputs are present or wrapped.
    pub(super) wide: Vec<FlatProj<'a, C>>,
}
