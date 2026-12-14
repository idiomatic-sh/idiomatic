//! Check `lookup_scope` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check, check_keys};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use ryo_language::LookupScope;

include!("../../../../../../tests/fixtures/relations/lookup_scope/expected.rs");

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
                expected(),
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
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::lookup_scope::item::",
        stringify!(LookupScopeItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check_keys::<LookupScope>(&source, |path, text, key, position| {
        let slot =
            ryo_replay::KeySlot::new(position.ordinal, position.count).expect("catalog key slot");
        point
            .verify_keyed_once(slot, || reader.keyed::<LookupScope>(path, text, key))
            .expect("one worker keyed fill")
    });
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<LookupScope>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
