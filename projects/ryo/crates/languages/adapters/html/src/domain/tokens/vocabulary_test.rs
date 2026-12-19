//! The `tokens` vocabulary cases.
use super::constants::STANDARD;
use super::types::Token;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use strum::EnumCount as _;

/// What a row asks: a token's name, how many tokens there are, or the standard.
type Input = Question;
/// The answer, as text or count.
type Value = Answer;
/// Unused failure type for infallible cases.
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

/// Answer produced by one `tokens` question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    /// Static vocabulary name or standard identifier.
    Text(&'static str),
    /// Token count.
    Count(usize),
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("token_is_named_as_the_standard_names_it"),
        word: Word::Succeeds,
        input: || Question::Name(Token::Characters),
        expect: Expect::Value(Answer::Text("characters")),
    },
    Case {
        name: CaseName("the_names_come_from_the_standard"),
        word: Word::Succeeds,
        input: || Question::Standard,
        expect: Expect::Value(Answer::Text("WHATWG HTML; parse5 8.0.0; SWC HTML 26.1.0")),
    },
    Case {
        name: CaseName("the_language_has_five_tokens"),
        word: Word::Succeeds,
        input: || Question::Count,
        expect: Expect::Value(Answer::Count(5)),
    },
];

/// Evaluates one `tokens` vocabulary question.
fn subject(question: Input) -> Value {
    match question {
        Question::Name(each) => {
            Answer::Text(<&str>::from(syntax_types::kind_name(Kind::Token(each))))
        }
        Question::Count => Answer::Count(Token::COUNT),
        Question::Standard => Answer::Text(STANDARD),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
