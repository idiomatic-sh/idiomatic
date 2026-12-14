//! Check `scope` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use crate::fixtures::reading::{ScopeExpectedRow, expected_rows, file, node, span};
use crate::fixtures::relations;
use ryo_language::{FactAnswer, FillExtent, Scope};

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
            expected: expected_rows::<ScopeExpectedRow>(&[ScopeExpectedRow {
                parent: node(0),
                child: node(0),
                span: span((1, 1), (1, 2)),
                file: file("scope/boundary.ts"),
            }]),
        },
        expect: Expect::Value(1),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::scope::item::",
        stringify!(ScopeItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<Scope>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    super::super::fixtures::contract::check_projection::<Scope>(
        CASES,
        concat!(
            env!("CARGO_CRATE_NAME"),
            "::domain::scopes::service::ScopeWriter.scope_rows"
        ),
    );
    run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
