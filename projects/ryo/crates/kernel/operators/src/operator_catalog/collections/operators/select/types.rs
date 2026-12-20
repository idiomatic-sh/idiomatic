//! Access paths and expressions retained by prepared selects.
use crate::compare::types::{Comparator, LiteralWord, Scalar, WholeNumber};
use crate::operator_catalog::errors::OperatorFault;
use crate::run::types::ColumnMask;
use crate::steps::types::SourceOrdinal;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count};
use ryo_tree::tree_read::types::Presence;
use std::sync::Arc;

/// An original column identified by its source in the recipe.
#[derive(Clone, Copy, Debug)]
pub struct ProjectedColumn {
    /// Input in the authored source list.
    pub source: SourceOrdinal,
    /// Column in that input.
    pub column: ColumnNumber,
}

/// The positive equality or membership whose postings can be read before evaluating the rest of the condition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Candidates {
    /// Scan the source candidates in encounter order.
    All,
    /// Probe one source column for a fixed word.
    Literal {
        /// Ordinal of the tested column.
        column: ColumnNumber,
        /// Word requested by the equality predicate.
        key: CellWord,
    },
    /// Probe one source column for a set of literal words.
    Member {
        /// Ordinal of the tested column.
        column: ColumnNumber,
        /// Distinct literal words requested by the membership predicate.
        keys: Arc<[LiteralWord]>,
    },
    /// Probe one side of a two-source equality join.
    Pair {
        /// Join column in the first source.
        left: ColumnNumber,
        /// Join column in the second source.
        right: ColumnNumber,
    },
}

/// Precomputed sorted positive literal constraint on one `(source, column)` from a select condition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BucketConstraint {
    /// Source ordinal constrained by the predicate.
    pub source: SourceOrdinal,
    /// Logical column constrained within `source`.
    pub column: ColumnNumber,
    /// Sorted distinct positive literal words required on `(source, column)`.
    pub words: Box<[LiteralWord]>,
}

/// Precomputed same-kind equality between columns of source 0 and source 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CrossEqualityKey {
    /// Column in source 0.
    pub left: ColumnNumber,
    /// Column in source 1.
    pub right: ColumnNumber,
    /// Shared cell kind of both columns.
    pub kind: CellKind,
}

/// Whether a source has any single-source indexable bucket filter in the select condition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SourceBucketHint {
    /// No single-source indexable bucket filter constrains this source.
    #[default]
    Absent,
    /// At least one single-source indexable literal/member filter constrains this source.
    Present,
}

/// Bit-packed path flags down `Scalar::And` from `select.condition` (LSB = root: 0=left, 1=right).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathBits(pub(crate) u64);

/// Number of `Scalar::And` hops from `select.condition` to a conjunct leaf (`0..=64`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathDepth(pub(crate) u8);

/// Bit-encoded path down `Scalar::And(left, right)` from `select.condition` (LSB = root: 0=left, 1=right).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConjunctPath {
    /// Navigation bits (`bit i == 0` takes left child, `1` takes right child).
    pub(crate) bits: PathBits,
    /// Number of `Scalar::And` hops from the root condition (`0..=64`).
    pub(crate) depth: PathDepth,
}

/// Source ordinal paired with a physical column ordinal inside a compiled check spec.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColRef {
    /// Input ordinal.
    pub(crate) src: SourceOrdinal,
    /// Column ordinal.
    pub(crate) col: ColumnNumber,
}

/// Lifetime-free compiled predicate check bound to opened cursors on each execution with zero allocs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompiledCheckSpec {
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
    /// Bare `CellKind::Flag` column predicate (`word == 1`).
    FlagCol(ColRef),
    /// Constant boolean verdict that always fails (constant true conjuncts are elided).
    AlwaysFails,
    /// Compound boolean tree (`Or`, `Not`, `Member`) lowered into branch-target flat bytecode.
    ExprTree,
    /// Text/dictionary/function predicate (`Test`, `Call`, `RejectedPattern`, `File` literal, `Symbol` order).
    ScalarText,
}

/// One compiled check paired with its `ConjunctPath` back into `select.condition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheckEntry {
    /// Compiled check instruction.
    pub(crate) spec: CompiledCheckSpec,
    /// Path from `select.condition` to this conjunct (for `MemberSet` borrowing and fallback).
    pub(crate) path: ConjunctPath,
}

/// One compiled single-source check paired with bucket-elision and candidate-index tags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaggedCheckSpec {
    /// Compiled check and path.
    pub(crate) entry: CheckEntry,
    /// Symbol column constrained positively by this conjunct (`select_bucket` elision tag).
    pub(crate) bucket_col: Option<ColumnNumber>,
    /// Original index within the source's pre-elision conjunct list (matches `CachedCandidate::pred_index`).
    pub(crate) pred_index: Count,
}

/// Lifetime-free compiled output projection expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompiledProjSpec {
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

/// Inline capacity for precompiled projection specs avoiding heap allocation for `<= 4` outputs.
pub(crate) const INLINE_PROJ_SPECS: usize = 4;

/// Precompiled output projection specs stored inline up to `INLINE_PROJ_SPECS` columns.
#[derive(Clone, Debug, PartialEq, Eq)]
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

impl AsRef<[CompiledProjSpec]> for CompiledProjList {
    fn as_ref(&self) -> &[CompiledProjSpec] {
        match self {
            Self::Inline { slots, len } => slots.get(..usize::from(*len)).unwrap_or(&[]),
            Self::Wide(slice) => slice,
        }
    }
}

