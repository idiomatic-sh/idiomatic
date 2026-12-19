//! Row cursors, lookup constraints and projection mappings used during selection.
use crate::compare::types::Scalar;
use crate::kernel_prepare::types::PreparedStep;
use crate::operator_catalog::collections::operators::select::types::{
    BucketConstraint, CachedCandidate, Candidates, ConjunctPath, CrossEqualityKey, Selection,
    SourceBucketHint, TaggedCheckSpec,
};
use crate::operator_catalog::types::SelectArguments;
use crate::steps::types::SourceOrdinal;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::Count;

/// Inline buffer capacity while flattening `Scalar::And` conjuncts with paths.
pub(super) const INLINE_CONJUNCTS: usize = 16;

/// Whether a two-source indexed equijoin drives from source 0 or source 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PairDirection {
    /// Source 0 drives source 1.
    Forward,
    /// Source 1 drives source 0.
    Reversed,
}

/// Whether a hit short-circuits the inner partner loop.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProbeMode {
    /// Emit all matching partner rows.
    Exhaustive,
    /// Stop scanning the partner for the current driving row after the first hit.
    StopOnFirst,
}

/// Lifecycle state of the cartesian odometer scanner.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScanPhase {
    /// Before yielding the initial zero tuple.
    Initial,
    /// Advancing the odometer on subsequent steps.
    Advancing,
    /// All combinations have been yielded.
    Exhausted,
}

/// A direct column list joined to a closure origin with an optional destination equality.
/// Obtain the checked projection from a [`SeedJoin`] before opening a writer.
#[derive(Debug)]
pub struct SeedProjection<'selection> {
    /// Caller-side column supplying the closure root.
    pub(crate) key: ColumnNumber,
    /// Optional driving column compared with the reached destination.
    pub(crate) residual: Option<ColumnNumber>,
    /// Every term was verified to be a direct column when this projection was constructed.
    pub(crate) terms: &'selection [Scalar],
}

/// Bitmask of source ordinals referenced by a scalar expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SourceMask(pub u64);

/// Relative selectivity priority of a cell domain for equality and join keys (`File` is lowest).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct KeyPriority(pub u8);

/// Whether a conjunct yielded a finite literal symbol constraint for a target column.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColumnWordsMatch {
    /// Conjunct constrained the column to literal symbol words appended to the buffer.
    Matched,
    /// Conjunct did not constrain the column to finite literal symbols.
    Unmatched,
}

/// Single-source candidate paired with its cell-domain selectivity priority.
pub(crate) struct ScoredCandidate {
    /// Selectivity priority of the constrained column's domain.
    pub priority: KeyPriority,
    /// Indexable candidate scan.
    pub candidate: Candidates,
}

/// Top-level conjunction leaves in evaluation order.
pub(crate) struct Conjuncts<'a>(pub Vec<&'a Scalar>);

/// A candidate expression and the source that must supply its index.
pub(crate) struct SourcePredicate<'a>(pub &'a Scalar, pub SourceOrdinal);

/// A predicate scoped to one input column.
pub(crate) struct ColumnPredicate<'a>(pub &'a Scalar, pub SourceOrdinal, pub ColumnNumber);

/// A selection and its authored probe and count policy.
/// Conversion to an optional [`SeedProjection`] rejects non-select steps, probe and count
/// modes, computed projections and predicates without a closure origin equality.
#[derive(Debug)]
pub struct SeedJoin<'a, 'args>(pub &'a PreparedStep, pub &'args SelectArguments);

/// An output key whose input column must be recovered.
pub(crate) struct ProjectionKey<'a>(pub &'a Selection, pub ColumnNumber);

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

/// Ordering score comparing candidate single-source index scans.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct CandidateScore {
    /// Prefer non-`File` domains first.
    pub tier: DomainTier,
    /// Prefer single-key `Literal` over multi-key `Member`.
    pub kind: CandidateKind,
    /// Cell-domain priority from `key_priority`.
    pub priority: KeyPriority,
    /// Inverse key count so smaller member sets rank higher.
    pub inv_len: Count,
}

/// Flattened `Scalar` conjunct paired with its bit-encoded path from `select.condition`.
#[derive(Clone, Copy)]
pub(super) struct LocatedConjunct<'a> {
    /// Borrowed conjunct expression.
    pub expr: &'a Scalar,
    /// Bit-encoded path down `Scalar::And` from root.
    pub path: ConjunctPath,
}

/// Inline-first buffer holding flattened conjuncts and their root paths.
pub(super) struct FlatConjuncts<'a> {
    /// Stack-resident leading entries (active when `wide` is empty).
    pub slots: [LocatedConjunct<'a>; INLINE_CONJUNCTS],
    /// Number of populated leading entries in `slots`.
    pub len: Count,
    /// Heap spill storage when more than `INLINE_CONJUNCTS` conjuncts exist.
    pub wide: Vec<LocatedConjunct<'a>>,
}

/// Whether `CellKind::File` output columns are elided during deduplication.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FileElision {
    /// Elide `CellKind::File` columns (`PairPhase::SingleFileClean`).
    ElideFile,
    /// Retain `CellKind::File` columns (`SingleFile` / `CrossFile`).
    KeepFile,
}

/// Precompiled single-source side checks and primary/alternate cached candidates.
pub(super) struct CompiledSide {
    /// Tagged single-source checks for this side.
    pub checks: Box<[TaggedCheckSpec]>,
    /// Best indexable single-source candidate on this side, if any.
    pub primary: Option<CachedCandidate>,
    /// Best alternate candidate on a different column than `primary`, if any.
    pub alt: Option<CachedCandidate>,
}

/// Summary of bucket constraints, cross equalities, and bucket hints extracted from conjuncts.
pub(super) struct ConjunctSummary {
    /// Positive literal symbol constraints per `(source, column)`.
    pub bucket_constraints: Box<[BucketConstraint]>,
    /// Same-kind equalities between source 0 and source 1 columns.
    pub cross_equalities: Box<[CrossEqualityKey]>,
    /// Per-source presence of any single-source indexable bucket filter.
    pub source_bucket_hints: [SourceBucketHint; 2],
}
