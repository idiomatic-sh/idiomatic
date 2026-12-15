//! Check `string_literal` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::StringLiteral;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("string_literal_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "string_literal",
                include_str!("../../../../../../tests/fixtures/relations/string_literal/input.rs"),
            )
        },
        expect: Expect::Value(3),
    },
    Case {
        name: CaseName("comment_only_file_has_no_string_literal_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

fn subject(source: Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::string_literal::item::",
        stringify!(StringLiteralItem),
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
            .verify_once(|| reader.read::<StringLiteral>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
