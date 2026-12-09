//! Unit tests for `RetainedKeyIndex` and `RetainedKeyStorage` defaults and accessors.

use super::types::{KeyState, RetainedKeyIndex, RetainedKeyStorage, ShapeWord};
use ryo_table::Position;
use ryo_tree::KindBits;

#[test]
fn retained_key_index_starts_fresh_and_exposes_mutable_storage() {
    let mut index = RetainedKeyIndex::<Position, ShapeWord>::default();
    assert_eq!(
        index.storage().state,
        KeyState::Fresh,
        "default key index starts in Fresh state"
    );
    assert!(
        index.storage().words.is_empty(),
        "default key index holds no words"
    );
    index
        .storage_mut()
        .words
        .push(ShapeWord::Kind(KindBits::from(1_u16)));
    index.storage_mut().state = KeyState::Complete;
    assert_eq!(
        index.storage().words.len(),
        1_usize,
        "storage_mut mutation is visible through storage"
    );
    assert_eq!(
        index.storage().state,
        KeyState::Complete,
        "state update persists through storage"
    );
}

#[test]
fn retained_key_storage_default_is_empty_and_fresh() {
    let storage = RetainedKeyStorage::<Position, ShapeWord>::default();
    assert!(storage.classes.is_empty(), "classes start empty");
    assert!(storage.words.is_empty(), "words start empty");
    assert!(storage.records.is_empty(), "records start empty");
    assert!(storage.buckets.is_empty(), "buckets start empty");
    assert!(storage.scratch.is_empty(), "scratch starts empty");
    assert_eq!(storage.state, KeyState::Fresh, "storage starts fresh");
}
