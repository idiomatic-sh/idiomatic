//! Worker-bound structural key interning.

use super::interface::KeysServicePort;
use super::types::{
    InternedKey, KeyDigest, KeyRecord, KeyRecordIndex, KeyState, KeyTextEntry, KeyTextPool,
    KeyTextSymbol, KeyWordIndex, KeyWordPush, RetainedKeyIndex, ShapeWord, WordRange,
};
use hashbrown::HashTable;
use hashbrown::hash_table::Entry;
use instrumentation::Instruments;
use rustc_hash::FxHasher;
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::{Count, NameText, Position};
use std::hash::{Hash, Hasher as _};
use std::sync::{Arc, Mutex, PoisonError};

/// Records key operations on the caller's worker.
#[derive(Clone, Debug)]
pub(super) struct KeysService<I: Instruments> {
    /// The recorder selected at composition.
    instruments: I,
    /// Bounded pool of reusable cleared shape-key indexes shared across cloned worker handles.
    spare: Arc<Mutex<Vec<RetainedKeyIndex<Position, ShapeWord>>>>,
}
impl<I: Instruments> KeysService<I> {
    /// Bind the recorder for structural key interning.
    pub(super) fn new(instruments: I) -> Self {
        Self {
            instruments,
            spare: Arc::new(Mutex::new(Vec::new())),
        }
    }
}
/// Maximum number of cleared shape-key indexes retained in the shared worker pool.
const SHAPE_SPARE_LIMIT: usize = 16;
/// Key-index class/record/bucket capacity above which buffers shrink back to `RETAIN_KEYS` (hysteresis).
const TRIGGER_KEYS: usize = 131_072;

/// Retained key-index capacity after shrinking an oversized index.
const RETAIN_KEYS: usize = 4_096;

/// Key-word capacity above which `words` shrinks back to `RETAIN_KEY_WORDS` (hysteresis).
const TRIGGER_KEY_WORDS: usize = 262_144;

/// Retained flattened key-word capacity after shrinking an oversized index.
const RETAIN_KEY_WORDS: usize = 8_192;

/// High-bit tag distinguishing inline 0..=3 byte key-text symbols from pooled entry indices.
const INLINE_TEXT_BIT: u32 = 1_u32 << 31_u32;

/// Encodes any 0..=3 byte slice bijectively into a single `Symbol` without hashing or storage.
#[inline]
fn inline_key_text(bytes: &[u8]) -> Option<Symbol> {
    let packed = match *bytes {
        [] => INLINE_TEXT_BIT,
        [b0] => INLINE_TEXT_BIT | (1_u32 << 24_u32) | (u32::from(b0) << 16_u32),
        [b0, b1] => {
            INLINE_TEXT_BIT
                | (2_u32 << 24_u32)
                | (u32::from(b0) << 16_u32)
                | (u32::from(b1) << 8_u32)
        }
        [b0, b1, b2] => {
            INLINE_TEXT_BIT
                | (3_u32 << 24_u32)
                | (u32::from(b0) << 16_u32)
                | (u32::from(b1) << 8_u32)
                | u32::from(b2)
        }
        [..] => return None,
    };
    Some(Symbol::from(packed))
}

/// Returns the cached digest of pooled text entry `place` for table rehashing.
#[inline]
fn text_entry_digest(entries: &[KeyTextEntry], place: KeyRecordIndex) -> u64 {
    entries
        .get(usize::try_from(place.0).unwrap_or(usize::MAX))
        .map_or(0_u64, |entry| entry.digest.0)
}

/// Checks whether pooled text entry `place` matches `digest` and `target`.
#[inline]
fn text_entry_matches(
    entries: &[KeyTextEntry],
    bytes: &[u8],
    target: &[u8],
    digest: KeyDigest,
    place: KeyRecordIndex,
) -> bool {
    let Some(entry) = entries.get(usize::try_from(place.0).unwrap_or(usize::MAX)) else {
        return false;
    };
    if entry.digest != digest {
        return false;
    }
    let start = usize::try_from(entry.start.0).unwrap_or(usize::MAX);
    let end = usize::try_from(entry.end.0).unwrap_or(usize::MAX);
    bytes.get(start..end) == Some(target)
}

/// Clears `vec` and shrinks it back to `retain` when its capacity exceeds `trigger`.
#[inline]
fn shrink_key_vec<T>(vec: &mut Vec<T>, trigger: Count, retain: Count) {
    vec.clear();
    if vec.capacity() > usize::from(trigger) {
        vec.shrink_to(usize::from(retain));
    }
}

/// Returns the cached digest of record `place` for table rehashing.
#[inline]
fn record_digest(records: &[KeyRecord], place: KeyRecordIndex) -> u64 {
    records
        .get(usize::try_from(place.0).unwrap_or(usize::MAX))
        .map_or(0_u64, |record| record.digest.0)
}

