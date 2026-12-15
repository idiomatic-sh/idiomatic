//! Per-worker witness evaluation state, bitsets, 4096-slot tagged cache, and lazy indexes.

use super::constants::UNSUPPORTED_SCOPE;
use crate::screen::concepts::compile::types::{FactSlot, ScopeTag};
use rustc_hash::FxHashMap;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::{
    schema::ColumnNumber,
    types::{Count, Position},
};

/// One 64-bit word inside a node-position bitset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BitWord(pub u64);

/// Compact bitset of tree node [`Position`] values.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WitnessBitMask {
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
pub(crate) struct PredicateTag(pub u32);

/// Cached match outcome inside the 4096-slot worker table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SlotVerdict {
    /// Subject word matched the predicate.
    Matches,
    /// Subject word missed the predicate.
    Misses,
}

/// One entry in the worker's 4096-slot tagged pattern answer table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TaggedSlot {
    /// Owning program scope tag, or `UNSUPPORTED_SCOPE` when vacant.
    pub scope: ScopeTag,
    /// Pattern slot tag.
    pub predicate: PredicateTag,
    /// Worker dictionary word identifier tested.
    pub subject: TextId,
    /// Cached match outcome.
    pub outcome: SlotVerdict,
}

impl Default for TaggedSlot {
    fn default() -> Self {
        Self {
            scope: ScopeTag(UNSUPPORTED_SCOPE),
            predicate: PredicateTag(0_u32),
            subject: TextId::from(0_u32),
            outcome: SlotVerdict::Misses,
        }
    }
}

/// Precomputed `(scope, predicate, base_hash)` state hoisted outside tight word-matching loops.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PreparedTagProbe {
    /// Owning program scope tag.
    pub scope: ScopeTag,
    /// Validated 32-bit predicate tag, or `None` when out of range / unsupported scope.
    pub predicate: Option<PredicateTag>,
    /// Pre-mixed `predicate * PREDICATE_HASH_MUL ^ scope_mix * SCOPE_HASH_MUL`.
    pub base_hash: Count,
}

/// Per-worker 4096-slot tagged pattern answer cache preserved across files.
#[derive(Debug, Default)]
pub(crate) struct TagSlotTable {
    /// Lazily allocated 4096-entry direct-mapped cache.
    pub slots: Vec<TaggedSlot>,
}

/// Key indexing a lazily built value-to-node-position map for one file's filled relation column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FactColumnKey {
    /// Fact slot inside the active `WitnessProgram`.
    pub slot: FactSlot,
    /// Column ordinal indexed within that relation.
    pub column: ColumnNumber,
}

/// Raw 64-bit cell payload used as a hash key without copying `CellWord` into collections.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct IndexedWord(pub u64);

/// Flat intrusive value-to-position index for one fact column, eliminating per-key `Vec` allocations.
#[derive(Debug, Default)]
pub(crate) struct FactColumnIndex {
    /// Head row index into `positions`/`previous` per distinct column value.
    pub heads: FxHashMap<IndexedWord, PosLink>,
    /// Previous row link per indexed row, or `LITERAL_LIST_END`.
    pub previous: Vec<PosLink>,
    /// Stored node position per indexed row (clamped at `MAX_FACT_BITMASK_KEY`).
    pub positions: Vec<Position>,
}

/// Lazy per-file map from column value to matching node positions.
#[derive(Debug, Default)]
pub(crate) struct LazyFactIndex {
    /// Built column indexes for the current file, cleared on every file boundary.
    pub columns: FxHashMap<FactColumnKey, FactColumnIndex>,
}

/// Cached distinct symbol words observed in one filled fact column for the current file.
#[derive(Debug)]
pub(crate) enum FactColumnWords {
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
pub(crate) struct LazyFactWordCache {
    /// Cached distinct-word summaries keyed by `(FactSlot, ColumnNumber)`.
    pub columns: FxHashMap<FactColumnKey, FactColumnWords>,
    /// Reusable bitset for O(1) `TextId` deduplication during column scans.
    pub seen: Vec<BitWord>,
    /// Reusable distinct-word scratch buffer populated during one column scan.
    pub unique_scratch: Vec<TextId>,
}

/// Linked-list node pointer inside [`LiteralPosIndex`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PosLink(pub u32);

/// Lazy file-local inverted index from projected `TextId` to tree [`Position`] values.
#[derive(Debug, Default)]
pub(crate) struct LiteralPosIndex {
    /// Head position of the linked list for each indexed `TextId`.
    pub heads: FxHashMap<TextId, PosLink>,
    /// Previous position link per scanned tree position.
    pub previous: Vec<PosLink>,
    /// Count of positions newly indexed during the current file.
    pub scanned_delta: Count,
}

/// Lazy per-file distinct-word scanner over `PositionWords::Projected`.
#[derive(Debug, Default)]
pub(crate) struct DistinctWordScan {
    /// Bitset of `TextId` values already discovered in the current file.
    pub seen: Vec<BitWord>,
    /// Distinct `TextId` values discovered so far, in scan order.
    pub unique: Vec<TextId>,
    /// Next position index to scan from `PositionWords`.
    pub cursor: Count,
}

/// Memoized evaluation status of one `ScreenNeed` for the current file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum NeedMemoAnswer {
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
pub(crate) enum DomainPrecision {
    /// Exact node set eligible to back an `ExactCandidate` certificate.
    Exact,
    /// Conservative superset (e.g. intersected with an `Unconstrained` / `Unknown` domain).
    Approximate,
}

/// Memoized evaluation status of one `ScreenDomain` for the current file.
#[derive(Clone, Debug, Default)]
pub(crate) enum DomainMemoAnswer {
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
pub(crate) enum FactSlotStatus {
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
pub(crate) struct WitnessEvalState {
    /// 4096-slot tagged pattern cache preserved across files.
    pub tag_cache: TagSlotTable,
    /// Lazy value-to-position indexes cleared on every file boundary.
    pub fact_index: LazyFactIndex,
    /// Lazy distinct-word cache per fact column cleared on every file boundary.
    pub fact_words: LazyFactWordCache,
    /// Lazy literal position index cleared on every file boundary.
    pub literal_positions: LiteralPosIndex,
    /// Lazy distinct-word scanner cleared on every file boundary.
    pub distinct_words: DistinctWordScan,
    /// Memoized need answers indexed by `NeedId`.
    pub need_answers: Vec<NeedMemoAnswer>,
    /// Memoized domain answers indexed by `DomainId`.
    pub domain_answers: Vec<DomainMemoAnswer>,
    /// Cached per-fact-slot status for the current file.
    pub fact_status: Vec<FactSlotStatus>,
    /// Indices of bindings surviving row-guard checks, reused across files without reallocation.
    pub active_bindings: Vec<Count>,
    /// Number of eligible Whole bindings counted in the last file's checks pass.
    pub distinct_pairs: Count,
}
