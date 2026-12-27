//! Writable suffix mutation, widening, and snapshot construction helpers for `InternService`.

use super::super::types::{Dictionary, OwnedSuffix, ReadPrefix};
use crate::lookup::types::{
    BoundaryCount, CompactEntry, CompactLength, CompactOffset, CompactSlot, FragmentHistory,
    FrozenDictionary, InlineSpelling, OrdinaryCount, OrdinaryEntry, OrdinaryIndex, PackedSpellings,
    SlotBounds, SnapshotId, SpellingBits, SpellingHash, SpellingOffset, SymbolSlots,
    SymbolSnapshot, TailPublication, TextBytes, TextCount, TextId, VisibleSlots, WideLength,
};
use hashbrown::HashTable;
use std::sync::{Arc, OnceLock};

/// Mutable writer over a single [`SymbolSlots`] segment.
pub(super) struct SlotWriter<'a>(pub &'a mut SymbolSlots);

impl SlotWriter<'_> {
    /// Append one spelling without changing its ordinary membership.
    #[inline]
    pub(super) fn append(&mut self, text: TextBytes<'_>) {
        self.0.bytes.0.extend_from_slice(<&[u8]>::from(text));
        let end = self.0.bytes.0.len();
        match &mut self.0.boundaries {
            SlotBounds::Small(small) => match u16::try_from(end) {
                Ok(offset) => small.push(CompactOffset(offset)),
                Err(_) => self.0.boundaries = wide_boundaries(small, SpellingOffset(end)),
            },
            SlotBounds::Full(full) => full.push(SpellingOffset(end)),
        }
    }

    /// Install one miss in the writable segment using the fingerprint already computed for lookup.
    pub(super) fn insert_ordinary(
        &mut self,
        id: TextId,
        text: TextBytes<'_>,
        fingerprint: SpellingHash,
    ) {
        let local = u32::from(id) - u32::from(self.0.first);
        if local == 0 {
            self.0.first_hash = fingerprint;
        }
        let offset = self.0.bytes.0.len();
        self.append(text);
        let slot = TextId::from(local);
        let SymbolSlots {
            bytes,
            boundaries,
            ordinary,
            ..
        } = self.0;
        if let OrdinaryIndex::Compact(compact) = ordinary {
            let growing_past_slots = compact.len() == compact.capacity()
                && compact.capacity() * 2 > usize::from(u8::MAX) + 1;
            if !growing_past_slots
                && let (Ok(small), Ok(length), Ok(offset)) = (
                    u8::try_from(u32::from(slot)),
                    u8::try_from(<&[u8]>::from(text).len()),
                    u16::try_from(offset),
                )
            {
                let inserted = compact.insert_unique(
                    fingerprint.0,
                    CompactEntry {
                        slot: CompactSlot(small),
                        length: CompactLength(length),
                        offset: CompactOffset(offset),
                    },
                    |other| SpellingHash::from(TextBytes::from(&bytes[*other])).0,
                );
                debug_assert_eq!(inserted.get().slot.0, small, "compact entry stores slot");
                return;
            }
            *ordinary = OrdinaryIndex::Wide(widen(compact, bytes, boundaries));
        }
        if let OrdinaryIndex::Wide(wide) = ordinary {
            let inserted = wide.insert_unique(
                fingerprint.0,
                wide_entry(slot, SpellingOffset(offset), text),
                |old| SpellingHash::from(TextBytes::from(&bytes[(&*boundaries, old.slot)])).0,
            );
            debug_assert_eq!(inserted.get().slot, slot, "wide entry stores slot");
        }
    }
}

/// Mutable writer over a live [`Dictionary`] managing copy-on-write suffix transitions.
pub(super) struct DictionaryWriter<'a>(pub &'a mut Dictionary);

