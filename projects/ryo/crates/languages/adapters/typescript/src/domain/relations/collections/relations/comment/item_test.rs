//! Check `comment` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading::CommentExpectedRow;
use crate::fixtures::{contracts, reading, relations};
use ryo_language::Comment;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("comment_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[
                (
                    "input.js",
                    include_str!("../../../../../../tests/fixtures/relations/comment/input.js"),
                ),
                (
                    "input.mts",
                    include_str!("../../../../../../tests/fixtures/relations/comment/input.mts"),
                ),
                (
                    "input.ts",
                    include_str!("../../../../../../tests/fixtures/relations/comment/input.ts"),
                ),
            ],
            expected: relations::named("comment"),
        },
        expect: Expect::Value(6),
    },
    Case {
        name: CaseName("slashes_inside_a_string_are_not_a_comment"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "const url = \"https://example.org\";")],
            expected: reading::expected_rows::<CommentExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::comment::item::",
        stringify!(CommentItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<Comment>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
