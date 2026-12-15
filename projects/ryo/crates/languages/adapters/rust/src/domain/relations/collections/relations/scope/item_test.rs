//! Check `scope` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::{ScopeExpectedRow, expected_rows, file, node, span};
use crate::fixtures::reading::SHOWN;
use ryo_language::Scope;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("scope_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "scope",
                include_str!("../../../../../../tests/fixtures/relations/scope/input.rs"),
            )
        },
        expect: Expect::Value(12),
    },
    Case {
        name: CaseName("comment_only_file_retains_its_module_scope"),
        word: Word::Succeeds,
        input: || {
            Source::Example(
                "// no declarations",
                expected_rows(&[ScopeExpectedRow {
                    parent: node(0),
                    child: node(0),
                    file: file(SHOWN),
                    span: span((1, 1), (1, 19)),
                }])
                .rows,
            )
        },
        expect: Expect::Value(1),
    },
];

fn subject(source: Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::scope::item::",
        stringify!(ScopeItem),
        ".fill"
    ));
    let worker = crate::fixtures::contracts::walk_with(point.worker());
    let reader = crate::inbound::use_cases::walk::fixtures::FillProbe::new(
        &worker,
        (point.storage()).clone(),
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
            point.storage(),
        )),
    );
    check(source, |path, text| {
        point
            .verify_once(|| reader.read::<Scope>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
