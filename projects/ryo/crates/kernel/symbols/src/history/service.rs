//! Extend a snapshot's membership directory without rewriting earlier spelling bytes.
mod pages;

use self::pages::{BucketSlot, add_to_page, branch_digit, page_bucket, visible_ids};
use super::interface::HistoryServicePort;
use super::types::{
    EdgeUpdate, HashShift, HistoryCursor, HistoryEntries, HistoryPart, HistoryParts, HistorySlots,
    WriterLine,
};
use crate::intern::types::DictionaryPoint;
use crate::lookup::types::{TextBytes, TextLookup};
use core::hash::BuildHasher;
use instrumentation::Instruments;
use std::collections::hash_map::RandomState;
use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::ops::Index;

use crate::lookup::types::{
    ActiveFamily, BucketLink, CollisionId, CollisionLink, EdgeTarget, FragmentHistory, HashPage,
    HashedSlot, HistoryCoverage, InheritedMembers, MembershipEdge, OrdinaryIndex, PageNode,
    PendingCount, PendingLink, PendingSegment, SegmentBranches, SegmentChildren, SegmentForest,
    SegmentList, SegmentRank, SegmentTree, SpellingHash, SymbolSlots, TextId, VisibleSlots,
    WriterFamily,
};
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};

impl WriterFamily {
    /// Allocate a fresh writer family identity for a new publication lineage.
    pub(crate) fn fresh() -> Self {
        let state = RandomState::new();
        let low = u128::from(BuildHasher::hash_one(&state, 0_u64));
        let high = u128::from(BuildHasher::hash_one(&state, 1_u64));
        Self(low | (high << 64))
    }
}

/// All IDs in this page are visible to its only writer.
pub(crate) const UNBOUNDED: VisibleSlots = VisibleSlots(1 << 32);

impl Drop for CollisionId {
    fn drop(&mut self) {
        // Other views stop the walk. A uniquely owned suffix is released iteratively.
        while let CollisionLink::Older(older) =
            std::mem::replace(&mut self.older, CollisionLink::End)
        {
            let Some(mut record) = Arc::into_inner(older) else {
                break;
            };
            self.older = std::mem::replace(&mut record.older, CollisionLink::End);
        }
    }
}

// Formatting a dictionary never recurses down an unbounded full-hash collision chain.
impl Debug for CollisionId {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        Debug::fmt(&self.id, f)
    }
}

/// Bind each publication branch to the caller's measurement kit.
#[derive(Clone)]
pub(super) struct HistoryService<I> {
    /// Measurements selected by the caller.
    instruments: I,
}

impl<I: Instruments> HistoryService<I> {
    /// Bind the selected instruments and direct inputs.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> HistoryServicePort for HistoryService<I> {
    type Instruments = I;
    fn historical_find(
        &self,
        history: &FragmentHistory,
        text: TextBytes<'_>,
        hash: SpellingHash,
        limit: VisibleSlots,
    ) -> TextLookup {
        if matches!(history.coverage, HistoryCoverage::Segments) {
            return HistoryParts::from(history)
                .flatten()
                .find_map(|(id, word)| {
                    (u64::from(u32::from(id)) < limit.0 && word == text)
                        .then_some(TextLookup::Found(id))
                })
                .unwrap_or(TextLookup::Missing);
        }
        if let InheritedMembers::Inherited(edge) = &history.common {
            let found = match resolve_leaf(edge, hash, limit) {
                ResolvedLeaf::Missing => TextLookup::Missing,
                ResolvedLeaf::Bucket(page, ceiling) => {
                    find_in_bucket(history, page, text, hash, ceiling)
                }
                ResolvedLeaf::Collision(ids, ceiling) => {
                    find_in_collision(history, ids, text, ceiling)
                }
            };
            if matches!(found, TextLookup::Found(_)) {
                return found;
            }
        }
        match resolve_leaf(&history.members, hash, limit) {
            ResolvedLeaf::Missing => TextLookup::Missing,
            ResolvedLeaf::Bucket(page, ceiling) => {
                find_in_bucket(history, page, text, hash, ceiling)
            }
            ResolvedLeaf::Collision(ids, ceiling) => find_in_collision(history, ids, text, ceiling),
        }
    }
    fn publish_history(&self, part: HistoryPart<'_>) -> FragmentHistory {
        self.instruments
            .measure(DictionaryPoint::Publish.into(), || {
                let prior = part.prior;
                let tail = part.tail;
                let line = part.line;
                let mut next = prior.clone();
                let family = if matches!(line, WriterLine::Continue) {
                    match std::mem::replace(&mut next.family, ActiveFamily::Sealed) {
                        ActiveFamily::Owned(existing) => existing,
                        ActiveFamily::Sealed => WriterFamily::fresh(),
                    }
                } else {
                    next.members.ceiling = next
                        .members
                        .ceiling
                        .min(VisibleSlots(u64::from(u32::from(tail.first))));
                    if matches!(next.common, InheritedMembers::None)
                        && matches!(next.members.node, EdgeTarget::Node(_))
                    {
                        next.common = InheritedMembers::Inherited(std::mem::replace(
                            &mut next.members,
                            MembershipEdge::empty(),
                        ));
                    }
                    WriterFamily::fresh()
                };
                // A different publisher can hand us a segment-only branch. Build its directory
                // once and keep sharing all existing spelling blocks with the frozen parent.
                if matches!(prior.coverage, HistoryCoverage::Segments) {
                    let mut writer = HistoryWriter(&mut next);
                    for older in HistoryParts::from(prior) {
                        writer.index_segment(older.part, family);
                    }
                    next.coverage = HistoryCoverage::Indexed;
                }
                HistoryWriter(&mut next).index_segment(tail, family);
                next.family = ActiveFamily::Owned(family);
                retain_segment(prior, tail, next)
            })
    }
}

