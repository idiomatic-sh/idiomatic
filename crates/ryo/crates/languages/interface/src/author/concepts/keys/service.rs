//! Stateless service implementing `Keys` structural key interning.

use super::interface::Keys;
use super::types::{
    KeyBucketLink, KeyDigest, KeyRecord, KeyRecordIndex, KeyState, KeyWordIndex, KeyWordPush,
    RetainedKeyIndex, WordRange,
};
use rustc_hash::FxHasher;
use ryo_table::Position;
use std::hash::{Hash, Hasher as _};

/// Stateless unit service for `Keys` operations.
#[derive(Clone, Copy, Debug, Default)]
pub struct KeysService;

impl Keys for KeysService {
    fn clear_keys<Class, Word>(&self, index: &mut RetainedKeyIndex<Class, Word>) {
        index.classes.clear();
        index.words.clear();
        index.records.clear();
        index.buckets.clear();
        index.scratch.clear();
        index.state = KeyState::Fresh;
    }

    fn intern_key<Class, Word>(
        &self,
        index: &mut RetainedKeyIndex<Class, Word>,
        at: Position,
    ) -> Position
    where
        Word: Hash + Eq + Clone,
    {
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
                return record.representative;
            }
            candidate = match record.previous {
                KeyBucketLink::Previous(previous) => Some(previous),
                KeyBucketLink::First => None,
            };
        }
        if index.words.try_reserve(index.scratch.len()).is_err()
            || index.records.try_reserve(1_usize).is_err()
            || index.buckets.try_reserve(1_usize).is_err()
        {
            index.state = KeyState::Partial;
            index.scratch.clear();
            return at;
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
        at
    }

    fn push_key_word<Class, Word>(
        &self,
        index: &mut RetainedKeyIndex<Class, Word>,
        word: Word,
    ) -> KeyWordPush {
        if index.scratch.try_reserve(1_usize).is_err() {
            index.state = KeyState::Partial;
            return KeyWordPush::IndexPartial;
        }
        index.scratch.push(word);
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
    index.classes.get(slot).copied().flatten()
}
