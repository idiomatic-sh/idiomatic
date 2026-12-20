//! Pre-bound zero-recursion inner-loop check and projection instructions.
use crate::compare::types::{Comparator, Scalar, SymbolSet, WholeNumber};
use crate::operator_catalog::collections::operators::select::types::{Candidates, Selection};
use crate::steps::types::SourceOrdinal;
use core::ops::Deref;
use core::ops::DerefMut;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use std::slice::Iter as SliceIter;
use std::vec::IntoIter as VecIntoIter;

/// Empty-spelling symbol IDs in the active dictionary (`""` and optional reserved absent word).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EmptySymbols {
    /// No empty-spelling symbol IDs are present in the active dictionary.
    #[default]
    None,
    /// Exactly one empty-spelling symbol ID is present (no distinct pair exists).
    Single(CellWord),
    /// Both `""` and the reserved absent word are present with distinct IDs.
    Pair {
        /// Interned `""` symbol word.
        ordinary: CellWord,
        /// Reserved empty absent-word sentinel.
        absent: CellWord,
    },
}

/// Outcome of evaluating a flat compiled check slice against a row tuple.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlatVerdict {
    /// Every check held.
    Holds,
    /// At least one check failed.
    Fails,
}

/// Pre-resolved column accessor hoisting direct contiguous slices outside hot row loops.
#[derive(Clone, Copy, Debug)]
pub(super) enum FlatCol<'a, C> {
    /// Contiguous cell slice requiring no per-cell cursor dispatch.
    Slice(&'a [CellWord]),
    /// General column cursor fallback (translated, packed, or empty).
    Cursor(&'a C),
}

/// Pre-bound, zero-recursion check compiled from one flattened `Scalar` conjunct.
#[derive(Debug)]
pub(super) enum Check<'a, C> {
    /// Two columns of identical `CellKind`: `lhs != MAX && lhs == rhs`.
    EqCC {
        /// Left input ordinal.
        left_src: SourceOrdinal,
        /// Borrowed left column accessor.
        left_col: FlatCol<'a, C>,
        /// Right input ordinal.
        right_src: SourceOrdinal,
        /// Borrowed right column accessor.
        right_col: FlatCol<'a, C>,
    },
    /// Two columns of identical `CellKind`: `lhs != rhs || lhs == MAX` (exact `compare_cells` semantics).
    NeCC {
        /// Left input ordinal.
        left_src: SourceOrdinal,
        /// Borrowed left column accessor.
        left_col: FlatCol<'a, C>,
        /// Right input ordinal.
        right_src: SourceOrdinal,
        /// Borrowed right column accessor.
        right_col: FlatCol<'a, C>,
    },
    /// Column compared for equality to a present constant word of matching domain.
    EqCK {
        /// Input ordinal.
        src: SourceOrdinal,
        /// Borrowed column accessor.
        col: FlatCol<'a, C>,
        /// Present (`!= u64::MAX`) constant word.
        val: CellWord,
    },
    /// Column compared for inequality to a present constant word of matching domain.
    NeCK {
        /// Input ordinal.
        src: SourceOrdinal,
        /// Borrowed column accessor.
        col: FlatCol<'a, C>,
        /// Present (`!= u64::MAX`) constant word.
        val: CellWord,
    },
    /// Positive `Scalar::MemberSet` (`Membership::Inside`) on matching domain.
    InSet {
        /// Input ordinal.
        src: SourceOrdinal,
        /// Borrowed column accessor.
        col: FlatCol<'a, C>,
        /// Sparse 64-bit word bitset.
        set: &'a SymbolSet,
    },
    /// Negative `Scalar::MemberSet` (`Membership::Outside`, admitting absent cells) on matching domain.
    NotInSet {
        /// Input ordinal.
        src: SourceOrdinal,
        /// Borrowed column accessor.
        col: FlatCol<'a, C>,
        /// Sparse 64-bit word bitset.
        set: &'a SymbolSet,
    },
    /// Negative `Scalar::MemberSet` (`Membership::OutsidePresent`, rejecting absent cells) on matching domain.
    NotEqSet {
        /// Input ordinal.
        src: SourceOrdinal,
        /// Borrowed column accessor.
        col: FlatCol<'a, C>,
        /// Sparse 64-bit word bitset.
        set: &'a SymbolSet,
    },
    /// Signed integer ordering (`CellKind::Number`) between two columns.
    SignedCC {
        /// Ordering comparator (`<`, `<=`, `>`, `>=`).
        op: Comparator,
        /// Left input ordinal.
        left_src: SourceOrdinal,
        /// Borrowed left column accessor.
        left_col: FlatCol<'a, C>,
        /// Right input ordinal.
        right_src: SourceOrdinal,
        /// Borrowed right column accessor.
        right_col: FlatCol<'a, C>,
    },
    /// Signed integer ordering (`CellKind::Number`) between a column and a present constant.
    SignedCK {
        /// Ordering comparator (`<`, `<=`, `>`, `>=`).
        op: Comparator,
        /// Input ordinal.
        src: SourceOrdinal,
        /// Borrowed column accessor.
        col: FlatCol<'a, C>,
        /// Present signed constant.
        val: WholeNumber,
    },
    /// Unsigned ordering (`CellKind::Node | CellKind::Span`) between two columns.
    UnsignedCC {
        /// Ordering comparator (`<`, `<=`, `>`, `>=`).
        op: Comparator,
        /// Left input ordinal.
        left_src: SourceOrdinal,
        /// Borrowed left column accessor.
        left_col: FlatCol<'a, C>,
        /// Right input ordinal.
        right_src: SourceOrdinal,
        /// Borrowed right column accessor.
        right_col: FlatCol<'a, C>,
    },
    /// Unsigned ordering (`CellKind::Node | CellKind::Span`) between a column and a present constant.
    UnsignedCK {
        /// Ordering comparator (`<`, `<=`, `>`, `>=`).
        op: Comparator,
        /// Input ordinal.
        src: SourceOrdinal,
        /// Borrowed column accessor.
        col: FlatCol<'a, C>,
        /// Present unsigned constant.
        val: CellWord,
    },
    /// Constant boolean verdict that always fails (constant true conjuncts are elided).
    AlwaysFails,
    /// Arbitrary scalar conjunct evaluated by the caller's general evaluator.
    Fallback(&'a Scalar),
}

/// Pre-bound output column projection avoiding recursive `Scalar` dispatch for direct columns.
#[derive(Debug)]
pub(super) enum FlatProjection<'a, C> {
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

/// Compiled predicate retaining native instructions or an authored scalar.
#[derive(Debug)]
pub struct FlatCheck<'a, C>(pub(super) Check<'a, C>);
impl<'a, C> From<&'a Scalar> for FlatCheck<'a, C> {
    fn from(term: &'a Scalar) -> Self {
        Self(Check::Fallback(term))
    }
}
impl<'a, C> From<&FlatCheck<'a, C>> for Option<&'a Scalar> {
    fn from(program: &FlatCheck<'a, C>) -> Self {
        if let Check::Fallback(term) = &program.0 {
            Some(*term)
        } else {
            None
        }
    }
}

