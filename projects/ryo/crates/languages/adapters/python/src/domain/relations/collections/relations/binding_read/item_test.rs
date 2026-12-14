//! Check `binding_read` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check, check_keys};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use ryo_language::BindingRead;

include!("../../../../../../tests/fixtures/relations/binding_read/expected.rs");

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("binding_read_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[
                    (
                        "aiter.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/binding_read/input.aiter.py"
                        ),
                    ),
                    (
                        "input.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/binding_read/input.py"
                        ),
                    ),
                ],
                expected(),
            )
        },
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("no_names"),
        word: Word::Succeeds,
        input: || Source::Sample("pass", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::binding_read::item::",
        stringify!(BindingReadItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check_keys::<BindingRead>(&source, |path, text, key, position| {
        let slot =
            ryo_replay::KeySlot::new(position.ordinal, position.count).expect("catalog key slot");
        point
            .verify_keyed_once(slot, || reader.keyed::<BindingRead>(path, text, key))
            .expect("one worker keyed fill")
    });
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<BindingRead>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