/// Read a sealed ordinary slot's fingerprint. Slot zero retains its intern-time hash.
fn indexed_hash(words: &SymbolSlots, slot: TextId) -> SpellingHash {
    let stored = || SpellingHash::from(TextBytes::from(&words.bytes[(&words.boundaries, slot)]));
    if u32::from(slot) != 0 {
        return stored();
    }
    debug_assert_eq!(words.first_hash, stored(), "cached slot zero hash");
    words.first_hash
}

/// Mutable view over a [`FragmentHistory`] while indexing immutable segment slots.
struct HistoryWriter<'a>(&'a mut FragmentHistory);

impl HistoryWriter<'_> {
    /// Add the ordinary slots of one immutable block to this writer's pages.
    fn index_segment(&mut self, part: &SymbolSlots, family: WriterFamily) {
        let mut insert = |slot: TextId| {
            let entry = HashedSlot {
                hash: indexed_hash(part, slot),
                id: TextId::from(u32::from(part.first) + u32::from(slot)),
            };
            if let EdgeUpdate::Replaced(edge) =
                add_to_page(&self.0.members, UNBOUNDED, HashShift(0), family, entry)
            {
                self.0.members = edge;
            }
        };
        match &part.ordinary {
            OrdinaryIndex::Compact(index) => index
                .iter()
                .for_each(|entry| insert(TextId::from(u32::from(entry.slot.0)))),
            OrdinaryIndex::Wide(index) => index.iter().for_each(|entry| insert(entry.slot)),
        }
    }
}

/// Retain spelling bytes without constructing the production membership index.
/// A replacement publisher and reader can use the sealed segments as their complete history.
impl From<HistoryPart<'_>> for FragmentHistory {
    fn from(part: HistoryPart<'_>) -> Self {
        let prior = part.prior;
        retain_segment(
            prior,
            part.tail,
            Self {
                coverage: HistoryCoverage::Segments,
                pending: prior.pending.clone(),
                segments: prior.segments.clone(),
                ..Self::empty()
            },
        )
    }
}

/// Keep the exact same ID directory for indexed and unindexed histories.
fn retain_segment(
    prior: &FragmentHistory,
    part: &Arc<SymbolSlots>,
    mut next: FragmentHistory,
) -> FragmentHistory {
    let count = match &prior.pending {
        PendingLink::Empty => 1,
        PendingLink::Segment(pending) => pending.count.0 + 1,
    };
    next.pending = if count < 8 {
        PendingLink::Segment(Arc::new(PendingSegment {
            part: Arc::clone(part),
            count: PendingCount(count),
            older: std::mem::replace(&mut next.pending, PendingLink::Empty),
        }))
    } else {
        next.segments = SegmentForest::Tree(pack_segment_group(prior, part, PendingCount(count)));
        PendingLink::Empty
    };
    next
}

