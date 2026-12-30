//! Flat CSR sibling key hash cache, ordered prefix projection, and direct-items slot operations.

use super::super::schema::{
    BucketHeadIdx, KeyHash, NO_SIB_LINK, PrefixFrame, PrefixHistory, PrefixLookup, PrefixRecord,
    RootNode, SibBuildHead, SibBuildLink, SibLinkIdx, SiblingBucket, SignificantOrdinalRange,
    SpanPos, SuffixByteBuf, TokenLocation,
};
use super::super::types::{
    CachedDirectItem, DirectItemsCache, DirectItemsSlot, DirectList, PrefixIndex, PrefixScan,
    PrefixStack, SiblingKeyCache, SiblingKeyIndex, SlotOrder, TokenRanks,
};
use crate::direct_match::concepts::vm_ir::schema::SourceBytes;
use crate::direct_match::concepts::vm_ops::schema::DirectItemsGranularity;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSignificance};
use ryo_language::{Count, Flag};
use std::array;
use std::cmp::Ordering;
use std::collections::hash_map::Entry;
use std::hash::Hash;
use std::mem;
use std::slice;

/// Construct an empty `PrefixStack` with zero eager heap allocations.
pub(super) const fn new_prefix_stack<Node>() -> PrefixStack<Node> {
    PrefixStack {
        path: Vec::new(),
        scans: Vec::new(),
        history: PrefixHistory {
            records: Vec::new(),
            suffixes: SuffixByteBuf(Vec::new()),
        },
    }
}

/// Create one empty ordinal space `DirectList`.
const fn new_direct_list<Node>(granularity: DirectItemsGranularity) -> DirectList<Node> {
    DirectList {
        granularity,
        loaded: Flag::Lowered,
        sorted_by_start: Flag::Lowered,
        items: Vec::new(),
    }
}

/// Start a `DirectItemsSlot` with all exact lists unpopulated.
pub(super) const fn new_direct_items_slot<Node>() -> DirectItemsSlot<Node> {
    DirectItemsSlot {
        owner: RootNode::Unset,
        credit: Count(0),
        cost: Count(0),
        active: new_direct_list(DirectItemsGranularity::NodesOnly),
        alternates: [
            new_direct_list(DirectItemsGranularity::SignificantTokens),
            new_direct_list(DirectItemsGranularity::AllTokens),
        ],
    }
}

/// Initialize a `SlotOrder` with empty slots in ascending index order.
pub(super) fn new_slot_order() -> SlotOrder {
    SlotOrder {
        recent: array::from_fn(Count),
        floor: Count(0),
    }
}

/// Record the predecessor during the merge. Trivia never changes the previous significant position.
pub(super) fn direct_item_token_after<Node>(
    prefix: &[CachedDirectItem<Node>],
    token: SyntaxToken,
    idx: Count,
) -> CachedDirectItem<Node> {
    let end = match token.significance {
        TokenSignificance::Trivia => direct_item_significant_end(prefix),
        TokenSignificance::Significant => Count(prefix.len() + 1),
    };
    CachedDirectItem::Token {
        token,
        idx,
        significant_end: end,
    }
}

/// Exclusive end of the most recent significant sibling in a list prefix.
#[inline]
pub(super) fn direct_item_significant_end<Node>(prefix: &[CachedDirectItem<Node>]) -> Count {
    match prefix.last() {
        Some(CachedDirectItem::Token {
            significant_end, ..
        }) => *significant_end,
        Some(CachedDirectItem::Node { .. }) | None => Count(prefix.len()),
    }
}

