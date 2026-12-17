//! Extend a snapshot's membership directory without rewriting earlier spelling bytes.
use super::interface::HistoryServicePort;
use super::types::{
    BranchDigit, HashShift, HistoryEntries, HistoryPart, HistoryParts, HistorySlots, PageWrite,
    VisibleRecord, WriterLine,
};
use crate::intern::types::DictionaryPoint;
use crate::lookup::types::{TextBytes, TextLookup};
use core::hash::BuildHasher;
use instrumentation::Instruments;
use std::collections::hash_map::RandomState;
use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::ops::Index;

use crate::lookup::types::{
    BucketLink, CollisionId, FragmentHistory, HashPage, HashedSlot, HistoryCoverage,
    MembershipEdge, OrdinaryIndex, PageNode, PendingCount, PendingSegment, SegmentChildren,
    SegmentList, SegmentRank, SegmentTree, SpellingHash, SymbolSlots, TextId, VisibleSlots,
    WordMeta, WriterFamily,
};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};

impl Default for WriterFamily {
    fn default() -> Self {
        let state = RandomState::new();
        let low = u128::from(BuildHasher::hash_one(&state, 0_u64));
        let high = u128::from(BuildHasher::hash_one(&state, 1_u64));
        Self(low | (high << 64))
    }
}

/// All IDs in this page are visible to its only writer.
pub(crate) const UNBOUNDED: VisibleSlots = VisibleSlots(1 << 32);

/// Allocate an empty write-once leaf for this continuation.
fn new_page(writer: WriterFamily) -> HashPage {
    HashPage {
        writer,
        words: std::array::from_fn(|_| OnceLock::new()),
        overflow: OnceLock::new(),
        buckets: std::array::from_fn(|_| AtomicU8::default()),
        used: AtomicU8::default(),
    }
}
/// Publish an unbounded edge over a newly owned page.
fn bound_node(node: PageNode) -> MembershipEdge {
    MembershipEdge {
        ceiling: UNBOUNDED,
        node: Some(Arc::new(node)),
    }
}
/// Select a branch by the next four bits of the spelling fingerprint.
fn branch_digit(hash: SpellingHash, shift: HashShift) -> BranchDigit {
    BranchDigit(usize::from((hash.0 >> shift.0).to_le_bytes()[0] & 15))
}

/// Locate the chain for the hash's high four bits.
fn page_bucket(page: &HashPage, hash: SpellingHash) -> Option<&AtomicU8> {
    page.buckets.get(usize::from(hash.0.to_be_bytes()[0] >> 4))
}

/// Publish exactly one membership entry before exposing the updated chain head.
fn put_cell(page: &HashPage, entry: HashedSlot) -> PageWrite {
    let used = page.used.load(Ordering::Acquire);
    let index = usize::from(used);
    let cell = page.words.get(index).or_else(|| {
        page.overflow
            .get_or_init(|| Box::new(std::array::from_fn(|_| OnceLock::new())))
            .get(index - page.words.len())
    });
    let Some(cell) = cell else {
        return PageWrite::Full;
    };
    let Some(bucket) = page_bucket(page, entry.hash) else {
        return PageWrite::Full;
    };
    if cell
        .set(WordMeta {
            hash: entry.hash,
            id: entry.id,
            older: BucketLink(bucket.load(Ordering::Acquire)),
        })
        .is_err()
    {
        return PageWrite::Full;
    }
    bucket.store(used + 1, Ordering::Release);
    page.used.store(used + 1, Ordering::Release);
    PageWrite::Stored
}
/// Fill a fresh leaf whose input already fits in its sixteen slots.
fn filled_page(
    words: impl IntoIterator<Item = HashedSlot>,
    writer: WriterFamily,
) -> MembershipEdge {
    let page = new_page(writer);
    for entry in words {
        assert_eq!(
            put_cell(&page, entry),
            PageWrite::Stored,
            "fresh page has room"
        );
    }
    bound_node(PageNode::Bucket(Box::new(page)))
}

