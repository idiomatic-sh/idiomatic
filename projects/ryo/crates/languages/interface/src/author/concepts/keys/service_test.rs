//! Unit tests for `KeysService`: deduplication, hash collisions, and capacity retention.

use super::interface::Keys as _;
use super::service::{KeysService, key_class_at};
use super::types::{InternedKey, KeyState, KeyWordPush, RetainedKeyIndex, ShapeWord};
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
            KeysService.push_key_word(&mut index, Colliding(word)),
            KeyWordPush::Pushed,
            "pushing colliding word should succeed"
        );
        observed.push(KeysService.intern_key(&mut index, Position::from(at)));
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
        1_usize,
        "all colliding keys share one bucket"
    );
}

#[test]
fn clearing_empties_every_field_and_keeps_capacity() {
    let mut index = RetainedKeyIndex::<Position, ShapeWord> {
        classes: vec![None, Some(Position::from(1_u32))],
        ..RetainedKeyIndex::default()
    };
    assert_eq!(
        KeysService.push_key_word(&mut index, ShapeWord::Literal(Symbol::from(3_u32))),
        KeyWordPush::Pushed,
        "pushing literal word should succeed"
    );
    let _rep = KeysService.intern_key(&mut index, Position::from(1_u32));
    index.state = KeyState::Complete;
    let kept_capacity = index.words.capacity();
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
        KeysService.push_key_word(&mut index, word_a),
        KeyWordPush::Pushed,
        "first push of word A succeeds"
    );
    assert_eq!(
        KeysService.intern_key(&mut index, Position::from(0_u32)),
        InternedKey::Representative(Position::from(0_u32)),
        "first key interns to position 0"
    );

    assert_eq!(
        KeysService.push_key_word(&mut index, word_b),
        KeyWordPush::Pushed,
        "push of word B succeeds after intern_key clears scratch"
    );
    assert_eq!(
        KeysService.intern_key(&mut index, Position::from(1_u32)),
        InternedKey::Representative(Position::from(1_u32)),
        "second distinct key interns to position 1"
    );

    assert_eq!(
        KeysService.push_key_word(&mut index, word_a),
        KeyWordPush::Pushed,
        "second push of word A succeeds"
    );
    assert_eq!(
        KeysService.intern_key(&mut index, Position::from(2_u32)),
        InternedKey::Representative(Position::from(0_u32)),
        "repeated word A matches position 0 without manual scratch clearing"
    );

    let empty_first = KeysService.intern_key(&mut index, Position::from(3_u32));
    let empty_second = KeysService.intern_key(&mut index, Position::from(4_u32));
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
    let representative = super::service::retain_distinct(
        &mut index,
        at,
        super::types::KeyDigest(5),
        Count::from(usize::MAX),
    );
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
        KeysService.push_key_word(&mut index, 9),
        KeyWordPush::IndexPartial
    );
    assert_eq!(KeysService.intern_key(&mut index, at), InternedKey::Refused);
    KeysService.clear_keys(&mut index);
    assert_eq!(
        KeysService.push_key_word(&mut index, 9),
        KeyWordPush::Pushed
    );
    assert_eq!(
        KeysService.intern_key(&mut index, at),
        InternedKey::Representative(at)
    );
}

use super::{
    interface::KeyBatches as _,
    service::KeyBatchService,
    types::{KeyBatch, KeyStep, StructuralKeySlot},
};
use ryo_table::Count;

#[derive(Clone, Default)]
struct BatchProbe(std::sync::Arc<std::sync::atomic::AtomicUsize>);
impl instrumentation::Instruments for BatchProbe {
    type Start = instrumentation::PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        assert_eq!(
            point,
            instrumentation::point_literal(b"language.keys.classify")
        );
        point
    }
    fn leave(&self, start: Self::Start, counts: &[instrumentation::MeasurementCount]) {
        assert_eq!(
            start,
            instrumentation::point_literal(b"language.keys.classify")
        );
        let [count] = counts else {
            panic!("missing key batch size")
        };
        assert_eq!(count.name, instrumentation::count_literal(b"elements"));
        let _previous = self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
    fn outcome(&self, _point: Self::Start, _outcome: instrumentation::OutcomeName) {}
}

