//! Check `flow_edge` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading::FlowEdgeExpectedRow;
use crate::fixtures::{contracts, reading, relations};
use ryo_language::FlowEdge;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("flow_edge_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.ts",
                include_str!("../../../../../../tests/fixtures/relations/flow_edge/input.ts"),
            )],
            expected: relations::named("flow_edge"),
        },
        expect: Expect::Value(63),
    },
    Case {
        name: CaseName("empty_module_has_only_the_implicit_error_edge"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "// empty")],
            expected: reading::expected_rows::<FlowEdgeExpectedRow>(&[FlowEdgeExpectedRow {
                source: reading::number(1),
                target: reading::number(0),
                edge_kind: reading::name("error-implicit"),
                ordinal: reading::number(0),
                file: reading::file("flow_edge/boundary.ts"),
            }]),
        },
        expect: Expect::Value(1),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::flow_edge::item::",
        stringify!(FlowEdgeItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<FlowEdge>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
