//! Check `resolves` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::Resolves;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("resolves_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "resolves",
                include_str!("../../../../../../tests/fixtures/relations/resolves/input.rs"),
            )
        },
        expect: Expect::Value(4),
    },
    Case {
        name: CaseName("comment_only_file_has_no_resolves_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

fn subject(source: Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::resolves::item::",
        stringify!(ResolvesItem),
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
            .verify_once(|| reader.read::<Resolves>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
