//! Dictionary reads and frozen-body identity.
use super::interface::LookupServicePort;
use super::types::DictionaryView;
use super::types::{
    BodyMatch, BoundaryCount, CompactEntry, FrozenDictionary, OrdinaryCount, OrdinaryIndex,
    PackedSpellings, PublishedView, SlotBounds, SnapshotId, SpellingBits, SpellingHash,
    SymbolSlots, SymbolSnapshot, TextBytes, TextCount, TextId, TextLookup, VisibleSlots,
};
use crate::history::interface::HistoryServicePort;
use crate::intern::types::{Dictionary, ReadPrefix};
use crate::probe::interface::ProbeServicePort;
use core::hash::BuildHasher as _;
use instrumentation::Instruments;
use std::collections::hash_map::RandomState;

impl Default for SnapshotId {
    fn default() -> Self {
        let state = RandomState::new();
        let low = u128::from(state.hash_one(0_u64));
        let high = u128::from(state.hash_one(1_u64));
        Self(low | (high << 64))
    }
}

/// Read packed suffixes directly, delegating older segments to the branch index.
#[derive(Clone)]
pub(super) struct LookupService<I, H> {
    /// Measurements selected by the caller.
    kit: I,
    /// Access to the immutable history indexes.
    history: H,
}

impl<I: Instruments, H: HistoryServicePort<Instruments = I>> LookupService<I, H> {
    /// Bind the selected instruments and direct inputs.
    pub(super) fn new(kit: I, history: H) -> Self {
        Self { kit, history }
    }
    /// Search the immutable prefix using its own index.
    fn find_frozen(
        &self,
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
            } => self
                .find_frozen(seed, text, hash)
                .or_else(|| {
                    self.history.historical_find(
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
}

impl<'a> From<&'a FrozenDictionary> for DictionaryView<'a> {
    fn from(prefix: &'a FrozenDictionary) -> Self {
        Self {
            prefix,
            own: None,
            next: None,
        }
    }
}
impl<'a> From<&'a Dictionary> for DictionaryView<'a> {
    fn from(words: &'a Dictionary) -> Self {
        Self {
            prefix: <&FrozenDictionary>::from((&words.base, &words.prefix)),
            own: words.own.as_deref(),
            next: Some(words.next),
        }
    }
}
impl<'a> From<&'a mut Dictionary> for DictionaryView<'a> {
    fn from(words: &'a mut Dictionary) -> Self {
        Self::from(&*words)
    }
}

impl From<(&FrozenDictionary, &FrozenDictionary)> for BodyMatch {
    fn from((left, right): (&FrozenDictionary, &FrozenDictionary)) -> Self {
        if left.1 == right.1 {
            Self::Shared
        } else {
            Self::Separate
        }
    }
}

/// Hash a spelling once for lookup and insertion.
impl From<TextBytes<'_>> for SpellingHash {
    fn from(text: TextBytes<'_>) -> Self {
        SpellingHash(rustc_hash::FxBuildHasher.hash_one(<&[u8]>::from(text)))
    }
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
impl<'a> From<(&'a PackedSpellings, CompactEntry)> for TextBytes<'a> {
    #[inline]
    fn from((bytes, entry): (&'a PackedSpellings, CompactEntry)) -> Self {
        let start = usize::from(entry.offset.0);
        let end = start + usize::from(entry.length.0);
        TextBytes::from(bytes.0.split_at(end).0.split_at(start).1)
    }
}
/// Borrow a byte range within one packed segment.
fn spelling(words: &SymbolSlots, slot: TextId) -> TextBytes<'_> {
    TextBytes::from((&words.bytes, &words.boundaries, slot))
}

