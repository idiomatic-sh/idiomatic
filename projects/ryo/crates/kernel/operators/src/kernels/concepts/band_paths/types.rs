//! Band plans, indexes and the read and output loans used by one probe.
use crate::compare::schema::ScalarCell;
use crate::compare::types::{Comparator, Scalar};
use crate::kernels::concepts::band::schema::{
    BandBound, BandDomain, BandShape, BandSide, PairPhase,
};
use crate::kernels::concepts::flat_eval::schema::FlatChecks;
use crate::kernels::concepts::selection_scan::types::SelectSpec;
use crate::operator_catalog::collections::operators::select::types::{
    CachedCandidate, Candidates, CrossEqualityKey, TaggedCheckSpec,
};
use crate::operator_catalog::concepts::select_execution::schema::{CandidateScore, PairDirection};
use rustc_hash::FxHashMap;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, Count, KeyReach, RowCount, RowNumber};
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use std::borrow::Cow;
/// Hashed equality partition key for one sorted-band row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct BandKey(pub(super) u64);

/// Order-preserving signed 64-bit sort key for a band inequality column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct BandOrder(pub(super) i64);

/// One entry in the sorted probed-side band layout.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct BandEntry {
    /// Equality partition key hash.
    pub(super) key: BandKey,
    /// Order-preserving band column value.
    pub(super) order: BandOrder,
    /// Row number in the probed source.
    pub(super) row: RowNumber,
}

/// Contiguous slice range inside `BandIndex::layout` for one `BandKey`.
#[derive(Clone, Copy)]
pub(super) struct RunRange {
    /// Inclusive start index.
    pub(super) start: Count,
    /// Exclusive end index.
    pub(super) end: Count,
}

/// Matched `(left, right)` row pair buffered for encounter-order sorting when driven in reverse.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct MatchedPair {
    /// Left source row number.
    pub(super) left: RowNumber,
    /// Right source row number.
    pub(super) right: RowNumber,
}

/// Whether a semi-join stops after the first matching probed row or emits all matches.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ProbeStop {
    /// Emit all matching partner rows.
    Exhaustive,
    /// Stop after the first matching partner row.
    StopOnFirst,
}

/// Whether projected expressions reference the probed side.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ProbedAccess {
    /// Projections depend only on the kept side.
    KeptOnly,
    /// At least one projection reads from the probed side.
    ReadsProbed,
}

/// Whether all inequality bounds share `band_kind` or require per-candidate mixed-kind rechecks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BoundKindMatch {
    /// Every bound evaluated to `band_kind`.
    Uniform,
    /// At least one bound evaluated to a different cell kind.
    Mixed,
}

/// Whether a conjunct was absorbed into band equalities/bounds or remained residual.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BandPlacement {
    /// Conjunct was placed into `eqs` or `band`.
    Placed,
    /// Conjunct belongs in `rest`.
    Residual,
}

/// Outcome of checking a slice of predicate conjuncts against a row tuple.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ConjunctVerdict {
    /// Every conjunct held.
    Holds,
    /// At least one conjunct failed.
    Fails,
}

/// Whether driver rows still need single-source filter evaluation during equijoin iteration.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DriverFilter {
    /// Evaluate `driver_preds` per driver row.
    CheckDriver,
    /// Driver rows were already filtered by an indexed single-source pass.
    AlreadyFiltered,
}

/// Whether matched pairs can be emitted immediately or must be sorted into `(lhs, rhs)` order.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OutputOrder {
    /// Emit matched pairs immediately in driver order.
    Direct,
    /// Buffer and sort matched pairs by `(left, right)` before emission.
    ReorderByLeft,
}

/// Chosen sorted-band decomposition paired with its semi-join stop policy.
pub(super) struct BandPlan<'a> {
    /// Classified band shape.
    pub(super) shape: BandShape<'a>,
    /// Semi-join stop policy.
    pub(super) stop: ProbeStop,
}

/// Active band column accumulator while scanning conjuncts.
pub(super) struct BandSlot<'a> {
    /// Inequality band column on the probed side.
    pub(super) column: ColumnNumber,
    /// Cell kind of `column`.
    pub(super) kind: CellKind,
    /// Signed or unsigned sort domain.
    pub(super) domain: BandDomain,
    /// Accumulated bounds on `column`.
    pub(super) bounds: Vec<BandBound<'a>>,
}

