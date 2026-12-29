//! Zero-per-bucket-allocation flat CSR sibling key hash cache types and sealing logic.

use super::super::constants::SIBLING_INDEX_SLOTS;
use super::{
    CachedDirectItem, DirectItemsCache, DirectItemsSlot, DirectList, KeyHash, RootNode,
    SignificantOrdinalRange, TokenLocation, TokenRanks,
};
use crate::direct_match::concepts::vm_ir::ops::DirectItemsGranularity;
use crate::direct_match::concepts::vm_ir::schema::EdgeId;
use crate::direct_match::schema::SourceBytes;
use rustc_hash::FxHashMap;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FactBytesMatch, SyntaxToken, TokenSignificance,
};
use ryo_language::{Count, Flag, KindBits};
use std::cmp::Ordering;
use std::collections::hash_map::Entry;
use std::hash::Hash;
use std::mem;
use std::slice;

/// One arena for the active preorder path. Marks are offsets, so growing
/// any column never invalidates a live parent.
pub(in super::super) struct PrefixStack<Node> {
    /// Bound parent and arena marks at each live depth.
    pub(in super::super) path: Vec<PrefixFrame<Node>>,
    /// Per-kind frontiers for both comparison directions.
    pub(in super::super) scans: Vec<PrefixScan>,
    /// Front-coded records shared by the live scans.
    pub(in super::super) history: PrefixHistory,
}

/// Offsets saved before a parent first needs an ordered projection.
pub(in super::super) struct PrefixFrame<Node> {
    /// Preorder depth of the root that requested the projection.
    depth: Count,
    /// Real syntax parent associated with the ordinals.
    parent: Node,
    /// First lane of the two equally sized kind ranges.
    base: Count,
    /// Beginning of this parent's records.
    records: Count,
    /// Beginning of this parent's local names.
    bytes: Count,
}

/// Candidate at a previously unseen sibling or a historical record.
pub(in super::super) struct PrefixCandidate<Node> {
    /// Slot of the candidate kind in the parent projection.
    pub(in super::super) pos: Count,
    /// Candidate node used to read the fact.
    pub(in super::super) node: Node,
}

/// Borrowed view of one direction on the current parent.
pub(in super::super) struct PrefixIndex<'a> {
    /// One ordered lane per distinct kind.
    pub(in super::super) by_kind: &'a mut [PrefixScan],
    /// File-local storage for name changes.
    pub(in super::super) history: &'a mut PrefixHistory,
}

/// Columns of the active name projections.
pub(in super::super) struct PrefixHistory {
    /// Changes to the running extreme, contiguous per kind and direction.
    pub(in super::super) records: Vec<PrefixRecord>,
    /// Suffixes in append order across all kinds and directions.
    pub(in super::super) suffixes: Vec<u8>,
}

/// One record in a front-coded, monotone sequence of local names.
#[derive(Clone, Copy)]
pub(in super::super) struct PrefixRecord {
    /// Inclusive sibling prefix where this record first won.
    pub(in super::super) end: Count,
    /// Bytes in common with the first name.
    common: Count,
    /// Start and end of this record's local suffix.
    start: Count,
    /// Exclusive end of this record's local suffix.
    stop: Count,
}

/// One running extreme. Allocate its exact number of possible records
/// only when a name first wins, leaving unused kinds and directions empty.
#[derive(Clone, Copy)]
pub(in super::super) struct PrefixScan {
    /// Actual sibling kind.
    pub(in super::super) kind: KindBits,
    /// Prefix already visited, including absent names.
    pub(in super::super) seen: Count,
    /// Upper bound on records from this direct kind.
    width: Count,
    /// Half-open record range.
    start: Count,
    /// Next free position.
    stop: Count,
}

