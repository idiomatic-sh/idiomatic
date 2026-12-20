//! Pre-bound zero-recursion inner-loop check and projection instructions.
use crate::compare::types::{Comparator, Scalar, SymbolSet, WholeNumber};
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, CheckEntry, CompiledProjSpec, CrossCheckSpec, Fallibility, Selection,
    TaggedCheckSpec,
};
use crate::steps::types::SourceOrdinal;
use core::ops::Deref;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellWord, Count};
use ryo_tree::tree_read::types::Presence;

/// Inline capacity for stack-resident compiled checks and projections before spilling to `Vec`.
pub const INLINE_FLAT: usize = 16;

/// Stack-inline cursor capacity covering common input table widths with zero heap allocation.
pub const INLINE_TABLE_CURSORS: usize = 8;

/// All opened physical column cursors of one input table, stack-inline up to `INLINE_TABLE_CURSORS`.
#[derive(Debug)]
pub enum TableCursors<C> {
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

impl<C> AsRef<[C]> for TableCursors<C> {
    #[inline]
    fn as_ref(&self) -> &[C] {
        match self {
            Self::Empty => &[],
            Self::Inline { slots, len } => slots.get(..usize::from(*len)).unwrap_or(&[]),
            Self::Wide(vec) => vec.as_slice(),
        }
    }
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
#[derive(Debug)]
pub(super) enum FlatCol<'a, C> {
    /// Contiguous cell slice requiring no per-cell cursor dispatch.
    Slice(&'a [CellWord]),
    /// General column cursor fallback (translated, packed, or empty).
    Cursor(&'a C),
}

impl<C> Clone for FlatCol<'_, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<C> Copy for FlatCol<'_, C> {}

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
    /// Constant boolean verdict that always fails.
    AlwaysFails,
    /// Text/dictionary/function scalar leaf (`Test`, `Call`, `RejectedPattern`, `File` literal, `Symbol` order).
    ScalarText(&'a Scalar),
}

impl<C> Clone for Check<'_, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<C> Copy for Check<'_, C> {}

/// Control-flow transition taken after evaluating one flat bytecode check instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BranchTarget {
    /// Continue execution at instruction index `pc`.
    Jump(u16),
    /// Terminate immediately: the predicate held.
    Hold,
    /// Terminate immediately: the predicate failed.
    Fail,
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

impl<C> Clone for FlatProjection<'_, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<C> Copy for FlatProjection<'_, C> {}

/// One instruction in a linear short-circuiting predicate program.
#[derive(Debug)]
pub struct FlatCheck<'a, C> {
    /// Leaf operation evaluated on the current row tuple.
    pub(super) op: Check<'a, C>,
    /// Control-flow target when `op` evaluates to true.
    pub(super) on_true: BranchTarget,
    /// Control-flow target when `op` evaluates to false.
    pub(super) on_false: BranchTarget,
}

impl<C> Clone for FlatCheck<'_, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<C> Copy for FlatCheck<'_, C> {}

impl<'a, C> FlatCheck<'a, C> {
    /// Wrap a single leaf operation as a standalone check (`Hold` on true, `Fail` on false).
    pub(super) const fn leaf(op: Check<'a, C>) -> Self {
        Self {
            op,
            on_true: BranchTarget::Hold,
            on_false: BranchTarget::Fail,
        }
    }
}

impl<'a, C> From<&'a Scalar> for FlatCheck<'a, C> {
    fn from(term: &'a Scalar) -> Self {
        Self::leaf(Check::ScalarText(term))
    }
}
impl<'a, C> From<&FlatCheck<'a, C>> for Option<&'a Scalar> {
    fn from(program: &FlatCheck<'a, C>) -> Self {
        if let Check::ScalarText(term) = &program.op {
            Some(*term)
        } else {
            None
        }
    }
}

/// Compiled projection retaining native instructions or an authored scalar.
#[derive(Debug)]
pub struct FlatProj<'a, C>(pub(super) FlatProjection<'a, C>);

impl<C> Clone for FlatProj<'_, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<C> Copy for FlatProj<'_, C> {}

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

/// Stack-inline list of compiled `FlatCheck`s avoiding heap allocation for `<= INLINE_FLAT` checks.
#[derive(Debug)]
pub struct FlatChecks<'a, C> {
    /// Fixed-capacity inline check slots (active when `wide` is empty).
    pub(super) slots: [FlatCheck<'a, C>; INLINE_FLAT],
    /// Number of populated leading entries in `slots` (`0..=INLINE_FLAT`).
    pub(super) len: Count,
    /// Heap spill buffer used only when more than `INLINE_FLAT` checks are present.
    pub(super) wide: Vec<FlatCheck<'a, C>>,
}

