//! The `syntax` service's cases.

use super::service::{kind_bits, kind_name, kind_of, kinds};
use super::types::Field;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::interface::Syntax as _;
use std::borrow::Cow;
use strum::IntoEnumIterator as _;

/// What a row asks of the service.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// Whether every kind's number names it again and every kind has a name, and how many kinds there are.
    Every,
    /// The names of the roles, in the order of their numbers, each with its number.
    Roles,
}

/// What a row asks.
type Input = Question;
/// The answer, as text.
type Value = Cow<'static, str>;
/// Infallible unit error type.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_kind_is_found_by_its_number_and_has_a_name"),
        word: Word::Succeeds,
        input: || Question::Every,
        expect: Expect::Value(Cow::Borrowed("true 43")),
    },
    Case {
        name: CaseName("every_role_is_named_by_its_number"),
        word: Word::Succeeds,
        input: || Question::Roles,
        expect: Expect::Value(Cow::Borrowed("0:none 1:children 2:value 3:checked")),
    },
];

/// Runs one syntax vocabulary query.
fn subject(question: Input) -> Value {
    let grammar =
        crate::domain::syntax::service::SyntaxService::new(crate::fixtures::contract::QuietKit);
    let answer = match question {
        Question::Every => {
            let round = kinds().all(|kind| {
                kind_of(kind_bits(kind)) == kind && !<&str>::from(kind_name(kind)).is_empty()
            });
            format!("{round} {}", kinds().count())
        }
        Question::Roles => Field::iter()
            .map(|field| {
                format!(
                    "{}:{}",
                    u16::from(grammar.field_bits(field)),
                    <&str>::from(grammar.field_name(field))
                )
            })
            .collect::<Vec<_>>()
            .join(" "),
    };
    Cow::Owned(answer)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| {
        Ok::<Value, Failure>(subject(input))
    });
}
