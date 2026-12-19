//! Per-worker witness evaluation state, bitsets, 4096-slot tagged cache, and lazy indexes.
use super::constants::INLINE_LITERAL_IDS;
use crate::screen::concepts::compile::types::{FactSlot, ScopeTag};
use rustc_hash::FxHashMap;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::{
    schema::ColumnNumber,
    types::{Count, Position},
};
use ryo_tree::tree_read::types::Presence;

/// One 64-bit word inside a node-position bitset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BitWord(pub u64);

/// Compact bitset of tree node [`Position`] values.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WitnessBitMask {
    /// Bitset words where bit `pos % 64` of word `pos / 64` represents `Position(pos)`.
    pub words: Vec<BitWord>,
}

/// Binary presence indicator for bitset operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BitHit {
    /// Bit is set.
    Present,
    /// Bit is clear.
    Absent,
}

/// Predicate identifier tagging a worker cache slot for one compiled pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PredicateTag(pub u32);

/// Cached match outcome inside the 4096-slot worker table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotVerdict {
    /// Subject word matched the predicate.
    Matches,
    /// Subject word missed the predicate.
    Misses,
}

/// One entry in the worker's 4096-slot tagged pattern answer table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaggedSlot {
    /// Owning program scope tag, or `UNSUPPORTED_SCOPE` when vacant.
    pub(crate) scope: ScopeTag,
    /// Pattern slot tag.
    pub(crate) predicate: PredicateTag,
    /// Worker dictionary word identifier tested.
    pub(crate) subject: TextId,
    /// Cached match outcome.
    pub(crate) outcome: SlotVerdict,
}

/// Precomputed `(scope, predicate, base_hash)` state hoisted outside tight word-matching loops.
#[derive(Clone, Copy, Debug)]
pub struct PreparedTagProbe {
    /// Owning program scope tag.
    pub(crate) scope: ScopeTag,
    /// Validated 32-bit predicate tag, or `None` when out of range / unsupported scope.
    pub(crate) predicate: Option<PredicateTag>,
    /// Pre-mixed `predicate * PREDICATE_HASH_MUL ^ scope_mix * SCOPE_HASH_MUL`.
    pub(crate) base_hash: Count,
}

/// Per-worker 4096-slot tagged pattern answer cache preserved across files.
#[derive(Debug, Default)]
pub struct TagSlotTable {
    /// Lazily allocated 4096-entry direct-mapped cache.
    pub(crate) slots: Vec<TaggedSlot>,
}

/// Key indexing a lazily built value-to-node-position map for one file's filled relation column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FactColumnKey {
    /// Fact slot inside the active `WitnessProgram`.
    pub slot: FactSlot,
    /// Column ordinal indexed within that relation.
    pub column: ColumnNumber,
}

/// Raw 64-bit cell payload used as a hash key without copying `CellWord` into collections.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IndexedWord(pub u64);

/// Flat intrusive value-to-position index for one fact column, eliminating per-key `Vec` allocations.
#[derive(Debug, Default)]
pub struct FactColumnIndex {
    /// Head row index into `positions`/`previous` per distinct column value.
    pub heads: FxHashMap<IndexedWord, PosLink>,
    /// Previous row link per indexed row, or `LITERAL_LIST_END`.
    pub previous: Vec<PosLink>,
    /// Stored node position per indexed row (clamped at `MAX_FACT_BITMASK_KEY`).
    pub positions: Vec<Position>,
}

/// Lazy per-file map from column value to matching node positions.
#[derive(Debug, Default)]
pub struct LazyFactIndex {
    /// Built column indexes for the current file, cleared on every file boundary.
    pub columns: FxHashMap<FactColumnKey, FactColumnIndex>,
}

/// Cached distinct symbol words observed in one filled fact column for the current file.
#[derive(Debug)]
pub enum FactColumnWords {
    /// First probe matched early; a second probe collects the complete distinct word list once.
    SeenOnce,
    /// Complete deduplicated set of `TextId`s present in this column for the current file.
    CompleteKnown(Box<[TextId]>),
    /// Fallback reader encountered a non-u32 cell; conservatively treat every probe as `MayHold`.
    AlwaysMayHold,
    /// Column yielded raw `ScreenWord::Text` or out-of-range IDs; bypass the word cache.
    Uncacheable,
}

/// Lazy per-file cache of distinct symbol words per filled fact column.
#[derive(Debug, Default)]
pub struct LazyFactWordCache {
    /// Cached distinct-word summaries keyed by `(FactSlot, ColumnNumber)`.
    pub columns: FxHashMap<FactColumnKey, FactColumnWords>,
    /// Reusable bitset for O(1) `TextId` deduplication during column scans.
    pub seen: Vec<BitWord>,
    /// Reusable distinct-word scratch buffer populated during one column scan.
    pub unique_scratch: Vec<TextId>,
}

/// Linked-list node pointer inside [`LiteralPosIndex`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PosLink(pub u32);

/// Lazy file-local inverted index from projected `TextId` to tree [`Position`] values.
#[derive(Debug, Default)]
pub struct LiteralPosIndex {
    /// Head position of the linked list for each indexed `TextId`.
    pub heads: FxHashMap<TextId, PosLink>,
    /// Previous position link per scanned tree position.
    pub previous: Vec<PosLink>,
    /// Count of positions newly indexed during the current file.
    pub scanned_delta: Count,
}

