//! Allocate and preserve text IDs across file layers and worker snapshots.
use super::interface::Intern;
use super::types::{
    Dictionary, DictionaryBytes, DictionaryPoint, DictionaryRestoreFault, DictionarySnapshot,
    ReadPrefix, SlotEndOffset, SlotOperation,
};
use crate::history::{interface::History as _, types::WriterLine};
use crate::lookup::interface::Lookup as _;
use crate::lookup::service::short_key;
use crate::lookup::service::{
    boundary_count, compact_bytes, find_in_layer, hash, indexed_hash, ordinary_count, read_prefix,
    segment_end, span_bytes,
};
use crate::lookup::types::{
    CompactEntry, CompactLength, CompactOffset, CompactSlot, FragmentHistory, FrozenDictionary,
    OrdinaryEntry, OrdinaryIndex, PackedSpellings, SlotBounds, SnapshotId, SpellingBits,
    SpellingHash, SpellingOffset, SymbolSlots, SymbolSnapshot, TailPublication, TextBytes,
    TextCount, TextId, TextLookup, VisibleSlots, WideLength,
};
use std::sync::{Arc, OnceLock, PoisonError};

impl From<DictionaryPoint> for instrumentation::PointName {
    fn from(value: DictionaryPoint) -> Self {
        use instrumentation::point_literal;
        match value {
            DictionaryPoint::Intern => const { point_literal(super::constants::INTERN) },
            DictionaryPoint::Publish => const { point_literal(super::constants::PUBLISH) },
            DictionaryPoint::Find => const { point_literal(super::constants::FIND) },
        }
    }
}