/// Compiled projection retaining native instructions or an authored scalar.
#[derive(Debug)]
pub struct FlatProj<'a, C>(pub(super) FlatProjection<'a, C>);
impl<'a, C> From<&'a Scalar> for FlatProj<'a, C> {
    fn from(term: &'a Scalar) -> Self {
        Self(FlatProjection::Fallback(term))
    }
}
impl<'a, C> From<&FlatProj<'a, C>> for Option<&'a Scalar> {
    fn from(program: &FlatProj<'a, C>) -> Self {
        if let FlatProjection::Fallback(term) = &program.0 {
            Some(*term)
        } else {
            None
        }
    }
}

/// Constraint enforced before the first source is scanned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanExtent {
    /// No column has been prefiltered.
    Full,
    /// The bucket has already constrained this column.
    Bucket(ColumnNumber),
}

/// Predicate and source facts available to the scan planner.
#[derive(Debug, Clone, Copy)]
pub struct ScanFilter<'a> {
    /// Authored candidate index.
    pub authored: &'a Candidates,
    /// Complete predicate, including constraints handled by the index.
    pub condition: &'a Scalar,
    /// Number of input tables.
    pub input_count: Count,
    /// Constraints already applied to the first table.
    pub extent: ScanExtent,
    /// Empty-spelling symbol IDs in the active dictionary.
    pub empty: EmptySymbols,
}

