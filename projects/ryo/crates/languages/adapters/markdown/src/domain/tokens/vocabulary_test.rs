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
/// Infallible unit error type.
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
        name: CaseName("a_token_is_named_as_the_type_of_the_standard"),
        word: Word::Succeeds,
        input: || Question::Name(Token::LineEnding),
        expect: Expect::Value(Cow::Borrowed("line-ending")),
    },
    Case {
        name: CaseName("white_space_is_whitespace"),
        word: Word::Succeeds,
        input: || Question::Name(Token::Whitespace),
        expect: Expect::Value(Cow::Borrowed("whitespace")),
    },
    Case {
        name: CaseName("the_names_come_from_the_pinned_micromark"),
        word: Word::Succeeds,
        input: || Question::Standard,
        expect: Expect::Value(Cow::Borrowed("micromark 6577c200")),
    },
    Case {
        name: CaseName("there_are_four_tokens"),
        word: Word::Succeeds,
        input: || Question::Count,
        expect: Expect::Value(Cow::Borrowed("4")),
    },
];

/// Answers one question about Markdown token kinds.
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