/// Group spelling buffers and share older disjoint ranges with the previous snapshot.
fn pack_segment_group(
    prior: &FragmentHistory,
    part: &Arc<SymbolSlots>,
    count: PendingCount,
) -> Arc<SegmentList> {
    let mut parts = Vec::with_capacity(count.0);
    let mut pending = &prior.pending;
    let mut first_id = part.first;
    parts.push(Arc::clone(part));
    while let PendingLink::Segment(older) = pending {
        first_id = older.part.first;
        parts.push(Arc::clone(&older.part));
        pending = &older.older;
    }
    parts.reverse();
    let block = parts.into_boxed_slice();
    let (tree, next) = match &prior.segments {
        SegmentForest::Tree(right) => match &right.next {
            SegmentForest::Tree(left) if right.tree.rank == left.tree.rank => (
                SegmentTree {
                    first: left.tree.first,
                    newest: block,
                    rank: SegmentRank(left.tree.rank.0 + 1),
                    children: SegmentBranches::Merged(SegmentChildren {
                        left: Arc::clone(&left.tree),
                        right: Arc::clone(&right.tree),
                    }),
                },
                left.next.clone(),
            ),
            SegmentForest::Empty | SegmentForest::Tree(_) => (
                SegmentTree {
                    first: first_id,
                    newest: block,
                    rank: SegmentRank(0),
                    children: SegmentBranches::Leaf,
                },
                prior.segments.clone(),
            ),
        },
        SegmentForest::Empty => (
            SegmentTree {
                first: first_id,
                newest: block,
                rank: SegmentRank(0),
                children: SegmentBranches::Leaf,
            },
            prior.segments.clone(),
        ),
    };
    Arc::new(SegmentList {
        tree: Arc::new(tree),
        next,
    })
}

/// Result of resolving which historical segment owns a global `TextId`.
enum SegmentLookup<'a> {
    /// Segment owning the requested ID.
    Found(&'a Arc<SymbolSlots>),
    /// No historical segment covers the requested ID.
    Missing,
}

/// Locate the addressed segment without reading bytes from the spelling pool.
fn segment_for(hist: &FragmentHistory, id: TextId) -> SegmentLookup<'_> {
    let mut recent = &hist.pending;
    while let PendingLink::Segment(segment) = recent {
        if id >= segment.part.first {
            return SegmentLookup::Found(&segment.part);
        }
        recent = &segment.older;
    }
    let mut forest = &hist.segments;
    let mut target_tree: Option<&SegmentTree> = None;
    while let SegmentForest::Tree(list) = forest {
        if id >= list.tree.first {
            target_tree = Some(list.tree.as_ref());
            break;
        }
        forest = &list.next;
    }
    let Some(mut node) = target_tree else {
        return SegmentLookup::Missing;
    };
    while node.newest.first().is_some_and(|part| id < part.first) {
        let SegmentBranches::Merged(children) = &node.children else {
            return SegmentLookup::Missing;
        };
        node = if id < children.right.first {
            &children.left
        } else {
            &children.right
        };
    }
    let end = node.newest.partition_point(|part| part.first <= id);
    match node.newest.get(..end).and_then(<[_]>::last) {
        Some(part) => SegmentLookup::Found(part),
        None => SegmentLookup::Missing,
    }
}

/// Walk one bucket chain in a leaf page looking for `text`.
fn find_in_bucket(
    hist: &FragmentHistory,
    page: &HashPage,
    text: TextBytes<'_>,
    hash: SpellingHash,
    ceiling: VisibleSlots,
) -> TextLookup {
    let BucketSlot::Slot(head) = page_bucket(page, hash) else {
        return TextLookup::Missing;
    };
    // A HashPage holds at most 16 entries (8 inline + 8 overflow). Collect full-hash
    // candidates first so the bucket walk never invokes the segment-tree walk.
    let mut candidates = [TextId::from(0); 16];
    let mut candidate_count = 0_usize;
    let mut entry = head.load(Ordering::Acquire);
    while entry > 0 {
        let index = usize::from(entry) - 1;
        let Some(word) = page
            .words
            .get(index)
            .or_else(|| page.overflow.get()?.get(index - page.words.len()))
            .and_then(OnceLock::get)
        else {
            return TextLookup::Missing;
        };
        if u64::from(u32::from(word.id)) < ceiling.0
            && word.hash == hash
            && let Some(slot) = candidates.get_mut(candidate_count)
        {
            *slot = word.id;
            candidate_count += 1;
        }
        let BucketLink(previous) = word.older;
        entry = previous;
    }
    let matched_ids = match candidates.get(..candidate_count) {
        Some(slice) => slice,
        None => &[],
    };
    for &id in matched_ids {
        if let SegmentLookup::Found(part) = segment_for(hist, id) {
            let slot = TextId::from(u32::from(id) - u32::from(part.first));
            if TextBytes::from(&part.bytes[(&part.boundaries, slot)]) == text {
                return TextLookup::Found(id);
            }
        }
    }
    TextLookup::Missing
}

