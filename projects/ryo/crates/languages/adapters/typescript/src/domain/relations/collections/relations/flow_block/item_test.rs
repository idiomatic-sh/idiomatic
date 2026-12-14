//! Check `flow_block` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use ryo_language::{FactAnswer, FillExtent, FlowBlock};

include!("../../../../../../tests/fixtures/relations/flow_block/expected.rs");

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("flow_block_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[
                (
                    "input.js",
                    include_str!("../../../../../../tests/fixtures/relations/flow_block/input.js"),
                ),
                (
                    "input.ts",
                    include_str!("../../../../../../tests/fixtures/relations/flow_block/input.ts"),
                ),
            ],
            expected: expected(),
        },
        expect: Expect::Value(74),
    },
    Case {
        name: CaseName("empty_module_keeps_its_entry_and_error_blocks"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "// empty")],
            expected: expected_rows::<FlowBlockExpectedRow>(&[
                FlowBlockExpectedRow {
                    block: number(0),
                    reachable: true,
                    live: true,
                    implicit_return: false,
                    file: file("flow_block/boundary.ts"),
                },
                FlowBlockExpectedRow {
                    block: number(1),
                    reachable: true,
                    live: true,
                    implicit_return: false,
                    file: file("flow_block/boundary.ts"),
                },
            ]),
        },
        expect: Expect::Value(2),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let reader = probe();
    check(source, |path, text| reader.reading::<FlowBlock>(path, text))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