impl PrefixScan {
    /// Only initialized records participate in historical binary searches.
    pub(in super::super) fn records<'a>(
        &self,
        history: &'a PrefixHistory,
    ) -> Result<&'a [PrefixRecord], WalkError> {
        history
            .records
            .get(self.start.0..self.stop.0)
            .ok_or(WalkError::Library)
    }

    /// Compare against an earlier prefix without reconstructing the name.
    pub(in super::super) fn compare(
        &self,
        history: &PrefixHistory,
        end: Count,
        key: SourceBytes<'_>,
    ) -> Result<FactBytesMatch<Ordering>, WalkError> {
        let records = self.records(history)?;
        let Some(first) = records.first() else {
            return Ok(FactBytesMatch::Absent);
        };
        let upper = if records.last().is_some_and(|last| last.end <= end) {
            records.len()
        } else {
            records.partition_point(|rec| rec.end <= end)
        };
        let Some(best) = records.get(..upper).and_then(<[_]>::last) else {
            return Ok(FactBytesMatch::Absent);
        };
        let head = history
            .suffixes
            .get(first.start.0..first.stop.0)
            .and_then(|name| name.get(..best.common.0))
            .ok_or(WalkError::Library)?;
        let tail = history
            .suffixes
            .get(best.start.0..best.stop.0)
            .ok_or(WalkError::Library)?;
        let (left, right) = key.0.split_at(head.len().min(key.0.len()));
        Ok(FactBytesMatch::Found(
            head.cmp(left).then_with(|| tail.cmp(right)),
        ))
    }

    /// Append a record without retaining provider handles or borrowing its bytes.
    pub(in super::super) fn extend(
        &mut self,
        history: &mut PrefixHistory,
        end: Count,
        key: SourceBytes<'_>,
        improves: Ordering,
    ) -> Result<Flag, WalkError> {
        if let FactBytesMatch::Found(order) = self.compare(history, end, SourceBytes(key.0))?
            && order.reverse() != improves
        {
            return Ok(Flag::Lowered);
        }
        let common = if let Some(first) = self.records(history)?.first() {
            let first = history
                .suffixes
                .get(first.start.0..first.stop.0)
                .ok_or(WalkError::Library)?;
            Count(
                first
                    .iter()
                    .zip(key.0)
                    .take_while(|(left, right)| left == right)
                    .count(),
            )
        } else {
            self.start = Count(history.records.len());
            self.stop = self.start;
            Count(0)
        };
        let start = Count(history.suffixes.len());
        history
            .suffixes
            .extend_from_slice(key.0.get(common.0..).ok_or(WalkError::Library)?);
        let record = PrefixRecord {
            end,
            common,
            start,
            stop: Count(history.suffixes.len()),
        };
        if self.start == self.stop {
            history.records.resize(
                self.start
                    .0
                    .checked_add(self.width.0)
                    .ok_or(WalkError::Library)?,
                record,
            );
        }
        if self.stop.0 - self.start.0 >= self.width.0 {
            return Err(WalkError::Library);
        }
        *history
            .records
            .get_mut(self.stop.0)
            .ok_or(WalkError::Library)? = record;
        self.stop.0 += 1;
        Ok(Flag::Raised)
    }
}

impl<Node> PrefixStack<Node> {
    /// Start empty. All columns die with the file or when switching programs.
    pub(in super::super) const fn new() -> Self {
        Self {
            path: Vec::new(),
            scans: Vec::new(),
            history: PrefixHistory {
                records: Vec::new(),
                suffixes: Vec::new(),
            },
        }
    }

    /// Count occurrences by actual kind, sharing a lane across all overlapping filters.
    fn bind(
        &mut self,
        depth: Count,
        parent: Node,
        items: &[CachedDirectItem<Node>],
    ) -> Result<(), WalkError> {
        let base = Count(self.scans.len());
        self.path.push(PrefixFrame {
            depth,
            parent,
            base,
            records: Count(self.history.records.len()),
            bytes: Count(self.history.suffixes.len()),
        });
        for item in items {
            let CachedDirectItem::Node { facts, .. } = item else {
                continue;
            };
            let lanes = self.scans.get_mut(base.0..).ok_or(WalkError::Library)?;
            match lanes.binary_search_by_key(&facts.kind, |scan| scan.kind) {
                Ok(idx) => lanes.get_mut(idx).ok_or(WalkError::Library)?.width.0 += 1,
                Err(idx) => self.scans.insert(
                    base.0 + idx,
                    PrefixScan {
                        kind: facts.kind,
                        seen: Count(0),
                        width: Count(1),
                        start: Count(0),
                        stop: Count(0),
                    },
                ),
            }
        }
        self.scans.extend_from_within(base.0..);
        Ok(())
    }

