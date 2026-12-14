//! Check `flow_edge` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::{FlowEdgeExpectedRow, expected_rows, file, name, number};
use crate::fixtures::contracts::probe;
use crate::fixtures::relations;
use ryo_language::{FactAnswer, FillExtent, FlowEdge};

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
            expected: expected_rows::<FlowEdgeExpectedRow>(&[FlowEdgeExpectedRow {
                source: number(1),
                target: number(0),
                edge_kind: name("error-implicit"),
                ordinal: number(0),
                file: file("flow_edge/boundary.ts"),
            }]),
        },
        expect: Expect::Value(1),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::flow_edge::item::",
        stringify!(FlowEdgeItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<FlowEdge>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