/// Checks whether record `place` matches `digest` and the complete `scratch` word sequence.
#[inline]
fn record_matches<Word>(
    records: &[KeyRecord],
    words: &[Word],
    scratch: &[Word],
    digest: KeyDigest,
    place: KeyRecordIndex,
) -> bool
where
    Word: Eq,
{
    let Some(record) = records.get(usize::try_from(place.0).unwrap_or(usize::MAX)) else {
        return false;
    };
    if record.digest != digest {
        return false;
    }
    let start = usize::try_from(record.words.start.0).unwrap_or(usize::MAX);
    let end = usize::try_from(record.words.end.0).unwrap_or(usize::MAX);
    words.get(start..end) == Some(scratch)
}

impl<I: Instruments> KeysServicePort for KeysService<I> {
    fn clear_keys<Class, Word>(&self, index: &mut RetainedKeyIndex<Class, Word>) {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(KeysService.clear_keys)
            )
            .into(),
            || {
                let trigger_keys = Count::from(TRIGGER_KEYS);
                let retain_keys = Count::from(RETAIN_KEYS);
                shrink_key_vec(&mut index.classes, trigger_keys, retain_keys);
                shrink_key_vec(
                    &mut index.words,
                    Count::from(TRIGGER_KEY_WORDS),
                    Count::from(RETAIN_KEY_WORDS),
                );
                shrink_key_vec(&mut index.records, trigger_keys, retain_keys);
                index.buckets.clear();
                if index.buckets.capacity() > TRIGGER_KEYS {
                    let records = &index.records;
                    index
                        .buckets
                        .shrink_to(RETAIN_KEYS, |&place| record_digest(records, place));
                }
                shrink_key_vec(
                    &mut index.texts.bytes,
                    Count::from(TRIGGER_KEY_WORDS),
                    Count::from(RETAIN_KEY_WORDS),
                );
                shrink_key_vec(&mut index.texts.entries, trigger_keys, retain_keys);
                index.texts.table.clear();
                if index.texts.table.capacity() > TRIGGER_KEYS {
                    let entries = &index.texts.entries;
                    index
                        .texts
                        .table
                        .shrink_to(RETAIN_KEYS, |&place| text_entry_digest(entries, place));
                }
                shrink_key_vec(&mut index.scratch, trigger_keys, retain_keys);
                index.state = KeyState::Fresh;
            },
        );
    }

    #[inline]
    fn intern_key<Class, Word>(
        &self,
        index: &mut RetainedKeyIndex<Class, Word>,
        at: Position,
    ) -> InternedKey
    where
        Word: Hash + Eq + Clone,
    {
        if index.state == KeyState::Partial {
            index.scratch.clear();
            return InternedKey::Refused;
        }
        let mut hasher = FxHasher::default();
        index.scratch.hash(&mut hasher);
        let digest = KeyDigest(hasher.finish());
        if index.buckets.len() < index.buckets.capacity() {
            let records = &index.records;
            let words = &index.words;
            let scratch = &index.scratch;
            match index.buckets.entry(
                digest.0,
                |&place| record_matches(records, words, scratch, digest, place),
                |&place| record_digest(records, place),
            ) {
                Entry::Occupied(occupied) => {
                    let place = *occupied.get();
                    index.scratch.clear();
                    return index
                        .records
                        .get(usize::try_from(place.0).unwrap_or(usize::MAX))
                        .map_or(InternedKey::Refused, |record| {
                            InternedKey::Representative(record.representative)
                        });
                }
                Entry::Vacant(vacant) => {
                    let word_len = index.scratch.len();
                    let Some(new_word_end) = index.words.len().checked_add(word_len) else {
                        index.state = KeyState::Partial;
                        index.scratch.clear();
                        return InternedKey::Refused;
                    };
                    let (Ok(start), Ok(end), Ok(place)) = (
                        u32::try_from(index.words.len()),
                        u32::try_from(new_word_end),
                        u32::try_from(index.records.len()),
                    ) else {
                        index.state = KeyState::Partial;
                        index.scratch.clear();
                        return InternedKey::Refused;
                    };
                    if (index.words.capacity() - index.words.len() < word_len
                        && index.words.try_reserve(word_len).is_err())
                        || (index.records.len() == index.records.capacity()
                            && index.records.try_reserve(1_usize).is_err())
                    {
                        index.state = KeyState::Partial;
                        index.scratch.clear();
                        return InternedKey::Refused;
                    }
                    index.words.extend_from_slice(&index.scratch);
                    index.scratch.clear();
                    index.records.push(KeyRecord {
                        digest,
                        words: WordRange {
                            start: KeyWordIndex(start),
                            end: KeyWordIndex(end),
                        },
                        representative: at,
                    });
                    let _inserted = vacant.insert(KeyRecordIndex(place));
                    return InternedKey::Representative(at);
                }
            }
        }
        let records = &index.records;
        let words = &index.words;
        let scratch = &index.scratch;
        if let Some(&place) = index.buckets.find(digest.0, |&place| {
            record_matches(records, words, scratch, digest, place)
        }) && let Some(record) = index
            .records
            .get(usize::try_from(place.0).unwrap_or(usize::MAX))
        {
            index.scratch.clear();
            return InternedKey::Representative(record.representative);
        }
        let word_count = Count::from(index.scratch.len());
        retain_distinct(index, at, digest, word_count)
    }

    #[inline]
    fn intern_key_text<Class, Word>(
        &self,
        index: &mut RetainedKeyIndex<Class, Word>,
        text: NameText<'_>,
    ) -> KeyTextSymbol {
        if index.state == KeyState::Partial {
            return KeyTextSymbol::IndexPartial;
        }
        let target = <&str>::from(text).as_bytes();
        if let Some(inline) = inline_key_text(target) {
            return KeyTextSymbol::Interned(inline);
        }
        let mut hasher = FxHasher::default();
        hasher.write(target);
        let digest = KeyDigest(hasher.finish());
        let pool = &mut index.texts;
        if pool.table.len() < pool.table.capacity() {
            let entries = &pool.entries;
            let bytes = &pool.bytes;
            match pool.table.entry(
                digest.0,
                |&place| text_entry_matches(entries, bytes, target, digest, place),
                |&place| text_entry_digest(entries, place),
            ) {
                Entry::Occupied(occupied) => {
                    return KeyTextSymbol::Interned(Symbol::from(occupied.get().0));
                }
                Entry::Vacant(vacant) => {
                    let Some(new_end) = pool.bytes.len().checked_add(target.len()) else {
                        index.state = KeyState::Partial;
                        return KeyTextSymbol::IndexPartial;
                    };
                    let (Ok(start), Ok(end), Ok(place)) = (
                        u32::try_from(pool.bytes.len()),
                        u32::try_from(new_end),
                        u32::try_from(pool.entries.len()),
                    ) else {
                        index.state = KeyState::Partial;
                        return KeyTextSymbol::IndexPartial;
                    };
                    if place >= INLINE_TEXT_BIT
                        || (pool.bytes.capacity() - pool.bytes.len() < target.len()
                            && pool.bytes.try_reserve(target.len()).is_err())
                        || (pool.entries.len() == pool.entries.capacity()
                            && pool.entries.try_reserve(1_usize).is_err())
                    {
                        index.state = KeyState::Partial;
                        return KeyTextSymbol::IndexPartial;
                    }
                    pool.bytes.extend_from_slice(target);
                    pool.entries.push(KeyTextEntry {
                        digest,
                        start: KeyWordIndex(start),
                        end: KeyWordIndex(end),
                    });
                    let _inserted = vacant.insert(KeyRecordIndex(place));
                    return KeyTextSymbol::Interned(Symbol::from(place));
                }
            }
        }
        let entries = &pool.entries;
        let bytes = &pool.bytes;
        if let Some(&place) = pool.table.find(digest.0, |&place| {
            text_entry_matches(entries, bytes, target, digest, place)
        }) {
            return KeyTextSymbol::Interned(Symbol::from(place.0));
        }
        retain_distinct_text(index, target, digest)
    }

    #[inline]
    fn push_key_word<Class, Word>(
        &self,
        index: &mut RetainedKeyIndex<Class, Word>,
        word: Word,
    ) -> KeyWordPush {
        if index.state == KeyState::Partial {
            return KeyWordPush::IndexPartial;
        }
        if index.scratch.len() == index.scratch.capacity()
            && index.scratch.try_reserve(1_usize).is_err()
        {
            index.state = KeyState::Partial;
            return KeyWordPush::IndexPartial;
        }
        index.scratch.push(word);
        KeyWordPush::Pushed
    }

    fn recycle_shape_keys(&self, mut index: RetainedKeyIndex<Position, ShapeWord>) {
        self.clear_keys(&mut index);
        let has_capacity = index.classes.capacity() > 0_usize
            || index.words.capacity() > 0_usize
            || index.records.capacity() > 0_usize
            || index.buckets.capacity() > 0_usize
            || index.texts.bytes.capacity() > 0_usize
            || index.texts.entries.capacity() > 0_usize
            || index.texts.table.capacity() > 0_usize
            || index.scratch.capacity() > 0_usize;
        if has_capacity {
            let mut pool = self.spare.lock().unwrap_or_else(PoisonError::into_inner);
            if pool.len() < SHAPE_SPARE_LIMIT {
                pool.push(index);
            }
        }
    }

    fn take_shape_keys(&self) -> RetainedKeyIndex<Position, ShapeWord> {
        let mut pool = self.spare.lock().unwrap_or_else(PoisonError::into_inner);
        pool.pop().unwrap_or_default()
    }
}

