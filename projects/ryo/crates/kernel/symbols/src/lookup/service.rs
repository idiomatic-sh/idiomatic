//! Dictionary reads and frozen-body identity.
use super::interface::Lookup;
use super::types::{
    BodyMatch, BoundaryCount, BucketLink, CompactEntry, EncodedTextCount, FragmentHistory,
    FrozenDictionary, MembershipEdge, OrdinaryCount, OrdinaryIndex, PackedSpellings, PageNode,
    PublishedView, SlotBounds, SnapshotId, SpellingBits, SpellingHash, SymbolSlots, SymbolSnapshot,
    TextBytes, TextCount, TextId, TextLookup, VisibleSlots, wrap_text_count,
};
use crate::history::{
    service::{branch_digit, page_bucket, segment_for, visible_ids},
    types::HashShift,
};
use crate::intern::types::{Dictionary, ReadPrefix};
use core::hash::BuildHasher as _;
use std::collections::hash_map::RandomState;
use std::sync::atomic::Ordering;

impl Default for SnapshotId {
    fn default() -> Self {
        let state = RandomState::new();
        let low = u128::from(state.hash_one(0_u64));
        let high = u128::from(state.hash_one(1_u64));
        Self(low | (high << 64))
    }
}

/// Read the exclusive word count from its portable encoding.
#[must_use = "use the decoded count as the exclusive upper bound on word IDs"]
pub const fn count_from_le_bytes(bytes: EncodedTextCount) -> TextCount {
    wrap_text_count(u64::from_le_bytes(bytes))
}

/// Compare shared backing identity for a caller's cached translation.
#[must_use = "check for BodyMatch::Shared before reusing a translation tied to the first snapshot"]
pub fn same(left: &FrozenDictionary, right: &FrozenDictionary) -> BodyMatch {
    if left.1 == right.1 {
        BodyMatch::Shared
    } else {
        BodyMatch::Separate
    }
}

/// Hash a spelling once for lookup and insertion.
pub(crate) fn hash(text: TextBytes<'_>) -> SpellingHash {
    SpellingHash(rustc_hash::FxBuildHasher.hash_one(<&[u8]>::from(text)))
}

/// Read a sealed ordinary slot's fingerprint. Slot zero retains its intern-time hash.
pub(crate) fn indexed_hash(words: &SymbolSlots, slot: TextId) -> SpellingHash {
    let stored = || hash(spelling(words, slot));
    if u32::from(slot) != 0 {
        return stored();
    }
    debug_assert_eq!(words.first_hash, stored(), "cached slot zero hash");
    words.first_hash
}

impl core::fmt::Debug for PublishedView {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(&self.0.get().is_some(), f)
    }
}

impl Clone for PublishedView {
    fn clone(&self) -> Self {
        Self::default()
    }
}

/// Read the original bytes directly when rehashing compact membership.
#[inline]
pub(crate) fn compact_bytes(bytes: &PackedSpellings, entry: CompactEntry) -> TextBytes<'_> {
    let start = usize::from(entry.offset.0);
    let end = start + usize::from(entry.length.0);
    TextBytes::from(bytes.0.split_at(end).0.split_at(start).1)
}

/// Borrow a byte range within one packed segment.
pub(crate) fn spelling(words: &SymbolSlots, slot: TextId) -> TextBytes<'_> {
    span_bytes(&words.bytes, &words.boundaries, slot)
}

/// Borrow an addressable spelling from the packed bytes and their slot ranges.
pub(crate) fn span_bytes<'a>(
    bytes: &'a PackedSpellings,
    boundaries: &SlotBounds,
    slot: TextId,
) -> TextBytes<'a> {
    let index = usize::try_from(u32::from(slot)).unwrap_or(usize::MAX);
    let pair = index..index.saturating_add(2);
    let (start, end) = match boundaries {
        SlotBounds::Small(small) => {
            let Some(&[left, right]) = small.get(pair) else {
                return TextBytes::from(&[][..]);
            };
            (usize::from(left.0), usize::from(right.0))
        }
        SlotBounds::Full(full) => {
            let Some([left, right]) = full.get(pair) else {
                return TextBytes::from(&[][..]);
            };
            (left.0, right.0)
        }
    };
    let (through_end, _) = bytes.0.split_at(end);
    let (_, spelling) = through_end.split_at(start);
    TextBytes::from(spelling)
}

/// Store up to three bytes directly or cover four to eight bytes with two overlapping ends.
#[inline]
pub(crate) fn short_key(text: TextBytes<'_>) -> Option<SpellingBits> {
    let bits = match <&[u8]>::from(text) {
        [] => 0,
        [first] => u64::from(*first),
        [first, second] => u64::from(u16::from_le_bytes([*first, *second])),
        [first, second, third] => u64::from(u32::from_le_bytes([*first, *second, *third, 0])),
        bytes if bytes.len() <= 8 => {
            let first = u32::from_le_bytes(*bytes.first_chunk::<4>()?);
            let last = u32::from_le_bytes(*bytes.last_chunk::<4>()?);
            (u64::from(first) << u32::BITS) | u64::from(last)
        }
        _ => return None,
    };
    Some(SpellingBits(bits))
}