    /// Returning to an ancestor rewinds all columns together. Active history
    /// is bounded by actual siblings along the path, independent of rule count.
    pub(in super::super) fn projection(
        &mut self,
        depth: Count,
        parent: Node,
        improves: Ordering,
        items: &[CachedDirectItem<Node>],
    ) -> Result<PrefixIndex<'_>, WalkError>
    where
        Node: Eq,
    {
        let keep = self.path.partition_point(|frame| frame.depth < depth);
        let same = self
            .path
            .get(keep)
            .is_some_and(|frame| frame.depth == depth && frame.parent == parent);
        let drop_from = keep + usize::from(same);
        if let Some(frame) = self.path.get(drop_from) {
            self.scans.truncate(frame.base.0);
            self.history.records.truncate(frame.records.0);
            self.history.suffixes.truncate(frame.bytes.0);
            self.path.truncate(drop_from);
        }
        if !same {
            self.bind(depth, parent, items)?;
        }
        let base = self.path.last().ok_or(WalkError::Library)?.base;
        let lanes = self.scans.get_mut(base.0..).ok_or(WalkError::Library)?;
        let (minima, maxima) = lanes.split_at_mut(lanes.len() / 2);
        let by_kind = match improves {
            Ordering::Less => minima,
            Ordering::Greater => maxima,
            Ordering::Equal => return Err(WalkError::Library),
        };
        Ok(PrefixIndex {
            by_kind,
            history: &mut self.history,
        })
    }
}

impl<Node> DirectList<Node> {
    /// Create one empty ordinal space.
    const fn new(granularity: DirectItemsGranularity) -> Self {
        Self {
            granularity,
            loaded: Flag::Lowered,
            sorted_by_start: Flag::Lowered,
            items: Vec::new(),
        }
    }
}

impl<Node> DirectItemsSlot<Node> {
    /// Start with all exact lists unpopulated.
    pub(in super::super) const fn new() -> Self {
        Self {
            owner: RootNode::Unset,
            credit: Count(0),
            cost: Count(0),
            active: DirectList::new(DirectItemsGranularity::NodesOnly),
            alternates: [
                DirectList::new(DirectItemsGranularity::SignificantTokens),
                DirectList::new(DirectItemsGranularity::AllTokens),
            ],
        }
    }
}

impl<Node> DirectItemsCache<Node> {
    /// Nested key extraction can evict its outer direct list. Detach
    /// the complete slot and reuse all ordinal buffers at this depth.
    pub(in super::super) fn detach(&mut self, idx: Count) -> DirectItemsSlot<Node> {
        let mut group = self.spares.pop().unwrap_or_else(DirectItemsSlot::new);
        if let Some(slot) = self.slots.get_mut(idx.0) {
            mem::swap(&mut group, slot);
        }
        group
    }

    /// Return every temporary view together, even if the last access
    /// selected a different token granularity than the next build.
    pub(in super::super) fn restore(&mut self, idx: Count, mut group: DirectItemsSlot<Node>) {
        if let Some(slot) = self.slots.get_mut(idx.0) {
            mem::swap(&mut group, slot);
        }
        group.owner = RootNode::Unset;
        group.credit = Count(0);
        group.cost = Count(0);
        self.spares.push(group);
    }
}

impl<Node> TokenRanks<Node>
where
    Node: Eq + Hash,
{
    /// Project an ordinal within its owner's range, never into a neighbor.
    pub(in super::super) fn at(
        &self,
        range: SignificantOrdinalRange,
        rank: Count,
    ) -> Result<TokenLocation, WalkError> {
        self.locations
            .get(range.start.0..range.end.0)
            .and_then(|owner| owner.get(rank.0))
            .copied()
            .ok_or(WalkError::Library)
    }

    /// Index each directly owned significant token once. The projection
    /// survives full-list eviction and contains neither trivia nor handles.
    pub(in super::super) fn project(
        &mut self,
        parent: Node,
        items: &[CachedDirectItem<Node>],
    ) -> SignificantOrdinalRange {
        let start = self.locations.len();
        self.locations
            .extend(items.iter().enumerate().filter_map(|(position, item)| {
                if let CachedDirectItem::Token { token, idx, .. } = item
                    && token.significance == TokenSignificance::Significant
                {
                    return Some(TokenLocation {
                        position: Count(position),
                        ordinal: *idx,
                    });
                }
                None
            }));
        let bounds = SignificantOrdinalRange {
            start: Count(start),
            end: Count(self.locations.len()),
        };
        self.owners.extend([(parent, bounds)]);
        bounds
    }
}

