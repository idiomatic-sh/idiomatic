//! Allocate and preserve text IDs across file layers and worker snapshots.
mod storage;

use self::storage::{DictionaryWriter, SlotWriter, persistent, visible_slots, wide_entry};
use super::interface::InternServicePort;
use super::types::{
    Dictionary, DictionaryBytes, DictionaryPoint, DictionaryRestoreFault, DictionarySnapshot,
    InternBatch, OwnedSuffix, PublishedView, ReadPrefix, SlotEndOffset, SlotOperation,
};
use crate::history::types::{HistoryPart, WriterLine};
use crate::lookup::interface::LookupServicePort;
use crate::lookup::types::{
    ActiveFamily, BoundaryCount, CompactEntry, CompactLength, CompactOffset, CompactSlot,
    DictionaryView, FragmentHistory, FrozenDictionary, OrdinaryCount, OrdinaryEntry, OrdinaryIndex,
    PackedSpellings, SlotBounds, SnapshotId, SpellingHash, SpellingOffset, SymbolSlots,
    SymbolSnapshot, TailPublication, TextBytes, TextCount, TextId, TextLookup, VisibleSlots,
};
use crate::probe::interface::ProbeServicePort;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use hashbrown::HashTable;
use hashbrown::hash_table::Entry as HashTableEntry;
use instrumentation::{Instruments, PointName};
use std::sync::Arc;

impl Debug for PublishedView {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        Debug::fmt(&self.0.get().is_some(), f)
    }
}

impl From<DictionaryPoint> for PointName {
    fn from(value: DictionaryPoint) -> Self {
        match value {
            DictionaryPoint::Intern => {
                const { instrumentation::point_literal(super::constants::INTERN) }
            }
            DictionaryPoint::Publish => {
                const { instrumentation::point_literal(super::constants::PUBLISH) }
            }
            DictionaryPoint::Find => {
                const { instrumentation::point_literal(super::constants::FIND) }
            }
        }
    }
}

/// Build writable layers with independent publication and lookup state.
#[derive(Clone)]
pub(super) struct InternService<I, L> {
    /// Measurements selected by the caller.
    instruments: I,
    /// Live and frozen membership and spelling reads.
    lookup: L,
}

impl<I: Instruments, L: LookupServicePort + ProbeServicePort> InternService<I, L> {
    /// Bind the selected instruments and direct inputs.
    pub(super) fn new(instruments: I, lookup: L) -> Self {
        Self {
            instruments,
            lookup,
        }
    }

    /// Keep the newest suffix packed. The first share of a populated worker over one packed seed
    /// retains both indexes directly; it never scans either one's entries.
    fn snapshot(&self, prefix: &FrozenDictionary, own: Arc<SymbolSlots>) -> FrozenDictionary {
        if BoundaryCount::from(&own.boundaries).0 <= 1 {
            return prefix.clone();
        }
        let (seed, history) = match prefix.0.as_ref() {
            SymbolSnapshot::Empty => {
                return FrozenDictionary(
                    Arc::new(SymbolSnapshot::Packed(own)),
                    SnapshotId::fresh(),
                );
            }
            SymbolSnapshot::Packed(seed) if OrdinaryCount::from(&own.ordinary).0 > 1 => {
                let count = TextCount::from(visible_slots(own.as_ref()).0);
                return FrozenDictionary(
                    Arc::new(SymbolSnapshot::Paired {
                        first: Arc::clone(seed),
                        second: own,
                        count,
                    }),
                    SnapshotId::fresh(),
                );
            }
            SymbolSnapshot::Packed(_) | SymbolSnapshot::Paired { .. } => {
                (prefix, FragmentHistory::empty())
            }
            SymbolSnapshot::Persistent {
                seed,
                history,
                publication,
                tail,
                ..
            } => {
                let history = match publication {
                    TailPublication::Direct(claim) => {
                        let line = if claim.set(()).is_ok() {
                            WriterLine::Continue
                        } else {
                            WriterLine::Fork
                        };
                        self.lookup.publish_history(HistoryPart {
                            prior: history,
                            tail,
                            line,
                        })
                    }
                    TailPublication::Shared(sealed) => {
                        let mut writer = ActiveFamily::Sealed;
                        let indexed = sealed.get_or_init(|| {
                            let mut indexed = self.lookup.publish_history(HistoryPart {
                                prior: history,
                                tail,
                                line: WriterLine::Continue,
                            });
                            // Only the child that indexed the packed tail can append to its pages.
                            writer = std::mem::replace(&mut indexed.family, ActiveFamily::Sealed);
                            Box::new(indexed)
                        });
                        let mut next = indexed.as_ref().clone();
                        if writer == ActiveFamily::Sealed {
                            // The first child can already be publishing IDs beyond this parent.
                            next.members.ceiling = next
                                .members
                                .ceiling
                                .min(VisibleSlots(u64::from(self.count(prefix))));
                        }
                        next.family = writer;
                        next
                    }
                };
                (seed, history)
            }
        };
        persistent(seed.clone(), history, own)
    }
}

