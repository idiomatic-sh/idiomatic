//! Check `comment` through the worker's production reader.

use super::super::fixtures::contract::{Source, check_with};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::read_at;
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
                "comment/input.html",
                include_bytes!("../../../../../../tests/fixtures/relations/comment/input.html"),
            )
        },
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("escaped_comment_delimiters_are_text"),
        word: Word::Succeeds,
        input: || Source::sample(b"<p>&lt;!--hello--&gt;</p>", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    check_with(source, Comment::kinds(), read_at::<Comment>)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
