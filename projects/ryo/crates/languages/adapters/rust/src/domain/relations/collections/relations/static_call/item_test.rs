//! Check `static_call` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::inbound::use_cases::walk::fixtures::FillProbe;
use ryo_language::StaticCall;
use ryo_language::TreesServicePort as FileTrees;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("static_call_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "static_call",
                include_str!("../../../../../../tests/fixtures/relations/static_call/input.rs"),
            )
        },
        expect: Expect::Value(3),
    },
    Case {
        name: CaseName("comment_only_file_has_no_static_call_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::static_call::item::",
        stringify!(StaticCallItem),
        ".fill"
    ));
    let worker = crate::fixtures::contracts::walk_with(point.worker());
    let reader = FillProbe::new(
        &worker,
        (point.storage()).clone(),
        FileTrees::empty(&ryo_provider_fixtures::trees(point.storage())),
    );
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.read::<StaticCall>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
