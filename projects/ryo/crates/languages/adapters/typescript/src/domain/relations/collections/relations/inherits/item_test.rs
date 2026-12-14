//! Check `inherits` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use crate::fixtures::reading::{InheritsExpectedRow, expected_rows};
use crate::fixtures::relations;
use ryo_language::{FactAnswer, FillExtent, Inherits};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("inherits_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.ts",
                include_str!("../../../../../../tests/fixtures/relations/inherits/input.ts"),
            )],
            expected: relations::named("inherits"),
        },
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("class_without_a_base"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "class Standalone {}")],
            expected: expected_rows::<InheritsExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::inherits::item::",
        stringify!(InheritsItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<Inherits>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    super::super::fixtures::contract::check_projection::<Inherits>(
        CASES,
        concat!(
            env!("CARGO_CRATE_NAME"),
            "::domain::name_facts::service::NameWriter.inherits_rows"
        ),
    );
    run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
