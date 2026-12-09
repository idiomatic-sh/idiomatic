//! Per-worker witness evaluation state, bitsets, 4096-slot tagged cache, and lazy indexes.

use super::constants::{BITS_PER_WORD, LITERAL_LIST_END, UNSUPPORTED_SCOPE};
use crate::screen::concepts::compile::types::FactSlot;
use rustc_hash::FxHashMap;
use ryo_symbols::TextId;
use ryo_table::{ColumnNumber, Count, Position};

/// One 64-bit word inside a node-position bitset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BitWord(pub u64);

/// Compact bitset of tree node [`Position`] values.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WitnessBitMask {
    /// Bitset words where bit `pos % 64` of word `pos / 64` represents `Position(pos)`.
    pub words: Vec<BitWord>,
}

impl WitnessBitMask {
    /// Marks `position` present in the bitset.
    pub(crate) fn insert_position(&mut self, position: Position) {
        let raw = usize::try_from(u32::from(position)).unwrap_or(0_usize);
        let word_idx = raw / BITS_PER_WORD;
        if self.words.len() <= word_idx {
            self.words.resize(word_idx + 1_usize, BitWord(0_u64));
        }
        if let Some(word) = self.words.get_mut(word_idx) {
            word.0 |= 1_u64 << (raw % BITS_PER_WORD);
        }
    }
    /// Tests whether `position` is set in the bitset.
    #[must_use = "Inspect containment to test membership in a witness node set."]
    pub(crate) fn contains_position(&self, position: Position) -> BitHit {
        let raw = usize::try_from(u32::from(position)).unwrap_or(0_usize);
        let hit = self
            .words
            .get(raw / BITS_PER_WORD)
            .is_some_and(|word| (word.0 & (1_u64 << (raw % BITS_PER_WORD))) != 0_u64);
        if hit { BitHit::Present } else { BitHit::Absent }
    }
    /// Reports whether any position is set in the bitset.
    #[must_use = "Check occupancy to decide whether a witness domain is empty."]
    pub(crate) fn has_any(&self) -> BitHit {
        if self.words.iter().any(|word| word.0 != 0_u64) {
            BitHit::Present
        } else {
            BitHit::Absent
        }
    }
    /// Computes the intersection of two bitsets.
    #[must_use = "Use the intersected WitnessBitMask as the result of Domain::Both."]
    pub(crate) fn intersect(&self, other: &Self) -> Self {
        Self {
            words: self
                .words
                .iter()
                .zip(&other.words)
                .map(|(lhs, rhs)| BitWord(lhs.0 & rhs.0))
                .collect(),
        }
    }
    /// Computes the union of two bitsets.
    #[must_use = "Use the unioned WitnessBitMask as the result of Domain::Either."]
    pub(crate) fn unite(&self, other: &Self) -> Self {
        let len = self.words.len().max(other.words.len());
        let words = (0_usize..len)
            .map(|idx| {
                BitWord(
                    self.words.get(idx).copied().unwrap_or_default().0
                        | other.words.get(idx).copied().unwrap_or_default().0,
                )
            })
            .collect();
        Self { words }
    }
}

/// Binary presence indicator for bitset operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BitHit {
    /// Bit is set.
    Present,
    /// Bit is clear.
    Absent,
}
/// Scope identifier tagging a worker cache slot for one `WitnessProgram`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ScopeTag(pub u32);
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
/// Lazy per-file map from column value to matching node positions.
#[derive(Debug, Default)]
pub(crate) struct LazyFactIndex {
    /// Built column indexes for the current file, cleared on every file boundary.
    pub columns: FxHashMap<FactColumnKey, FxHashMap<IndexedWord, Vec<Position>>>,
}
impl LazyFactIndex {
    /// Drops all cached value-to-position maps at a file boundary.
    pub(crate) fn clear(&mut self) {
        self.columns.clear();
    }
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

impl LiteralPosIndex {
    /// Clears the inverted index and resets the last-file delta at a file boundary.
    pub(crate) fn clear(&mut self) {
        self.heads.clear();
        self.previous.clear();
        self.scanned_delta = Count::from(0_usize);
    }