impl PrefixScan {
    /// Only initialized records participate in historical binary searches.
    pub(super) fn records<'a>(
        &self,
        history: &'a PrefixHistory,
    ) -> Result<&'a [PrefixRecord], WalkError> {
        history
            .records
            .get(self.start.0..self.stop.0)
            .ok_or(WalkError::Library)
    }

    /// Compare against an earlier prefix without reconstructing the name.
    pub(super) fn compare(
        &self,
        history: &PrefixHistory,
        end: Count,
        key: SourceBytes<'_>,
    ) -> Result<PrefixLookup<Ordering>, WalkError> {
        let records = self.records(history)?;
        let Some(first) = records.first() else {
            return Ok(PrefixLookup::Absent);
        };
        let upper = if records.last().is_some_and(|last| last.end <= end) {
            records.len()
        } else {
            records.partition_point(|rec| rec.end <= end)
        };
        let Some(best) = records.get(..upper).and_then(<[_]>::last) else {
            return Ok(PrefixLookup::Absent);
        };
        let head = history
            .suffixes
            .0
            .get(first.start.0..first.stop.0)
            .and_then(|name| name.get(..best.common.0))
            .ok_or(WalkError::Library)?;
        let tail = history
            .suffixes
            .0
            .get(best.start.0..best.stop.0)
            .ok_or(WalkError::Library)?;
        let (left, right) = key.0.split_at(head.len().min(key.0.len()));
        Ok(PrefixLookup::Found(
            head.cmp(left).then_with(|| tail.cmp(right)),
        ))
    }

    /// Append a record without retaining provider handles or borrowing its bytes.
    pub(super) fn extend(
        &mut self,
        history: &mut PrefixHistory,
        end: Count,
        key: SourceBytes<'_>,
        improves: Ordering,
    ) -> Result<Flag, WalkError> {
        if let PrefixLookup::Found(order) = self.compare(history, end, SourceBytes(key.0))?
            && order.reverse() != improves
        {
            return Ok(Flag::Lowered);
        }
        let common = if let Some(first) = self.records(history)?.first() {
            let first = history
                .suffixes
                .0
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
        let start = Count(history.suffixes.0.len());
        history
            .suffixes
            .0
            .extend_from_slice(key.0.get(common.0..).ok_or(WalkError::Library)?);
        let record = PrefixRecord {
            end,
            common,
            start,
            stop: Count(history.suffixes.0.len()),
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
            bytes: Count(self.history.suffixes.0.len()),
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

    /// Returning to an ancestor rewinds all columns together.
    pub(super) fn projection(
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
            self.history.suffixes.0.truncate(frame.bytes.0);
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

impl<Node> DirectItemsCache<Node> {
    /// Nested key extraction can evict its outer direct list. Detach the complete slot.
    pub(super) fn detach(&mut self, idx: Count) -> DirectItemsSlot<Node> {
        let mut group = self.spares.pop().unwrap_or_else(new_direct_items_slot);
        if let Some(slot) = self.slots.get_mut(idx.0) {
            mem::swap(&mut group, slot);
        }
        group
    }

    /// Return every temporary view together.
    pub(super) fn restore(&mut self, idx: Count, mut group: DirectItemsSlot<Node>) {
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
    pub(super) fn at(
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

    /// Index each directly owned significant token once.
    pub(super) fn project(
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

impl<Node> SiblingKeyIndex<Node> {
    /// Borrow the sorted candidate-index slice for a sealed `bucket` without copying.
    #[inline]
    pub(super) fn bucket_slice<'a>(
        &'a self,
        bucket: &'a SiblingBucket,
    ) -> Result<&'a [Count], WalkError> {
        match bucket {
            SiblingBucket::One(single) => Ok(slice::from_ref(single)),
            SiblingBucket::Two(pair) => Ok(pair.as_slice()),
            SiblingBucket::Span { start, len } => {
                let Ok(lo) = usize::try_from(start.0) else {
                    return Err(WalkError::Library);
                };
                let Ok(count) = usize::try_from(len.0) else {
                    return Err(WalkError::Library);
                };
                let hi = lo.checked_add(count).ok_or(WalkError::Library)?;
                self.bucket_entries.get(lo..hi).ok_or(WalkError::Library)
            }
            SiblingBucket::Building { .. } => Err(WalkError::Library),
        }
    }
}

impl SlotOrder {
    /// Renew the width credit and move this index to the top of the LRU stack.
    #[inline]
    pub(super) fn touch(&mut self, idx: Count, width: Count) -> Count {
        if let Some(pos) = self.recent.iter().position(|&entry| entry == idx)
            && let Some(prefix) = self.recent.get_mut(..=pos)
        {
            prefix.rotate_right(1);
        }
        Count(self.floor.0.saturating_add(width.0.max(1)))
    }
}

impl<Node> SiblingKeyCache<Node> {
    /// Insert one concrete hash for item index `cand_idx` into `slots[kslot]` in a single hash probe.
    #[inline]
    pub(super) fn insert_one_hash(
        &mut self,
        kslot: Count,
        hash_val: KeyHash,
        cand_idx: Count,
    ) -> Result<(), WalkError> {
        let idx_slot = self.slots.get_mut(kslot.0).ok_or(WalkError::Library)?;
        match idx_slot.buckets.entry(hash_val) {
            Entry::Vacant(vacant) => {
                let inserted = vacant.insert(SiblingBucket::One(cand_idx));
                *inserted = SiblingBucket::One(cand_idx);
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
                            let Ok(link_raw) = u32::try_from(self.build_links.len()) else {
                                return Err(WalkError::Library);
                            };
                            let link_idx = SibLinkIdx(link_raw);
                            self.build_links.push(SibBuildLink {
                                cand_idx,
                                next: NO_SIB_LINK,
                            });
                            let Ok(head_raw) = u32::try_from(self.build_heads.len()) else {
                                return Err(WalkError::Library);
                            };
                            let head_idx = BucketHeadIdx(head_raw);
                            self.build_heads.push(SibBuildHead {
                                key: hash_val,
                                first,
                                second,
                                head: link_idx,
                                tail: link_idx,
                                len: SpanPos(3),
                                last_idx: cand_idx,
                            });
                            *entry = SiblingBucket::Building { head_idx };
                        }
                    }
                    SiblingBucket::Building { head_idx } => {
                        let Ok(hpos) = usize::try_from(head_idx.0) else {
                            return Err(WalkError::Library);
                        };
                        let head = self.build_heads.get_mut(hpos).ok_or(WalkError::Library)?;
                        if head.last_idx != cand_idx {
                            let Ok(link_raw) = u32::try_from(self.build_links.len()) else {
                                return Err(WalkError::Library);
                            };
                            let link_idx = SibLinkIdx(link_raw);
                            let Ok(prev_tail) = usize::try_from(head.tail.0) else {
                                return Err(WalkError::Library);
                            };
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
                            head.len =
                                SpanPos(head.len.0.checked_add(1).ok_or(WalkError::Library)?);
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
    pub(super) fn rewind_build_scratch(&mut self, base_heads: Count, base_links: Count) {
        self.build_heads.truncate(base_heads.0);
        self.build_links.truncate(base_links.0);
    }

    /// Seal one multi-entry bucket head into `slots[kslot].bucket_entries`.
    fn seal_one_bucket(&mut self, kslot: Count, head: SibBuildHead) -> Result<(), WalkError> {
        let idx_slot = self.slots.get_mut(kslot.0).ok_or(WalkError::Library)?;
        let Ok(start_raw) = u32::try_from(idx_slot.bucket_entries.len()) else {
            return Err(WalkError::Library);
        };
        let Ok(count) = usize::try_from(head.len.0) else {
            return Err(WalkError::Library);
        };
        idx_slot.bucket_entries.reserve(count);
        idx_slot.bucket_entries.push(head.first);
        idx_slot.bucket_entries.push(head.second);
        let mut cur = head.head;
        while cur != NO_SIB_LINK {
            let Ok(lpos) = usize::try_from(cur.0) else {
                return Err(WalkError::Library);
            };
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
            start: SpanPos(start_raw),
            len: head.len,
        };
        Ok(())
    }

    /// Materialize all multi-entry (3+) buckets recorded since `(base_heads, base_links)` into flat CSR storage.
    pub(super) fn seal_buckets(
        &mut self,
        kslot: Count,
        base_heads: Count,
        base_links: Count,
    ) -> Result<(), WalkError> {
        let res = self.seal_buckets_inner(kslot, base_heads);
        self.rewind_build_scratch(base_heads, base_links);
        res
    }

    /// Inner sealing loop packing multi-entry buckets contiguously into `slots[kslot].bucket_entries`.
    fn seal_buckets_inner(&mut self, kslot: Count, base_heads: Count) -> Result<(), WalkError> {
        let total_heads = self.build_heads.len();
        if base_heads.0 > total_heads {
            return Err(WalkError::Library);
        }
        for idx in base_heads.0..total_heads {
            let head = self
                .build_heads
                .get(idx)
                .copied()
                .ok_or(WalkError::Library)?;
            self.seal_one_bucket(kslot, head)?;
        }
        Ok(())
    }
}
