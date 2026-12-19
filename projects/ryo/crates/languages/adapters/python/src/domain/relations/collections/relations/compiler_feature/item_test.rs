//! Check `compiler_feature` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading::CompilerFeatureExpectedRow;
use crate::fixtures::{contracts, reading, relations};
use ryo_language::CompilerFeature;
use ryo_replay::PointProbe;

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
                reading::expected_rows(&[CompilerFeatureExpectedRow {
                    file: reading::file("item.py"),
                    feature: reading::name("python.future-annotations"),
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
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::compiler_feature::item::",
        stringify!(CompilerFeatureItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<CompilerFeature>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