impl DictionaryWriter<'_> {
    /// Append directly when the writer has exclusive access. A shared segment retains the
    /// published prefix and gets a fresh writable segment before receiving the next ID.
    #[inline]
    pub(super) fn with_writable_slot(
        &mut self,
        id: TextId,
        operation: impl FnOnce(&mut SymbolSlots),
    ) {
        self.0.next = TextCount::from(u64::from(u32::from(id)) + 1);
        let has_exclusive = match &mut self.0.own {
            OwnedSuffix::Allocated(arc) => Arc::get_mut(arc).is_some(),
            OwnedSuffix::Empty => false,
        };
        if !has_exclusive {
            self.begin_suffix();
        }
        match &mut self.0.own {
            OwnedSuffix::Allocated(arc) => operation(Arc::make_mut(arc)),
            OwnedSuffix::Empty => {
                let mut slots = empty_slots(id);
                operation(&mut slots);
                self.0.own = OwnedSuffix::Allocated(Arc::new(slots));
            }
        }
    }

    /// The first ID belongs to the writable suffix that assigns all following local slots.
    #[inline(never)]
    fn begin_suffix(&mut self) {
        if let Some(view) = self.0.published.0.take() {
            self.0.prefix = ReadPrefix::Frozen(view);
            self.0.own = OwnedSuffix::Empty;
        }
    }
}

/// Move each address once when cumulative spelling bytes first exceed the compact width.
#[cold]
fn wide_boundaries(small: &[CompactOffset], end: SpellingOffset) -> SlotBounds {
    let mut full = Vec::with_capacity(small.len() + 1);
    full.extend(
        small
            .iter()
            .map(|offset| SpellingOffset(usize::from(offset.0))),
    );
    full.push(end);
    SlotBounds::Full(full)
}

impl SlotBounds {
    /// Create initial compact boundary storage starting at byte offset zero.
    pub(crate) fn empty() -> Self {
        let mut bounds = Vec::with_capacity(2);
        bounds.push(CompactOffset(0));
        Self::Small(bounds)
    }
}

/// Preserve the complete short spelling or store a direct address for the long spelling.
pub(super) fn wide_entry(
    slot: TextId,
    offset: SpellingOffset,
    text: TextBytes<'_>,
) -> OrdinaryEntry {
    OrdinaryEntry {
        slot,
        length: WideLength(u32::try_from(<&[u8]>::from(text).len()).unwrap_or(u32::MAX)),
        key_or_offset: match InlineSpelling::from(text) {
            InlineSpelling::Inline(bits) => bits,
            InlineSpelling::Overflow => SpellingBits(u64::try_from(offset.0).unwrap_or(u64::MAX)),
        },
    }
}

/// Widen once at an unrepresentable entry or before spending a resize on unreachable compact slots.
#[cold]
fn widen(
    compact: &HashTable<CompactEntry>,
    bytes: &PackedSpellings,
    boundaries: &SlotBounds,
) -> HashTable<OrdinaryEntry> {
    let mut wider = HashTable::with_capacity(compact.len() + 1);
    for previous in compact {
        let word = TextBytes::from(&bytes[*previous]);
        let location = SpellingOffset(usize::from(previous.offset.0));
        let slot = TextId::from(u32::from(previous.slot.0));
        let inserted = wider.insert_unique(
            SpellingHash::from(word).0,
            wide_entry(slot, location, word),
            |stored| SpellingHash::from(TextBytes::from(&bytes[(boundaries, stored.slot)])).0,
        );
        debug_assert_eq!(inserted.get().slot, slot, "widened entry preserves slot");
    }
    wider
}

/// Initial empty writable storage for a suffix starting at a global ID.
fn empty_slots(first: TextId) -> SymbolSlots {
    SymbolSlots {
        first,
        bytes: PackedSpellings::empty(),
        boundaries: SlotBounds::empty(),
        ordinary: OrdinaryIndex::Compact(HashTable::new()),
        first_hash: SpellingHash::ZERO,
    }
}

/// Count the visible prefix and all slots in a published segment.
pub(super) fn visible_slots(slots: &SymbolSlots) -> VisibleSlots {
    let length = BoundaryCount::from(&slots.boundaries).0.saturating_sub(1);
    VisibleSlots(u64::from(u32::from(slots.first)) + u64::try_from(length).unwrap_or(u64::MAX))
}

/// Attach a packed tail to an immutable directory without copying spelling bytes.
pub(super) fn persistent(
    seed: FrozenDictionary,
    history: FragmentHistory,
    tail: Arc<SymbolSlots>,
) -> FrozenDictionary {
    let count = TextCount::from(visible_slots(tail.as_ref()).0);
    FrozenDictionary(
        Arc::new(SymbolSnapshot::Persistent {
            publication: if OrdinaryCount::from(&tail.ordinary).0 > 1 {
                TailPublication::Shared(OnceLock::new())
            } else {
                TailPublication::Direct(OnceLock::new())
            },
            seed,
            history,
            tail,
            count,
        }),
        SnapshotId::fresh(),
    )
}
