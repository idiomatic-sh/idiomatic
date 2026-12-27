//! Worker-bound structural key interning.

use super::interface::KeysServicePort;
use super::types::{
    InternedKey, KeyBucketLink, KeyDigest, KeyRecord, KeyRecordIndex, KeyState, KeyWordIndex,
    KeyWordPush, RetainedKeyIndex, ShapeWord, WordRange,
};
use rustc_hash::FxHashMap;

use instrumentation::Instruments;
use rustc_hash::FxHasher;
use ryo_table::table::types::{Count, Position};
use std::hash::{Hash, Hasher as _};
use std::sync::{Arc, PoisonError, RwLock};

/// Records key operations on the caller's worker.
#[derive(Clone, Debug)]
pub(super) struct KeysService<I: Instruments> {
    /// The recorder selected at composition.
    instruments: I,
    /// Bounded pool of reusable cleared shape-key indexes shared across cloned worker handles.
    spare: Arc<RwLock<Vec<RetainedKeyIndex<Position, ShapeWord>>>>,
}
impl<I: Instruments> KeysService<I> {
    /// Bind the recorder for structural key interning.
    pub(super) fn new(instruments: I) -> Self {
        Self {
            instruments,
            spare: Arc::new(RwLock::new(Vec::new())),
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

/// Clears `vec` and shrinks it back to `retain` when its capacity exceeds `trigger`.
#[inline]
fn shrink_key_vec<T>(vec: &mut Vec<T>, trigger: Count, retain: Count) {
    vec.clear();
    if vec.capacity() > usize::from(trigger) {
        vec.shrink_to(usize::from(retain));
    }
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
                    index.buckets.shrink_to(RETAIN_KEYS);
                }
                shrink_key_vec(&mut index.scratch, trigger_keys, retain_keys);
                index.state = KeyState::Fresh;
            },
        );
    }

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
        let mut candidate = index.buckets.get(&digest).copied();
        while let Some(place) = candidate {
            let Some(record) = index.records.get(place.0) else {
                break;
            };
            if index.words.get(record.words.start.0..record.words.end.0)
                == Some(index.scratch.as_slice())
            {
                index.scratch.clear();
                return InternedKey::Representative(record.representative);
            }
            candidate = match record.previous {
                KeyBucketLink::Previous(previous) => Some(previous),
                KeyBucketLink::First => None,
            };
        }
        let words = Count::from(index.scratch.len());
        retain_distinct(index, at, digest, words)
    }

    fn push_key_word<Class, Word>(
        &self,
        index: &mut RetainedKeyIndex<Class, Word>,
        word: Word,
    ) -> KeyWordPush {
        if index.state == KeyState::Partial || index.scratch.try_reserve(1_usize).is_err() {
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
            || index.scratch.capacity() > 0_usize;
        if has_capacity {
            let mut pool = self.spare.write().unwrap_or_else(PoisonError::into_inner);
            if pool.len() < SHAPE_SPARE_LIMIT {
                pool.push(index);
            }
        }
    }

    fn take_shape_keys(&self) -> RetainedKeyIndex<Position, ShapeWord> {
        let mut pool = self.spare.write().unwrap_or_else(PoisonError::into_inner);
        pool.pop().unwrap_or_else(RetainedKeyIndex::empty)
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
    if index
        .words
        .try_reserve(usize::from(words).max(index.scratch.len()))
        .is_err()
        || index.records.try_reserve(1_usize).is_err()
        || index.buckets.try_reserve(1_usize).is_err()
    {
        index.state = KeyState::Partial;
        index.scratch.clear();
        return InternedKey::Refused;
    }
    let start = index.words.len();
    index.words.extend_from_slice(&index.scratch);
    index.scratch.clear();
    let place = KeyRecordIndex(index.records.len());
    let previous = index
        .buckets
        .insert(digest, place)
        .map_or(KeyBucketLink::First, KeyBucketLink::Previous);
    index.records.push(KeyRecord {
        words: WordRange {
            start: KeyWordIndex(start),
            end: KeyWordIndex(index.words.len()),
        },
        representative: at,
        previous,
    });
    InternedKey::Representative(at)
}

impl<Class, Word> RetainedKeyIndex<Class, Word> {
    /// Create an empty retained structural key index.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            classes: Vec::new(),
            words: Vec::new(),
            records: Vec::new(),
            buckets: FxHashMap::default(),
            scratch: Vec::new(),
            state: KeyState::Fresh,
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