impl<Node> CachedDirectItem<Node> {
    /// Record the predecessor during the merge. Trivia never changes the
    /// previous significant position or the token ordinal.
    pub(in super::super) fn token_after(prefix: &[Self], token: SyntaxToken, idx: Count) -> Self {
        let end = match token.significance {
            TokenSignificance::Trivia => Self::significant_end(prefix),
            TokenSignificance::Significant => Count(prefix.len() + 1),
        };
        Self::Token {
            token,
            idx,
            significant_end: end,
        }
    }

    /// Exclusive end of the most recent significant sibling in a list prefix.
    #[inline]
    pub(in super::super) fn significant_end(prefix: &[Self]) -> Count {
        match prefix.last() {
            Some(Self::Token {
                significant_end, ..
            }) => *significant_end,
            Some(Self::Node { .. }) | None => Count(prefix.len()),
        }
    }
}

/// Sentinel link index terminating a multi-entry sibling bucket build chain.
pub(in super::super) const NO_SIB_LINK: u32 = u32::MAX;

/// One build-time intrusive posting link for a sibling bucket with 3+ items.
#[derive(Clone, Copy)]
pub(in super::super) struct SibBuildLink {
    /// Direct-item candidate index in the parent's direct-items list.
    pub(in super::super) cand_idx: Count,
    /// Next link index in `SiblingKeyCache::build_links`, or `NO_SIB_LINK` at tail.
    pub(in super::super) next: u32,
}

/// Build-time header tracking a multi-entry (3+) sibling bucket prior to CSR sealing.
#[derive(Clone, Copy)]
pub(in super::super) struct SibBuildHead {
    /// Bucket hash key updated to `SiblingBucket::Span` during sealing.
    pub(in super::super) key: KeyHash,
    /// First candidate index recorded for this bucket.
    pub(in super::super) first: Count,
    /// Second candidate index recorded for this bucket.
    pub(in super::super) second: Count,
    /// Index of the third entry's link in `SiblingKeyCache::build_links`.
    pub(in super::super) head: u32,
    /// Index of the tail link in `SiblingKeyCache::build_links`.
    pub(in super::super) tail: u32,
    /// Total number of deduplicated entries in this bucket (`>= 3`).
    pub(in super::super) len: u32,
    /// Most recently appended candidate index for O(1) deduplication.
    pub(in super::super) last_idx: Count,
}

/// Cache key identifying a `(parent_node, edge_id, mode)` sibling hash index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) struct SiblingIndexTag<Node> {
    /// Parent AST node owning the sibling list.
    pub(in super::super) owner: RootNode<Node>,
    /// Compiled edge identifier distinguishing key definitions.
    pub(in super::super) edge: EdgeId,
    /// Direct-items granularity under which item indices were computed.
    pub(in super::super) granularity: DirectItemsGranularity,
}

/// Copy-only bucket descriptor for a hashed sibling key (zero per-bucket heap allocations).
#[derive(Clone, Copy)]
pub(in super::super) enum SiblingBucket {
    /// Exactly one sibling item index hashes to this bucket.
    One(Count),
    /// Exactly two distinct sibling item indices hash to this bucket.
    Two([Count; 2]),
    /// Temporary build-time handle referencing `SiblingKeyCache::build_heads[head_idx]` (3+ items).
    Building {
        /// Index into `SiblingKeyCache::build_heads`.
        head_idx: u32,
    },
    /// Sealed contiguous slice `bucket_entries[start..start + len]` (3+ items).
    Span {
        /// Inclusive start offset into `SiblingKeyIndex::bucket_entries`.
        start: u32,
        /// Number of sorted candidate indices in this bucket.
        len: u32,
    },
}

/// One slot in the sibling key bounded index.
pub(in super::super) struct SiblingKeyIndex<Node> {
    /// Tag identifying which parent, edge, and mode built this index.
    pub(in super::super) tag: SiblingIndexTag<Node>,
    /// Hash buckets mapping `KeyHash` to inline or CSR direct-item indices.
    pub(in super::super) buckets: FxHashMap<KeyHash, SiblingBucket>,
    /// Flat CSR backing array storing sealed multi-entry (3+) bucket slices.
    pub(in super::super) bucket_entries: Vec<Count>,
    /// Raised when at least two items share a hash bucket.
    pub(in super::super) has_any_duplicate: Flag,
    /// `GreedyDual` credit, measured in direct items to revisit on eviction.
    pub(in super::super) credit: Count,
    /// Monotonic build generation incremented whenever this slot is populated.
    pub(in super::super) build_gen: u64,
    /// Active `build_sibling_index` nesting depth pinning this slot against eviction.
    pub(in super::super) build_depth: u16,
}

