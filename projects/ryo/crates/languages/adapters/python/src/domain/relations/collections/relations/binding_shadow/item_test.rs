//! Check `binding_shadow` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::{contracts, relations};
use ryo_language::BindingShadow;
use ryo_replay::{KeySlot, PointProbe};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("binding_shadow_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[
                    (
                        "distinct.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/binding_shadow/input.distinct.py"
                        ),
                    ),
                    (
                        "input.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/binding_shadow/input.py"
                        ),
                    ),
                ],
                relations::named("binding_shadow"),
            )
        },
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("first_binding"),
        word: Word::Succeeds,
        input: || Source::Sample("x = 1", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::binding_shadow::item::",
        stringify!(BindingShadowItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check_keys::<BindingShadow>(&source, |path, text, key, position| {
        let slot = KeySlot::new(position.ordinal, position.count).expect("catalog key slot");
        point
            .verify_keyed_once(slot, || reader.keyed::<BindingShadow>(path, text, key))
            .expect("one worker keyed fill")
    });
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<BindingShadow>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
