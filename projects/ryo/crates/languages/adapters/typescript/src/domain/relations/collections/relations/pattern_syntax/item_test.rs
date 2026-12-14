//! Check `pattern_syntax` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use crate::fixtures::reading::{PatternSyntaxExpectedRow, expected_rows};
use crate::fixtures::relations;
use ryo_language::{FactAnswer, FillExtent, PatternSyntax};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("pattern_syntax_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.ts",
                include_str!("../../../../../../tests/fixtures/relations/pattern_syntax/input.ts"),
            )],
            expected: relations::named("pattern_syntax"),
        },
        expect: Expect::Value(49),
    },
    Case {
        name: CaseName("slashes_in_a_string_have_no_pattern_syntax"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "const text = \"/abc/\";")],
            expected: expected_rows::<PatternSyntaxExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::pattern_syntax::item::",
        stringify!(PatternSyntaxItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<PatternSyntax>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    super::super::fixtures::contract::check_projection::<PatternSyntax>(
        CASES,
        concat!(
            env!("CARGO_CRATE_NAME"),
            "::domain::patterns::service::PatternsService.pattern_syntax_rows"
        ),
    );
    run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