impl<C> Default for FlatChecks<'_, C> {
    #[inline]
    fn default() -> Self {
        Self {
            slots: [const { FlatCheck::leaf(Check::AlwaysFails) }; INLINE_FLAT],
            len: Count(0_usize),
            wide: Vec::new(),
        }
    }
}

impl<'a, C> Deref for FlatChecks<'a, C> {
    type Target = [FlatCheck<'a, C>];

    #[inline]
    fn deref(&self) -> &Self::Target {
        if self.wide.is_empty() {
            self.slots.get(..usize::from(self.len)).unwrap_or(&[])
        } else {
            self.wide.as_slice()
        }
    }
}

impl<'a, C> FromIterator<FlatCheck<'a, C>> for FlatChecks<'a, C> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = FlatCheck<'a, C>>,
    {
        let mut out = Self::default();
        for check in iter {
            if !out.wide.is_empty() {
                out.wide.push(check);
                continue;
            }
            let used = usize::from(out.len);
            if let Some(slot) = out.slots.get_mut(used) {
                *slot = check;
                out.len = Count::from(used + 1_usize);
            } else {
                out.wide.reserve(INLINE_FLAT * 2_usize);
                out.wide.extend_from_slice(&out.slots);
                out.wide.push(check);
            }
        }
        out
    }
}

/// Stack-inline list of compiled `FlatProj`s avoiding heap allocation for `<= INLINE_FLAT` outputs.
#[derive(Debug)]
pub struct FlatProjs<'a, C> {
    /// Fixed-capacity inline projection slots (active when `wide` is empty).
    pub(super) slots: [FlatProj<'a, C>; INLINE_FLAT],
    /// Number of populated leading entries in `slots` (`0..=INLINE_FLAT`).
    pub(super) len: Count,
    /// Heap spill buffer used only when more than `INLINE_FLAT` outputs are present.
    pub(super) wide: Vec<FlatProj<'a, C>>,
}

impl<C> Default for FlatProjs<'_, C> {
    #[inline]
    fn default() -> Self {
        Self {
            slots: [const { FlatProj(FlatProjection::Value(CellWord(u64::MAX))) }; INLINE_FLAT],
            len: Count(0_usize),
            wide: Vec::new(),
        }
    }
}

impl<'a, C> Deref for FlatProjs<'a, C> {
    type Target = [FlatProj<'a, C>];

    #[inline]
    fn deref(&self) -> &Self::Target {
        if self.wide.is_empty() {
            self.slots.get(..usize::from(self.len)).unwrap_or(&[])
        } else {
            self.wide.as_slice()
        }
    }
}

impl<'a, C> FromIterator<FlatProj<'a, C>> for FlatProjs<'a, C> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = FlatProj<'a, C>>,
    {
        let mut out = Self::default();
        for proj in iter {
            if !out.wide.is_empty() {
                out.wide.push(proj);
                continue;
            }
            let used = usize::from(out.len);
            if let Some(slot) = out.slots.get_mut(used) {
                *slot = proj;
                out.len = Count::from(used + 1_usize);
            } else {
                out.wide.reserve(INLINE_FLAT * 2_usize);
                out.wide.extend_from_slice(&out.slots);
                out.wide.push(proj);
            }
        }
        out
    }
}

/// Optional bucketed column to elide while binding tagged single-source check specs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipColumn {
    /// No column is elided.
    None,
    /// Elide checks already guaranteed by bucketing on this column.
    Column(ColumnNumber),
}

impl From<Option<ColumnNumber>> for SkipColumn {
    fn from(column: Option<ColumnNumber>) -> Self {
        column.map_or(Self::None, Self::Column)
    }
}

/// Optional candidate predicate index to elide while binding tagged single-source check specs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipPredicate {
    /// No predicate index is elided.
    None,
    /// Elide the check matching this original conjunct ordinal.
    Index(Count),
}

impl From<Option<Count>> for SkipPredicate {
    fn from(index: Option<Count>) -> Self {
        index.map_or(Self::None, Self::Index)
    }
}

