//! Check `function` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use crate::fixtures::reading::{FunctionExpectedRow, expected_rows};
use crate::fixtures::relations;
use ryo_language::{FactAnswer, FillExtent, Function};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("function_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.tsx",
                include_str!("../../../../../../tests/fixtures/relations/function/input.tsx"),
            )],
            expected: relations::named("function"),
        },
        expect: Expect::Value(3),
    },
    Case {
        name: CaseName("class_without_methods_has_no_function"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "class Empty {}")],
            expected: expected_rows::<FunctionExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::function::item::",
        stringify!(FunctionItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<Function>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    super::super::fixtures::contract::check_projection::<Function>(
        CASES,
        concat!(
            env!("CARGO_CRATE_NAME"),
            "::domain::scopes::service::ScopeWriter.function_rows"
        ),
    );
    run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
