//! The `tokens` vocabulary cases.
use super::constants::STANDARD;
use super::types::Token;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use std::borrow::Cow;
use strum::EnumCount as _;

/// What a row asks: a token's name, how many tokens there are, or the standard.
type Input = Question;
/// The answer, as text.
type Value = Cow<'static, str>;
/// Infallible unit test.
type Failure = ();

/// What a row asks of the vocabulary.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// The name of a token, as the standard names it.
    Name(Token),
    /// How many tokens there are.
    Count,
    /// The standard the names come from.
    Standard,
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_token_is_named_as_the_rule_of_the_abnf"),
        word: Word::Succeeds,
        input: || Question::Name(Token::KeyvalSep),
        expect: Expect::Value(Cow::Borrowed("keyval-sep")),
    },
    Case {
        name: CaseName("white_space_is_ws"),
        word: Word::Succeeds,
        input: || Question::Name(Token::Ws),
        expect: Expect::Value(Cow::Borrowed("ws")),
    },
    Case {
        name: CaseName("the_names_come_from_the_abnf_of_toml_1_1"),
        word: Word::Succeeds,
        input: || Question::Standard,
        expect: Expect::Value(Cow::Borrowed("toml.abnf 1.1.0")),
    },
    Case {
        name: CaseName("there_are_twenty_four_tokens"),
        word: Word::Succeeds,
        input: || Question::Count,
        expect: Expect::Value(Cow::Borrowed("24")),
    },
];

/// Evaluates one `tokens` service question.
fn subject(question: Input) -> Value {
    match question {
        Question::Name(each) => {
            Cow::Borrowed(<&str>::from(syntax_types::kind_name(Kind::Token(each))))
        }
        Question::Count => Cow::Owned(Token::COUNT.to_string()),
        Question::Standard => Cow::Borrowed(STANDARD),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
