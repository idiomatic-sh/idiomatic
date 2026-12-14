//! Check `flow_member` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::{FlowMemberExpectedRow, expected_rows, file, node, number};
use crate::fixtures::contracts::probe;
use crate::fixtures::relations;
use ryo_language::{FactAnswer, FillExtent, FlowMember};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("flow_member_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.ts",
                include_str!("../../../../../../tests/fixtures/relations/flow_member/input.ts"),
            )],
            expected: relations::named("flow_member"),
        },
        expect: Expect::Value(61),
    },
    Case {
        name: CaseName("empty_module_is_the_only_flow_member"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "// empty")],
            expected: expected_rows::<FlowMemberExpectedRow>(&[FlowMemberExpectedRow {
                node: node(0),
                block: number(1),
                file: file("flow_member/boundary.ts"),
            }]),
        },
        expect: Expect::Value(1),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::flow_member::item::",
        stringify!(FlowMemberItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<FlowMember>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
