//! Check `constant_key` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check, check_keys};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use ryo_language::ConstantKey;

include!("../../../../../../tests/fixtures/relations/constant_key/expected.rs");

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("constant_key_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[(
                    "input.py",
                    include_str!(
                        "../../../../../../tests/fixtures/relations/constant_key/input.py"
                    ),
                )],
                expected(),
            )
        },
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("no_constants"),
        word: Word::Succeeds,
        input: || Source::Sample("pass", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::constant_key::item::",
        stringify!(ConstantKeyItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check_keys::<ConstantKey>(&source, |path, text, key, position| {
        let slot =
            ryo_replay::KeySlot::new(position.ordinal, position.count).expect("catalog key slot");
        point
            .verify_keyed_once(slot, || reader.keyed::<ConstantKey>(path, text, key))
            .expect("one worker keyed fill")
    });
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<ConstantKey>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
