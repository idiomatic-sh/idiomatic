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
                "comment/input.toml",
                include_bytes!("../../../../../../tests/fixtures/relations/comment/input.toml"),
            )
        },
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("hash_inside_a_string_is_text"),
        word: Word::Succeeds,
        input: || Source::sample(b"key = \"#\"", Vec::new()),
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
