//! Check `string_literal` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::{StringLiteralExpectedRow, expected_rows};
use crate::fixtures::contracts::probe;
use crate::fixtures::relations;
use ryo_language::{FactAnswer, FillExtent, StringLiteral};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("string_literal_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.ts",
                include_str!("../../../../../../tests/fixtures/relations/string_literal/input.ts"),
            )],
            expected: relations::named("string_literal"),
        },
        expect: Expect::Value(3),
    },
    Case {
        name: CaseName("comment_text_is_not_a_string_literal"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "// \"hello\"")],
            expected: expected_rows::<StringLiteralExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::string_literal::item::",
        stringify!(StringLiteralItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<StringLiteral>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
