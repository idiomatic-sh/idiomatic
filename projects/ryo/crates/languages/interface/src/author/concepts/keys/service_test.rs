//! Unit tests for `KeysService`: deduplication, hash collisions, and capacity retention.
use super::interface::KeysServicePort;

use super::types::{
    InternedKey, KeyDigest, KeyState, KeyTextSymbol, KeyWordPush, RetainedKeyIndex, ShapeWord,
};
use instrumentation::Off;
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::{Count, NameText, Position};
use std::hash::{Hash, Hasher};

/// Test word whose values all share a hash digest to force collision chains.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Colliding(u32);

impl Hash for Colliding {
    fn hash<H>(&self, _state: &mut H)
    where
        H: Hasher,
    {
    }
}

#[test]
fn equal_keys_share_the_first_occurrence() {
    check(&super::factory::new(Off));
}
fn check(service: &impl KeysServicePort) {
    let mut index = RetainedKeyIndex::<Position, ShapeWord>::default();
    let mut observed = Vec::new();
    for (at, word) in [(2_u32, 1_u32), (6_u32, 2_u32), (9_u32, 1_u32)] {
        assert_eq!(
            service.push_key_word(&mut index, ShapeWord::Identifier(Symbol::from(word))),
            KeyWordPush::Pushed,
            "pushing a word should succeed"
        );
        observed.push(service.intern_key(&mut index, Position::from(at)));
    }
    assert_eq!(
        observed,
        vec![
            InternedKey::Representative(Position::from(2_u32)),
            InternedKey::Representative(Position::from(6_u32)),
            InternedKey::Representative(Position::from(2_u32)),
        ],
        "equal keys resolve to the first representative"
    );
    assert_eq!(
        index.records.len(),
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
            super::factory::new(Off).push_key_word(&mut index, Colliding(word)),
            KeyWordPush::Pushed,
            "pushing colliding word should succeed"
        );
        observed.push(super::factory::new(Off).intern_key(&mut index, Position::from(at)));
    }
    assert_eq!(
        observed,
        vec![
            InternedKey::Representative(Position::from(2_u32)),
            InternedKey::Representative(Position::from(5_u32)),
            InternedKey::Representative(Position::from(2_u32)),
        ],
        "collision chains compare full words"
    );
    assert_eq!(
        index.records.len(),
        2_usize,
        "two distinct records exist in the collision chain"
    );
    assert_eq!(
        index.buckets.len(),
        2_usize,
        "each distinct key occupies its own slot even on hash collision"
    );
}

