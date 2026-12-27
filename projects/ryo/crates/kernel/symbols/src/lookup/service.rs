//! Dictionary reads and frozen-body identity.
mod slot;

use self::slot::{find_slot, spelling};
use super::interface::LookupServicePort;
use super::types::{
    BodyMatch, BorrowedSuffix, BoundaryCount, CompactEntry, DictionaryView, FrozenDictionary,
    InlineSpelling, OrdinaryCount, OrdinaryIndex, PackedSpellings, SlotBounds, SnapshotId,
    SpellingBits, SpellingHash, SymbolSlots, SymbolSnapshot, TextBytes, TextCount, TextId,
    TextLookup, ViewCount, VisibleSlots,
};
use crate::history::interface::HistoryServicePort;
use crate::history::types::HistoryPart;
use crate::intern::types::{Dictionary, DictionaryPoint, OwnedSuffix, ReadPrefix};
use crate::lookup::types::FragmentHistory;
use crate::probe::interface::ProbeServicePort;
use core::hash::BuildHasher as _;
use instrumentation::{Instruments, PointName};
use rustc_hash::FxBuildHasher;
use std::collections::hash_map::RandomState;
use std::ops::Index;

impl SnapshotId {
    /// Allocate a fresh per-snapshot backing identity.
    pub(crate) fn fresh() -> Self {
        let state = RandomState::new();
        let low = u128::from(state.hash_one(0_u64));
        let high = u128::from(state.hash_one(1_u64));
        Self(low | (high << 64))
    }
}

/// First persistent layer cached on the stack to avoid heap allocation at depth one.
enum FirstLayer<'a> {
    /// No persistent layer encountered yet.
    None,
    /// Outermost persistent layer.
    One(&'a FragmentHistory, &'a SymbolSlots),
}

/// Read packed suffixes directly, delegating older segments to the branch index.
#[derive(Clone)]
pub(super) struct LookupService<I, H> {
    /// Measurements selected by the caller.
    instruments: I,
    /// Access to the immutable history indexes.
    history: H,
}

impl<I: Instruments, H: HistoryServicePort> LookupService<I, H> {
    /// Bind the selected instruments and direct inputs.
    pub(super) fn new(instruments: I, history: H) -> Self {
        Self {
            instruments,
            history,
        }
    }
    /// Search one persistent layer's history and tail segments.
    fn find_layer(
        &self,
        history: &FragmentHistory,
        tail: &SymbolSlots,
        text: TextBytes<'_>,
        hash: SpellingHash,
    ) -> TextLookup {
        let in_history = self.history.historical_find(
            history,
            text,
            hash,
            VisibleSlots(u64::from(u32::from(tail.first))),
        );
        if matches!(in_history, TextLookup::Found(_)) {
            return in_history;
        }
        match find_slot(tail, text, hash) {
            TextLookup::Found(id) => {
                TextLookup::Found(TextId::from(u32::from(tail.first) + u32::from(id)))
            }
            TextLookup::Missing => TextLookup::Missing,
        }
    }
    /// Search the immutable prefix using its own index.
    fn find_frozen(
        &self,
        words: &FrozenDictionary,
        text: TextBytes<'_>,
        hash: SpellingHash,
    ) -> TextLookup {
        let mut first_layer = FirstLayer::None;
        let mut extra_layers: Vec<(&FragmentHistory, &SymbolSlots)> = Vec::new();
        let mut current = words;
        let seed_snapshot = loop {
            match current.0.as_ref() {
                SymbolSnapshot::Persistent {
                    seed,
                    history,
                    tail,
                    ..
                } => {
                    match first_layer {
                        FirstLayer::None => {
                            first_layer = FirstLayer::One(history, tail.as_ref());
                        }
                        FirstLayer::One(_, _) => {
                            if extra_layers.is_empty() {
                                extra_layers.reserve(4);
                            }
                            extra_layers.push((history, tail.as_ref()));
                        }
                    }
                    current = seed;
                }
                leaf @ (SymbolSnapshot::Empty
                | SymbolSnapshot::Packed(_)
                | SymbolSnapshot::Paired { .. }) => break leaf,
            }
        };
        let seed_found = match seed_snapshot {
            SymbolSnapshot::Packed(slots) => find_slot(slots, text, hash),
            SymbolSnapshot::Paired { first, second, .. } => {
                let in_first = find_slot(first, text, hash);
                if matches!(in_first, TextLookup::Found(_)) {
                    in_first
                } else {
                    match find_slot(second, text, hash) {
                        TextLookup::Found(id) => {
                            TextLookup::Found(TextId::from(u32::from(second.first) + u32::from(id)))
                        }
                        TextLookup::Missing => TextLookup::Missing,
                    }
                }
            }
            SymbolSnapshot::Empty | SymbolSnapshot::Persistent { .. } => TextLookup::Missing,
        };
        if matches!(seed_found, TextLookup::Found(_)) {
            return seed_found;
        }
        for (history, tail) in extra_layers.into_iter().rev() {
            let found = self.find_layer(history, tail, text, hash);
            if matches!(found, TextLookup::Found(_)) {
                return found;
            }
        }
        match first_layer {
            FirstLayer::None => TextLookup::Missing,
            FirstLayer::One(history, tail) => self.find_layer(history, tail, text, hash),
        }
    }
}

