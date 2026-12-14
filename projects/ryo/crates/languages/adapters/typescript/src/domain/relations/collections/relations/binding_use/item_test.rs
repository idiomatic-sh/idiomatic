//! Check `binding_use` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use crate::fixtures::reading::{BindingUseExpectedRow, expected_rows};
use crate::fixtures::relations;
use ryo_language::{BindingUse, FactAnswer, FillExtent};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("binding_use_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.ts",
                include_str!("../../../../../../tests/fixtures/relations/binding_use/input.ts"),
            )],
            expected: relations::named("binding_use"),
        },
        expect: Expect::Value(6),
    },
    Case {
        name: CaseName("declaration_without_a_use"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "let pending;")],
            expected: expected_rows::<BindingUseExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::binding_use::item::",
        stringify!(BindingUseItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<BindingUse>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    super::super::fixtures::contract::check_projection::<BindingUse>(
        CASES,
        concat!(
            env!("CARGO_CRATE_NAME"),
            "::domain::bindings::service::BindingsService.indexed"
        ),
    );
    run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
