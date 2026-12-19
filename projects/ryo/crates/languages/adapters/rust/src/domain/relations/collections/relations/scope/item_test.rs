//! Check `scope` through the same reader used by the worker.
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract;
use crate::fixtures::contract::ScopeExpectedRow;
use crate::fixtures::reading::SHOWN;
use crate::inbound::use_cases::walk::fixtures::FillProbe;
use ryo_language::Scope;
use ryo_language::TreesServicePort as FileTrees;
use ryo_replay::PointProbe;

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
                contract::expected_rows(&[ScopeExpectedRow {
                    parent: contract::node(0),
                    child: contract::node(0),
                    file: contract::file(SHOWN),
                    span: contract::span((1, 1), (1, 19)),
                }])
                .rows,
            )
        },
        expect: Expect::Value(1),
    },
];

fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::scope::item::",
        stringify!(ScopeItem),
        ".fill"
    ));
    let worker = crate::fixtures::contracts::walk_with(point.worker());
    let reader = FillProbe::new(
        &worker,
        (point.storage()).clone(),
        FileTrees::empty(&ryo_provider_fixtures::trees(point.storage())),
    );
    super::super::fixtures::contract::check(source, |path, text| {
        point
            .verify_once(|| reader.read::<Scope>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