/// Split mixed hashes by the next nibble and preserve full-hash collision chains.
fn split_pages(words: Vec<HashedSlot>, shift: HashShift, writer: WriterFamily) -> MembershipEdge {
    if words.len() <= 16 {
        return filled_page(words, writer);
    }
    if let Some((first, rest)) = words.split_first()
        && rest.iter().all(|entry| entry.hash == first.hash)
    {
        return collision_node(*first, rest);
    }
    let mut groups: [Vec<HashedSlot>; 16] = std::array::from_fn(|_| Vec::new());
    for entry in words {
        if let Some(group) = groups.get_mut(branch_digit(entry.hash, shift).0) {
            group.push(entry);
        }
    }
    let children = groups.map(|group| {
        if group.is_empty() {
            MembershipEdge::default()
        } else {
            split_pages(group, HashShift(shift.0 + 4), writer)
        }
    });
    bound_node(PageNode::Branch(Box::new(children)))
}
/// Extend an owned leaf in place; a split or inherited edge returns its replacement.
fn add_to_page(
    edge: &MembershipEdge,
    inherited: VisibleSlots,
    shift: HashShift,
    writer: WriterFamily,
    entry: HashedSlot,
) -> Option<MembershipEdge> {
    let ceiling = inherited.min(edge.ceiling);
    match edge.node.as_deref() {
        None => Some(filled_page([entry], writer)),
        Some(PageNode::Bucket(page)) => {
            if ceiling == UNBOUNDED
                && page.writer == writer
                && put_cell(page, entry) == PageWrite::Stored
            {
                return None;
            }
            let mut entries = Vec::with_capacity(17);
            for cell in page.words.iter().chain(
                page.overflow
                    .get()
                    .into_iter()
                    .flat_map(|later| later.iter()),
            ) {
                if let Some(word) = cell.get()
                    && u64::from(u32::from(word.id)) < ceiling.0
                {
                    entries.push(HashedSlot {
                        hash: word.hash,
                        id: word.id,
                    });
                }
            }
            entries.push(entry);
            Some(split_pages(entries, shift, writer))
        }
        Some(PageNode::Branch(children)) => {
            let digit = branch_digit(entry.hash, shift);
            let replacement = add_to_page(
                children.get(digit.0)?,
                ceiling,
                HashShift(shift.0 + 4),
                writer,
                entry,
            )?;
            let mut next = children.clone();
            if ceiling != UNBOUNDED {
                for child in next.as_mut() {
                    child.ceiling = child.ceiling.min(ceiling);
                }
            }
            *next.get_mut(digit.0)? = replacement;
            Some(bound_node(PageNode::Branch(next)))
        }
        Some(PageNode::Collision { hash, ids }) => {
            let next = extend_collision(*hash, ids, ceiling, shift, entry);
            if *hash == entry.hash {
                Some(next)
            } else {
                add_to_page(&next, UNBOUNDED, shift, writer, entry)
            }
        }
    }
}

/// Initialize a full-hash collision group from a page's original ordinary insertion order.
fn collision_node(first: HashedSlot, rest: &[HashedSlot]) -> MembershipEdge {
    let first_id = Arc::new(CollisionId {
        id: first.id,
        older: None,
        older_limit: UNBOUNDED,
    });
    let ids = rest.iter().fold(first_id, |older, entry| {
        Arc::new(CollisionId {
            id: entry.id,
            older: Some(older),
            older_limit: UNBOUNDED,
        })
    });
    bound_node(PageNode::Collision {
        hash: first.hash,
        ids,
    })
}

/// Locate the newest ID visible to a fork. Existing records and spelling buffers stay shared.
fn visible_ids(
    ids: &Arc<CollisionId>,
    ceiling: VisibleSlots,
) -> impl Iterator<Item = VisibleRecord<'_>> {
    std::iter::successors(
        Some(VisibleRecord {
            record: ids,
            limit: ceiling,
        }),
        |entry| {
            entry.record.older.as_ref().map(|older| VisibleRecord {
                record: older,
                limit: entry.limit.min(entry.record.older_limit),
            })
        },
    )
    .filter(|entry| u64::from(u32::from(entry.record.id)) < entry.limit.0)
}

/// Extend a same-hash chain, or build one radix level around its shared, visible prefix.
/// The ordinary writer descends this level when adding a different full hash.
fn extend_collision(
    hash: SpellingHash,
    head: &Arc<CollisionId>,
    ceiling: VisibleSlots,
    shift: HashShift,
    entry: HashedSlot,
) -> MembershipEdge {
    let visible = visible_ids(head, ceiling).next();
    if hash == entry.hash {
        let ids = Arc::new(CollisionId {
            id: entry.id,
            older: visible.map(|prior| Arc::clone(prior.record)),
            older_limit: visible.map_or(UNBOUNDED, |prior| prior.limit),
        });
        return bound_node(PageNode::Collision { hash, ids });
    }
    let Some(VisibleRecord {
        record: older,
        limit,
    }) = visible
    else {
        return MembershipEdge::default();
    };
    let mut old = bound_node(PageNode::Collision {
        hash,
        ids: Arc::clone(older),
    });
    old.ceiling = limit;
    let digit = branch_digit(hash, shift);
    let mut children = std::array::from_fn(|_| MembershipEdge::default());
    if let Some(child) = children.get_mut(digit.0) {
        *child = old;
    }
    bound_node(PageNode::Branch(Box::new(children)))
}