/// Reserve all three storage areas before publishing a new representative.
fn retain_distinct<Class, Word>(
    index: &mut RetainedKeyIndex<Class, Word>,
    at: Position,
    digest: KeyDigest,
    words: Count,
) -> InternedKey
where
    Word: Clone,
{
    let needed_words = usize::from(words).max(index.scratch.len());
    let Some(new_word_end) = index.words.len().checked_add(index.scratch.len()) else {
        index.state = KeyState::Partial;
        index.scratch.clear();
        return InternedKey::Refused;
    };
    let (Ok(start), Ok(end), Ok(place)) = (
        u32::try_from(index.words.len()),
        u32::try_from(new_word_end),
        u32::try_from(index.records.len()),
    ) else {
        index.state = KeyState::Partial;
        index.scratch.clear();
        return InternedKey::Refused;
    };
    if index.words.try_reserve(needed_words).is_err() || index.records.try_reserve(1_usize).is_err()
    {
        index.state = KeyState::Partial;
        index.scratch.clear();
        return InternedKey::Refused;
    }
    let existing_records = &index.records;
    if index
        .buckets
        .try_reserve(1_usize, |&existing| {
            record_digest(existing_records, existing)
        })
        .is_err()
    {
        index.state = KeyState::Partial;
        index.scratch.clear();
        return InternedKey::Refused;
    }
    index.words.extend_from_slice(&index.scratch);
    index.scratch.clear();
    let record_place = KeyRecordIndex(place);
    index.records.push(KeyRecord {
        digest,
        words: WordRange {
            start: KeyWordIndex(start),
            end: KeyWordIndex(end),
        },
        representative: at,
    });
    let updated_records = &index.records;
    let _inserted = index
        .buckets
        .insert_unique(digest.0, record_place, |&existing| {
            record_digest(updated_records, existing)
        });
    InternedKey::Representative(at)
}