/// Borrow an addressable spelling from the packed bytes and their slot ranges.
impl<'a> From<(&'a PackedSpellings, &'a SlotBounds, TextId)> for TextBytes<'a> {
    fn from((bytes, boundaries, slot): (&'a PackedSpellings, &'a SlotBounds, TextId)) -> Self {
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
}
/// Store up to three bytes directly or cover four to eight bytes with two overlapping ends.
impl From<TextBytes<'_>> for Option<SpellingBits> {
    #[inline]
    fn from(text: TextBytes<'_>) -> Self {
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
    if let Some(key) = Option::<SpellingBits>::from(text) {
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
impl<'a> From<(&'a FrozenDictionary, &'a ReadPrefix)> for &'a FrozenDictionary {
    fn from((base, prefix): (&'a FrozenDictionary, &'a ReadPrefix)) -> Self {
        match prefix {
            ReadPrefix::Base => base,
            ReadPrefix::Frozen(view) => view,
        }
    }
}
impl<I: Instruments, H: HistoryServicePort<Instruments = I>> ProbeServicePort
    for LookupService<I, H>
{
    /// Probe the read prefix and write suffix using one fingerprint.
    fn probe(
        &self,
        words: DictionaryView<'_>,
        text: TextBytes<'_>,
        hash: SpellingHash,
    ) -> TextLookup {
        let Some(own) = words.own else {
            return self
                .find_frozen(words.prefix, text, hash)
                .map_or(TextLookup::Missing, TextLookup::Found);
        };
        if u32::from(own.first) == 0 {
            return find_slot(own, text, hash).map_or(TextLookup::Missing, TextLookup::Found);
        }
        let base = || self.find_frozen(words.prefix, text, hash);
        let suffix = || {
            find_slot(own, text, hash)
                .map(|slot| TextId::from(u32::from(own.first) + u32::from(slot)))
        };
        let ordinary = OrdinaryCount::from(&own.ordinary).0;
        let found = if u64::try_from(ordinary).unwrap_or(u64::MAX) > u64::from(u32::from(own.first))
        {
            suffix().or_else(base)
        } else {
            base().or_else(suffix)
        };
        found.map_or(TextLookup::Missing, TextLookup::Found)
    }
}
/// Count the spellings that publishing the tail would add to its membership index.
impl From<&OrdinaryIndex> for OrdinaryCount {
    fn from(index: &OrdinaryIndex) -> Self {
        match index {
            OrdinaryIndex::Compact(index) => OrdinaryCount(index.len()),
            OrdinaryIndex::Wide(index) => OrdinaryCount(index.len()),
        }
    }
}

/// Number of entries in the active boundary representation.
impl From<&SlotBounds> for BoundaryCount {
    fn from(bounds: &SlotBounds) -> Self {
        BoundaryCount(match bounds {
            SlotBounds::Small(small) => small.len(),
            SlotBounds::Full(full) => full.len(),
        })
    }
}

/// Count the visible prefix and all slots in the newly published segment.
impl From<&SymbolSlots> for TextCount {
    fn from(slots: &SymbolSlots) -> Self {
        let length = BoundaryCount::from(&slots.boundaries).0.saturating_sub(1);
        TextCount::from(
            u64::from(u32::from(slots.first)) + u64::try_from(length).unwrap_or(u64::MAX),
        )
    }
}

impl<I: Instruments, H: HistoryServicePort<Instruments = I>> LookupServicePort
    for LookupService<I, H>
{
    fn count<'a>(&self, words: impl Into<DictionaryView<'a>>) -> TextCount {
        TextCount::from(words.into())
    }

    fn find<'a>(&self, words: impl Into<DictionaryView<'a>>, text: TextBytes<'_>) -> TextLookup {
        let view = words.into();
        let probe = || self.probe(view, text, SpellingHash::from(text));
        // Frozen snapshots have no worker. Reading their membership while serializing
        // a plan must leave the live worker's lookup count unchanged.
        if view.next.is_some() {
            self.kit
                .measure(crate::intern::types::DictionaryPoint::Find.into(), probe)
        } else {
            probe()
        }
    }
    fn text<'a>(&self, words: impl Into<DictionaryView<'a>>, id: TextId) -> TextBytes<'a> {
        TextBytes::from((words.into(), id))
    }
}

/// Resolve a slot against the borrowed suffix or the retained immutable segments.
impl<'a> From<(DictionaryView<'a>, TextId)> for TextBytes<'a> {
    fn from((view, id): (DictionaryView<'a>, TextId)) -> Self {
        if let Some(own) = view.own
            && let Some(local) = u32::from(id).checked_sub(u32::from(own.first))
        {
            return spelling(own, TextId::from(local));
        }
        match view.prefix.0.as_ref() {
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
                } else if u64::from(u32::from(id)) < u64::from(TextCount::from(seed)) {
                    TextBytes::from(&seed[id])
                } else {
                    TextBytes::from(&history[id])
                }
            }
        }
    }
}

impl From<DictionaryView<'_>> for TextCount {
    fn from(view: DictionaryView<'_>) -> Self {
        if let Some(next) = view.next {
            return next;
        }
        match view.prefix.0.as_ref() {
            SymbolSnapshot::Empty => TextCount::from(0),
            SymbolSnapshot::Packed(slots) => TextCount::from(slots.as_ref()),
            SymbolSnapshot::Persistent { count, .. } | SymbolSnapshot::Paired { count, .. } => {
                *count
            }
        }
    }
}

impl From<&Dictionary> for TextCount {
    fn from(words: &Dictionary) -> Self {
        words.next
    }
}
impl From<&FrozenDictionary> for TextCount {
    fn from(words: &FrozenDictionary) -> Self {
        Self::from(DictionaryView::from(words))
    }
}
impl AsRef<FrozenDictionary> for Dictionary {
    fn as_ref(&self) -> &FrozenDictionary {
        &self.base
    }
}
impl std::ops::Index<TextId> for Dictionary {
    type Output = [u8];
    fn index(&self, index: TextId) -> &Self::Output {
        TextBytes::from((DictionaryView::from(self), index)).into()
    }
}
impl std::ops::Index<TextId> for FrozenDictionary {
    type Output = [u8];
    fn index(&self, index: TextId) -> &Self::Output {
        TextBytes::from((DictionaryView::from(self), index)).into()
    }
}
