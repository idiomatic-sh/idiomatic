//! Check `pattern_child` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading::PatternChildExpectedRow;
use crate::fixtures::{contracts, reading, relations};
use ryo_language::PatternChild;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("pattern_child_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.ts",
                include_str!("../../../../../../tests/fixtures/relations/pattern_child/input.ts"),
            )],
            expected: relations::named("pattern_child"),
        },
        expect: Expect::Value(8),
    },
    Case {
        name: CaseName("division_has_no_pattern_children"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "left / right;")],
            expected: reading::expected_rows::<PatternChildExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::pattern_child::item::",
        stringify!(PatternChildItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<PatternChild>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    contract::check_projection::<PatternChild>(
        CASES,
        concat!(
            env!("CARGO_CRATE_NAME"),
            "::domain::patterns::service::PatternsService.pattern_child_rows"
        ),
    );
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
