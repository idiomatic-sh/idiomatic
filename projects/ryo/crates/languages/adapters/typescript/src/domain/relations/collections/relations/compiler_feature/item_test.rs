//! Check `compiler_feature` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::{CompilerFeatureExpectedRow, expected_rows, file, name};
use crate::fixtures::contracts::probe;
use crate::fixtures::relations;
use ryo_language::{CompilerFeature, FactAnswer, FillExtent};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("compiler_feature_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[
                (
                    "input.cjs",
                    include_str!(
                        "../../../../../../tests/fixtures/relations/compiler_feature/input.cjs"
                    ),
                ),
                (
                    "input.js",
                    include_str!(
                        "../../../../../../tests/fixtures/relations/compiler_feature/input.js"
                    ),
                ),
                (
                    "input.jsx",
                    include_str!(
                        "../../../../../../tests/fixtures/relations/compiler_feature/input.jsx"
                    ),
                ),
                (
                    "input.mjs",
                    include_str!(
                        "../../../../../../tests/fixtures/relations/compiler_feature/input.mjs"
                    ),
                ),
                (
                    "input.ts",
                    include_str!(
                        "../../../../../../tests/fixtures/relations/compiler_feature/input.ts"
                    ),
                ),
            ],
            expected: relations::named("compiler_feature"),
        },
        expect: Expect::Value(5),
    },
    Case {
        name: CaseName("plain_javascript_disables_typescript_syntax"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.js", "void 0;")],
            expected: expected_rows::<CompilerFeatureExpectedRow>(&[CompilerFeatureExpectedRow {
                feature: name("typescript.syntax"),
                enabled: false,
                file: file("compiler_feature/boundary.js"),
            }]),
        },
        expect: Expect::Value(1),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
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
    run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