/// Preselected single-source indexable candidate paired with its predicate index and column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CachedCandidate {
    /// Original predicate index inside the source's conjunct list.
    pub pred_index: Count,
    /// Column probed by `candidate` (for `select_bucket` matching).
    pub column: ColumnNumber,
    /// Pre-built `Candidates::Literal` or `Candidates::Member`.
    pub candidate: Candidates,
}

/// Whether every cross-source equality in a two-source select is `CellKind::File`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileOnlyCross {
    /// Every cross-source equality is on `CellKind::File` (or there are none).
    OnlyFile,
    /// At least one non-`File` cross-source equality exists.
    HasNonFile,
}

/// Classification of a cross-source check for exact-key and single-file elision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrossCheckKind {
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrossCheckSpec {
    /// Underlying check instruction and AST path.
    pub(crate) entry: CheckEntry,
    /// Whether this check is a primary equijoin key and/or `CellKind::File` equality.
    pub(crate) kind: CrossCheckKind,
}

/// Precompiled static two-source pushdown/equijoin plan derived solely from `Selection`.
#[derive(Clone, Debug, PartialEq, Eq)]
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
    pub non_file_pairs: Box<[CrossEqualityKey]>,
    /// Whether every cross-source equality is `CellKind::File`.
    pub file_only_cross: FileOnlyCross,
    /// Precompiled cross-source checks tagged for primary-key and single-file elision.
    pub cross_checks: Box<[CrossCheckSpec]>,
}

/// Precompiled single-source check list avoiding heap allocation for 0..=1 checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SingleCheckList {
    /// Single-source plan unavailable (references source > 0 or predicate depth > 64).
    Unavailable,
    /// Single-source select with zero checks (all constant-true).
    Empty,
    /// Single-source select with exactly one check stored inline.
    One(TaggedCheckSpec),
    /// Single-source select with two or more checks on the heap.
    Many(Box<[TaggedCheckSpec]>),
}

impl<'a> From<&'a SingleCheckList> for Option<&'a [TaggedCheckSpec]> {
    fn from(list: &'a SingleCheckList) -> Self {
        match list {
            SingleCheckList::Unavailable => None,
            SingleCheckList::Empty => Some(&[]),
            SingleCheckList::One(only) => Some(std::slice::from_ref(only)),
            SingleCheckList::Many(slice) => Some(slice),
        }
    }
}

/// Precomputed active deduplication column ordinals for single-file and general phases.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CompiledDedupCols {
    /// Active deduplication column ordinals for `PairPhase::SingleFileClean`.
    pub clean: Box<[ColumnNumber]>,
    /// Active deduplication column ordinals for `SingleFile` / `CrossFile`.
    pub general: Box<[ColumnNumber]>,
}

/// Whether a scalar expression contains a fallible pattern term whose lazy error order must hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fallibility {
    /// No fallible pattern terms occur in the expression.
    Pure,
    /// Expression contains at least one fallible pattern term.
    Fallible,
}

/// Precomputed immutable access-plan summary derived once per `Selection` during preparation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SelectPlan {
    /// Whether the condition may fault and must not be reordered.
    pub fallibility: Fallibility,
    /// Whether any top-level conjunct is an ordering inequality eligible for sorted-band.
    pub has_band_ineq: Presence,
    /// Bitmask of columns referenced in `condition` or `values` for source 0 and source 1.
    pub used_columns: [ColumnMask; 2],
    /// Precomputed positive literal constraints per `(source, column)` for O(1) bucket-scan checks.
    pub bucket_constraints: Box<[BucketConstraint]>,
    /// Precomputed cross-source equalities for O(1) native partner probe selection.
    pub cross_equalities: Box<[CrossEqualityKey]>,
    /// Precomputed per-source bucket filter presence for O(1) pair ordering.
    pub source_bucket_hints: [SourceBucketHint; 2],
    /// Precompiled output projection specs (`None` only in uncompiled test defaults).
    pub proj_specs: Option<CompiledProjList>,
    /// Precomputed active deduplication columns (`None` only in uncompiled test defaults).
    pub dedup_cols: Option<CompiledDedupCols>,
    /// Precompiled single-source checks for 1-source `run_select_general`.
    pub single_checks: SingleCheckList,
    /// Precompiled two-source pushdown/equijoin plan (when pure and paths fit in `u64`).
    pub pair: Option<Box<CompiledPairPlan>>,
}

#[derive(Debug)]
/// An immutable selection recipe and its bound scalar expressions.
pub(crate) struct Selection {
    /// A rejected literal reported at rule admission; row evaluation remains lazy.
    pub admission: Option<Box<OperatorFault>>,
    /// Candidate rows admitted by indexable equality constraints.
    pub candidates: Candidates,
    /// Expressions in projection order.
    pub values: Vec<Scalar>,
    /// Predicate evaluated against the selected rows.
    pub condition: Scalar,
    /// Keep only the first selected row of each value.
    pub multiplicity: Multiplicity,
    /// Precomputed static access summary shared across all files and worker forks.
    pub plan: Arc<SelectPlan>,
}

/// Whether equal projected rows remain in encounter order or appear only once.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Multiplicity {
    /// Emit each matching row.
    All,
    /// Emit the first instance of each projected row.
    Distinct,
}
