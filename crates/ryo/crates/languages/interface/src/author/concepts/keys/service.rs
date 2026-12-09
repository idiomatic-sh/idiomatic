//! Stateless service implementing `Keys` structural key interning.

use super::interface::Keys;
use super::types::{
    KeyBucketLink, KeyDigest, KeyRecord, KeyRecordIndex, KeyState, KeyWordIndex, KeyWordPush,
    RetainedKeyIndex, RetainedKeyStorage, WordRange,
};
use rustc_hash::FxHasher;
use ryo_table::Position;
use std::hash::{Hash, Hasher as _};

impl<Class, Word> RetainedKeyIndex<Class, Word> {
    /// Borrows the internal storage for read access inside the crate.
    #[inline]
    pub(crate) fn storage(&self) -> &RetainedKeyStorage<Class, Word> {
        self.as_ref()
    }

    /// Borrows the internal storage mutably inside the crate.
    #[inline]
    pub(crate) fn storage_mut(&mut self) -> &mut RetainedKeyStorage<Class, Word> {
        self.as_mut()
    }
}

/// Stateless unit service for `Keys` operations.
#[derive(Clone, Copy, Debug, Default)]
pub struct KeysService;

impl Keys for KeysService {
    fn clear_keys<Class, Word>(&self, index: &mut RetainedKeyIndex<Class, Word>) {
        let storage = index.storage_mut();
        storage.classes.clear();
        storage.words.clear();
        storage.records.clear();
        storage.buckets.clear();
        storage.scratch.clear();
        storage.state = KeyState::Fresh;
    }

    fn intern_key<Class, Word>(
        &self,
        index: &mut RetainedKeyIndex<Class, Word>,
        at: Position,
    ) -> Position
    where
        Word: Hash + Eq + Clone,
    {
        let storage = index.storage_mut();
        let mut hasher = FxHasher::default();
        storage.scratch.hash(&mut hasher);
        let digest = KeyDigest(hasher.finish());
        let mut candidate = storage.buckets.get(&digest).copied();
        while let Some(place) = candidate {
            let Some(record) = storage.records.get(place.0) else {
                break;
            };
            if storage.words.get(record.words.start.0..record.words.end.0)
                == Some(storage.scratch.as_slice())
            {
                storage.scratch.clear();
                return record.representative;
            }
            candidate = match record.previous {
                KeyBucketLink::Previous(previous) => Some(previous),
                KeyBucketLink::First => None,
            };
        }
        if storage.words.try_reserve(storage.scratch.len()).is_err()
            || storage.records.try_reserve(1_usize).is_err()
            || storage.buckets.try_reserve(1_usize).is_err()
        {
            storage.state = KeyState::Partial;
            storage.scratch.clear();
            return at;
        }
        let start = storage.words.len();
        storage.words.extend_from_slice(&storage.scratch);
        storage.scratch.clear();
        let place = KeyRecordIndex(storage.records.len());
        let previous = storage
            .buckets
            .get(&digest)
            .copied()
            .map_or(KeyBucketLink::First, KeyBucketLink::Previous);
        storage.records.push(KeyRecord {
            words: WordRange {
                start: KeyWordIndex(start),
                end: KeyWordIndex(storage.words.len()),
            },
            representative: at,
            previous,
        });
        let _previous_head = storage.buckets.insert(digest, place);
        at
    }

    fn push_key_word<Class, Word>(
        &self,
        index: &mut RetainedKeyIndex<Class, Word>,
        word: Word,
    ) -> KeyWordPush {
        let storage = index.storage_mut();
        if storage.scratch.try_reserve(1_usize).is_err() {
            storage.state = KeyState::Partial;
            return KeyWordPush::IndexPartial;
        }
        storage.scratch.push(word);
        KeyWordPush::Pushed
    }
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
    index.storage().classes.get(slot).copied().flatten()
}
