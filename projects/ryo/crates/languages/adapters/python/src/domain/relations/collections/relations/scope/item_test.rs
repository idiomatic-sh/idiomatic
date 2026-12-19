//! Check `scope` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading::ScopeExpectedRow;
use crate::fixtures::{contracts, reading, relations};
use ryo_language::Scope;
use ryo_replay::{KeySlot, PointProbe};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("scope_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[(
                    "input.py",
                    include_str!("../../../../../../tests/fixtures/relations/scope/input.py"),
                )],
                relations::named("scope"),
            )
        },
        expect: Expect::Value(10),
    },
    Case {
        name: CaseName("module_encloses_itself"),
        word: Word::Succeeds,
        input: || {
            Source::Sample(
                "pass\n",
                reading::expected_rows(&[ScopeExpectedRow {
                    file: reading::file("item.py"),
                    parent: reading::node(0),
                    child: reading::node(0),
                    span: reading::span((1, 1), (2, 1)),
                }])
                .rows,
            )
        },
        expect: Expect::Value(1),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::scope::item::",
        stringify!(ScopeItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check_keys::<Scope>(&source, |path, text, key, position| {
        let slot = KeySlot::new(position.ordinal, position.count).expect("catalog key slot");
        point
            .verify_keyed_once(slot, || reader.keyed::<Scope>(path, text, key))
            .expect("one worker keyed fill")
    });
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<Scope>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