impl Drop for CollisionId {
    fn drop(&mut self) {
        // Other views stop the walk. A uniquely owned suffix is released iteratively.
        while let Some(mut record) = self.older.take().and_then(Arc::into_inner) {
            self.older = record.older.take();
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
    kit: I,
}

impl<I: Instruments> HistoryService<I> {
    /// Bind the selected instruments and direct inputs.
    pub(super) fn new(kit: I) -> Self {
        Self { kit }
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
        history
            .common
            .as_ref()
            .and_then(|edge| find_page(history, edge, text, hash, limit))
            .or_else(|| find_page(history, &history.members, text, hash, limit))
            .map_or(TextLookup::Missing, TextLookup::Found)
    }
    fn publish_history(
        &self,
        prior: &FragmentHistory,
        part: HistoryPart<'_>,
        line: WriterLine,
    ) -> FragmentHistory {
        self.kit.measure(DictionaryPoint::Publish.into(), || {
            publish_history(prior, part.0, line)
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

/// Add a formerly packed suffix to the membership and ID directories.
fn publish_history(
    prior: &FragmentHistory,
    part: &Arc<SymbolSlots>,
    line: WriterLine,
) -> FragmentHistory {
    let mut next = prior.clone();
    let family = if matches!(line, WriterLine::Continue) {
        next.family.take().unwrap_or_default()
    } else {
        next.members.ceiling = next
            .members
            .ceiling
            .min(VisibleSlots(u64::from(u32::from(part.first))));
        if next.common.is_none() && next.members.node.is_some() {
            next.common = Some(std::mem::take(&mut next.members));
        }
        WriterFamily::default()
    };
    // A different publisher can hand us a segment-only branch. Build its directory
    // once and keep sharing all existing spelling blocks with the frozen parent.
    if matches!(prior.coverage, HistoryCoverage::Segments) {
        for older in HistoryParts::from(prior) {
            index_segment(&mut next, older.0, family);
        }
        next.coverage = HistoryCoverage::Indexed;
    }
    index_segment(&mut next, part, family);
    next.family = Some(family);
    retain_segment(prior, part, next)
}

/// Add the ordinary slots of one immutable block to this writer's pages.
fn index_segment(next: &mut FragmentHistory, part: &SymbolSlots, family: WriterFamily) {
    let mut insert = |slot: TextId| {
        let entry = HashedSlot {
            hash: indexed_hash(part, slot),
            id: TextId::from(u32::from(part.first) + u32::from(slot)),
        };
        if let Some(edge) = add_to_page(&next.members, UNBOUNDED, HashShift(0), family, entry) {
            next.members = edge;
        }
    };
    match &part.ordinary {
        OrdinaryIndex::Compact(index) => index
            .iter()
            .for_each(|entry| insert(TextId::from(u32::from(entry.slot.0)))),
        OrdinaryIndex::Wide(index) => index.iter().for_each(|entry| insert(entry.slot)),
    }
}

/// Retain spelling bytes without constructing the production membership index.
/// A replacement publisher and reader can use the sealed segments as their complete history.
impl From<(&FragmentHistory, HistoryPart<'_>)> for FragmentHistory {
    fn from((prior, part): (&FragmentHistory, HistoryPart<'_>)) -> Self {
        retain_segment(
            prior,
            part.0,
            Self {
                coverage: HistoryCoverage::Segments,
                pending: prior.pending.clone(),
                segments: prior.segments.clone(),
                ..Self::default()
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
    let count = prior
        .pending
        .as_ref()
        .map_or(1, |pending| pending.count.0 + 1);
    next.pending = if count < 8 {
        Some(Arc::new(PendingSegment {
            part: Arc::clone(part),
            count: PendingCount(count),
            older: next.pending.take(),
        }))
    } else {
        next.segments = Some(pack_segment_group(prior, part, PendingCount(count)));
        None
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
    let mut pending = prior.pending.as_deref();
    let mut first_id = part.first;
    parts.push(Arc::clone(part));
    while let Some(older) = pending {
        first_id = older.part.first;
        parts.push(Arc::clone(&older.part));
        pending = older.older.as_deref();
    }
    parts.reverse();
    let block = parts.into_boxed_slice();
    let first = prior.segments.as_ref();
    let next = first.and_then(|list| list.next.as_ref());
    let (tree, next) = match (first, next) {
        (Some(right), Some(left)) if right.tree.rank == left.tree.rank => (
            SegmentTree {
                first: left.tree.first,
                newest: block,
                rank: SegmentRank(left.tree.rank.0 + 1),
                children: Some(SegmentChildren {
                    left: Arc::clone(&left.tree),
                    right: Arc::clone(&right.tree),
                }),
            },
            left.next.clone(),
        ),
        _ => (
            SegmentTree {
                first: first_id,
                newest: block,
                rank: SegmentRank(0),
                children: None,
            },
            prior.segments.clone(),
        ),
    };
    Arc::new(SegmentList {
        tree: Arc::new(tree),
        next,
    })
}

/// Locate the addressed segment without reading bytes from the spelling pool.
fn segment_for(hist: &FragmentHistory, id: TextId) -> Option<&Arc<SymbolSlots>> {
    let mut recent = hist.pending.as_deref();
    while let Some(segment) = recent {
        if id >= segment.part.first {
            return Some(&segment.part);
        }
        recent = segment.older.as_deref();
    }
    let mut forest = hist.segments.as_deref();
    while let Some(list) = forest {
        if id >= list.tree.first {
            let mut node = list.tree.as_ref();
            while node.newest.first().is_some_and(|part| id < part.first) {
                let children = node.children.as_ref()?;
                node = if id < children.right.first {
                    &children.left
                } else {
                    &children.right
                };
            }
            let end = node.newest.partition_point(|part| part.first <= id);
            return node.newest.get(..end)?.last();
        }
        forest = list.next.as_deref();
    }
    None
}
/// Read the requested slot from its historical segment.
fn historical_text(history: &FragmentHistory, id: TextId) -> TextBytes<'_> {
    segment_for(history, id).map_or(TextBytes::from(&[][..]), |part| {
        let slot = TextId::from(u32::from(id) - u32::from(part.first));
        TextBytes::from(&part.bytes[(&part.boundaries, slot)])
    })
}

/// Acquire the bucket head before following its immutable cells.
fn find_page(
    hist: &FragmentHistory,
    mut edge: &MembershipEdge,
    text: TextBytes<'_>,
    hash: SpellingHash,
    mut ceiling: VisibleSlots,
) -> Option<TextId> {
    let mut shift = HashShift(0);
    loop {
        ceiling = ceiling.min(edge.ceiling);
        match edge.node.as_deref()? {
            PageNode::Bucket(page) => {
                let mut entry = page_bucket(page, hash)?.load(Ordering::Acquire);
                while entry > 0 {
                    let index = usize::from(entry) - 1;
                    let word = page
                        .words
                        .get(index)
                        .or_else(|| page.overflow.get()?.get(index - page.words.len()))?
                        .get()?;
                    if u64::from(u32::from(word.id)) < ceiling.0
                        && word.hash == hash
                        && historical_text(hist, word.id) == text
                    {
                        return Some(word.id);
                    }
                    let BucketLink(previous) = word.older;
                    entry = previous;
                }
                return None;
            }
            PageNode::Branch(children) => {
                edge = children.get(branch_digit(hash, shift).0)?;
                shift.0 += 4;
            }
            PageNode::Collision { hash: stored, ids } => {
                if *stored != hash {
                    return None;
                }
                return visible_ids(ids, ceiling)
                    .find(|entry| historical_text(hist, entry.record.id) == text)
                    .map(|entry| entry.record.id);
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
) -> Option<MembershipEdge> {
    add_to_page(edge, inherited, shift, writer, entry)
}

impl Index<TextId> for FragmentHistory {
    type Output = [u8];
    fn index(&self, index: TextId) -> &Self::Output {
        historical_text(self, index).into()
    }
}

impl<'a> From<&'a FragmentHistory> for HistoryParts<'a> {
    fn from(history: &'a FragmentHistory) -> Self {
        Self {
            history,
            through: Some(TextId::from(u32::MAX)),
        }
    }
}

impl<'a> Iterator for HistoryParts<'a> {
    type Item = HistoryPart<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        let part = segment_for(self.history, self.through.take()?)?;
        self.through = u32::from(part.first).checked_sub(1).map(TextId::from);
        Some(HistoryPart(part))
    }
}

impl<'a> IntoIterator for HistoryPart<'a> {
    type Item = (TextId, TextBytes<'a>);
    type IntoIter = HistoryEntries<'a>;
    fn into_iter(self) -> Self::IntoIter {
        let slots = match &self.0.ordinary {
            OrdinaryIndex::Compact(index) => HistorySlots::Compact(index.iter()),
            OrdinaryIndex::Wide(index) => HistorySlots::Wide(index.iter()),
        };
        HistoryEntries { part: self, slots }
    }
}

impl<'a> Iterator for HistoryEntries<'a> {
    type Item = (TextId, TextBytes<'a>);
    fn next(&mut self) -> Option<Self::Item> {
        let local = match &mut self.slots {
            HistorySlots::Compact(entries) => TextId::from(u32::from(entries.next()?.slot.0)),
            HistorySlots::Wide(entries) => entries.next()?.slot,
        };
        let part = self.part.0;
        let id = TextId::from(u32::from(part.first) + u32::from(local));
        Some((id, TextBytes::from(&part.bytes[(&part.boundaries, local)])))
    }
}