#[test]
fn clearing_empties_every_field_and_keeps_capacity() {
    let mut index = RetainedKeyIndex::<Position, ShapeWord> {
        classes: vec![None, Some(Position::from(1_u32))],
        ..RetainedKeyIndex::default()
    };
    assert_eq!(
        super::factory::new(Off).push_key_word(&mut index, ShapeWord::Literal(Symbol::from(3_u32))),
        KeyWordPush::Pushed,
        "pushing literal word should succeed"
    );
    let _rep = super::factory::new(Off).intern_key(&mut index, Position::from(1_u32));
    index.state = KeyState::Complete;
    let kept_capacity = index.words.capacity();
    assert_eq!(
        index.classes.get(1).copied().flatten(),
        Some(Position::from(1_u32)),
        "class is readable before clear"
    );
    super::factory::new(Off).clear_keys(&mut index);
    assert_eq!(
        index.classes.get(1).copied().flatten(),
        None,
        "class is absent after clear"
    );
    assert!(index.classes.is_empty(), "classes cleared");
    assert!(index.words.is_empty(), "words cleared");
    assert!(index.records.is_empty(), "records cleared");
    assert!(index.buckets.is_empty(), "buckets cleared");
    assert!(index.scratch.is_empty(), "scratch cleared");
    assert_eq!(index.state, KeyState::Fresh, "state reset to Fresh");
    assert_eq!(
        index.words.capacity(),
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
        super::factory::new(Off).push_key_word(&mut index, word_a),
        KeyWordPush::Pushed,
        "first push of word A succeeds"
    );
    assert_eq!(
        super::factory::new(Off).intern_key(&mut index, Position::from(0_u32)),
        InternedKey::Representative(Position::from(0_u32)),
        "first key interns to position 0"
    );

    assert_eq!(
        super::factory::new(Off).push_key_word(&mut index, word_b),
        KeyWordPush::Pushed,
        "push of word B succeeds after intern_key clears scratch"
    );
    assert_eq!(
        super::factory::new(Off).intern_key(&mut index, Position::from(1_u32)),
        InternedKey::Representative(Position::from(1_u32)),
        "second distinct key interns to position 1"
    );

    assert_eq!(
        super::factory::new(Off).push_key_word(&mut index, word_a),
        KeyWordPush::Pushed,
        "second push of word A succeeds"
    );
    assert_eq!(
        super::factory::new(Off).intern_key(&mut index, Position::from(2_u32)),
        InternedKey::Representative(Position::from(0_u32)),
        "repeated word A matches position 0 without manual scratch clearing"
    );

    let empty_first = super::factory::new(Off).intern_key(&mut index, Position::from(3_u32));
    let empty_second = super::factory::new(Off).intern_key(&mut index, Position::from(4_u32));
    assert_eq!(
        empty_first,
        InternedKey::Representative(Position::from(3_u32)),
        "empty key interns to its first position"
    );
    assert_eq!(
        empty_second,
        InternedKey::Representative(Position::from(3_u32)),
        "subsequent empty key resolves to first empty representative"
    );
}

#[test]
fn refused_arena_reservation_cannot_publish_a_fabricated_representative() {
    let mut index = RetainedKeyIndex::<Position, u32>::default();
    let at = Position::from(47_u32);
    index.scratch.push(9);
    let representative =
        super::service::reserve_for_test(&mut index, at, KeyDigest(5), Count::from(usize::MAX));
    assert_eq!(index.state, KeyState::Partial);
    assert_eq!(index.records.len(), 0);
    assert_eq!(index.words.len(), 0);
    assert_eq!(index.buckets.len(), 0);
    assert_eq!(index.scratch.len(), 0);
    assert_eq!(
        representative,
        InternedKey::Refused,
        "a failed insertion did not retain a representative"
    );
    assert_eq!(
        super::factory::new(Off).push_key_word(&mut index, 9),
        KeyWordPush::IndexPartial
    );
    assert_eq!(
        super::factory::new(Off).intern_key(&mut index, at),
        InternedKey::Refused
    );
    super::factory::new(Off).clear_keys(&mut index);
    assert_eq!(
        super::factory::new(Off).push_key_word(&mut index, 9),
        KeyWordPush::Pushed
    );
    assert_eq!(
        super::factory::new(Off).intern_key(&mut index, at),
        InternedKey::Representative(at)
    );
}

#[test]
fn recycle_shape_keys_parks_cleared_buffers_for_take_shape_keys() {
    let keys = super::factory::new(Off);
    let peer = keys.clone();
    let mut index = keys.take_shape_keys();
    assert_eq!(index.classes.capacity(), 0_usize);

    index.classes.push(Some(Position::from(0_u32)));
    assert_eq!(
        keys.push_key_word(&mut index, ShapeWord::Literal(Symbol::from(7_u32))),
        KeyWordPush::Pushed
    );
    assert_eq!(
        keys.intern_key(&mut index, Position::from(0_u32)),
        InternedKey::Representative(Position::from(0_u32))
    );
    index.state = KeyState::Complete;
    let classes_ptr = index.classes.as_ptr();
    let words_ptr = index.words.as_ptr();
    let records_ptr = index.records.as_ptr();
    let scratch_ptr = index.scratch.as_ptr();
    let buckets_cap = index.buckets.capacity();

    keys.recycle_shape_keys(index);

    let reused = peer.take_shape_keys();
    assert_eq!(reused.classes.len(), 0_usize);
    assert_eq!(reused.words.len(), 0_usize);
    assert_eq!(reused.records.len(), 0_usize);
    assert_eq!(reused.buckets.len(), 0_usize);
    assert_eq!(reused.scratch.len(), 0_usize);
    assert_eq!(reused.state, KeyState::Fresh);
    assert_eq!(reused.classes.as_ptr(), classes_ptr);
    assert_eq!(reused.words.as_ptr(), words_ptr);
    assert_eq!(reused.records.as_ptr(), records_ptr);
    assert_eq!(reused.scratch.as_ptr(), scratch_ptr);
    assert_eq!(reused.buckets.capacity(), buckets_cap);

    let empty = peer.take_shape_keys();
    assert_eq!(empty.classes.capacity(), 0_usize);
}