impl<'a> From<&'a FrozenDictionary> for DictionaryView<'a> {
    fn from(prefix: &'a FrozenDictionary) -> Self {
        Self {
            prefix,
            own: BorrowedSuffix::None,
            next: ViewCount::FromPrefix,
        }
    }
}
impl<'a> From<&'a Dictionary> for DictionaryView<'a> {
    fn from(words: &'a Dictionary) -> Self {
        Self {
            prefix: match &words.prefix {
                ReadPrefix::Base => &words.base,
                ReadPrefix::Frozen(view) => view,
            },
            own: match &words.own {
                OwnedSuffix::Empty => BorrowedSuffix::None,
                OwnedSuffix::Allocated(slots) => BorrowedSuffix::Live(slots.as_ref()),
            },
            next: ViewCount::Live(words.next),
        }
    }
}
impl<'a> From<&'a mut Dictionary> for DictionaryView<'a> {
    fn from(words: &'a mut Dictionary) -> Self {
        (&*words).into()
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
        let bytes: &[u8] = text.into();
        SpellingHash(FxBuildHasher.hash_one(bytes))
    }
}

/// Read the original bytes directly when rehashing compact membership.
impl Index<CompactEntry> for PackedSpellings {
    type Output = [u8];
    #[inline]
    fn index(&self, index: CompactEntry) -> &Self::Output {
        let start = usize::from(index.offset.0);
        let end = start + usize::from(index.length.0);
        self.0.split_at(end).0.split_at(start).1
    }
}
/// Borrow an addressable spelling from the packed bytes and their slot ranges.
impl Index<(&SlotBounds, TextId)> for PackedSpellings {
    type Output = [u8];
    fn index(&self, (boundaries, slot): (&SlotBounds, TextId)) -> &Self::Output {
        let index = usize::try_from(u32::from(slot)).unwrap_or(usize::MAX);
        let pair = index..index.saturating_add(2);
        let (start, end) = match boundaries {
            SlotBounds::Small(small) => {
                let Some(&[left, right]) = small.get(pair) else {
                    return &[];
                };
                (usize::from(left.0), usize::from(right.0))
            }
            SlotBounds::Full(full) => {
                let Some([left, right]) = full.get(pair) else {
                    return &[];
                };
                (left.0, right.0)
            }
        };
        let (through_end, _) = self.0.split_at(end);
        through_end.split_at(start).1
    }
}
/// Store up to three bytes directly or cover four to eight bytes with two overlapping ends.
impl From<TextBytes<'_>> for InlineSpelling {
    #[inline]
    fn from(text: TextBytes<'_>) -> Self {
        let raw: &[u8] = text.into();
        let bits = match raw {
            [] => 0,
            [first] => u64::from(*first),
            [first, second] => u64::from(u16::from_le_bytes([*first, *second])),
            [first, second, third] => u64::from(u32::from_le_bytes([*first, *second, *third, 0])),
            bytes if bytes.len() <= 8 => {
                let (Some(first_chunk), Some(last_chunk)) =
                    (bytes.first_chunk::<4>(), bytes.last_chunk::<4>())
                else {
                    return Self::Overflow;
                };
                let first = u32::from_le_bytes(*first_chunk);
                let last = u32::from_le_bytes(*last_chunk);
                (u64::from(first) << u32::BITS) | u64::from(last)
            }
            _ => return Self::Overflow,
        };
        Self::Inline(SpellingBits(bits))
    }
}
impl<I: Instruments, H: HistoryServicePort> ProbeServicePort for LookupService<I, H> {
    fn publish_history(&self, part: HistoryPart<'_>) -> FragmentHistory {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LookupService.publish_history)
            )),
            || self.history.publish_history(part),
        )
    }

    /// Probe the read prefix and write suffix using one fingerprint.
    fn probe(
        &self,
        words: DictionaryView<'_>,
        text: TextBytes<'_>,
        hash: SpellingHash,
    ) -> TextLookup {
        let BorrowedSuffix::Live(own) = words.own else {
            return self.find_frozen(words.prefix, text, hash);
        };
        if u32::from(own.first) == 0 {
            return find_slot(own, text, hash);
        }
        let base = || self.find_frozen(words.prefix, text, hash);
        let suffix = || match find_slot(own, text, hash) {
            TextLookup::Found(slot) => {
                TextLookup::Found(TextId::from(u32::from(own.first) + u32::from(slot)))
            }
            TextLookup::Missing => TextLookup::Missing,
        };
        let ordinary = OrdinaryCount::from(&own.ordinary).0;
        if u64::try_from(ordinary).unwrap_or(u64::MAX) > u64::from(u32::from(own.first)) {
            let found = suffix();
            if matches!(found, TextLookup::Found(_)) {
                found
            } else {
                base()
            }
        } else {
            let found = base();
            if matches!(found, TextLookup::Found(_)) {
                found
            } else {
                suffix()
            }
        }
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
fn visible_slots(slots: &SymbolSlots) -> VisibleSlots {
    let length = BoundaryCount::from(&slots.boundaries).0.saturating_sub(1);
    VisibleSlots(u64::from(u32::from(slots.first)) + u64::try_from(length).unwrap_or(u64::MAX))
}

impl<I: Instruments, H: HistoryServicePort> LookupServicePort for LookupService<I, H> {
    fn count<'a>(&self, words: impl Into<DictionaryView<'a>>) -> TextCount {
        TextCount::from(words.into())
    }

    fn find<'a>(&self, words: impl Into<DictionaryView<'a>>, text: TextBytes<'_>) -> TextLookup {
        self.instruments.measure(DictionaryPoint::Find.into(), || {
            self.probe(words.into(), text, SpellingHash::from(text))
        })
    }
    fn text<'a>(&self, words: impl Into<DictionaryView<'a>>, id: TextId) -> TextBytes<'a> {
        TextBytes::from((words.into(), id))
    }
}

/// Resolve a slot against the borrowed suffix or the retained immutable segments.
impl<'a> From<(DictionaryView<'a>, TextId)> for TextBytes<'a> {
    fn from((view, id): (DictionaryView<'a>, TextId)) -> Self {
        if let BorrowedSuffix::Live(own) = view.own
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
        if let ViewCount::Live(next) = view.next {
            return next;
        }
        match view.prefix.0.as_ref() {
            SymbolSnapshot::Empty => TextCount::from(0),
            SymbolSnapshot::Packed(slots) => TextCount::from(visible_slots(slots.as_ref()).0),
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
        let view: DictionaryView<'_> = words.into();
        view.into()
    }
}
impl AsRef<FrozenDictionary> for Dictionary {
    fn as_ref(&self) -> &FrozenDictionary {
        &self.base
    }
}
impl Index<TextId> for Dictionary {
    type Output = [u8];
    fn index(&self, index: TextId) -> &Self::Output {
        TextBytes::from((DictionaryView::from(self), index)).into()
    }
}
impl Index<TextId> for FrozenDictionary {
    type Output = [u8];
    fn index(&self, index: TextId) -> &Self::Output {
        TextBytes::from((DictionaryView::from(self), index)).into()
    }
}
