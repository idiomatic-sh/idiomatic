//! Static lifetime-free compiled `Select` plan contracts and stack-inline table cursors.
use crate::compare::types::{Comparator, WholeNumber};
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::concepts::select_execution::service::{Fallibility, KeyPriority};
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use ryo_table::{CellKind, CellWord, ColumnNumber, Count};
use ryo_tree::Presence;

/// Bitmask of logical columns (`0..64`, or `u64::MAX` when any column `>= 64` is referenced).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ColumnMask(pub u64);

/// All-columns mask sentinel indicating every logical column may be read.
pub(crate) const ALL_COLUMNS_MASK: ColumnMask = ColumnMask(u64::MAX);

/// Whether every cross-source equality in a two-source select is `CellKind::File`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileOnlyCross {
    /// Every cross-source equality is on `CellKind::File` (or there are none).
    OnlyFile,
    /// At least one non-`File` cross-source equality exists.
    HasNonFile,
}

/// Whether a single-source indexable candidate has higher selectivity than `CellKind::File`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum DomainTier {
    /// `CellKind::File` domain (lowest selectivity in single-file plans).
    File,
    /// Any non-`File` domain (`Node`, `Span`, `Symbol`, `Number`, `Flag`).
    NonFile,
}

/// Whether a single-source indexable candidate probes one literal word or a multi-key set.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum CandidateKind {
    /// Multi-key `Candidates::Member`.
    Member,
    /// Single-key `Candidates::Literal`.
    Literal,
}

/// Ordering score comparing single-source indexable candidate scans.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct CandidateRank {
    /// Prefer non-`File` domains first.
    pub tier: DomainTier,
    /// Prefer single-key `Literal` over multi-key `Member`.
    pub kind: CandidateKind,
    /// Cell-domain priority from `key_priority`.
    pub priority: KeyPriority,
    /// Inverse member list length (`usize::MAX` for literals).
    pub inv_len: Count,
}

/// Bit-encoded path down `Scalar::And(left, right)` from `select.condition` (LSB = root: 0=left, 1=right).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ConjunctPath {
    /// Navigation bits (`bit i == 0` takes left child, `1` takes right child).
    pub bits: u64,
    /// Number of `Scalar::And` hops from the root condition (`0..=64`).
    pub depth: u8,
}

/// Source ordinal paired with a physical column ordinal inside a compiled check spec.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ColRef {
    /// Input ordinal.
    pub src: SourceOrdinal,
    /// Column ordinal.
    pub col: ColumnNumber,
}

/// Lifetime-free compiled predicate check bound to opened cursors on each execution with zero allocs.
#[derive(Clone, Copy, Debug)]
pub(crate) enum CompiledCheckSpec {
    /// Two columns of identical `CellKind`: `lhs != MAX && lhs == rhs`.
    EqCC(ColRef, ColRef),
    /// Two columns of identical `CellKind`: `lhs != rhs || lhs == MAX`.
    NeCC(ColRef, ColRef),
    /// Column compared for equality to a present constant word of matching domain.
    EqCK(ColRef, CellWord),
    /// Column compared for inequality to a present constant word of matching domain.
    NeCK(ColRef, CellWord),
    /// Positive `Scalar::MemberSet` (`Membership::Inside`) on matching domain (`set` resolved via `path`).
    InSet(ColRef),
    /// Negative `Scalar::MemberSet` (`Membership::Outside`, admitting absent cells; `set` via `path`).
    NotInSet(ColRef),
    /// Negative `Scalar::MemberSet` (`Membership::OutsidePresent`, rejecting absent cells; `set` via `path`).
    NotEqSet(ColRef),
    /// Signed integer ordering (`CellKind::Number`) between two columns.
    SignedCC(Comparator, ColRef, ColRef),
    /// Signed integer ordering (`CellKind::Number`) between a column and a present constant.
    SignedCK(Comparator, ColRef, WholeNumber),
    /// Unsigned ordering (`CellKind::Node | CellKind::Span`) between two columns.
    UnsignedCC(Comparator, ColRef, ColRef),
    /// Unsigned ordering (`CellKind::Node | CellKind::Span`) between a column and a present constant.
    UnsignedCK(Comparator, ColRef, CellWord),
    /// Constant boolean verdict that always fails (constant true conjuncts are elided).
    AlwaysFails,
    /// General scalar conjunct resolved from `select.condition` by `path`.
    Fallback,
}