/// Probe immutable or writable ordinary membership without chasing an ID for a second span lookup.
#[inline]
fn find_slot(words: &SymbolSlots, text: TextBytes<'_>, hash: SpellingHash) -> Option<TextId> {
    let raw_text = <&[u8]>::from(text);
    let wide = match &words.ordinary {
        OrdinaryIndex::Compact(index) => {
            return index
                .find(hash.0, |entry| {
                    let len = usize::from(entry.length.0);
                    let start = usize::from(entry.offset.0);
                    len == raw_text.len() && words.bytes.0.get(start..start + len) == Some(raw_text)
                })
                .map(|entry| TextId::from(u32::from(entry.slot.0)));
        }
        OrdinaryIndex::Wide(index) => index,
    };
    let size = u32::try_from(raw_text.len()).unwrap_or(u32::MAX);
    if let Some(key) = short_key(text) {
        return wide
            .find(hash.0, |entry| {
                entry.length.0 == size && entry.key_or_offset == key
            })
            .map(|entry| entry.slot);
    }
    if size <= 16 {
        let head = raw_text.first_chunk::<8>()?;
        let tail = raw_text.last_chunk::<8>()?;
        return wide
            .find(hash.0, |entry| {
                if entry.length.0 != size {
                    return false;
                }
                let start = usize::try_from(entry.key_or_offset.0).unwrap_or(usize::MAX);
                words
                    .bytes
                    .0
                    .get(start..start.saturating_add(raw_text.len()))
                    .is_some_and(|bytes| {
                        bytes.first_chunk::<8>() == Some(head)
                            && bytes.last_chunk::<8>() == Some(tail)
                    })
            })
            .map(|entry| entry.slot);
    }
    if size <= 32 {
        let head = raw_text.first_chunk::<16>()?;
        let tail = raw_text.last_chunk::<16>()?;
        return wide
            .find(hash.0, |entry| {
                if entry.length.0 != size {
                    return false;
                }
                let start = usize::try_from(entry.key_or_offset.0).unwrap_or(usize::MAX);
                words
                    .bytes
                    .0
                    .get(start..start.saturating_add(raw_text.len()))
                    .is_some_and(|bytes| {
                        bytes.first_chunk::<16>() == Some(head)
                            && bytes.last_chunk::<16>() == Some(tail)
                    })
            })
            .map(|entry| entry.slot);
    }
    wide.find(hash.0, |entry| {
        if entry.length.0 != size {
            return false;
        }
        if size == u32::MAX {
            return spelling(words, entry.slot) == text;
        }
        let start = usize::try_from(entry.key_or_offset.0).unwrap_or(usize::MAX);
        words
            .bytes
            .0
            .get(start..start.saturating_add(raw_text.len()))
            == Some(raw_text)
    })
    .map(|entry| entry.slot)
}

/// Resolve the worker's current read prefix without duplicating an unchanged base handle.
pub(crate) const fn read_prefix<'a>(
    base: &'a FrozenDictionary,
    prefix: &'a ReadPrefix,
) -> &'a FrozenDictionary {
    match prefix {
        ReadPrefix::Base => base,
        ReadPrefix::Frozen(view) => view,
    }
}

/// Search the immutable prefix using its own index.
fn find_frozen(
    words: &FrozenDictionary,
    text: TextBytes<'_>,
    hash: SpellingHash,
) -> Option<TextId> {
    match words.0.as_ref() {
        SymbolSnapshot::Empty => None,
        SymbolSnapshot::Packed(slots) => find_slot(slots, text, hash),
        SymbolSnapshot::Paired { first, second, .. } => {
            find_slot(first, text, hash).or_else(|| {
                find_slot(second, text, hash)
                    .map(|id| TextId::from(u32::from(second.first) + u32::from(id)))
            })
        }
        SymbolSnapshot::Persistent {
            seed,
            history,
            tail,
            ..
        } => find_frozen(seed, text, hash)
            .or_else(|| {
                historical_find(
                    history,
                    text,
                    hash,
                    VisibleSlots(u64::from(u32::from(tail.first))),
                )
            })
            .or_else(|| {
                find_slot(tail, text, hash)
                    .map(|id| TextId::from(u32::from(tail.first) + u32::from(id)))
            }),
    }
}

