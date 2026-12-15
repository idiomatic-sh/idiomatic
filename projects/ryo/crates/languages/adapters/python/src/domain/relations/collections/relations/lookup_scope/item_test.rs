//! Check `lookup_scope` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::{contracts, relations};
use ryo_language::LookupScope;
use ryo_replay::{KeySlot, PointProbe};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("lookup_scope_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[
                    (
                        "class.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/lookup_scope/input.class.py"
                        ),
                    ),
                    (
                        "comprehension.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/lookup_scope/input.comprehension.py"
                        ),
                    ),
                    (
                        "global.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/lookup_scope/input.global.py"
                        ),
                    ),
                    (
                        "nested-global.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/lookup_scope/input.nested-global.py"
                        ),
                    ),
                    (
                        "input.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/lookup_scope/input.py"
                        ),
                    ),
                    (
                        "type-parameter.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/lookup_scope/input.type-parameter.py"
                        ),
                    ),
                ],
                relations::named("lookup_scope"),
            )
        },
        expect: Expect::Value(20),
    },
    Case {
        name: CaseName("no_lookup"),
        word: Word::Succeeds,
        input: || Source::Sample("pass", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::lookup_scope::item::",
        stringify!(LookupScopeItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check_keys::<LookupScope>(&source, |path, text, key, position| {
        let slot = KeySlot::new(position.ordinal, position.count).expect("catalog key slot");
        point
            .verify_keyed_once(slot, || reader.keyed::<LookupScope>(path, text, key))
            .expect("one worker keyed fill")
    });
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<LookupScope>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
