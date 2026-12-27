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

impl<I: Instruments> KeysServicePort for KeysService<I> {
    fn clear_keys<Class, Word>(&self, index: &mut RetainedKeyIndex<Class, Word>) {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(KeysService.clear_keys)
            )
            .into(),
            || index.clear_and_shrink(),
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
        index.retain_distinct(at, digest, words)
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

impl<Class, Word> RetainedKeyIndex<Class, Word> {
    /// Clears all internal buffers and shrinks oversized capacities back to retained limits.
    fn clear_and_shrink(&mut self) {
        self.classes.clear();
        if self.classes.capacity() > TRIGGER_KEYS {
            self.classes.shrink_to(RETAIN_KEYS);
        }
        self.words.clear();
        if self.words.capacity() > TRIGGER_KEY_WORDS {
            self.words.shrink_to(RETAIN_KEY_WORDS);
        }
        self.records.clear();
        if self.records.capacity() > TRIGGER_KEYS {
            self.records.shrink_to(RETAIN_KEYS);
        }
        self.buckets.clear();
        if self.buckets.capacity() > TRIGGER_KEYS {
            self.buckets.shrink_to(RETAIN_KEYS);
        }
        self.scratch.clear();
        if self.scratch.capacity() > TRIGGER_KEYS {
            self.scratch.shrink_to(RETAIN_KEYS);
        }
        self.state = KeyState::Fresh;
    }

    /// Reserve all three storage areas before publishing a new representative.
    fn retain_distinct(&mut self, at: Position, digest: KeyDigest, words: Count) -> InternedKey
    where
        Word: Clone,
    {
        if self
            .words
            .try_reserve(usize::from(words).max(self.scratch.len()))
            .is_err()
            || self.records.try_reserve(1_usize).is_err()
            || self.buckets.try_reserve(1_usize).is_err()
        {
            self.state = KeyState::Partial;
            self.scratch.clear();
            if self.scratch.capacity() > TRIGGER_KEYS {
                self.scratch.shrink_to(RETAIN_KEYS);
            }
            return InternedKey::Refused;
        }
        let start = self.words.len();
        self.words.extend_from_slice(&self.scratch);
        self.scratch.clear();
        if self.scratch.capacity() > TRIGGER_KEYS {
            self.scratch.shrink_to(RETAIN_KEYS);
        }
        let place = KeyRecordIndex(self.records.len());
        let previous = self
            .buckets
            .insert(digest, place)
            .map_or(KeyBucketLink::First, KeyBucketLink::Previous);
        self.records.push(KeyRecord {
            words: WordRange {
                start: KeyWordIndex(start),
                end: KeyWordIndex(self.words.len()),
            },
            representative: at,
            previous,
        });
        InternedKey::Representative(at)
    }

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
    index.retain_distinct(at, digest, words)
}