impl<I: Instruments, L: LookupServicePort + ProbeServicePort> LookupServicePort
    for InternService<I, L>
{
    fn count<'a>(&self, words: impl Into<DictionaryView<'a>>) -> TextCount {
        self.lookup.count(words)
    }
    fn find<'a>(&self, words: impl Into<DictionaryView<'a>>, text: TextBytes<'_>) -> TextLookup {
        self.lookup.find(words, text)
    }
    fn text<'a>(&self, words: impl Into<DictionaryView<'a>>, id: TextId) -> TextBytes<'a> {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(InternService.text)
            )),
            || self.lookup.text(words, id),
        )
    }
}

impl<I: Instruments, L: LookupServicePort + ProbeServicePort> InternServicePort
    for InternService<I, L>
{
    type Instruments = I;
    fn layer(&self, base: &FrozenDictionary) -> Dictionary {
        Dictionary {
            base: base.clone(),
            prefix: ReadPrefix::Base,
            next: self.count(base),
            own: OwnedSuffix::Empty,
            published: PublishedView::empty(),
        }
    }
    fn seeded(&self, words: &FrozenDictionary) -> Dictionary {
        Dictionary {
            base: FrozenDictionary::empty(),
            prefix: ReadPrefix::Frozen(words.clone()),
            next: self.count(words),
            own: OwnedSuffix::Empty,
            published: PublishedView::empty(),
        }
    }
    fn base<'a>(&self, words: &'a Dictionary) -> &'a FrozenDictionary {
        &words.base
    }
    /// Forget worker additions. Unshared buffers below soft caps retain their allocation for the next
    /// file; oversized suffixes from large files are released so Peak RSS does not ratchet across files.
    fn clear(&self, words: &mut Dictionary) {
        drop(words.published.0.take());
        words.prefix = ReadPrefix::Base;
        words.next = self.count(&words.base);
        if let OwnedSuffix::Allocated(arc_slots) = &mut words.own
            && let Some(slots) = Arc::get_mut(arc_slots)
        {
            let ordinary_cap = match &slots.ordinary {
                OrdinaryIndex::Compact(index) => index.capacity(),
                OrdinaryIndex::Wide(index) => index.capacity(),
            };
            let boundaries_cap = match &slots.boundaries {
                SlotBounds::Small(small) => small.capacity(),
                SlotBounds::Full(full) => full.capacity(),
            };
            let oversized = slots.bytes.0.capacity() > SOFT_CAP_BYTES
                || ordinary_cap > SOFT_CAP_SLOTS
                || boundaries_cap > SOFT_CAP_SLOTS;
            if oversized {
                words.own = OwnedSuffix::Empty;
            } else if let Ok(first) = u32::try_from(u64::from(words.next)) {
                slots.first = TextId::from(first);
                match &mut slots.ordinary {
                    OrdinaryIndex::Compact(index) => index.clear(),
                    OrdinaryIndex::Wide(index) => index.clear(),
                }
                match &mut slots.boundaries {
                    SlotBounds::Small(small) => small.truncate(1),
                    SlotBounds::Full(full) => full.truncate(1),
                }
                slots.bytes.0.clear();
            } else {
                words.own = OwnedSuffix::Empty;
            }
        } else {
            words.own = OwnedSuffix::Empty;
        }
    }

    /// Retain immutable spelling bytes and reserved slots while allowing subsequent independent mutation.
    fn share(&self, words: &Dictionary) -> FrozenDictionary {
        let prefix = DictionaryView::from(words).prefix;
        match &words.own {
            OwnedSuffix::Allocated(own) if BoundaryCount::from(&own.boundaries).0 > 1 => words
                .published
                .0
                .get_or_init(|| self.snapshot(prefix, Arc::clone(own)))
                .clone(),
            OwnedSuffix::Empty | OwnedSuffix::Allocated(_) => prefix.clone(),
        }
    }

    /// Finalize the file. A live snapshot keeps its byte buffers at the same addresses.
    fn freeze(&self, mut words: Dictionary) -> FrozenDictionary {
        let own = std::mem::replace(&mut words.own, OwnedSuffix::Empty);
        let published = words.published.0.take();
        let prefix = DictionaryView::from(&words).prefix;
        match own {
            OwnedSuffix::Empty => prefix.clone(),
            OwnedSuffix::Allocated(slots) => {
                published.unwrap_or_else(|| self.snapshot(prefix, slots))
            }
        }
    }
    fn intern(&self, words: &mut Dictionary, text: TextBytes<'_>) -> TextId {
        let start = self.instruments.enter(DictionaryPoint::Intern.into());

        let hash = SpellingHash::from(text);
        let id = match self.lookup.probe((&*words).into(), text, hash) {
            TextLookup::Found(id) => id,
            TextLookup::Missing => {
                let id = checked_id(words.next, SlotOperation::Intern);
                DictionaryWriter(words).with_writable_slot(id, |slots| {
                    SlotWriter(slots).insert_ordinary(id, text, hash);
                });
                id
            }
        };
        self.instruments.leave(start, &[]);
        id
    }

    fn reserve(&self, words: &mut Dictionary, text: TextBytes<'_>) -> TextId {
        let id = checked_id(words.next, SlotOperation::Reserve);
        DictionaryWriter(words).with_writable_slot(id, |slots| SlotWriter(slots).append(text));
        id
    }

    fn intern_all<B, E>(
        &self,
        batch: &mut InternBatch<'_>,
        input: impl IntoIterator<Item = Result<B, E>>,
    ) -> Result<(), E>
    where
        B: AsRef<[u8]>,
    {
        for word in input {
            batch
                .ids
                .0
                .push(self.intern(batch.words, word?.as_ref().into()));
        }
        Ok(())
    }
    /// Extract a plain-data snapshot of `words` preserving exact slot IDs, bytes, and reservations.
    fn snapshot_frozen(&self, words: &FrozenDictionary) -> DictionarySnapshot {
        let slot_count = usize::try_from(u64::from(self.count(words))).unwrap_or(0_usize);
        let mut bytes = Vec::new();
        let mut ends = Vec::with_capacity(slot_count);
        let mut reserved = Vec::new();
        for index in 0_usize..slot_count {
            let Ok(raw_id) = u32::try_from(index) else {
                break;
            };
            let id = TextId::from(raw_id);
            let spelling = self.text(words, id);
            let raw_bytes: &[u8] = spelling.into();
            bytes.extend_from_slice(raw_bytes);
            let end = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
            ends.push(SlotEndOffset(end));
            // Checking each slot is part of serialization. Only an explicit lookup
            // enters the public find operation, just as for an intern probe.
            let membership =
                self.lookup
                    .probe(words.into(), spelling, SpellingHash::from(spelling));
            if membership != TextLookup::Found(id) {
                if reserved.is_empty() {
                    reserved.reserve(4);
                }
                reserved.push(id);
            }
        }
        DictionarySnapshot {
            bytes: DictionaryBytes(bytes),
            ends,
            reserved,
        }
    }
    fn restore_frozen(
        &self,
        snapshot: DictionarySnapshot,
    ) -> Result<FrozenDictionary, DictionaryRestoreFault> {
        validate_snapshot(&snapshot)?;
        if snapshot.ends.is_empty() {
            return Ok(FrozenDictionary::empty());
        }
        let ordinary_total = TextCount::from(
            u64::try_from(snapshot.ends.len() - snapshot.reserved.len()).unwrap_or(u64::MAX),
        );
        let fits_compact = snapshot.ends.len() <= usize::from(u8::MAX) + 1
            && u16::try_from(snapshot.bytes.0.len()).is_ok()
            && snapshot
                .ends
                .iter()
                .scan(0_u32, |prev, &end| {
                    let len = end.0 - *prev;
                    *prev = end.0;
                    Some(len)
                })
                .all(|len| u8::try_from(len).is_ok());
        let boundaries = build_bounds(&snapshot.ends, SpellingOffset(snapshot.bytes.0.len()));
        let packed = PackedSpellings(snapshot.bytes.0);
        let indexed = if fits_compact {
            build_compact_index(&packed, &snapshot.ends, &snapshot.reserved, ordinary_total)?
        } else {
            build_wide_index(
                &packed,
                &boundaries,
                &snapshot.ends,
                &snapshot.reserved,
                ordinary_total,
            )?
        };
        let slots = SymbolSlots {
            first: TextId::from(0),
            bytes: packed,
            boundaries,
            ordinary: indexed.ordinary,
            first_hash: indexed.first_hash,
        };
        Ok(FrozenDictionary(
            Arc::new(SymbolSnapshot::Packed(Arc::new(slots))),
            SnapshotId::fresh(),
        ))
    }
}

