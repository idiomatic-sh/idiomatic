//! Check `comment` through the worker's production reader.

use super::super::fixtures::contract::{Source, check_with};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading;
use ryo_language::{Comment, RelationsItem as _};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("comment_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                ryo_language::Relation::Comment,
                "comment/input.md",
                include_bytes!("../../../../../../tests/fixtures/relations/comment/input.md"),
            )
        },
        expect: Expect::Value(3),
    },
    Case {
        name: CaseName("inline_code_does_not_open_a_comment"),
        word: Word::Succeeds,
        input: || Source::sample(b"`<!-- text -->`", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::comment::item::",
        stringify!(CommentItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    check_with(source, Comment::kinds(), |path, source| {
        point
            .verify_once(|| reader.read_at::<Comment>(path, source))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