impl<Node> SiblingKeyIndex<Node> {
    /// Borrow the sorted candidate-index slice for a sealed `bucket` without copying.
    #[inline]
    pub(in super::super) fn bucket_slice<'a>(
        &'a self,
        bucket: &'a SiblingBucket,
    ) -> Result<&'a [Count], WalkError> {
        match bucket {
            SiblingBucket::One(single) => Ok(slice::from_ref(single)),
            SiblingBucket::Two(pair) => Ok(pair.as_slice()),
            SiblingBucket::Span { start, len } => {
                let lo = usize::try_from(*start).ok().ok_or(WalkError::Library)?;
                let count = usize::try_from(*len).ok().ok_or(WalkError::Library)?;
                let hi = lo.checked_add(count).ok_or(WalkError::Library)?;
                self.bucket_entries.get(lo..hi).ok_or(WalkError::Library)
            }
            SiblingBucket::Building { .. } => Err(WalkError::Library),
        }
    }
}

/// Stack order for bounded `GreedyDual` replacement with recency protection.
pub(in super::super) struct SlotOrder {
    /// Most recently used slot first. Moving indices keeps cursors stable.
    pub(in super::super) recent: [usize; SIBLING_INDEX_SLOTS],
    /// Lowest credit paid on eviction.
    pub(in super::super) floor: Count,
}

impl SlotOrder {
    /// Begin with empty slots in index order.
    pub(in super::super) fn new() -> Self {
        Self {
            recent: std::array::from_fn(std::convert::identity),
            floor: Count(0),
        }
    }

    /// Renew the width credit and move this index to the top of the LRU stack.
    #[inline]
    pub(in super::super) fn touch(&mut self, idx: usize, width: Count) -> Count {
        if let Some(pos) = self.recent.iter().position(|&entry| entry == idx)
            && let Some(prefix) = self.recent.get_mut(..=pos)
        {
            prefix.rotate_right(1);
        }
        Count(self.floor.0.saturating_add(width.0.max(1)))
    }
}

/// Result of selecting a slot in `SiblingKeyCache`.
#[derive(Clone, Copy)]
pub(in super::super) struct SlotSelect {
    /// Index of the selected slot in `SiblingKeyCache::slots`.
    pub(in super::super) idx: Count,
    /// Raised when the selected slot already matched the requested tag.
    pub(in super::super) hit: Flag,
}

/// Sibling key bounded index owned by `MatcherState`.
pub(in super::super) struct SiblingKeyCache<Node> {
    /// Fixed-size array of sibling hash index slots.
    pub(in super::super) slots: [SiblingKeyIndex<Node>; SIBLING_INDEX_SLOTS],
    /// Re-entrant build-time posting links for 3+ entry sibling buckets.
    pub(in super::super) build_links: Vec<SibBuildLink>,
    /// Re-entrant build-time multi-entry sibling bucket headers.
    pub(in super::super) build_heads: Vec<SibBuildHead>,
    /// Replacement order shared by all projections.
    pub(in super::super) order: SlotOrder,
    /// Monotonic build generation counter assigned when any slot is populated.
    pub(in super::super) next_gen: u64,
}