/// Search a full-hash collision chain for a visible spelling equal to `text`.
fn find_in_collision(
    hist: &FragmentHistory,
    ids: &Arc<CollisionId>,
    text: TextBytes<'_>,
    ceiling: VisibleSlots,
) -> TextLookup {
    for entry in visible_ids(ids, ceiling) {
        let id = entry.record.id;
        if let SegmentLookup::Found(part) = segment_for(hist, id) {
            let slot = TextId::from(u32::from(id) - u32::from(part.first));
            if TextBytes::from(&part.bytes[(&part.boundaries, slot)]) == text {
                return TextLookup::Found(id);
            }
        }
    }
    TextLookup::Missing
}

/// Leaf node reached by descending a radix membership directory.
enum ResolvedLeaf<'a> {
    /// No entry matches the hash prefix.
    Missing,
    /// Write-once bucket page with clamped visibility ceiling.
    Bucket(&'a HashPage, VisibleSlots),
    /// Exact-hash collision chain with clamped visibility ceiling.
    Collision(&'a Arc<CollisionId>, VisibleSlots),
}

/// Descend radix branches until reaching a leaf bucket, collision chain, or empty slot.
fn resolve_leaf(
    mut edge: &MembershipEdge,
    hash: SpellingHash,
    mut ceiling: VisibleSlots,
) -> ResolvedLeaf<'_> {
    let mut shift = HashShift(0);
    loop {
        ceiling = ceiling.min(edge.ceiling);
        let EdgeTarget::Node(target) = &edge.node else {
            return ResolvedLeaf::Missing;
        };
        match target.as_ref() {
            PageNode::Bucket(page) => return ResolvedLeaf::Bucket(page, ceiling),
            PageNode::Branch(children) => {
                let Some(child) = children.get(branch_digit(hash, shift).0) else {
                    return ResolvedLeaf::Missing;
                };
                edge = child;
                shift.0 += 4;
            }
            PageNode::Collision { hash: stored, ids } => {
                if *stored != hash {
                    return ResolvedLeaf::Missing;
                }
                return ResolvedLeaf::Collision(ids, ceiling);
            }
        }
    }
}

/// Force synthetic collisions independently of the production hash function.
#[cfg(test)]
pub(super) fn insert_for_test(
    edge: &MembershipEdge,
    inherited: VisibleSlots,
    shift: HashShift,
    writer: WriterFamily,
    entry: HashedSlot,
) -> EdgeUpdate {
    add_to_page(edge, inherited, shift, writer, entry)
}

impl Index<TextId> for FragmentHistory {
    type Output = [u8];
    fn index(&self, index: TextId) -> &Self::Output {
        match segment_for(self, index) {
            SegmentLookup::Missing => &[],
            SegmentLookup::Found(part) => {
                let slot = TextId::from(u32::from(index) - u32::from(part.first));
                &part.bytes[(&part.boundaries, slot)]
            }
        }
    }
}

impl<'a> From<&'a FragmentHistory> for HistoryParts<'a> {
    fn from(history: &'a FragmentHistory) -> Self {
        Self {
            history,
            through: HistoryCursor::Through(TextId::from(u32::MAX)),
        }
    }
}

impl<'a> Iterator for HistoryParts<'a> {
    type Item = HistoryEntries<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        let HistoryCursor::Through(limit) = self.through else {
            return None;
        };
        self.through = HistoryCursor::Exhausted;
        let SegmentLookup::Found(part) = segment_for(self.history, limit) else {
            return None;
        };
        self.through = match u32::from(part.first).checked_sub(1) {
            Some(prev) => HistoryCursor::Through(TextId::from(prev)),
            None => HistoryCursor::Exhausted,
        };
        Some(history_entries(part.as_ref()))
    }
}

/// Iterate the ordinary interned entries of one immutable history segment.
fn history_entries(part: &SymbolSlots) -> HistoryEntries<'_> {
    let slots = match &part.ordinary {
        OrdinaryIndex::Compact(index) => HistorySlots::Compact(index.iter()),
        OrdinaryIndex::Wide(index) => HistorySlots::Wide(index.iter()),
    };
    HistoryEntries { part, slots }
}

impl<'a> Iterator for HistoryEntries<'a> {
    type Item = (TextId, TextBytes<'a>);
    fn next(&mut self) -> Option<Self::Item> {
        let local = match &mut self.slots {
            HistorySlots::Compact(entries) => TextId::from(u32::from(entries.next()?.slot.0)),
            HistorySlots::Wide(entries) => entries.next()?.slot,
        };
        let part = self.part;
        let id = TextId::from(u32::from(part.first) + u32::from(local));
        Some((id, TextBytes::from(&part.bytes[(&part.boundaries, local)])))
    }
}