#[test]
fn recycle_shape_keys_retains_multiple_worker_spares_up_to_cap() {
    let keys = super::factory::new(Off);
    let peers: Vec<_> = std::iter::repeat_with(|| keys.clone())
        .take(18_usize)
        .collect();
    let mut active: Vec<_> = peers.iter().map(KeysServicePort::take_shape_keys).collect();
    let mut parked_ptrs = Vec::new();
    for (slot, index) in active.iter_mut().enumerate() {
        index.classes.push(Some(Position::from(
            u32::try_from(slot).unwrap_or(u32::MAX),
        )));
        parked_ptrs.push(index.classes.as_ptr());
    }
    for (peer, index) in peers.iter().zip(active) {
        peer.recycle_shape_keys(index);
    }

    let mut popped_ptrs = Vec::new();
    for _ in 0_usize..16_usize {
        let reused = keys.take_shape_keys();
        assert!(reused.classes.capacity() > 0_usize);
        popped_ptrs.push(reused.classes.as_ptr());
    }
    popped_ptrs.reverse();
    assert_eq!(
        popped_ptrs,
        parked_ptrs[..16_usize],
        "pool retains the first 16 recycled buffers and drops excess above cap"
    );
    assert_eq!(
        keys.take_shape_keys().classes.capacity(),
        0_usize,
        "17th pop falls back to a fresh empty index"
    );
}

#[test]
fn intern_key_text_packs_short_strings_inline_and_deduplicates_longer_strings() {
    let keys = super::factory::new(Off);
    let mut index = RetainedKeyIndex::<Position, ShapeWord>::default();

    let empty = keys.intern_key_text(&mut index, NameText::from(""));
    let one_a = keys.intern_key_text(&mut index, NameText::from("a"));
    let one_b = keys.intern_key_text(&mut index, NameText::from("b"));
    let two_eq = keys.intern_key_text(&mut index, NameText::from("=="));
    let three_eq = keys.intern_key_text(&mut index, NameText::from("==="));
    assert!(matches!(empty, KeyTextSymbol::Interned(_)));
    assert_eq!(one_a, keys.intern_key_text(&mut index, NameText::from("a")));
    assert_ne!(empty, one_a);
    assert_ne!(one_a, one_b);
    assert_ne!(two_eq, three_eq);
    assert!(
        index.texts.entries.is_empty(),
        "0..=3 byte strings pack inline without pooling"
    );

    let alpha_first = keys.intern_key_text(&mut index, NameText::from("alpha"));
    let beta = keys.intern_key_text(&mut index, NameText::from("beta"));
    let alpha_second = keys.intern_key_text(&mut index, NameText::from("alpha"));
    assert_eq!(alpha_first, alpha_second);
    assert_ne!(alpha_first, beta);
    assert_ne!(alpha_first, one_a);
    assert_eq!(index.texts.entries.len(), 2_usize);

    let retained_bytes_cap = index.texts.bytes.capacity();
    keys.clear_keys(&mut index);
    assert_eq!(index.texts.entries.len(), 0_usize);
    assert_eq!(index.texts.bytes.len(), 0_usize);
    assert_eq!(index.texts.table.len(), 0_usize);
    assert_eq!(index.texts.bytes.capacity(), retained_bytes_cap);
}
