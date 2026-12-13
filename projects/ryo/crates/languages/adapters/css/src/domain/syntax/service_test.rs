//! The `syntax` service's cases.

use super::service::{kind_bits, kind_name, kind_of, kinds};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::interface::FieldCodes as _;
use crate::domain::syntax::interface::{Declarations as _, Syntax as _};
use crate::domain::syntax::types::Field;
use strum::IntoEnumIterator as _;

/// Vocabulary and declaration reading scenarios.
#[derive(Clone, Copy)]
enum Question {
    /// Every kind and role is numbered in order.
    Vocabulary,
    /// Only a delimiter followed by the decoded keyword is important.
    Important,
}

/// A question about the CSS grammar.
type Input = Question;
/// Whether all answers agree with the grammar and the number checked.
type Value = (bool, usize);
/// Infallible unit test.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_kind_is_found_by_its_number_and_has_a_name"),
        word: Word::Succeeds,
        input: || Question::Vocabulary,
        expect: Expect::Value((true, 34)),
    },
    Case {
        name: CaseName("important_requires_a_bang_and_decoded_identifier"),
        word: Word::Succeeds,
        input: || Question::Important,
        expect: Expect::Value((true, 3)),
    },
];

/// Checks kind and field round-trip numbering and non-empty names.
fn subject(input: Input) -> Value {
    if matches!(input, Question::Important) {
        return important_pairs();
    }
    let round = kinds()
        .all(|kind| kind_of(kind_bits(kind)) == kind && !<&str>::from(kind_name(kind)).is_empty());
    let grammar =
        crate::domain::syntax::service::SyntaxService::new(crate::fixtures::contract::QuietKit);
    let fields_ok = Field::iter().enumerate().all(|(idx, field)| {
        usize::from(u16::from(grammar.field_bits(field))) == idx
            && !<&str>::from(grammar.field_name(field)).is_empty()
    });
    (round && fields_ok, kinds().count())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| {
        Ok::<Value, Failure>(subject(input))
    });
}

/// Check decoded spelling and distinguish a delimiter from quoted punctuation.
fn important_pairs() -> Value {
    use super::types::{Importance, Kind, Word as DeclarationWord};
    use crate::domain::tokens::types::Token;
    let reader = super::service::SyntaxService::new(crate::fixtures::contract::QuietKit);
    let ident = DeclarationWord {
        kind: Kind::Token(Token::Ident),
        spelled: r"\69mportant".into(),
        decoded: Some("Important".into()),
    };
    let pairs = [
        (Token::Delim, "!", Importance::Important),
        (Token::Delim, "?", Importance::Regular),
        (Token::String, "!", Importance::Regular),
    ];
    let valid = pairs.into_iter().all(|(kind, text, expected)| {
        let bang = DeclarationWord {
            kind: Kind::Token(kind),
            spelled: text.into(),
            decoded: None,
        };
        reader.is_important_pair(bang, ident) == expected
    });
    (valid, pairs.len())
}