/// One compiled check paired with its `ConjunctPath` back into `select.condition`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CheckEntry {
    /// Compiled check instruction.
    pub spec: CompiledCheckSpec,
    /// Path from `select.condition` to this conjunct (for `MemberSet` borrowing and fallback).
    pub path: ConjunctPath,
}

/// One compiled single-source check paired with bucket-elision and candidate-index tags.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TaggedCheckSpec {
    /// Compiled check and path.
    pub entry: CheckEntry,
    /// Symbol column constrained positively by this conjunct (`select_bucket` elision tag).
    pub bucket_col: Option<ColumnNumber>,
    /// Original index within the source's pre-elision conjunct list (matches `CachedCandidate::pred_index`).
    pub pred_index: Count,
}

/// Lifetime-free compiled output projection expression.
#[derive(Clone, Copy, Debug)]
pub(crate) enum CompiledProjSpec {
    /// Direct column copy from `(src, col)`.
    Column {
        /// Input ordinal.
        src: SourceOrdinal,
        /// Column ordinal.
        col: ColumnNumber,
    },
    /// Constant cell word.
    Value(CellWord),
    /// General projection expression at `select.values[index]`.
    Fallback(Count),
}

/// One typed cross-source equality `(0, left) = (1, right)` extracted during plan compilation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CachedCrossEq {
    /// Column in left source (`0`).
    pub left: ColumnNumber,
    /// Column in right source (`1`).
    pub right: ColumnNumber,
    /// Shared cell domain of both columns.
    pub kind: CellKind,
}

/// Preselected single-source indexable candidate paired with its predicate index and column.
#[derive(Clone, Debug)]
pub(crate) struct CachedCandidate {
    /// Original predicate index inside the source's conjunct list.
    pub pred_index: Count,
    /// Column probed by `candidate` (for `select_bucket` matching).
    pub column: ColumnNumber,
    /// Pre-built `Candidates::Literal` or `Candidates::Member`.
    pub candidate: Candidates,
}

/// Classification of a cross-source check for exact-key and single-file elision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CrossCheckKind {
    /// Residual cross predicate always checked.
    General,
    /// Cross-source `CellKind::File` equality (elided in `PairPhase::SingleFileClean`).
    FileEq,
    /// Primary equijoin equality (elided under `KeyMatchKind::ExactSingle`).
    PrimaryEq,
    /// Both primary equijoin equality and `CellKind::File` equality.
    PrimaryFileEq,
}

/// Precompiled cross-source check tagged for zero-allocation elision during binding.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CrossCheckSpec {
    /// Underlying check instruction and AST path.
    pub entry: CheckEntry,
    /// Whether this check is a primary equijoin key and/or `CellKind::File` equality.
    pub kind: CrossCheckKind,
}