/// Request to bind precompiled check specs against opened column cursors.
#[derive(Debug, Clone, Copy)]
pub enum CompiledChecksRequest<'spec, 'expr> {
    /// Bind plain constant or residual check entries.
    Entries {
        /// Precompiled check entries.
        entries: &'spec [CheckEntry],
        /// Root condition AST for `MemberSet` and fallback path resolution.
        root: &'expr Scalar,
    },
    /// Bind tagged single-source check specs with optional bucket and candidate elision.
    Tagged {
        /// Precompiled single-source checks.
        specs: &'spec [TaggedCheckSpec],
        /// Bucketed column already enforced before row evaluation.
        skip_bucket: SkipColumn,
        /// Candidate predicate index already enforced by an indexed scan.
        skip_pred: SkipPredicate,
        /// Root condition AST for `MemberSet` and fallback path resolution.
        root: &'expr Scalar,
    },
    /// Bind tagged cross-source check specs with optional primary-key and single-file elision.
    Cross {
        /// Precompiled cross-source checks.
        specs: &'spec [CrossCheckSpec],
        /// Whether exact single-column primary equijoin keys are elided.
        elide_primary: Presence,
        /// Whether `CellKind::File` equalities are elided (`PairPhase::SingleFileClean`).
        elide_file: Presence,
        /// Root condition AST for `MemberSet` and fallback path resolution.
        root: &'expr Scalar,
    },
}

/// Source expressions (and optional precompiled specs) for output projection binding.
#[derive(Debug, Clone, Copy)]
pub enum ProjectionSource<'a> {
    /// Compile directly from authored projection expressions.
    Dynamic(&'a [Scalar]),
    /// Bind precompiled projection specs with `values` retained only for fallback expressions.
    Precompiled {
        /// Authored projection expressions for fallback lookup.
        values: &'a [Scalar],
        /// Precompiled lifetime-free projection specs.
        specs: &'a [CompiledProjSpec],
    },
}

/// Constraint enforced before the first source is scanned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanExtent {
    /// No column has been prefiltered.
    Full,
    /// The bucket has already constrained this column.
    Bucket(ColumnNumber),
}

/// Whether a select predicate was statically proven pure or may fault.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanPurity {
    /// Predicate cannot fault and may be reordered or bucket-elided.
    Pure,
    /// Predicate may fault and must preserve left-to-right evaluation.
    Fallible,
}

/// Precompiled single-source scan metadata attached to a [`ScanFilter`].
#[derive(Debug, Clone, Copy)]
pub enum ScanCompilation<'a> {
    /// No precompiled single-source specs are available; inspect `condition` dynamically.
    Dynamic,
    /// Precompiled purity and single-source check specs from `SelectPlan`.
    Precompiled {
        /// Statically computed predicate purity.
        purity: ScanPurity,
        /// Precompiled single-source tagged checks.
        checks: &'a [TaggedCheckSpec],
    },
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
    /// Precompiled single-source check metadata when available.
    pub compiled: ScanCompilation<'a>,
}

/// Crate-internal wrapper for a [`ScanFilter`] built from [`Selection`].
pub(crate) struct SelectionFilter<'a>(pub(crate) ScanFilter<'a>);

impl<'a> From<(&'a Selection, Count, Option<ColumnNumber>)> for SelectionFilter<'a> {
    fn from(
        (selection, input_count, bucket): (&'a Selection, Count, Option<ColumnNumber>),
    ) -> Self {
        let compiled = if selection.plan.proj_specs.is_some()
            && let Some(checks) = Option::<&[TaggedCheckSpec]>::from(&selection.plan.single_checks)
        {
            let purity = match selection.plan.fallibility {
                Fallibility::Pure => ScanPurity::Pure,
                Fallibility::Fallible => ScanPurity::Fallible,
            };
            ScanCompilation::Precompiled { purity, checks }
        } else {
            ScanCompilation::Dynamic
        };
        Self(ScanFilter {
            authored: &selection.candidates,
            condition: &selection.condition,
            input_count,
            extent: bucket.map_or(ScanExtent::Full, ScanExtent::Bucket),
            compiled,
        })
    }
}

/// Borrowed opened column cursors bound by `flat_eval::service::bind`.
#[derive(Debug)]
pub(super) struct FlatBinder<'a, C> {
    /// Opened column cursors per source.
    pub(super) columns: &'a [&'a [C]],
}

impl<C> Clone for FlatBinder<'_, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<C> Copy for FlatBinder<'_, C> {}

/// Prepared candidate scan choice and residual compiled checks for a non-band select.
#[derive(Debug)]
pub struct SelectScanPlan<'a, C> {
    /// Effective candidate scan (falls back to `Candidates::All` when already bucketed).
    pub candidates: &'a Candidates,
    /// Compiled residual predicate checks (stack-inline up to `INLINE_FLAT`).
    pub checks: FlatChecks<'a, C>,
}
