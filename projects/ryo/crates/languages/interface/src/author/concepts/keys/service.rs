//! Stateless service implementing `Keys` structural key interning.

use super::interface::{KeyBatches, Keys};
use super::types::{
    InternedKey, KeyBatch, KeyBucketLink, KeyDigest, KeyRecord, KeyRecordIndex, KeyState, KeyStep,
    KeyWordIndex, KeyWordPush, RetainedKeyIndex, StructuralKeySlot, WordRange,
};
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use rustc_hash::FxHasher;
use ryo_table::{Count, Position};
use std::hash::{Hash, Hasher as _};

/// Stateless unit service for `Keys` operations.
#[derive(Clone, Copy, Debug, Default)]
pub struct KeysService;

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

impl Keys for KeysService {
    fn clear_keys<Class, Word>(&self, index: &mut RetainedKeyIndex<Class, Word>) {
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
}

/// Reserve all three storage areas before publishing a new representative.
pub(super) fn retain_distinct<Class, Word>(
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
        .get(&digest)
        .copied()
        .map_or(KeyBucketLink::First, KeyBucketLink::Previous);
    index.records.push(KeyRecord {
        words: WordRange {
            start: KeyWordIndex(start),
            end: KeyWordIndex(index.words.len()),
        },
        representative: at,
        previous,
    });
    let _previous_head = index.buckets.insert(digest, place);
    InternedKey::Representative(at)
}

/// Reads the equivalence class recorded at `at`, if any.
#[must_use = "discarding the key class drops the lookup result"]
pub(crate) fn key_class_at<Class, Word>(
    index: &RetainedKeyIndex<Class, Word>,
    at: Position,
) -> Option<Class>
where
    Class: Copy,
{
    let Ok(slot) = usize::try_from(u32::from(at)) else {
        return None;
    };
    index.classes.get(slot).copied().flatten()
}

/// Worker-bound reverse classification of one provider's structural keys.
#[derive(Clone, Debug)]
pub struct KeyBatchService<K, I> {
    /// Key interning policy shared by all passes of this worker.
    keys: K,
    /// Instruments selected by the language worker.
    instruments: I,
}

impl<K: Keys, I: Instruments> KeyBatchService<K, I> {
    /// Bind the provider's interning policy and recorder once for all its files.
    #[must_use = "returns the worker-bound key classifier"]
    pub const fn new(keys: K, instruments: I) -> Self {
        Self { keys, instruments }
    }
}

impl<K: Keys, I: Instruments> Keys for KeyBatchService<K, I> {
    fn clear_keys<Class, Word>(&self, index: &mut RetainedKeyIndex<Class, Word>) {
        self.keys.clear_keys(index);
    }
    fn intern_key<Class, Word>(
        &self,
        index: &mut RetainedKeyIndex<Class, Word>,
        at: Position,
    ) -> InternedKey
    where
        Word: Hash + Eq + Clone,
    {
        self.keys.intern_key(index, at)
    }
    fn push_key_word<Class, Word>(
        &self,
        index: &mut RetainedKeyIndex<Class, Word>,
        word: Word,
    ) -> KeyWordPush {
        self.keys.push_key_word(index, word)
    }
}

impl<K: Keys, I: Instruments> KeyBatches for KeyBatchService<K, I> {
    fn classify<Word, Build>(
        &self,
        index: &mut RetainedKeyIndex<Position, Word>,
        classes: &mut Vec<StructuralKeySlot>,
        count: Count,
        build: Build,
    ) -> KeyBatch
    where
        Word: Hash + Eq + Clone,
        Build:
            FnMut(Position, &mut RetainedKeyIndex<Position, Word>, &[StructuralKeySlot]) -> KeyStep,
    {
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::KeyClasses));
        self.keys.clear_keys(index);
        classes.clear();
        let result = if self.assign_classes(index, classes, count, build).is_some() {
            index.state = KeyState::Complete;
            KeyBatch::Complete
        } else {
            classes.clear();
            index.state = KeyState::Partial;
            KeyBatch::Partial
        };
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Elements),
                value: CountAmount::from(u64::try_from(usize::from(count)).unwrap_or(u64::MAX)),
            }],
        );
        result
    }
}

impl<K: Keys, I> KeyBatchService<K, I> {
    /// Children have higher positions than their parents. Refuse a partial suffix before publication.
    fn assign_classes<Word>(
        &self,
        index: &mut RetainedKeyIndex<Position, Word>,
        classes: &mut Vec<StructuralKeySlot>,
        count: Count,
        mut build: impl FnMut(
            Position,
            &mut RetainedKeyIndex<Position, Word>,
            &[StructuralKeySlot],
        ) -> KeyStep,
    ) -> Option<()>
    where
        Word: Hash + Eq + Clone,
    {
        let count = usize::from(count);
        if u32::try_from(count.saturating_sub(1)).is_err() || classes.try_reserve(count).is_err() {
            return None;
        }
        classes.resize(count, StructuralKeySlot::Skipped);
        for raw in (0..count).rev() {
            let Ok(position) = u32::try_from(raw) else {
                return None;
            };
            let at = Position::from(position);
            index.scratch.clear();
            let action = build(at, index, classes);
            if index.state == KeyState::Partial {
                return None;
            }
            match action {
                KeyStep::Skipped => {}
                KeyStep::Refused => return None,
                KeyStep::Built => {
                    *classes.get_mut(raw)? = match self.keys.intern_key(index, at) {
                        InternedKey::Representative(rep) => StructuralKeySlot::Class(rep),
                        InternedKey::Refused => return None,
                    }
                }
            }
        }
        Some(())
    }
}