/// Maximum spelling byte capacity retained in a cleared worker suffix (`128 KiB`).
const SOFT_CAP_BYTES: usize = 128 * 1024;

/// Maximum boundary / hash-table slot capacity retained in a cleared worker suffix.
const SOFT_CAP_SLOTS: usize = 8_192;

/// Check the combined slot number before mutating any buffer.
fn checked_id(next: TextCount, operation: SlotOperation) -> TextId {
    let slot = u64::from(next);
    let candidate = u32::try_from(slot).unwrap_or(u32::MAX);
    // The final ID is valid exactly once. Never publish a saturated ID for a later slot.
    assert!(
        u64::from(candidate) == slot,
        "{}: slot {slot} exceeds the dictionary capacity",
        match operation {
            SlotOperation::Intern => super::constants::WORD_ID,
            SlotOperation::Reserve => super::constants::RESERVED_ID,
        }
    );
    TextId::from(candidate)
}

/// Rebuilt ordinary index plus slot-zero spelling fingerprint.
struct IndexedSlots {
    /// Rebuilt ordinary lookup table.
    ordinary: OrdinaryIndex,
    /// Fingerprint for slot 0 (or default when slot 0 is reserved).
    first_hash: SpellingHash,
}

/// Tracks the previous reserved slot ID while verifying strict ascending order without bare `Option`.
#[derive(Clone, Copy)]
enum PriorReserved {
    /// No reserved slot ID seen yet.
    None,
    /// Previous reserved slot ID.
    Id(TextId),
}

