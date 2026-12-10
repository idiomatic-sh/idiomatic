//! Unit cases for `DocumentsService`.

use super::interface::Documents as _;
use super::service::DocumentsService;
use super::types::Keyness;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;

/// Case input: a syntax kind.
type Input = Kind;
/// Case value: whether it can be a key part.
type Value = Keyness;
/// Infallible unit test.
type Failure = ();

/// Table of `documents` service cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("unquoted_key_is_a_key_part"),
        word: Word::Succeeds,
        input: || Kind::Token(Token::UnquotedKey),
        expect: Expect::Value(Keyness::Part),
    },
    Case {
        name: CaseName("basic_string_is_a_key_part"),
        word: Word::Succeeds,
        input: || Kind::Token(Token::BasicString),
        expect: Expect::Value(Keyness::Part),
    },
    Case {
        name: CaseName("multiline_string_is_not_a_key_part"),
        word: Word::Succeeds,
        input: || Kind::Token(Token::MlBasicString),
        expect: Expect::Value(Keyness::Other),
    },
];

/// Runs `DocumentsService::keyness`.
fn subject(kind: Input) -> Value {
    DocumentsService.keyness(kind)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