/// Equality join columns for a two-source equijoin.
#[derive(Clone, Copy)]
pub(super) struct EquijoinKeys {
    /// Join column in the left source.
    pub(super) left: ColumnNumber,
    /// Join column in the right source.
    pub(super) right: ColumnNumber,
}

/// Selected single-source candidate paired with its index in the source predicate slice.
pub(super) struct IndexedCandidate {
    /// Position of the chosen predicate in `preds`.
    pub(super) index: Count,
    /// Indexable candidate scan.
    pub(super) candidate: Candidates,
}

/// Scored single-source candidate retained while scanning predicates.
pub(super) struct BestCandidate {
    /// Comparison score.
    pub(super) score: CandidateScore,
    /// Position of the winning predicate in `preds`.
    pub(super) index: Count,
    /// Winning indexable candidate.
    pub(super) candidate: Candidates,
}

/// Partitioned, sorted probed rows and hash-key run index.
pub(super) struct BandIndex {
    /// Probed rows sorted by `(key, order, row)`.
    pub(super) layout: Vec<BandEntry>,
    /// Contiguous slice ranges per `BandKey` when `eqs` is non-empty.
    pub(super) runs: Option<FxHashMap<BandKey, RunRange>>,
}

/// Computed inclusive `[lo, hi]` search range and whether any mixed-kind bound needs re-evaluation.
pub(super) struct SearchBounds {
    /// Inclusive lower bound in mapped signed order.
    pub(super) lo: BandOrder,
    /// Inclusive upper bound in mapped signed order.
    pub(super) hi: BandOrder,
    /// Whether any bound had a mismatched cell kind and must be checked per candidate.
    pub(super) kind_match: BoundKindMatch,
}

/// Packed 64-bit occupancy word inside a `RowBitmap`.
#[derive(Clone, Copy, Default)]
pub(super) struct BitmapWord(pub(super) u64);

/// Whether a partner row is marked present in a `RowBitmap`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RowPresence {
    /// Row passed pre-filtering.
    Present,
    /// Row was rejected by pre-filtering.
    Absent,
}

/// Compact 1-bit row-membership bitmap built from pre-filtered partner rows.
pub(super) struct RowBitmap {
    /// Packed 64-bit occupancy words indexed by `row / 64`.
    pub(super) words: Vec<BitmapWord>,
}

/// One entry in a compact local partner hash index, sorted by `(key, row)`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct LocalEntry {
    /// Single column word or composite key hash.
    pub(super) key: BandKey,
    /// Partner row number in ascending encounter order.
    pub(super) row: RowNumber,
}

/// Compact sorted/hashed local lookup built over selective or multi-key partner rows.
pub(super) struct LocalHashIndex {
    /// Partner rows grouped by `key` in ascending `RowNumber` order.
    pub(super) rows: Vec<RowNumber>,
    /// Contiguous slice ranges inside `rows` per `BandKey`.
    pub(super) runs: FxHashMap<BandKey, RunRange>,
}

/// Whether `PartnerProbe::TableIndex` borrows postings via `rows_of` or routes pieces via `matching`/`find`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TableProbeMode {
    /// Borrow `&[RowNumber]` directly via `partner.rows_of` (zero-copy on single-file and `EveryPiece`).
    BorrowRows,
    /// Route through `partner.matching` / `partner.find` (`FilePieces` population; avoids materialization).
    MatchPieces,
}

/// Whether a driver row in a `StopOnFirst` scan-partner join has already found its first match.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DriverMatch {
    /// No partner row has matched this driver row yet.
    Unmatched,
    /// Earliest matching partner row has already been recorded.
    Matched,
}

/// Matched `(driver, left, right)` tuple buffered during `StopOnFirst` scan-partner execution.
#[derive(Clone, Copy)]
pub(super) struct MatchedSemiPair {
    /// Driving row number used to restore exact ascending driver order.
    pub(super) driver: RowNumber,
    /// Left source row number.
    pub(super) left: RowNumber,
    /// Right source row number.
    pub(super) right: RowNumber,
}

/// Whether a partner-side streaming scan should continue or stop early (`remaining == 0`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ScanStep {
    /// Keep scanning remaining partner rows.
    Continue,
    /// All surviving driver rows have been matched (`StopOnFirst` early exit).
    Done,
}

