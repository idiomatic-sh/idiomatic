//! Check `function` through the same reader used by the worker.
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract;
use crate::fixtures::contract::FunctionExpectedRow;
use crate::fixtures::reading::SHOWN;
use crate::inbound::use_cases::walk::fixtures::FillProbe;
use ryo_language::Function;
use ryo_language::TreesServicePort as FileTrees;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("function_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "function",
                include_str!("../../../../../../tests/fixtures/relations/function/input.rs"),
            )
        },
        expect: Expect::Value(4),
    },
    Case {
        name: CaseName("a_single_function_has_the_declared_name_and_span"),
        word: Word::Succeeds,
        input: || {
            Source::Example(
                "fn f() {}",
                contract::expected_rows(&[FunctionExpectedRow {
                    id: contract::node(1),
                    name: contract::name("f"),
                    file: contract::file(SHOWN),
                    span: contract::span((1, 1), (1, 10)),
                }])
                .rows,
            )
        },
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("comment_only_file_has_no_function_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::function::item::",
        stringify!(FunctionItem),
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
            .verify_once(|| reader.read::<Function>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
