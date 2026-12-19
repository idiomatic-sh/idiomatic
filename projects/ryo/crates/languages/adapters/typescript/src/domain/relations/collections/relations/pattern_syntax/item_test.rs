//! Check `pattern_syntax` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading::PatternSyntaxExpectedRow;
use crate::fixtures::{contracts, reading, relations};
use ryo_language::PatternSyntax;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_replay::PointProbe;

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
            expected: reading::expected_rows::<PatternSyntaxExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::pattern_syntax::item::",
        stringify!(PatternSyntaxItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<PatternSyntax>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    contract::check_projection::<PatternSyntax>(
        CASES,
        concat!(
            env!("CARGO_CRATE_NAME"),
            "::domain::patterns::service::PatternsService.pattern_syntax_rows"
        ),
    );
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