impl<I> Dictionary<I>
where
    I: instrumentation::Instruments,
{
    /// Retain immutable spelling bytes and reserved slots while allowing subsequent independent mutation.
    #[must_use = "keep the snapshot to read these IDs after the writable dictionary changes"]
    pub fn share(&self) -> FrozenDictionary {
        let prefix = read_prefix(&self.base, &self.prefix);
        match &self.own {
            Some(own) if boundary_count(&own.boundaries).0 > 1 => self.published(prefix, own),
            _ => prefix.clone(),
        }
    }

    /// Return the one existing observable snapshot for this suffix.
    fn published(&self, prefix: &FrozenDictionary, own: &Arc<SymbolSlots>) -> FrozenDictionary {
        let mut first = None;
        let cell = own.view.0.get_or_init(|| {
            let view = self.snapshot(prefix, Arc::clone(own));
            first = Some(view.clone());
            std::sync::Mutex::new(Some(view))
        });
        first.unwrap_or_else(|| {
            cell.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get_or_insert_with(|| self.snapshot(prefix, Arc::clone(own)))
                .clone()
        })
    }

    /// Finalize the file. A live snapshot keeps its byte buffers at the same addresses.
    #[must_use = "freezing consumes the dictionary, so keep the returned snapshot to read its IDs"]
    pub fn freeze(mut self) -> FrozenDictionary {
        let prefix = read_prefix(&self.base, &self.prefix);
        match self.own.take() {
            None => prefix.clone(),
            Some(slots) => take_published(&slots).unwrap_or_else(|| self.snapshot(prefix, slots)),
        }
    }

    /// Keep the newest suffix packed. The first share of a populated worker over one packed seed
    /// retains both indexes directly; it never scans either one's entries.
    fn snapshot(&self, prefix: &FrozenDictionary, own: Arc<SymbolSlots>) -> FrozenDictionary {
        if boundary_count(&own.boundaries).0 <= 1 {
            return prefix.clone();
        }
        let (seed, history) = match prefix.0.as_ref() {
            SymbolSnapshot::Empty => {
                return FrozenDictionary(
                    Arc::new(SymbolSnapshot::Packed(own)),
                    SnapshotId::default(),
                );
            }
            SymbolSnapshot::Packed(seed) if ordinary_count(&own.ordinary).0 > 1 => {
                let count = segment_end(&own);
                return FrozenDictionary(
                    Arc::new(SymbolSnapshot::Paired {
                        first: Arc::clone(seed),
                        second: own,
                        count,
                    }),
                    SnapshotId::default(),
                );
            }
            SymbolSnapshot::Packed(_) | SymbolSnapshot::Paired { .. } => {
                (prefix, FragmentHistory::default())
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
                        self.publish_history(history, tail, line, indexed_hash)
                    }
                    TailPublication::Shared(sealed) => {
                        let mut writer = None;
                        let indexed = sealed.get_or_init(|| {
                            let mut indexed = self.publish_history(
                                history,
                                tail,
                                WriterLine::Continue,
                                indexed_hash,
                            );
                            // Only the child that indexed the packed tail can append to its pages.
                            writer = indexed.family.take();
                            Box::new(indexed)
                        });
                        let mut next = indexed.as_ref().clone();
                        if writer.is_none() {
                            // The first child can already be publishing IDs beyond this parent.
                            next.members.ceiling = next
                                .members
                                .ceiling
                                .min(VisibleSlots(u64::from(prefix.count())));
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

/// Worker dictionary factory sharing the instruments selected at composition.
#[derive(Clone, Debug)]
pub struct DictionaryFactory<I> {
    /// Instruments cloned into every independent writable suffix.
    instruments: I,
}

impl<I: instrumentation::Instruments> DictionaryFactory<I> {
    /// Select the instruments used throughout a file or worker lifetime.
    #[must_use = "use the factory to open file and worker dictionaries"]
    pub const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Create a write suffix with one handle to the readable prefix.
    fn writable(&self, base: FrozenDictionary, prefix: ReadPrefix) -> Dictionary<I> {
        let next = read_prefix(&base, &prefix).count();
        Dictionary {
            instruments: self.instruments.clone(),
            base,
            prefix,
            next,
            own: None,
        }
    }
}

impl<I: instrumentation::Instruments> super::interface::Dictionaries for DictionaryFactory<I> {
    type Instruments = I;

    fn layer(&self, base: &FrozenDictionary) -> Dictionary<I> {
        self.writable(base.clone(), ReadPrefix::Base)
    }

    fn seeded(&self, words: &FrozenDictionary) -> Dictionary<I> {
        self.writable(
            FrozenDictionary::default(),
            ReadPrefix::Frozen(words.clone()),
        )
    }
}

/// Borrow the immutable base of a file layer.
#[must_use = "read the returned base to inspect the IDs this layer keeps when cleared"]
pub const fn base<I>(dictionary: &Dictionary<I>) -> &FrozenDictionary {
    &dictionary.base
}

/// Maximum spelling byte capacity retained in a cleared worker suffix (`128 KiB`).
const SOFT_CAP_BYTES: usize = 128 * 1024;

/// Maximum boundary / hash-table slot capacity retained in a cleared worker suffix.
const SOFT_CAP_SLOTS: usize = 8_192;

/// Forget worker additions. Unshared buffers below soft caps retain their allocation for the next
/// file; oversized suffixes from large files are released so Peak RSS does not ratchet across files.
pub fn clear<I>(dictionary: &mut Dictionary<I>) {
    drop(dictionary.own.as_deref().and_then(take_published));
    dictionary.prefix = ReadPrefix::Base;
    dictionary.next = dictionary.base.count();
    if let Some(slots) = dictionary.own.as_mut().and_then(Arc::get_mut) {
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
            dictionary.own = None;
        } else if let Ok(first) = u32::try_from(u64::from(dictionary.next)) {
            drop(slots.view.0.take());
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
            dictionary.own = None;
        }
    } else {
        dictionary.own = None;
    }
}

/// Retain immutable spelling bytes and reserved slots while allowing subsequent independent mutation.
#[must_use = "keep the snapshot to read these IDs after the writable dictionary changes"]
pub fn share(dictionary: &Dictionary<impl instrumentation::Instruments>) -> FrozenDictionary {
    dictionary.share()
}

/// Move the cached view out before the writer releases its suffix. Immutable readers
/// may continue holding the same spelling buffers after the writer goes away.
fn take_published(own: &SymbolSlots) -> Option<FrozenDictionary> {
    let cell = own.view.0.get()?;
    cell.lock().unwrap_or_else(PoisonError::into_inner).take()
}

impl<I> Drop for Dictionary<I> {
    fn drop(&mut self) {
        drop(self.own.as_deref().and_then(take_published));
    }
}

/// Finalize the file. A live snapshot keeps its byte buffers at the same addresses.
#[must_use = "freezing consumes the dictionary, so keep the returned snapshot to read its IDs"]
pub fn freeze(dictionary: Dictionary<impl instrumentation::Instruments>) -> FrozenDictionary {
    dictionary.freeze()
}

/// Check the combined slot number before mutating any buffer.
pub(super) fn checked_id(next: TextCount, operation: SlotOperation) -> TextId {
    match u32::try_from(u64::from(next)) {
        Ok(id) => TextId::from(id),
        // ignore: idiomatic.arch/no-lint-suppressions - Intern::intern returns TextId infallibly so u32::MAX overflow must abort rather than silently alias TextId(0)
        #[expect(
            clippy::panic,
            reason = "dictionary ID overflow cannot be recovered without aliasing TextId(0)"
        )]
        Err(error) => match operation {
            SlotOperation::Intern => panic!("word ID: {error:?}"),
            SlotOperation::Reserve => panic!("word id: {error:?}"),
        },
    }
}

/// Append one spelling without changing its ordinary membership.
#[inline]
fn append(words: &mut SymbolSlots, text: TextBytes<'_>) {
    words.bytes.0.extend_from_slice(<&[u8]>::from(text));
    let end = words.bytes.0.len();
    match &mut words.boundaries {
        SlotBounds::Small(small) => match u16::try_from(end) {
            Ok(offset) => small.push(CompactOffset(offset)),
            Err(_) => words.boundaries = wide_boundaries(small, SpellingOffset(end)),
        },
        SlotBounds::Full(full) => full.push(SpellingOffset(end)),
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

impl Default for SlotBounds {
    fn default() -> Self {
        let mut bounds = Vec::with_capacity(2);
        bounds.push(CompactOffset(0));
        Self::Small(bounds)
    }
}

/// Preserve the complete short spelling or store a direct address for the long spelling.
fn wide_entry(slot: TextId, offset: SpellingOffset, text: TextBytes<'_>) -> OrdinaryEntry {
    OrdinaryEntry {
        slot,
        length: WideLength(u32::try_from(<&[u8]>::from(text).len()).unwrap_or(u32::MAX)),
        key_or_offset: short_key(text)
            .unwrap_or_else(|| SpellingBits(u64::try_from(offset.0).unwrap_or(u64::MAX))),
    }
}

/// Widen once at an unrepresentable entry or before spending a resize on unreachable compact slots.
#[cold]
fn widen(
    compact: &hashbrown::HashTable<CompactEntry>,
    bytes: &PackedSpellings,
    boundaries: &SlotBounds,
) -> hashbrown::HashTable<OrdinaryEntry> {
    let mut wider = hashbrown::HashTable::with_capacity(compact.len() + 1);
    for previous in compact {
        let word = compact_bytes(bytes, *previous);
        let location = SpellingOffset(usize::from(previous.offset.0));
        let _inserted = wider.insert_unique(
            hash(word).0,
            wide_entry(TextId::from(u32::from(previous.slot.0)), location, word),
            |stored| hash(span_bytes(bytes, boundaries, stored.slot)).0,
        );
    }
    wider
}

impl<I: instrumentation::Instruments> Intern for Dictionary<I> {
    fn intern(&mut self, text: TextBytes<'_>) -> TextId {
        let start = self.instruments.enter(DictionaryPoint::Intern.into());
        let fingerprint = hash(text);
        let id = match find_in_layer(self, text, fingerprint) {
            TextLookup::Found(id) => id,
            TextLookup::Missing => {
                let id = checked_id(self.next, SlotOperation::Intern);
                write_slot(self, id, |slots| {
                    insert_ordinary(slots, id, text, fingerprint);
                });
                id
            }
        };
        self.instruments.leave(start, &[]);
        id
    }

    fn reserve(&mut self, text: TextBytes<'_>) -> TextId {
        let id = checked_id(self.next, SlotOperation::Reserve);
        write_slot(self, id, |slots| append(slots, text));
        id
    }

    fn intern_all<B, E>(
        &mut self,
        words: impl IntoIterator<Item = Result<B, E>>,
        mut emit: impl FnMut(TextId),
    ) -> Result<(), E>
    where
        B: AsRef<[u8]>,
    {
        for word in words {
            emit(self.intern(word?.as_ref().into()));
        }
        Ok(())
    }
}

/// Install one miss in the writable segment using the fingerprint already computed for lookup.
fn insert_ordinary(
    slots: &mut SymbolSlots,
    id: TextId,
    text: TextBytes<'_>,
    fingerprint: SpellingHash,
) {
    let local = u32::from(id) - u32::from(slots.first);
    if local == 0 {
        slots.first_hash = fingerprint;
    }
    let offset = slots.bytes.0.len();
    append(slots, text);
    let slot = TextId::from(local);
    let SymbolSlots {
        bytes,
        boundaries,
        ordinary,
        ..
    } = slots;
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
            let _inserted = compact.insert_unique(
                fingerprint.0,
                CompactEntry {
                    slot: CompactSlot(small),
                    length: CompactLength(length),
                    offset: CompactOffset(offset),
                },
                |other| hash(compact_bytes(bytes, *other)).0,
            );
            return;
        }
        *ordinary = OrdinaryIndex::Wide(widen(compact, bytes, boundaries));
    }
    if let OrdinaryIndex::Wide(wide) = ordinary {
        let _inserted = wide.insert_unique(
            fingerprint.0,
            wide_entry(slot, SpellingOffset(offset), text),
            |old| hash(span_bytes(bytes, boundaries, old.slot)).0,
        );
    }
}

/// Append directly when the writer has exclusive access. A shared segment retains the
/// published prefix and gets a fresh writable segment before receiving the next ID.
#[inline]
fn write_slot<I>(dictionary: &mut Dictionary<I>, id: TextId, write: impl FnOnce(&mut SymbolSlots)) {
    if let Some(slots) = dictionary.own.as_mut().and_then(Arc::get_mut) {
        write(slots);
    } else {
        write(start_writable(dictionary, id));
    }
    dictionary.next = TextCount::from(u64::from(u32::from(id)) + 1);
}

/// The first ID belongs to the writable suffix that assigns all following local slots.
#[inline(never)]
fn start_writable<I>(dictionary: &mut Dictionary<I>, first: TextId) -> &mut SymbolSlots {
    if let Some(view) = dictionary.own.as_deref().and_then(take_published) {
        dictionary.prefix = ReadPrefix::Frozen(view);
        dictionary.own = None;
    }
    Arc::make_mut(dictionary.own.get_or_insert_with(|| {
        Arc::new(SymbolSlots {
            first,
            view: crate::lookup::types::PublishedView::default(),
            bytes: PackedSpellings::default(),
            boundaries: SlotBounds::default(),
            ordinary: OrdinaryIndex::Compact(hashbrown::HashTable::new()),
            first_hash: SpellingHash::default(),
        })
    }))
}

/// Attach a packed tail to an immutable directory without copying spelling bytes.
fn persistent(
    seed: FrozenDictionary,
    history: FragmentHistory,
    tail: Arc<SymbolSlots>,
) -> FrozenDictionary {
    let count = segment_end(&tail);
    FrozenDictionary(
        Arc::new(SymbolSnapshot::Persistent {
            publication: if ordinary_count(&tail.ordinary).0 > 1 {
                TailPublication::Shared(OnceLock::new())
            } else {
                TailPublication::Direct(OnceLock::new())
            },
            seed,
            history,
            tail,
            count,
        }),
        SnapshotId::default(),
    )
}

/// Extract a plain-data snapshot of `words` preserving exact slot IDs, bytes, and reservations.
#[must_use = "use the returned snapshot to persist or restore the frozen dictionary"]
pub fn snapshot_frozen(words: &FrozenDictionary) -> DictionarySnapshot {
    let slot_count = usize::try_from(u64::from(words.count())).unwrap_or(0_usize);
    let mut bytes = Vec::new();
    let mut ends = Vec::with_capacity(slot_count);
    let mut reserved = Vec::new();
    for index in 0_usize..slot_count {
        let Ok(raw_id) = u32::try_from(index) else {
            break;
        };
        let id = TextId::from(raw_id);
        let spelling = words.text(id);
        let raw_bytes: &[u8] = spelling.into();
        bytes.extend_from_slice(raw_bytes);
        let end = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
        ends.push(SlotEndOffset(end));
        if words.find(spelling) != TextLookup::Found(id) {
            reserved.push(id);
        }
    }
    DictionarySnapshot {
        bytes: DictionaryBytes(bytes),
        ends,
        reserved,
    }
}

/// Rebuilt ordinary index plus slot-zero spelling fingerprint.
struct IndexedSlots {
    /// Rebuilt ordinary lookup table.
    ordinary: OrdinaryIndex,
    /// Fingerprint for slot 0 (or default when slot 0 is reserved).
    first_hash: SpellingHash,
}

/// Validate boundaries and reserved slot ordering for a [`DictionarySnapshot`].
fn validate_snapshot(snapshot: &DictionarySnapshot) -> Result<(), DictionaryRestoreFault> {
    let slot_count = u32::try_from(snapshot.ends.len())
        .map_err(|_overflow| DictionaryRestoreFault::SlotCountOverflow)?;
    let mut prev_end = 0_usize;
    for &end in &snapshot.ends {
        let end_usize = usize::try_from(end.0)
            .map_err(|_overflow| DictionaryRestoreFault::InvalidBoundaries)?;
        if end_usize < prev_end || end_usize > snapshot.bytes.0.len() {
            return Err(DictionaryRestoreFault::InvalidBoundaries);
        }
        prev_end = end_usize;
    }
    if prev_end != snapshot.bytes.0.len() {
        return Err(DictionaryRestoreFault::InvalidBoundaries);
    }
    let mut prev_reserved: Option<TextId> = None;
    for &id in &snapshot.reserved {
        if u32::from(id) >= slot_count || prev_reserved.is_some_and(|prev| id <= prev) {
            return Err(DictionaryRestoreFault::InvalidReservedSlot);
        }
        prev_reserved = Some(id);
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
    let mut compact = hashbrown::HashTable::with_capacity(cap);
    let mut first_hash = SpellingHash::default();
    let mut res_pos = 0_usize;
    let mut start = 0_usize;
    for (index, &end_offset) in ends.iter().enumerate() {
        let end = usize::try_from(end_offset.0)
            .map_err(|_overflow| DictionaryRestoreFault::InvalidBoundaries)?;
        let raw_id =
            u32::try_from(index).map_err(|_overflow| DictionaryRestoreFault::SlotCountOverflow)?;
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
        let fingerprint = hash(text);
        if raw_id == 0 {
            first_hash = fingerprint;
        }
        if compact
            .find(fingerprint.0, |entry| compact_bytes(packed, *entry) == text)
            .is_some()
        {
            return Err(DictionaryRestoreFault::DuplicateOrdinarySpelling);
        }
        let (Ok(small), Ok(length), Ok(offset)) = (
            u8::try_from(raw_id),
            u8::try_from(slice.len()),
            u16::try_from(start),
        ) else {
            return Err(DictionaryRestoreFault::InvalidBoundaries);
        };
        let _inserted = compact.insert_unique(
            fingerprint.0,
            CompactEntry {
                slot: CompactSlot(small),
                length: CompactLength(length),
                offset: CompactOffset(offset),
            },
            |other| hash(compact_bytes(packed, *other)).0,
        );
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
    let mut wide: hashbrown::HashTable<OrdinaryEntry> = hashbrown::HashTable::with_capacity(cap);
    let mut first_hash = SpellingHash::default();
    let mut res_pos = 0_usize;
    let mut start = 0_usize;
    for (index, &end_offset) in ends.iter().enumerate() {
        let end = usize::try_from(end_offset.0)
            .map_err(|_overflow| DictionaryRestoreFault::InvalidBoundaries)?;
        let raw_id =
            u32::try_from(index).map_err(|_overflow| DictionaryRestoreFault::SlotCountOverflow)?;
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
        let fingerprint = hash(text);
        if raw_id == 0 {
            first_hash = fingerprint;
        }
        if wide
            .find(fingerprint.0, |entry| {
                span_bytes(packed, boundaries, entry.slot) == text
            })
            .is_some()
        {
            return Err(DictionaryRestoreFault::DuplicateOrdinarySpelling);
        }
        let _inserted = wide.insert_unique(
            fingerprint.0,
            wide_entry(id, SpellingOffset(start), text),
            |old| hash(span_bytes(packed, boundaries, old.slot)).0,
        );
        start = end;
    }
    Ok(IndexedSlots {
        ordinary: OrdinaryIndex::Wide(wide),
        first_hash,
    })
}

/// Rebuild a [`FrozenDictionary`] from a plain-data [`DictionarySnapshot`] in O(N) time,
/// validating all boundaries, reservations, and ordinary spelling uniqueness.
///
/// # Errors
///
/// Returns [`DictionaryRestoreFault`] if boundaries, reserved slots, or ordinary uniqueness are invalid.
pub fn restore_frozen(
    snapshot: DictionarySnapshot,
) -> Result<FrozenDictionary, DictionaryRestoreFault> {
    validate_snapshot(&snapshot)?;
    if snapshot.ends.is_empty() {
        return Ok(FrozenDictionary::default());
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
        view: crate::lookup::types::PublishedView::default(),
        first: TextId::from(0),
        bytes: packed,
        boundaries,
        ordinary: indexed.ordinary,
        first_hash: indexed.first_hash,
    };
    Ok(FrozenDictionary(
        Arc::new(SymbolSnapshot::Packed(Arc::new(slots))),
        SnapshotId::default(),
    ))
}
