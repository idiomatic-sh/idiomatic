//! Classification, refusal and recovery against independently specified classes.
use super::interface::{ClassifyServicePort, KeyClassesServicePort};
use crate::author::concepts::keys;
use crate::author::concepts::keys::interface::KeysServicePort as _;
use crate::author::concepts::keys::types::{
    KeyBatch, KeyState, KeyStep, KeyWordPush, RetainedKeyIndex, StructuralKeySlot,
    StructuralKeySlots,
};
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_table::table::types::{Count, Position};
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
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

#[derive(Clone, Default)]
struct BatchProbe(Arc<AtomicUsize>);
impl Instruments for BatchProbe {
    type Start = PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        assert_eq!(
            point,
            instrumentation::point_literal(b"language.keys.classify")
        );
        point
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        assert_eq!(
            start,
            instrumentation::point_literal(b"language.keys.classify")
        );
        let [count] = counts else {
            panic!("missing key batch size")
        };
        assert_eq!(count.name, instrumentation::count_literal(b"elements"));
        let _previous = self.0.fetch_add(1, Ordering::SeqCst);
    }
    fn outcome(&self, _point: Self::Start, _outcome: OutcomeName) {}
}

#[test]
fn reverse_key_pass_keeps_collisions_distinct_and_clears_skipped_scratch() {
    let probe = BatchProbe::default();
    let worker = super::factory::new(probe.clone(), keys::factory::new(Off));

    let mut index = RetainedKeyIndex::default();
    let mut classes = StructuralKeySlots(vec![StructuralKeySlot::Class(Position::from(88))]);
    let mut visits = Vec::new();
    let answer = bind(&worker, &mut index, &mut classes, |at, index, assigned| {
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
            keys::factory::new(Off).push_key_word(index, Colliding(word)),
            KeyWordPush::Pushed
        );
        if raw == 2 {
            KeyStep::Skipped
        } else {
            KeyStep::Built
        }
    })
    .classify(Count::from(4_usize));
    assert_eq!(answer, KeyBatch::Complete);
    assert_eq!(visits, [3, 2, 1, 0]);
    assert_eq!(
        classes.0,
        [
            StructuralKeySlot::Class(Position::from(0)),
            StructuralKeySlot::Class(Position::from(3)),
            StructuralKeySlot::Skipped,
            StructuralKeySlot::Class(Position::from(3))
        ]
    );
    assert_eq!(probe.0.load(Ordering::SeqCst), 1);
}

#[test]
fn refused_key_pass_withholds_suffix_and_clears_on_the_next_empty_file() {
    let probe = BatchProbe::default();
    let worker = super::factory::new(probe.clone(), keys::factory::new(Off));

    let mut index = RetainedKeyIndex::<Position, u32>::default();
    let mut classes = StructuralKeySlots::default();
    let result = bind(&worker, &mut index, &mut classes, |at, _, _| {
        if u32::from(at) == 0 {
            KeyStep::Refused
        } else {
            KeyStep::Built
        }
    })
    .classify(Count::from(2_usize));
    assert_eq!(result, KeyBatch::Partial);
    assert_eq!(classes.0.len(), 0);
    assert_eq!(index.state, KeyState::Partial);
    check(&mut bind(&worker, &mut index, &mut classes, |_, _, _| {
        panic!("invalid size")
    }));
    assert_eq!(classes.0.len(), 0);
    assert_eq!(
        bind(&worker, &mut index, &mut classes, |_, _, _| panic!(
            "empty file"
        ))
        .classify(Count::from(0_usize)),
        KeyBatch::Complete
    );
    assert_eq!(classes.0.len(), 0);
    assert_eq!(index.records.len(), 0);
    assert_eq!(probe.0.load(Ordering::SeqCst), 3);
}

fn check(service: &mut impl ClassifyServicePort) {
    assert_eq!(service.classify(Count::from(usize::MAX)), KeyBatch::Partial);
}

fn bind<'a, S, Word, B>(
    worker: &'a S,
    index: &'a mut RetainedKeyIndex<Position, Word>,
    classes: &'a mut StructuralKeySlots,
    build: B,
) -> S::Session<'a, Word, B>
where
    S: KeyClassesServicePort,
    Word: Clone + Eq + Hash + 'a,
    B: FnMut(Position, &mut RetainedKeyIndex<Position, Word>, &[StructuralKeySlot]) -> KeyStep + 'a,
{
    S::Session::from((worker, index, classes, build))
}