/// Lazy per-file distinct-word scanner over `PositionWords::Projected`.
#[derive(Debug, Default)]
pub struct DistinctWordScan {
    /// Bitset of `TextId` values already discovered in the current file.
    pub seen: Vec<BitWord>,
    /// Distinct `TextId` values discovered so far, in scan order.
    pub unique: Vec<TextId>,
    /// Next position index to scan from `PositionWords`.
    pub cursor: Count,
}

/// Memoized evaluation status of one `ScreenNeed` for the current file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NeedMemoAnswer {
    /// Not yet evaluated.
    #[default]
    Pending,
    /// May hold (or unknown/partial — conservative).
    MayHold,
    /// Proved unsatisfiable in this file.
    Empty,
}

/// Precision of a materialized witness node set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DomainPrecision {
    /// Exact node set eligible to back an `ExactCandidate` certificate.
    Exact,
    /// Conservative superset (e.g. intersected with an `Unconstrained` / `Unknown` domain).
    Approximate,
}

/// Memoized evaluation status of one `ScreenDomain` for the current file.
#[derive(Clone, Debug, Default)]
pub enum DomainMemoAnswer {
    /// Not yet evaluated.
    #[default]
    Pending,
    /// Unconstrained or unknown.
    Unconstrained,
    /// Materialized bitset of candidate positions with exactness metadata.
    Nodes {
        /// Candidate tree positions.
        mask: WitnessBitMask,
        /// Whether `mask` is exact or only a conservative superset.
        precision: DomainPrecision,
    },
}

/// Per-file cached fact probe outcome preventing duplicate `facts` requests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FactSlotStatus {
    /// Not yet probed for this file.
    #[default]
    Unread,
    /// Relation is partial or returned `Facts::Unknown`.
    Unknown,
    /// Relation is known to have zero rows in this file.
    Empty,
    /// Relation is known to have at least one row in this file.
    Occupied,
}

/// Per-worker mutable witness evaluation state held inside `ScreenScratch`.
#[derive(Debug, Default)]
pub struct WitnessEvalState {
    /// 4096-slot tagged pattern cache preserved across files.
    pub(crate) tag_cache: TagSlotTable,
    /// Lazy value-to-position indexes cleared on every file boundary.
    pub(crate) fact_index: LazyFactIndex,
    /// Lazy distinct-word cache per fact column cleared on every file boundary.
    pub(crate) fact_words: LazyFactWordCache,
    /// Lazy literal position index cleared on every file boundary.
    pub(crate) literal_positions: LiteralPosIndex,
    /// Lazy distinct-word scanner cleared on every file boundary.
    pub(crate) distinct_words: DistinctWordScan,
    /// Memoized need answers indexed by `NeedId`.
    pub(crate) need_answers: Vec<NeedMemoAnswer>,
    /// Memoized domain answers indexed by `DomainId`.
    pub(crate) domain_answers: Vec<DomainMemoAnswer>,
    /// Cached per-fact-slot status for the current file.
    pub(crate) fact_status: Vec<FactSlotStatus>,
    /// Indices of bindings surviving row-guard checks, reused across files without reallocation.
    pub(crate) active_bindings: Vec<Count>,
    /// Number of eligible Whole bindings counted in the last file's checks pass.
    pub(crate) distinct_pairs: Count,
}

/// Stack-first set of `TextId`s avoiding heap allocation for common literal text disjunctions.
pub(super) struct LiteralIdSet {
    /// Stack storage for up to `INLINE_LITERAL_IDS` unique ids.
    pub(super) inline: [TextId; INLINE_LITERAL_IDS],
    /// Number of valid entries in `inline`.
    pub(super) len: Count,
    /// Overflow storage when a disjunction exceeds `INLINE_LITERAL_IDS` unique ids.
    pub(super) overflow: Vec<TextId>,
}

/// Remaining unseen words in a position projection.
pub(crate) struct RemainingWords<'a> {
    /// Per-file membership cache.
    pub scan: &'a mut DistinctWordScan,
    /// Current projection.
    pub column: &'a [TextId],
}

/// Policies retained by [`super::service::WitnessRunService`].
pub(super) struct WitnessRunPolicies<I, G, M> {
    /// Shared file recorder.
    pub(super) instruments: I,
    /// Admission policy.
    pub(super) guards: G,
    /// Word matching policy.
    pub(super) words: M,
}

/// Verdict produced for one cut binding during witness checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CutVerdict {
    /// All crossing roots proved empty; defer empty outcome pending late coverage.
    DeferredEmpty,
    /// Some crossing roots proved empty; record absence mask.
    Absent,
    /// Cut binding remains live.
    Run,
}

/// Outcome of evaluating a cut binding's crossing roots and origin domains.
pub(crate) struct CutBindingOutcome {
    /// Resulting checks verdict for the cut binding.
    pub(super) verdict: CutVerdict,
    /// Number of non-empty crossing roots.
    pub(super) alive_roots: Count,
}

/// Summary of evaluating all witness roots for one uncut binding.
pub(crate) struct UncutRootOutcome {
    /// `Presence::Present` when every root evaluated empty.
    pub(super) all_empty: Presence,
    /// Number of non-empty roots.
    pub(super) alive_roots: Count,
}
