//! Check `scope` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading::ScopeExpectedRow;
use crate::fixtures::{contracts, reading, relations};
use ryo_language::Scope;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("scope_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.ts",
                include_str!("../../../../../../tests/fixtures/relations/scope/input.ts"),
            )],
            expected: relations::named("scope"),
        },
        expect: Expect::Value(3),
    },
    Case {
        name: CaseName("empty_statement_keeps_only_the_module_scope"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", ";")],
            expected: reading::expected_rows::<ScopeExpectedRow>(&[ScopeExpectedRow {
                parent: reading::node(0),
                child: reading::node(0),
                span: reading::span((1, 1), (1, 2)),
                file: reading::file("scope/boundary.ts"),
            }]),
        },
        expect: Expect::Value(1),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::scope::item::",
        stringify!(ScopeItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<Scope>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    contract::check_projection::<Scope>(
        CASES,
        concat!(
            env!("CARGO_CRATE_NAME"),
            "::domain::scopes::service::ScopeWriter.scope_rows"
        ),
    );
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