/// Partner lookup strategy selected for one equijoin execution.
pub(super) enum PartnerProbe<'a, C> {
    /// Linearly scan a tiny partner table without building a postings or hash index.
    LinearScan {
        /// Partner join column cursor.
        partner_key: C,
        /// Total row count in `partner` (when `filtered` is `None`).
        partner_len: RowCount,
        /// Optional pre-filtered partner row ordinals.
        filtered: Option<Vec<RowNumber>>,
    },
    /// Probe `partner.rows_of` (or `matching`/`find` for `FilePieces`) with optional row bitmap.
    TableIndex {
        /// Partner join column.
        partner_col: ColumnNumber,
        /// Optional pre-filtered partner row bitmap (eliding `partner_checks`).
        bitmap: Option<RowBitmap>,
        /// Borrow `rows_of` vs piece-routed `matching`/`find`.
        mode: TableProbeMode,
    },
    /// Probe a local single-column or composite hash index built over filtered partner rows.
    LocalIndex {
        /// Driver-side cursors hashed in the same order as the partner index.
        driver_cols: Vec<&'a C>,
        /// Compact local partner index.
        index: LocalHashIndex,
    },
    /// Build a tiny `LocalHashIndex` on the smaller driver side and stream-scan the large `EveryPiece` partner.
    ScanPartner {
        /// Driver-side cursors hashed to build the small local index.
        driver_cols: Vec<&'a C>,
        /// Partner-side cursors hashed per streamed partner row.
        partner_cols: Vec<&'a C>,
        /// Optional pre-filtered partner row ordinals (in ascending order).
        filtered: Option<Vec<RowNumber>>,
    },
}

/// Bundled state for driving a pushed equijoin in either forward or reversed direction.
pub(super) struct EquijoinPlan<'a, C> {
    /// Driving side.
    pub(super) driver_side: BandSide,
    /// Partner side.
    pub(super) partner_side: BandSide,
    /// Single-column driving key cursor (used for `PartnerProbe::TableIndex`).
    pub(super) driving_col: ColumnNumber,
    /// Compiled single-source checks on `driver` (empty when already prefiltered).
    pub(super) driver_checks: FlatChecks<'a, C>,
    /// Compiled single-source checks on `partner` (empty when satisfied by bitmap or local index).
    pub(super) partner_checks: FlatChecks<'a, C>,
    /// Compiled residual cross-source checks after stripping exact matched join equalities.
    pub(super) cross_checks: FlatChecks<'a, C>,
    /// Pre-filtered driver rows when an indexable single-source predicate was available.
    pub(super) driver_prefiltered: Option<Vec<RowNumber>>,
    /// Chosen partner lookup strategy.
    pub(super) probe: PartnerProbe<'a, C>,
    /// Semi-join stop policy.
    pub(super) stop: ProbeStop,
    /// Output ordering policy.
    pub(super) order: OutputOrder,
}

/// Whether the chosen partner probe guarantees exact primary-key equality without hash collisions.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyMatchKind {
    /// Primary single-column join equality is collision-free and may be stripped from `cross`.
    ExactSingle,
    /// Composite hash lookup requires retaining join equalities in `cross` for exact verification.
    HashedComposite,
}

/// Partner probe strategy paired with residual partner checks and key-match exactness.
pub(super) struct ChosenPartner<'a, C> {
    /// Selected partner probe strategy.
    pub(super) probe: PartnerProbe<'a, C>,
    /// Compiled partner checks not yet enforced by `probe`.
    pub(super) checks: FlatChecks<'a, C>,
    /// Whether the primary join equality can be stripped from `cross`.
    pub(super) key_match: KeyMatchKind,
}

/// Partner single-source predicates supplied in either dynamic AST or precompiled spec form.
#[derive(Clone, Copy)]
pub(super) enum PartnerPreds<'a, 'b> {
    /// Dynamic AST conjunct slice (fallback when `SelectPlan::pair` is unavailable).
    Dynamic(&'b [&'a Scalar]),
    /// Precompiled tagged single-source checks and cached candidate.
    Compiled {
        /// Precompiled single-source checks for the partner side.
        specs: &'b [TaggedCheckSpec],
        /// Optional bucket-filtered column on the partner side.
        bucket: Option<ColumnNumber>,
        /// Preselected indexable candidate after accounting for `bucket`.
        candidate: Option<&'b CachedCandidate>,
        /// Root `select.condition` for `MemberSet` and fallback path resolution.
        root: &'a Scalar,
    },
}