/// Validate boundaries and reserved slot ordering for a [`DictionarySnapshot`].
fn validate_snapshot(snapshot: &DictionarySnapshot) -> Result<(), DictionaryRestoreFault> {
    let Ok(slot_count) = u32::try_from(snapshot.ends.len()) else {
        return Err(DictionaryRestoreFault::SlotCountOverflow);
    };
    let mut prev_end = 0_usize;
    for &end in &snapshot.ends {
        let Ok(end_usize) = usize::try_from(end.0) else {
            return Err(DictionaryRestoreFault::InvalidBoundaries);
        };
        if end_usize < prev_end || end_usize > snapshot.bytes.0.len() {
            return Err(DictionaryRestoreFault::InvalidBoundaries);
        }
        prev_end = end_usize;
    }
    if prev_end != snapshot.bytes.0.len() {
        return Err(DictionaryRestoreFault::InvalidBoundaries);
    }
    let mut prev_reserved = PriorReserved::None;
    for &id in &snapshot.reserved {
        if u32::from(id) >= slot_count {
            return Err(DictionaryRestoreFault::InvalidReservedSlot);
        }
        if let PriorReserved::Id(prev) = prev_reserved
            && id <= prev
        {
            return Err(DictionaryRestoreFault::InvalidReservedSlot);
        }
        prev_reserved = PriorReserved::Id(id);
    }
    Ok(())
}

/// Build compact or full [`SlotBounds`] from validated `ends` and `total_bytes`.
fn build_bounds(ends: &[SlotEndOffset], total_bytes: SpellingOffset) -> SlotBounds {
    if u16::try_from(total_bytes.0).is_ok() {
        let mut small = Vec::with_capacity(ends.len() + 1);
        small.push(CompactOffset(0));
        for &end in ends {
            small.push(CompactOffset(u16::try_from(end.0).unwrap_or(u16::MAX)));
        }
        SlotBounds::Small(small)
    } else {
        let mut full = Vec::with_capacity(ends.len() + 1);
        full.push(SpellingOffset(0));
        for &end in ends {
            full.push(SpellingOffset(usize::try_from(end.0).unwrap_or(usize::MAX)));
        }
        SlotBounds::Full(full)
    }
}

