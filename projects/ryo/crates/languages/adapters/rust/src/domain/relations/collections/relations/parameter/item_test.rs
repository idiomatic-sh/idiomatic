//! Check `parameter` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::inbound::use_cases::walk::fixtures::FillProbe;
use ryo_language::Parameter;
use ryo_language::TreesServicePort as FileTrees;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("parameter_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "parameter",
                include_str!("../../../../../../tests/fixtures/relations/parameter/input.rs"),
            )
        },
        expect: Expect::Value(8),
    },
    Case {
        name: CaseName("comment_only_file_has_no_parameter_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::parameter::item::",
        stringify!(ParameterItem),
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
            .verify_once(|| reader.read::<Parameter>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
