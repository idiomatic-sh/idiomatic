//! Check `defines` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::Defines;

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
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::defines::item::",
        stringify!(DefinesItem),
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
            .verify_once(|| reader.read::<Defines>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