/// Populate compact ordinary index entries for a snapshot whose slots all fit compact limits.
fn build_compact_index(
    packed: &PackedSpellings,
    ends: &[SlotEndOffset],
    reserved: &[TextId],
    ordinary_total: TextCount,
) -> Result<IndexedSlots, DictionaryRestoreFault> {
    let cap = usize::try_from(u64::from(ordinary_total)).unwrap_or(0_usize);
    let mut compact = HashTable::with_capacity(cap);
    let mut first_hash = SpellingHash::ZERO;
    let mut res_pos = 0_usize;
    let mut start = 0_usize;
    for (index, &end_offset) in ends.iter().enumerate() {
        let Ok(end) = usize::try_from(end_offset.0) else {
            return Err(DictionaryRestoreFault::InvalidBoundaries);
        };
        let Ok(raw_id) = u32::try_from(index) else {
            return Err(DictionaryRestoreFault::SlotCountOverflow);
        };
        let id = TextId::from(raw_id);
        if reserved.get(res_pos) == Some(&id) {
            res_pos += 1;
            start = end;
            continue;
        }
        let slice = packed
            .0
            .get(start..end)
            .ok_or(DictionaryRestoreFault::InvalidBoundaries)?;
        let text = TextBytes::from(slice);
        let fingerprint = SpellingHash::from(text);
        if raw_id == 0 {
            first_hash = fingerprint;
        }
        let (Ok(small), Ok(length), Ok(offset)) = (
            u8::try_from(raw_id),
            u8::try_from(slice.len()),
            u16::try_from(start),
        ) else {
            return Err(DictionaryRestoreFault::InvalidBoundaries);
        };
        match compact.entry(
            fingerprint.0,
            |entry| TextBytes::from(&packed[*entry]) == text,
            |other| SpellingHash::from(TextBytes::from(&packed[*other])).0,
        ) {
            HashTableEntry::Occupied(_) => {
                return Err(DictionaryRestoreFault::DuplicateOrdinarySpelling);
            }
            HashTableEntry::Vacant(slot) => {
                let inserted = slot.insert(CompactEntry {
                    slot: CompactSlot(small),
                    length: CompactLength(length),
                    offset: CompactOffset(offset),
                });
                debug_assert_eq!(inserted.get().slot.0, small, "compact restore stores slot");
            }
        }
        start = end;
    }
    Ok(IndexedSlots {
        ordinary: OrdinaryIndex::Compact(compact),
        first_hash,
    })
}

/// Populate wide ordinary index entries for a snapshot.
fn build_wide_index(
    packed: &PackedSpellings,
    boundaries: &SlotBounds,
    ends: &[SlotEndOffset],
    reserved: &[TextId],
    ordinary_total: TextCount,
) -> Result<IndexedSlots, DictionaryRestoreFault> {
    let cap = usize::try_from(u64::from(ordinary_total)).unwrap_or(0_usize);
    let mut wide: HashTable<OrdinaryEntry> = HashTable::with_capacity(cap);
    let mut first_hash = SpellingHash::ZERO;
    let mut res_pos = 0_usize;
    let mut start = 0_usize;
    for (index, &end_offset) in ends.iter().enumerate() {
        let Ok(end) = usize::try_from(end_offset.0) else {
            return Err(DictionaryRestoreFault::InvalidBoundaries);
        };
        let Ok(raw_id) = u32::try_from(index) else {
            return Err(DictionaryRestoreFault::SlotCountOverflow);
        };
        let id = TextId::from(raw_id);
        if reserved.get(res_pos) == Some(&id) {
            res_pos += 1;
            start = end;
            continue;
        }
        let slice = packed
            .0
            .get(start..end)
            .ok_or(DictionaryRestoreFault::InvalidBoundaries)?;
        let text = TextBytes::from(slice);
        let fingerprint = SpellingHash::from(text);
        if raw_id == 0 {
            first_hash = fingerprint;
        }
        match wide.entry(
            fingerprint.0,
            |entry| TextBytes::from(&packed[(boundaries, entry.slot)]) == text,
            |old| SpellingHash::from(TextBytes::from(&packed[(boundaries, old.slot)])).0,
        ) {
            HashTableEntry::Occupied(_) => {
                return Err(DictionaryRestoreFault::DuplicateOrdinarySpelling);
            }
            HashTableEntry::Vacant(slot) => {
                let inserted = slot.insert(wide_entry(id, SpellingOffset(start), text));
                debug_assert_eq!(inserted.get().slot, id, "wide restore stores slot");
            }
        }
        start = end;
    }
    Ok(IndexedSlots {
        ordinary: OrdinaryIndex::Wide(wide),
        first_hash,
    })
}
