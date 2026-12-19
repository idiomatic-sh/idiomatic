//! Check `annotates` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading::AnnotatesExpectedRow;
use crate::fixtures::{contracts, reading, relations};
use ryo_language::Annotates;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("annotates_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.ts",
                include_str!("../../../../../../tests/fixtures/relations/annotates/input.ts"),
            )],
            expected: relations::named("annotates"),
        },
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("inferred_binding_has_no_type_annotation"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "const flag = true;")],
            expected: reading::expected_rows::<AnnotatesExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::annotates::item::",
        stringify!(AnnotatesItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<Annotates>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    contract::check_projection::<Annotates>(
        CASES,
        concat!(
            env!("CARGO_CRATE_NAME"),
            "::domain::name_facts::service::NameWriter.annotates_rows"
        ),
    );
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
