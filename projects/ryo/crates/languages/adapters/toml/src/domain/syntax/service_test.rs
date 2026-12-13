//! The `syntax` service's cases.

use super::interface::{Syntax as _, Values as _, Vocabulary as _};
use super::service::{SyntaxService, kind_bits, kind_name, kind_of, kinds};
use super::types::Field;
use super::types::Kind;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use std::borrow::Cow;
use strum::IntoEnumIterator as _;

/// What a row asks of the service.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// Whether every kind's number names it again and every kind has a name, and how many kinds there are.
    Every,
    /// The name of an extra.
    Extra(Extra),
    /// How many extras there are.
    Extras,
    /// The names of the roles, in the order of their numbers, each with its number.
    Roles,
    /// What a kind of element is as a value.
    Value(Kind),
}

/// What a row asks.
type Input = Question;
/// The answer, as text.
type Value = Cow<'static, str>;
/// Infallible unit test.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_kind_is_found_by_its_number_and_has_a_name"),
        word: Word::Succeeds,
        input: || Question::Every,
        expect: Expect::Value(Cow::Borrowed("true 32")),
    },
    Case {
        name: CaseName("text_the_parser_could_not_read_is_an_error"),
        word: Word::Succeeds,
        input: || Question::Extra(Extra::Error),
        expect: Expect::Value(Cow::Borrowed("error")),
    },
    Case {
        name: CaseName("there_is_one_extra"),
        word: Word::Succeeds,
        input: || Question::Extras,
        expect: Expect::Value(Cow::Borrowed("1")),
    },
    Case {
        name: CaseName("every_role_is_named_by_its_number"),
        word: Word::Succeeds,
        input: || Question::Roles,
        expect: Expect::Value(Cow::Borrowed("0:none 1:key 2:val 3:simple-key")),
    },
    Case {
        name: CaseName("every_spelling_of_a_string_is_a_string"),
        word: Word::Succeeds,
        input: || Question::Value(Kind::Token(Token::MlLiteralString)),
        expect: Expect::Value(Cow::Borrowed("Some(String)")),
    },
    Case {
        name: CaseName("an_inline_table_is_an_inline_mapping"),
        word: Word::Succeeds,
        input: || Question::Value(Kind::Node(Node::InlineTable)),
        expect: Expect::Value(Cow::Borrowed("Some(InlineMapping)")),
    },
    Case {
        name: CaseName("text_the_parser_could_not_read_is_no_value"),
        word: Word::Succeeds,
        input: || Question::Value(Kind::Extra(Extra::Error)),
        expect: Expect::Value(Cow::Borrowed("None")),
    },
];

/// Evaluates one `syntax` service question.
fn subject(question: Input) -> Value {
    let grammar = SyntaxService::new(crate::fixtures::contract::QuietKit);
    match question {
        Question::Every => {
            let round = kinds().all(|kind| {
                kind_of(kind_bits(kind)) == kind && !<&str>::from(kind_name(kind)).is_empty()
            });
            Cow::Owned(format!("{round} {}", kinds().count()))
        }
        Question::Extra(extra) => Cow::Borrowed(<&str>::from(kind_name(Kind::Extra(extra)))),
        Question::Extras => Cow::Owned(
            kinds()
                .filter(|kind| matches!(kind, Kind::Extra(_)))
                .count()
                .to_string(),
        ),
        Question::Roles => Cow::Owned(
            Field::iter()
                .map(|field| {
                    format!(
                        "{}:{}",
                        u16::from(grammar.field_bits(field)),
                        <&str>::from(grammar.field_name(field))
                    )
                })
                .collect::<Vec<_>>()
                .join(" "),
        ),
        Question::Value(kind) => Cow::Owned(format!("{:?}", grammar.value_kind(kind))),
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
