//! Check `flow_block` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading::FlowBlockExpectedRow;
use crate::fixtures::{contracts, reading, relations};
use ryo_language::FlowBlock;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_replay::PointProbe;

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
            expected: relations::named("flow_block"),
        },
        expect: Expect::Value(74),
    },
    Case {
        name: CaseName("empty_module_keeps_its_entry_and_error_blocks"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "// empty")],
            expected: reading::expected_rows::<FlowBlockExpectedRow>(&[
                FlowBlockExpectedRow {
                    block: reading::number(0),
                    reachable: true,
                    live: true,
                    implicit_return: false,
                    file: reading::file("flow_block/boundary.ts"),
                },
                FlowBlockExpectedRow {
                    block: reading::number(1),
                    reachable: true,
                    live: true,
                    implicit_return: false,
                    file: reading::file("flow_block/boundary.ts"),
                },
            ]),
        },
        expect: Expect::Value(2),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::flow_block::item::",
        stringify!(FlowBlockItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<FlowBlock>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