/// Precompiled static two-source pushdown/equijoin plan derived solely from `Selection`.
#[derive(Debug)]
pub(crate) struct CompiledPairPlan {
    /// Constant conjuncts referencing neither source.
    pub constants: Box<[CheckEntry]>,
    /// Source-0 single-source checks tagged for bucket elision.
    pub left_checks: Box<[TaggedCheckSpec]>,
    /// Source-1 single-source checks tagged for bucket elision.
    pub right_checks: Box<[TaggedCheckSpec]>,
    /// Best indexable single-source candidate on source 0, if any.
    pub left_candidate: Option<CachedCandidate>,
    /// Best source-0 candidate on a column other than `left_candidate.column` (used if bucketed).
    pub left_alt_candidate: Option<CachedCandidate>,
    /// Best indexable single-source candidate on source 1, if any.
    pub right_candidate: Option<CachedCandidate>,
    /// Best source-1 candidate on a column other than `right_candidate.column` (used if bucketed).
    pub right_alt_candidate: Option<CachedCandidate>,
    /// Distinct non-`File` cross-source equality column pairs.
    pub non_file_pairs: Box<[CachedCrossEq]>,
    /// Whether every cross-source equality is `CellKind::File`.
    pub file_only_cross: FileOnlyCross,
    /// Precompiled cross-source checks tagged for primary-key and single-file elision.
    pub cross_checks: Box<[CrossCheckSpec]>,
}

/// Whether `StepRecipe::select_plan` holds a compiled `Select` plan or is inactive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SelectPlanState {
    /// Non-`Select` step (no compiled select plan).
    Absent,
    /// Precompiled `Select` plan populated at bind time.
    Ready,
}

/// Inline capacity for precompiled projection specs avoiding heap allocation for `<= 4` outputs.
pub(crate) const INLINE_PROJ_SPECS: usize = 4;

/// Precompiled output projection specs stored inline up to `INLINE_PROJ_SPECS` columns.
#[derive(Debug)]
pub(crate) enum CompiledProjList {
    /// Zero to `INLINE_PROJ_SPECS` projection specs stored inline.
    Inline {
        /// Fixed-capacity projection slots.
        slots: [CompiledProjSpec; INLINE_PROJ_SPECS],
        /// Number of populated leading entries.
        len: Count,
    },
    /// Heap slice for projections wider than `INLINE_PROJ_SPECS`.
    Wide(Box<[CompiledProjSpec]>),
}

/// Precompiled single-source check list avoiding heap allocation for 0..=1 checks.
#[derive(Debug)]
pub(crate) enum SingleCheckList {
    /// Single-source plan unavailable (non-1-source or predicate depth > 64).
    Unavailable,
    /// Single-source select with zero checks (all constant-true).
    Empty,
    /// Single-source select with exactly one check stored inline.
    One(TaggedCheckSpec),
    /// Single-source select with two or more checks on the heap.
    Many(Box<[TaggedCheckSpec]>),
}

/// Precompiled static `Select` plan owned inline by `StepRecipe::select_plan`.
#[derive(Debug)]
pub(crate) struct CompiledSelectPlan {
    /// Whether this plan was compiled for a `BoundOperation::Select` step.
    pub state: SelectPlanState,
    /// Number of input sources compiled for this `Selection`.
    pub input_count: Count,
    /// Precomputed `has_fallible(&select.condition)`.
    pub fallibility: Fallibility,
    /// Precomputed `has_band_inequality(&select.condition)`.
    pub has_band_ineq: Presence,
    /// Bitmasks of logical columns read from sources 0 and 1.
    pub used_cols: [ColumnMask; 2],
    /// Precomputed `has_bucket_filter(condition, 0/1)` for pair evaluation ordering.
    pub has_bucket_filter: [Presence; 2],
    /// Precompiled output projection specs.
    pub proj_specs: CompiledProjList,
    /// Precomputed active deduplication column ordinals for `PairPhase::SingleFileClean`.
    pub dedup_clean: Box<[ColumnNumber]>,
    /// Precomputed active deduplication column ordinals for `SingleFile` / `CrossFile`.
    pub dedup_general: Box<[ColumnNumber]>,
    /// Precompiled two-source pushdown/equijoin plan (when 2-source, pure, and paths fit in `u64`).
    pub pair: Option<Box<CompiledPairPlan>>,
    /// Precompiled single-source checks for 1-source `run_select_general`.
    pub single_checks: SingleCheckList,
}