/// Crate-internal wrapper for a [`ScanFilter`] built from [`Selection`].
pub(crate) struct SelectionFilter<'a>(pub(crate) ScanFilter<'a>);

impl<'a> From<(&'a Selection, Count, Option<ColumnNumber>, EmptySymbols)> for SelectionFilter<'a> {
    fn from(
        (selection, input_count, bucket, empty): (
            &'a Selection,
            Count,
            Option<ColumnNumber>,
            EmptySymbols,
        ),
    ) -> Self {
        Self(ScanFilter {
            authored: &selection.candidates,
            condition: &selection.condition,
            input_count,
            extent: bucket.map_or(ScanExtent::Full, ScanExtent::Bucket),
            empty,
        })
    }
}

/// Compiled predicate checks for a single scan.
#[repr(transparent)]
#[derive(Debug)]
pub struct CompiledChecks<'a, C>(pub Vec<FlatCheck<'a, C>>);

impl<C> Default for CompiledChecks<'_, C> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<'a, C> Deref for CompiledChecks<'a, C> {
    type Target = Vec<FlatCheck<'a, C>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<C> DerefMut for CompiledChecks<'_, C> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<'a, C> From<Vec<FlatCheck<'a, C>>> for CompiledChecks<'a, C> {
    fn from(value: Vec<FlatCheck<'a, C>>) -> Self {
        Self(value)
    }
}

impl<'a, C> From<CompiledChecks<'a, C>> for Vec<FlatCheck<'a, C>> {
    fn from(value: CompiledChecks<'a, C>) -> Self {
        value.0
    }
}

impl<'a, C> AsRef<[FlatCheck<'a, C>]> for CompiledChecks<'a, C> {
    fn as_ref(&self) -> &[FlatCheck<'a, C>] {
        &self.0
    }
}

impl<'a, C> IntoIterator for CompiledChecks<'a, C> {
    type Item = FlatCheck<'a, C>;
    type IntoIter = VecIntoIter<FlatCheck<'a, C>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'b, 'a, C> IntoIterator for &'b CompiledChecks<'a, C> {
    type Item = &'b FlatCheck<'a, C>;
    type IntoIter = SliceIter<'b, FlatCheck<'a, C>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a, C> FromIterator<FlatCheck<'a, C>> for CompiledChecks<'a, C> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = FlatCheck<'a, C>>,
    {
        Self(iter.into_iter().collect())
    }
}

/// Compiled output column projections for a single scan.
#[repr(transparent)]
#[derive(Debug)]
pub struct CompiledProjections<'a, C>(pub Vec<FlatProj<'a, C>>);

impl<C> Default for CompiledProjections<'_, C> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<'a, C> Deref for CompiledProjections<'a, C> {
    type Target = Vec<FlatProj<'a, C>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<C> DerefMut for CompiledProjections<'_, C> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<'a, C> From<Vec<FlatProj<'a, C>>> for CompiledProjections<'a, C> {
    fn from(value: Vec<FlatProj<'a, C>>) -> Self {
        Self(value)
    }
}

impl<'a, C> From<CompiledProjections<'a, C>> for Vec<FlatProj<'a, C>> {
    fn from(value: CompiledProjections<'a, C>) -> Self {
        value.0
    }
}

impl<'a, C> AsRef<[FlatProj<'a, C>]> for CompiledProjections<'a, C> {
    fn as_ref(&self) -> &[FlatProj<'a, C>] {
        &self.0
    }
}

impl<'a, C> IntoIterator for CompiledProjections<'a, C> {
    type Item = FlatProj<'a, C>;
    type IntoIter = VecIntoIter<FlatProj<'a, C>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'b, 'a, C> IntoIterator for &'b CompiledProjections<'a, C> {
    type Item = &'b FlatProj<'a, C>;
    type IntoIter = SliceIter<'b, FlatProj<'a, C>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a, C> FromIterator<FlatProj<'a, C>> for CompiledProjections<'a, C> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = FlatProj<'a, C>>,
    {
        Self(iter.into_iter().collect())
    }
}

/// Prepared candidate scan choice and residual compiled checks for a non-band select.
#[derive(Debug)]
pub struct SelectScanPlan<'a, C> {
    /// Effective candidate scan (falls back to `Candidates::All` when already bucketed).
    pub candidates: &'a Candidates,
    /// Compiled residual predicate checks.
    pub checks: CompiledChecks<'a, C>,
}
