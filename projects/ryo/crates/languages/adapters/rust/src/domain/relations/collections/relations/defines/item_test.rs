//! Check `defines` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::inbound::use_cases::walk::fixtures::FillProbe;
use ryo_language::Defines;
use ryo_language::TreesServicePort as FileTrees;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("defines_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "defines",
                include_str!("../../../../../../tests/fixtures/relations/defines/input.rs"),
            )
        },
        expect: Expect::Value(40),
    },
    Case {
        name: CaseName("extern_crate_has_the_pinned_import_refinement"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "extern_crate",
                include_str!("../../../../../../tests/fixtures/relations/extern_crate/input.rs"),
            )
        },
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("comment_only_file_has_no_defines_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::defines::item::",
        stringify!(DefinesItem),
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
            .verify_once(|| reader.read::<Defines>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
