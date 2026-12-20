//! The `tokens` vocabulary cases: an opening token's mirror closes its block.
use super::constants::STANDARD;
use super::interface::TokensServicePort as _;
use super::types::{MirrorToken, Token};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;

/// A token.
type Input = Token;
/// Its mirror.
type Value = MirrorToken;
/// Infallible unit test.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_function_closes_with_a_parenthesis"),
        word: Word::Succeeds,
        input: || Token::Function,
        expect: Expect::Value(MirrorToken::Closing(Token::RightParenthesis)),
    },
    Case {
        name: CaseName("a_curly_bracket_closes_with_its_own"),
        word: Word::Succeeds,
        input: || Token::LeftCurly,
        expect: Expect::Value(MirrorToken::Closing(Token::RightCurly)),
    },
    Case {
        name: CaseName("an_ident_opens_nothing"),
        word: Word::Succeeds,
        input: || Token::Ident,
        expect: Expect::Value(MirrorToken::Unpaired),
    },
];

/// Returns the closing mirror token of `token`, if any.
fn subject(token: Input) -> Value {
    super::factory::new(QuietKit).mirror(token)
}

#[test]
fn succeeds() {
    assert!(
        STANDARD.contains("§4 Tokenization"),
        "standard reference must cite §4 Tokenization"
    );
    cases::run(CASES, Word::Succeeds, |token| {
        Ok::<Value, Failure>(subject(token))
    });
}