/// Probe the read prefix and write suffix using one fingerprint.
pub(crate) fn find_in_layer<I>(
    words: &Dictionary<I>,
    text: TextBytes<'_>,
    hash: SpellingHash,
) -> TextLookup {
    let Some(own) = words.own.as_deref() else {
        return find_frozen(read_prefix(&words.base, &words.prefix), text, hash)
            .map_or(TextLookup::Missing, TextLookup::Found);
    };
    if u32::from(own.first) == 0 {
        return find_slot(own, text, hash).map_or(TextLookup::Missing, TextLookup::Found);
    }
    let base = || find_frozen(read_prefix(&words.base, &words.prefix), text, hash);
    let suffix = || {
        find_slot(own, text, hash).map(|slot| TextId::from(u32::from(own.first) + u32::from(slot)))
    };
    let ordinary = ordinary_count(&own.ordinary).0;
    let found = if u64::try_from(ordinary).unwrap_or(u64::MAX) > u64::from(u32::from(own.first)) {
        suffix().or_else(base)
    } else {
        base().or_else(suffix)
    };
    found.map_or(TextLookup::Missing, TextLookup::Found)
}

/// Count the spellings that publishing the tail would add to its membership index.
pub(crate) fn ordinary_count(index: &OrdinaryIndex) -> OrdinaryCount {
    match index {
        OrdinaryIndex::Compact(index) => OrdinaryCount(index.len()),
        OrdinaryIndex::Wide(index) => OrdinaryCount(index.len()),
    }
}

/// Number of entries in the active boundary representation.
pub(crate) fn boundary_count(bounds: &SlotBounds) -> BoundaryCount {
    BoundaryCount(match bounds {
        SlotBounds::Small(small) => small.len(),
        SlotBounds::Full(full) => full.len(),
    })
}

/// Count the visible prefix and all slots in the newly published segment.
pub(crate) fn segment_end(slots: &SymbolSlots) -> TextCount {
    let length = boundary_count(&slots.boundaries).0.saturating_sub(1);
    TextCount::from(u64::from(u32::from(slots.first)) + u64::try_from(length).unwrap_or(u64::MAX))
}

impl Lookup for FrozenDictionary {
    fn count(&self) -> TextCount {
        match self.0.as_ref() {
            SymbolSnapshot::Empty => TextCount::from(0),
            SymbolSnapshot::Packed(slots) => segment_end(slots),
            SymbolSnapshot::Persistent { count, .. } | SymbolSnapshot::Paired { count, .. } => {
                *count
            }
        }
    }

    fn find(&self, text: TextBytes<'_>) -> TextLookup {
        find_frozen(self, text, hash(text)).map_or(TextLookup::Missing, TextLookup::Found)
    }

    fn text(&self, id: TextId) -> TextBytes<'_> {
        match self.0.as_ref() {
            SymbolSnapshot::Empty => TextBytes::from(&[][..]),
            SymbolSnapshot::Packed(slots) => spelling(slots, id),
            SymbolSnapshot::Paired { first, second, .. } => {
                if u32::from(id) < u32::from(second.first) {
                    spelling(first, id)
                } else {
                    spelling(
                        second,
                        TextId::from(u32::from(id) - u32::from(second.first)),
                    )
                }
            }
            SymbolSnapshot::Persistent {
                seed,
                history,
                tail,
                ..
            } => {
                if u32::from(id) >= u32::from(tail.first) {
                    spelling(tail, TextId::from(u32::from(id) - u32::from(tail.first)))
                } else if u64::from(u32::from(id)) < u64::from(seed.count()) {
                    seed.text(id)
                } else {
                    historical_text(history, id)
                }
            }
        }
    }
}

impl<I: instrumentation::Instruments> Lookup for Dictionary<I> {
    fn count(&self) -> TextCount {
        self.next
    }
    fn find(&self, text: TextBytes<'_>) -> TextLookup {
        let search = || find_in_layer(self, text, hash(text));
        match &self.instruments {
            Some(kit) => kit.measure(crate::intern::types::DictionaryPoint::Find.into(), search),
            None => search(),
        }
    }
    #[inline]
    fn text(&self, id: TextId) -> TextBytes<'_> {
        if let Some(own) = self.own.as_deref()
            && let Some(local) = u32::from(id).checked_sub(u32::from(own.first))
        {
            return spelling(own, TextId::from(local));
        }
        read_prefix(&self.base, &self.prefix).text(id)
    }
}
/// Read the requested slot from its historical segment.
fn historical_text(hist: &FragmentHistory, id: TextId) -> TextBytes<'_> {
    segment_for(hist, id).map_or(TextBytes::from(&[][..]), |part| {
        spelling(part, TextId::from(u32::from(id) - u32::from(part.first)))
    })
}

/// Probe a protected seed before the fork’s private membership.
pub(crate) fn historical_find(
    hist: &FragmentHistory,
    text: TextBytes<'_>,
    hash: SpellingHash,
    limit: VisibleSlots,
) -> Option<TextId> {
    hist.common
        .as_ref()
        .and_then(|edge| find_page(hist, edge, text, hash, limit))
        .or_else(|| find_page(hist, &hist.members, text, hash, limit))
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