/// Reserve all three text-pool storage areas before publishing a new distinct pooled string.
fn retain_distinct_text<Class, Word>(
    index: &mut RetainedKeyIndex<Class, Word>,
    target: &[u8],
    digest: KeyDigest,
) -> KeyTextSymbol {
    let pool = &mut index.texts;
    let Some(new_end) = pool.bytes.len().checked_add(target.len()) else {
        index.state = KeyState::Partial;
        return KeyTextSymbol::IndexPartial;
    };
    let (Ok(start), Ok(end), Ok(place)) = (
        u32::try_from(pool.bytes.len()),
        u32::try_from(new_end),
        u32::try_from(pool.entries.len()),
    ) else {
        index.state = KeyState::Partial;
        return KeyTextSymbol::IndexPartial;
    };
    if place >= INLINE_TEXT_BIT
        || pool.bytes.try_reserve(target.len()).is_err()
        || pool.entries.try_reserve(1_usize).is_err()
    {
        index.state = KeyState::Partial;
        return KeyTextSymbol::IndexPartial;
    }
    let existing_entries = &pool.entries;
    if pool
        .table
        .try_reserve(1_usize, |&existing| {
            text_entry_digest(existing_entries, existing)
        })
        .is_err()
    {
        index.state = KeyState::Partial;
        return KeyTextSymbol::IndexPartial;
    }
    pool.bytes.extend_from_slice(target);
    let record_place = KeyRecordIndex(place);
    pool.entries.push(KeyTextEntry {
        digest,
        start: KeyWordIndex(start),
        end: KeyWordIndex(end),
    });
    let updated_entries = &pool.entries;
    let _inserted = pool
        .table
        .insert_unique(digest.0, record_place, |&existing| {
            text_entry_digest(updated_entries, existing)
        });
    KeyTextSymbol::Interned(Symbol::from(place))
}

impl<Class, Word> Default for RetainedKeyIndex<Class, Word> {
    fn default() -> Self {
        Self {
            classes: Vec::new(),
            words: Vec::new(),
            records: Vec::new(),
            buckets: HashTable::new(),
            texts: KeyTextPool::default(),
            scratch: Vec::new(),
            state: KeyState::default(),
        }
    }
}

/// Exercise an oversized reservation without allocating an impossible scratch vector.
#[cfg(test)]
pub(super) fn reserve_for_test<Word>(
    index: &mut RetainedKeyIndex<Position, Word>,
    at: Position,
    digest: KeyDigest,
    words: Count,
) -> InternedKey
where
    Word: Clone,
{
    retain_distinct(index, at, digest, words)
}