/// Inputs to `BandAttempt::choose_partner_probe` describing the oriented driver/partner sides.
pub(super) struct PartnerChoiceInput<'a, 'b> {
    /// Join direction (`Forward` or `Reversed`).
    pub(super) direction: PairDirection,
    /// Driving side.
    pub(super) driver_side: BandSide,
    /// Partner side.
    pub(super) partner_side: BandSide,
    /// Primary driving join column.
    pub(super) driving_col: ColumnNumber,
    /// Primary partner join column.
    pub(super) partner_col: ColumnNumber,
    /// Partner single-source predicates after stripping bucketed columns.
    pub(super) partner_preds: PartnerPreds<'a, 'b>,
    /// Pre-filtered partner rows if an indexed single-source predicate was available.
    pub(super) partner_prefiltered: Option<Vec<RowNumber>>,
    /// Estimated surviving driver row count.
    pub(super) driver_est: Count,
    /// Distinct non-`File` cross equalities available for composite local indexing.
    pub(super) non_file_pairs: &'b [CrossEqualityKey],
    /// Single-file vs cross-file execution phase.
    pub(super) phase: PairPhase,
    /// Piece-routing reach for `partner` on `partner_col`.
    pub(super) partner_reach: KeyReach,
}

/// Oriented join key column lists for driver and partner sides.
pub(super) struct OrientedKeyColumns {
    /// Join key columns on the driving side.
    pub(super) driver: Vec<ColumnNumber>,
    /// Matching join key columns on the partner side.
    pub(super) partner: Vec<ColumnNumber>,
}

/// Whether sampling a partner table's primary equijoin column reveals skewed high-fanout buckets.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BucketSkew {
    /// Sampled buckets are small; cached single-column `TableIndex` probing is selective.
    Selective,
    /// At least one sampled bucket exceeds the fanout threshold; composite hashing avoids blowup.
    Skewed,
}

/// Pre-filtered side estimates and predicates prior to choosing join direction.
pub(super) struct PreparedSides<'b, 'a> {
    /// Left predicates after stripping any bucketed column.
    pub(super) left_preds: Cow<'b, [&'a Scalar]>,
    /// Right predicates after stripping any bucketed column.
    pub(super) right_preds: Cow<'b, [&'a Scalar]>,
    /// Pre-filtered left rows when an indexed single-source predicate existed.
    pub(super) left_indexed: Option<Vec<RowNumber>>,
    /// Pre-filtered right rows when an indexed single-source predicate existed.
    pub(super) right_indexed: Option<Vec<RowNumber>>,
    /// Chosen driving direction.
    pub(super) direction: PairDirection,
    /// Semi-join stop policy.
    pub(super) stop: ProbeStop,
}

/// Whether a linear partner probe should continue scanning or stop after its first match.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PartnerStep {
    /// Keep scanning remaining partner rows.
    Continue,
    /// Stop scanning after the first matched partner row (`StopOnFirst`).
    Stop,
}

/// Mutable buffers accumulated while streaming `partner` against a small `driver_index`.
pub(super) struct ScanPartnerState {
    /// Per-driver-entry match flags used for `StopOnFirst` deduplication and early exit.
    pub(super) matched: Vec<DriverMatch>,
    /// Count of surviving driver entries not yet matched (`StopOnFirst`).
    pub(super) remaining: Count,
    /// Matched `(left, right)` pairs buffered for `(left, right)` sorting (`Exhaustive`).
    pub(super) matched_pairs: Vec<MatchedPair>,
    /// Earliest matching partner pair per driver row (`StopOnFirst`).
    pub(super) semi_pairs: Vec<MatchedSemiPair>,
    /// Reusable active row pair `[left, right]`.
    pub(super) cur: [RowNumber; 2],
}

/// Mutable output scratch shared across driver rows in `execute_equijoin_plan`.
pub(super) struct DriverRunState {
    /// Buffered pairs restored into `(lhs, rhs)` order when reversed.
    pub(super) matched_pairs: Vec<MatchedPair>,
    /// Reusable active row pair `[left, right]`.
    pub(super) cur: [RowNumber; 2],
}

/// Driver row paired with its pre-filter status for `visit_equijoin_driver`.
#[derive(Clone, Copy)]
pub(super) struct DriverStep {
    /// Driving row number.
    pub(super) row: RowNumber,
    /// Whether `plan.driver_checks` must still be evaluated on `row`.
    pub(super) filter: DriverFilter,
}

/// One kept-side operand evaluated in comparison order.
pub(super) struct EvaluatedBound {
    /// Comparator normalized to place the probed column first.
    pub(super) op: Comparator,
    /// Value read from the kept row.
    pub(super) value: ScalarCell,
}