    /// Indexes any unindexed tail of `words` and returns all tree positions holding `target`.
    #[must_use = "Use the returned WitnessBitMask as the positions matching this literal."]
    pub(crate) fn positions_of(&mut self, target: TextId, words: &[TextId]) -> WitnessBitMask {
        let end = PosLink(LITERAL_LIST_END);
        let already = self.previous.len();
        if let Some(tail) = words.get(already..) {
            for &word in tail {
                let pos_u32 = u32::try_from(self.previous.len()).unwrap_or(LITERAL_LIST_END);
                let prev = self.heads.insert(word, PosLink(pos_u32)).unwrap_or(end);
                self.previous.push(prev);
            }
            let added = self.previous.len().saturating_sub(already);
            self.scanned_delta = Count::from(usize::from(self.scanned_delta).saturating_add(added));
        }
        let mut mask = WitnessBitMask::default();
        let mut cursor = self.heads.get(&target).copied().unwrap_or(end);
        while cursor != end {
            mask.insert_position(Position::from(cursor.0));
            let next_idx = usize::try_from(cursor.0).unwrap_or(usize::MAX);
            cursor = self.previous.get(next_idx).copied().unwrap_or(end);
        }
        mask
    }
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

impl DistinctWordScan {
    /// Resets the distinct-word scan for a new file while keeping allocated capacity.
    pub(crate) fn clear(&mut self) {
        for word in self.unique.drain(..) {
            let raw = usize::try_from(u32::from(word)).unwrap_or(0_usize);
            if let Some(slot) = self.seen.get_mut(raw / BITS_PER_WORD) {
                slot.0 = 0_u64;
            }
        }
        self.cursor = Count::from(0_usize);
    }

    /// Advances the scan until the next unseen `TextId` is discovered.
    pub(crate) fn next_distinct(&mut self, column: &[TextId]) -> Option<TextId> {
        let mut idx = usize::from(self.cursor);
        while let Some(&word) = column.get(idx) {
            idx = idx.saturating_add(1_usize);
            let raw = usize::try_from(u32::from(word)).unwrap_or(0_usize);
            let block = raw / BITS_PER_WORD;
            if self.seen.len() <= block {
                self.seen.resize(block + 1_usize, BitWord(0_u64));
            }
            let bit = 1_u64 << (raw % BITS_PER_WORD);
            if let Some(entry) = self.seen.get_mut(block)
                && (entry.0 & bit) == 0_u64
            {
                entry.0 |= bit;
                self.unique.push(word);
                self.cursor = Count::from(idx);
                return Some(word);
            }
        }
        self.cursor = Count::from(idx);
        None
    }

    /// Tests whether `target` appears anywhere in `column`, scanning lazily on demand.
    #[must_use = "Inspect BitHit to determine whether the word occurs in this file."]
    pub(crate) fn contains_word(&mut self, column: &[TextId], target: TextId) -> BitHit {
        let raw = usize::try_from(u32::from(target)).unwrap_or(0_usize);
        if self
            .seen
            .get(raw / BITS_PER_WORD)
            .is_some_and(|word| (word.0 & (1_u64 << (raw % BITS_PER_WORD))) != 0_u64)
        {
            return BitHit::Present;
        }
        while let Some(next_word) = self.next_distinct(column) {
            if next_word == target {
                return BitHit::Present;
            }
        }
        BitHit::Absent
    }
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

impl DomainPrecision {
    /// Combines two precisions; the result is `Exact` only when both operands are `Exact`.
    #[must_use = "Propagate the combined DomainPrecision to guard exact certification."]
    pub(crate) const fn combine(self, other: Self) -> Self {
        match (self, other) {
            (Self::Exact, Self::Exact) => Self::Exact,
            (Self::Exact | Self::Approximate, Self::Approximate)
            | (Self::Approximate, Self::Exact) => Self::Approximate,
        }
    }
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
impl DomainMemoAnswer {
    /// Wraps an exact materialized node bitset.
    #[must_use = "Return an exact DomainMemoAnswer from a fully constrained domain."]
    pub(crate) const fn exact(mask: WitnessBitMask) -> Self {
        Self::Nodes {
            mask,
            precision: DomainPrecision::Exact,
        }
    }
    /// Wraps an approximate superset node bitset that must not certify exact outputs.
    #[must_use = "Return an approximate DomainMemoAnswer when an operand was unconstrained."]
    pub(crate) const fn approx(mask: WitnessBitMask) -> Self {
        Self::Nodes {
            mask,
            precision: DomainPrecision::Approximate,
        }
    }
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
    /// Number of eligible Whole bindings counted in the last file's checks pass.
    pub distinct_pairs: Count,
}

impl WitnessEvalState {
    /// Resets all file-local evaluation state while preserving `tag_cache` across files.
    pub(crate) fn reset_file(&mut self, need_count: Count, domain_count: Count, fact_count: Count) {
        self.fact_index.clear();
        self.literal_positions.clear();
        self.distinct_words.clear();
        self.need_answers.clear();
        self.need_answers
            .resize(usize::from(need_count), NeedMemoAnswer::Pending);
        self.domain_answers.clear();
        self.domain_answers
            .resize(usize::from(domain_count), DomainMemoAnswer::Pending);
        self.fact_status.clear();
        self.fact_status
            .resize(usize::from(fact_count), FactSlotStatus::Unread);
        self.distinct_pairs = Count::from(0_usize);
    }
}