impl<Node> SiblingKeyCache<Node> {
    /// Insert one concrete hash for item index `cand_idx` into `slots[kslot]` in a single hash probe.
    #[inline]
    pub(in super::super) fn insert_one_hash(
        &mut self,
        kslot: usize,
        hash_val: KeyHash,
        cand_idx: Count,
    ) -> Result<(), WalkError> {
        let idx_slot = self.slots.get_mut(kslot).ok_or(WalkError::Library)?;
        match idx_slot.buckets.entry(hash_val) {
            Entry::Vacant(vacant) => {
                let _: &mut SiblingBucket = vacant.insert(SiblingBucket::One(cand_idx));
            }
            Entry::Occupied(mut occupied) => {
                idx_slot.has_any_duplicate = Flag::Raised;
                let entry = occupied.get_mut();
                match *entry {
                    SiblingBucket::One(first) => {
                        if first != cand_idx {
                            *entry = SiblingBucket::Two([first, cand_idx]);
                        }
                    }
                    SiblingBucket::Two([first, second]) => {
                        if second != cand_idx {
                            let link_idx = u32::try_from(self.build_links.len())
                                .ok()
                                .ok_or(WalkError::Library)?;
                            self.build_links.push(SibBuildLink {
                                cand_idx,
                                next: NO_SIB_LINK,
                            });
                            let head_idx = u32::try_from(self.build_heads.len())
                                .ok()
                                .ok_or(WalkError::Library)?;
                            self.build_heads.push(SibBuildHead {
                                key: hash_val,
                                first,
                                second,
                                head: link_idx,
                                tail: link_idx,
                                len: 3,
                                last_idx: cand_idx,
                            });
                            *entry = SiblingBucket::Building { head_idx };
                        }
                    }
                    SiblingBucket::Building { head_idx } => {
                        let hpos = usize::try_from(head_idx).ok().ok_or(WalkError::Library)?;
                        let head = self.build_heads.get_mut(hpos).ok_or(WalkError::Library)?;
                        if head.last_idx != cand_idx {
                            let link_idx = u32::try_from(self.build_links.len())
                                .ok()
                                .ok_or(WalkError::Library)?;
                            let prev_tail =
                                usize::try_from(head.tail).ok().ok_or(WalkError::Library)?;
                            self.build_links.push(SibBuildLink {
                                cand_idx,
                                next: NO_SIB_LINK,
                            });
                            let tail_link = self
                                .build_links
                                .get_mut(prev_tail)
                                .ok_or(WalkError::Library)?;
                            tail_link.next = link_idx;
                            head.tail = link_idx;
                            head.last_idx = cand_idx;
                            head.len = head.len.checked_add(1).ok_or(WalkError::Library)?;
                        }
                    }
                    SiblingBucket::Span { .. } => return Err(WalkError::Library),
                }
            }
        }
        Ok(())
    }

    /// Rewind re-entrant build scratch buffers back to `(base_heads, base_links)` without mid-file shrinking.
    #[inline]
    pub(in super::super) fn rewind_build_scratch(&mut self, base_heads: usize, base_links: usize) {
        self.build_heads.truncate(base_heads);
        self.build_links.truncate(base_links);
    }

    /// Materialize all multi-entry (3+) buckets recorded since `(base_heads, base_links)` into flat CSR storage.
    pub(in super::super) fn seal_buckets(
        &mut self,
        kslot: usize,
        base_heads: usize,
        base_links: usize,
    ) -> Result<(), WalkError> {
        let res = self.seal_buckets_inner(Count(kslot), Count(base_heads));
        self.rewind_build_scratch(base_heads, base_links);
        res
    }

    /// Inner sealing loop packing multi-entry buckets contiguously into `slots[kslot].bucket_entries`.
    fn seal_buckets_inner(&mut self, kslot: Count, base_heads: Count) -> Result<(), WalkError> {
        let heads = self
            .build_heads
            .get(base_heads.0..)
            .ok_or(WalkError::Library)?;
        if heads.is_empty() {
            return Ok(());
        }
        let idx_slot = self.slots.get_mut(kslot.0).ok_or(WalkError::Library)?;
        for head in heads {
            let start = u32::try_from(idx_slot.bucket_entries.len())
                .ok()
                .ok_or(WalkError::Library)?;
            let count = usize::try_from(head.len).ok().ok_or(WalkError::Library)?;
            idx_slot.bucket_entries.reserve(count);
            idx_slot.bucket_entries.push(head.first);
            idx_slot.bucket_entries.push(head.second);
            let mut cur = head.head;
            while cur != NO_SIB_LINK {
                let lpos = usize::try_from(cur).ok().ok_or(WalkError::Library)?;
                let link = self
                    .build_links
                    .get(lpos)
                    .copied()
                    .ok_or(WalkError::Library)?;
                idx_slot.bucket_entries.push(link.cand_idx);
                cur = link.next;
            }
            let bucket = idx_slot
                .buckets
                .get_mut(&head.key)
                .ok_or(WalkError::Library)?;
            *bucket = SiblingBucket::Span {
                start,
                len: head.len,
            };
        }
        Ok(())
    }
}
