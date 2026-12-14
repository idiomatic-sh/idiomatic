//! Check `compiler_feature` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use crate::fixtures::reading::{CompilerFeatureExpectedRow, expected_rows, file, name};
use crate::fixtures::relations;
use ryo_language::CompilerFeature;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("compiler_feature_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[
                    (
                        "disabled.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/compiler_feature/input.disabled.py"
                        ),
                    ),
                    (
                        "input.py",
                        include_str!(
                            "../../../../../../tests/fixtures/relations/compiler_feature/input.py"
                        ),
                    ),
                ],
                relations::named("compiler_feature"),
            )
        },
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("module_without_future_directive"),
        word: Word::Succeeds,
        input: || {
            Source::Sample(
                "pass",
                expected_rows(&[CompilerFeatureExpectedRow {
                    file: file("item.py"),
                    feature: name("python.future-annotations"),
                    enabled: false,
                }])
                .rows,
            )
        },
        expect: Expect::Value(1),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::compiler_feature::item::",
        stringify!(CompilerFeatureItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<CompilerFeature>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
