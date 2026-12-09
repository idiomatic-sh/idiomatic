//! Unit tests for `KeysService`: deduplication, hash collisions, and capacity retention.

use super::interface::Keys as _;
use super::service::{KeysService, key_class_at};
use super::types::{KeyState, KeyWordPush, RetainedKeyIndex, ShapeWord};
use ryo_relations::Symbol;
use ryo_table::Position;

/// Test word whose values all share a hash digest to force collision chains.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Colliding(u32);

impl std::hash::Hash for Colliding {
    fn hash<H>(&self, _state: &mut H)
    where
        H: std::hash::Hasher,
    {
    }
}

#[test]
fn equal_keys_share_the_first_occurrence() {
    let mut index = RetainedKeyIndex::<Position, ShapeWord>::default();
    let mut observed = Vec::new();
    for (at, word) in [(2_u32, 1_u32), (6_u32, 2_u32), (9_u32, 1_u32)] {
        assert_eq!(
            KeysService.push_key_word(&mut index, ShapeWord::Identifier(Symbol::from(word))),
            KeyWordPush::Pushed,
            "pushing a word should succeed"
        );
        observed.push(KeysService.intern_key(&mut index, Position::from(at)));
    }
    assert_eq!(
        observed,
        vec![
            Position::from(2_u32),
            Position::from(6_u32),
            Position::from(2_u32),
        ],
        "equal keys resolve to the first representative"
    );
    assert_eq!(
        index.storage().records.len(),
        2_usize,
        "only distinct keys allocate records"
    );
}

#[test]
fn colliding_digests_stay_distinct_classes() {
    let mut index = RetainedKeyIndex::<Position, Colliding>::default();
    let mut observed = Vec::new();
    for (at, word) in [(2_u32, 10_u32), (5_u32, 11_u32), (8_u32, 10_u32)] {
        assert_eq!(
            KeysService.push_key_word(&mut index, Colliding(word)),
            KeyWordPush::Pushed,
            "pushing colliding word should succeed"
        );
        observed.push(KeysService.intern_key(&mut index, Position::from(at)));
    }
    assert_eq!(
        observed,
        vec![
            Position::from(2_u32),
            Position::from(5_u32),
            Position::from(2_u32),
        ],
        "collision chains compare full words"
    );
    assert_eq!(
        index.storage().records.len(),
        2_usize,
        "two distinct records exist in the collision chain"
    );
    assert_eq!(
        index.storage().buckets.len(),
        1_usize,
        "all colliding keys share one bucket"
    );
}

#[test]
fn clearing_empties_every_field_and_keeps_capacity() {
    let mut index = RetainedKeyIndex::<Position, ShapeWord>::default();
    index.storage_mut().classes = vec![None, Some(Position::from(1_u32))];
    assert_eq!(
        KeysService.push_key_word(&mut index, ShapeWord::Literal(Symbol::from(3_u32))),
        KeyWordPush::Pushed,
        "pushing literal word should succeed"
    );
    let _rep = KeysService.intern_key(&mut index, Position::from(1_u32));
    index.storage_mut().state = KeyState::Complete;
    let kept_capacity = index.storage().words.capacity();
    assert_eq!(
        key_class_at(&index, Position::from(1_u32)),
        Some(Position::from(1_u32)),
        "class is readable before clear"
    );
    KeysService.clear_keys(&mut index);
    assert_eq!(
        key_class_at(&index, Position::from(1_u32)),
        None,
        "class is absent after clear"
    );
    let storage = index.storage();
    assert!(storage.classes.is_empty(), "classes cleared");
    assert!(storage.words.is_empty(), "words cleared");
    assert!(storage.records.is_empty(), "records cleared");
    assert!(storage.buckets.is_empty(), "buckets cleared");
    assert!(storage.scratch.is_empty(), "scratch cleared");
    assert_eq!(storage.state, KeyState::Fresh, "state reset to Fresh");
    assert_eq!(
        storage.words.capacity(),
        kept_capacity,
        "retained capacity is preserved"
    );
}

#[test]
fn intern_key_clears_scratch_between_public_trait_calls() {
    let mut index = RetainedKeyIndex::<Position, ShapeWord>::default();
    let word_a = ShapeWord::Identifier(Symbol::from(10_u32));
    let word_b = ShapeWord::Identifier(Symbol::from(20_u32));

    assert_eq!(
        KeysService.push_key_word(&mut index, word_a),
        KeyWordPush::Pushed,
        "first push of word A succeeds"
    );
    assert_eq!(
        KeysService.intern_key(&mut index, Position::from(0_u32)),
        Position::from(0_u32),
        "first key interns to position 0"
    );

    assert_eq!(
        KeysService.push_key_word(&mut index, word_b),
        KeyWordPush::Pushed,
        "push of word B succeeds after intern_key clears scratch"
    );
    assert_eq!(
        KeysService.intern_key(&mut index, Position::from(1_u32)),
        Position::from(1_u32),
        "second distinct key interns to position 1"
    );

    assert_eq!(
        KeysService.push_key_word(&mut index, word_a),
        KeyWordPush::Pushed,
        "second push of word A succeeds"
    );
    assert_eq!(
        KeysService.intern_key(&mut index, Position::from(2_u32)),
        Position::from(0_u32),
        "repeated word A matches position 0 without manual scratch clearing"
    );

    let empty_first = KeysService.intern_key(&mut index, Position::from(3_u32));
    let empty_second = KeysService.intern_key(&mut index, Position::from(4_u32));
    assert_eq!(
        empty_first,
        Position::from(3_u32),
        "empty key interns to its first position"
    );
    assert_eq!(
        empty_second,
        Position::from(3_u32),
        "subsequent empty key resolves to first empty representative"
    );
}
