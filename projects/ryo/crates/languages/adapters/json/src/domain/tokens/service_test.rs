//! The `tokens` service's cases.

use super::service::standard;
use super::types::Token;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::service::kind_name;
use crate::domain::syntax::types::Kind;
use strum::EnumCount as _;

/// What a row asks: a token's name, how many tokens there are, or the standard.
type Input = Question;
/// The answer, as text.
type Value = &'static str;
/// Token vocabulary checks never fail.
type Failure = ();

/// What a row asks of the service.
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
        name: CaseName("token_is_named_as_the_standard_names_it"),
        word: Word::Succeeds,
        input: || Question::Name(Token::BeginObject),
        expect: Expect::Value("begin-object"),
    },
    Case {
        name: CaseName("the_names_come_from_the_standard"),
        word: Word::Succeeds,
        input: || Question::Standard,
        expect: Expect::Value(
            "RFC 8259, the JSON Data Interchange Format (STD 90, December 2017), the terminal rules of its ABNF in the pinned `tests/fixtures/standard/json.abnf`",
        ),
    },
    Case {
        name: CaseName("the_language_has_twelve_tokens"),
        word: Word::Succeeds,
        input: || Question::Count,
        expect: Expect::Value("12"),
    },
];

/// Answers one token vocabulary question.
fn subject(question: Input) -> Value {
    let answer = match question {
        Question::Name(each) => <&str>::from(kind_name(Kind::Token(each))).to_owned(),
        Question::Count => Token::COUNT.to_string(),
        Question::Standard => <&str>::from(standard()).to_owned(),
    };
    match answer.as_str() {
        "begin-object" => "begin-object",
        "12" => "12",
        _ if answer == <&str>::from(standard()) => <&str>::from(standard()),
        _ => "unexpected",
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
