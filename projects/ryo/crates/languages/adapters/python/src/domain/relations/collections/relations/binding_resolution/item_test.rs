//! Check `binding_resolution` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use ryo_language::BindingResolution;

include!("../../../../../../tests/fixtures/relations/binding_resolution/expected.rs");

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("binding_resolution_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[
                    (
                        "c2.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/binding_resolution/input.c2.py"
                        ),
                    ),
                    (
                        "c3-conditional-delete.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/binding_resolution/input.c3-conditional-delete.py"
                        ),
                    ),
                    (
                        "c3-delete.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/binding_resolution/input.c3-delete.py"
                        ),
                    ),
                    (
                        "c3-routed.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/binding_resolution/input.c3-routed.py"
                        ),
                    ),
                    (
                        "c3.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/binding_resolution/input.c3.py"
                        ),
                    ),
                    (
                        "c5-method.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/binding_resolution/input.c5-method.py"
                        ),
                    ),
                    (
                        "c5-outside.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/binding_resolution/input.c5-outside.py"
                        ),
                    ),
                    (
                        "c6.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/binding_resolution/input.c6.py"
                        ),
                    ),
                    (
                        "c8.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/binding_resolution/input.c8.py"
                        ),
                    ),
                    (
                        "c9.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/binding_resolution/input.c9.py"
                        ),
                    ),
                    (
                        "input.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/binding_resolution/input.py"
                        ),
                    ),
                ],
                expected(),
            )
        },
        expect: Expect::Value(17),
    },
    Case {
        name: CaseName("no_references"),
        word: Word::Succeeds,
        input: || Source::Sample("pass", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::binding_resolution::item::",
        stringify!(BindingResolutionItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<BindingResolution>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