/// Shared inputs for the duration of the scan.
pub(super) struct BandInputs<'scan, 'read: 'scan, 'cols: 'read, S: TableRead + 'cols, P> {
    /// The selected tables, if the request has exactly two sources.
    pub(super) inputs: Option<[&'scan S; 2]>,
    /// Columns and piece routing.
    pub(super) ctx: PairContext<'read, S::Cursor<'cols>>,
    /// Predicate compiler for the opened columns.
    pub(super) compiler: &'scan P,
}

/// One evaluation and publication stream shared by successive attempts.
pub(super) struct BandOutput<E, F> {
    /// Evaluate against the current pair.
    pub(super) eval: E,
    /// Publish an accepted pair through the same evaluator.
    pub(super) emit: F,
}

/// A single probe can borrow both sides, but only one can publish at a time.
pub(super) struct BandAttempt<R, W> {
    /// Opened inputs stay shared across probes.
    pub(super) read: R,
    /// Evaluation and publication are exclusive to this probe.
    pub(super) write: W,
}
impl<R, W> From<(R, W)> for BandAttempt<R, W> {
    fn from(parts: (R, W)) -> Self {
        Self {
            read: parts.0,
            write: parts.1,
        }
    }
}

/// Pre-filtered compiled side estimates and chosen direction for zero-alloc equijoin.
pub(super) struct CompiledPreparedSides<'b> {
    /// Selected left candidate after accounting for `bucketed[0]`.
    pub(super) left_candidate: Option<&'b CachedCandidate>,
    /// Selected right candidate after accounting for `bucketed[1]`.
    pub(super) right_candidate: Option<&'b CachedCandidate>,
    /// Pre-filtered left rows when an indexed single-source predicate existed.
    pub(super) left_indexed: Option<Vec<RowNumber>>,
    /// Pre-filtered right rows when an indexed single-source predicate existed.
    pub(super) right_indexed: Option<Vec<RowNumber>>,
    /// Chosen driving direction.
    pub(super) direction: PairDirection,
    /// Semi-join stop policy.
    pub(super) stop: ProbeStop,
}

/// Execute-time orientation of a compiled equijoin's driver and partner sides.
pub(super) struct OrientedCompiled<'a> {
    /// Driving side.
    pub(super) driver_side: BandSide,
    /// Partner side.
    pub(super) partner_side: BandSide,
    /// Primary driving join column.
    pub(super) driving_col: ColumnNumber,
    /// Primary partner join column.
    pub(super) partner_col: ColumnNumber,
    /// Driver single-source check specs.
    pub(super) driver_specs: &'a [TaggedCheckSpec],
    /// Partner single-source check specs.
    pub(super) partner_specs: &'a [TaggedCheckSpec],
    /// Driver bucketed column.
    pub(super) driver_bucket: Option<ColumnNumber>,
    /// Partner bucketed column.
    pub(super) partner_bucket: Option<ColumnNumber>,
    /// Partner preselected indexable candidate.
    pub(super) partner_candidate: Option<&'a CachedCandidate>,
    /// Pre-filtered driver rows.
    pub(super) driver_prefiltered: Option<Vec<RowNumber>>,
    /// Pre-filtered partner rows.
    pub(super) partner_prefiltered: Option<Vec<RowNumber>>,
    /// Output ordering policy.
    pub(super) order: OutputOrder,
}

/// Execution context passed into two-source band and pushdown join executors.
#[derive(Clone, Copy, Debug)]
pub struct PairContext<'a, C> {
    /// Pre-opened column cursors for both input sources (`columns[0]`, `columns[1]`).
    pub(crate) columns: &'a [&'a [C]],
    /// Logical column already bucket-filtered by `select_bucket` for each source, if any.
    pub(crate) bucketed: [Option<ColumnNumber>; 2],
    /// Single-file vs cross-file execution phase.
    pub(crate) phase: PairPhase,
    /// Piece-routing reach for each side's primary join key column (`EveryPiece` when non-population).
    pub(crate) reaches: [KeyReach; 2],
}

impl<'a, C> From<(&'a [&'a [C]], SelectSpec<'_>)> for PairContext<'a, C> {
    fn from(parts: (&'a [&'a [C]], SelectSpec<'_>)) -> Self {
        Self {
            columns: parts.0,
            bucketed: parts.1.bucketed,
            phase: parts.1.phase,
            reaches: parts.1.reaches,
        }
    }
}