#[test]
fn reverse_key_pass_keeps_collisions_distinct_and_clears_skipped_scratch() {
    let probe = BatchProbe::default();
    let service = KeyBatchService::new(KeysService, probe.clone());
    let mut index = RetainedKeyIndex::default();
    let mut classes = vec![StructuralKeySlot::Class(Position::from(88))];
    let mut visits = Vec::new();
    let answer = service.classify(
        &mut index,
        &mut classes,
        Count::from(4_usize),
        |at, index, assigned| {
            let raw = u32::from(at);
            visits.push(raw);
            if raw == 0 {
                assert_eq!(
                    assigned.get(1),
                    Some(&StructuralKeySlot::Class(Position::from(3)))
                );
            }
            let word = if raw == 0 { 2 } else { 1 };
            assert_eq!(
                service.push_key_word(index, Colliding(word)),
                KeyWordPush::Pushed
            );
            if raw == 2 {
                KeyStep::Skipped
            } else {
                KeyStep::Built
            }
        },
    );
    assert_eq!(answer, KeyBatch::Complete);
    assert_eq!(visits, [3, 2, 1, 0]);
    assert_eq!(
        classes,
        [
            StructuralKeySlot::Class(Position::from(0)),
            StructuralKeySlot::Class(Position::from(3)),
            StructuralKeySlot::Skipped,
            StructuralKeySlot::Class(Position::from(3))
        ]
    );
    assert_eq!(probe.0.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn refused_key_pass_withholds_suffix_and_clears_on_the_next_empty_file() {
    let probe = BatchProbe::default();
    let service = KeyBatchService::new(KeysService, probe.clone());
    let mut index = RetainedKeyIndex::<Position, u32>::default();
    let mut classes = Vec::new();
    let result = service.classify(
        &mut index,
        &mut classes,
        Count::from(2_usize),
        |at, _, _| {
            if u32::from(at) == 0 {
                KeyStep::Refused
            } else {
                KeyStep::Built
            }
        },
    );
    assert_eq!(result, KeyBatch::Partial);
    assert_eq!(classes.len(), 0);
    assert_eq!(index.state, KeyState::Partial);
    assert_eq!(
        service.classify(
            &mut index,
            &mut classes,
            Count::from(usize::MAX),
            |_, _, _| panic!("invalid size")
        ),
        KeyBatch::Partial
    );
    assert_eq!(classes.len(), 0);
    assert_eq!(
        service.classify(
            &mut index,
            &mut classes,
            Count::from(0_usize),
            |_, _, _| panic!("empty file")
        ),
        KeyBatch::Complete
    );
    assert_eq!(classes.len(), 0);
    assert_eq!(index.records.len(), 0);
    assert_eq!(probe.0.load(std::sync::atomic::Ordering::SeqCst), 3);
}

/// A policy that refuses the second position after accepting the suffix.
struct RefuseFirst;

impl super::interface::Keys for RefuseFirst {
    fn clear_keys<Class, Word>(&self, index: &mut RetainedKeyIndex<Class, Word>) {
        KeysService.clear_keys(index);
    }

    fn intern_key<Class, Word>(
        &self,
        index: &mut RetainedKeyIndex<Class, Word>,
        at: Position,
    ) -> InternedKey
    where
        Word: std::hash::Hash + Eq + Clone,
    {
        if u32::from(at) == 0 {
            InternedKey::Refused
        } else {
            KeysService.intern_key(index, at)
        }
    }

    fn push_key_word<Class, Word>(
        &self,
        index: &mut RetainedKeyIndex<Class, Word>,
        word: Word,
    ) -> KeyWordPush {
        KeysService.push_key_word(index, word)
    }
}

#[test]
fn selected_key_policy_can_refuse_after_a_published_suffix() {
    let probe = BatchProbe::default();
    let service = KeyBatchService::new(RefuseFirst, probe.clone());
    let mut index = RetainedKeyIndex::<Position, u32>::default();
    let mut classes = Vec::new();
    let answer = service.classify(
        &mut index,
        &mut classes,
        Count::from(2_usize),
        |at, index, assigned| {
            if u32::from(at) == 0 {
                assert_eq!(
                    assigned.get(1),
                    Some(&StructuralKeySlot::Class(Position::from(1)))
                );
            }
            assert_eq!(
                service.push_key_word(index, u32::from(at)),
                KeyWordPush::Pushed
            );
            KeyStep::Built
        },
    );
    assert_eq!(answer, KeyBatch::Partial);
    assert_eq!(classes.len(), 0);
    assert_eq!(index.state, KeyState::Partial);
    assert_eq!(probe.0.load(std::sync::atomic::Ordering::SeqCst), 1);
}
