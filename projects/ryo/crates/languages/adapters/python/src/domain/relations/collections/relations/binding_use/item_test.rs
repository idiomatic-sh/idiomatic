//! Check `binding_use` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::{contracts, relations};
use ryo_language::BindingUse;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("binding_use_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[
                    (
                        "builtin.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/binding_use/input.builtin.py"
                        ),
                    ),
                    (
                        "input.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/binding_use/input.py"
                        ),
                    ),
                ],
                relations::named("binding_use"),
            )
        },
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("unused_declaration"),
        word: Word::Succeeds,
        input: || Source::Sample("x = 1", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::binding_use::item::",
        stringify!(BindingUseItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<BindingUse>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
