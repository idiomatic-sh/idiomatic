//! Check `visibility` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::inbound::use_cases::walk::fixtures::FillProbe;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::Visibility;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("visibility_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "visibility",
                include_str!("../../../../../../tests/fixtures/relations/visibility/input.rs"),
            )
        },
        expect: Expect::Value(15),
    },
    Case {
        name: CaseName("comment_only_file_has_no_visibility_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::visibility::item::",
        stringify!(VisibilityItem),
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
            .verify_once(|| reader.read::<Visibility>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
