//! The `syntax` service: free functions named by verb over the domain's types, with no IO and no
//! ports. It maps a kind to the number the node table holds and back, says its name, and says the role a node of a kind has under its
//! parent.

use super::types::{Field, Kind, Valueness};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{FieldCode, NameText, field_code_from_le_bytes};
use strum::IntoEnumIterator as _;

ryo_language::kinds!(pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Error));

/// Whether the element is a value of the grammar: a string, a number, a literal, an object or an array.
#[must_use = "returns whether a syntax kind represents a JSON value"]
pub(crate) fn is_value(kind: Kind) -> Valueness {
    match kind {
        Kind::Token(Token::String | Token::Number | Token::True | Token::False | Token::Null)
        | Kind::Node(Node::Object | Node::Array) => Valueness::Value,
        Kind::Node(Node::JsonText | Node::Member)
        | Kind::Token(
            Token::BeginArray
            | Token::BeginObject
            | Token::EndArray
            | Token::EndObject
            | Token::NameSeparator
            | Token::ValueSeparator
            | Token::Ws,
        )
        | Kind::Extra(Extra::Error | Extra::LineComment | Extra::BlockComment) => Valueness::Other,
    }
}

/// The number the element table holds for a role.
#[must_use = "returns the numeric FieldCode for a JSON grammar field"]
pub(crate) const fn field_bits(field: Field) -> FieldCode {
    let raw: u16 = match field {
        Field::None => 0,
        Field::Name => 1,
        Field::Value => 2,
    };
    field_code_from_le_bytes(raw.to_le_bytes())
}

/// A role's name, in kebab case: text that leaves the engine.
#[must_use = "returns the static vocabulary name for a JSON grammar field"]
pub(crate) fn field_name(field: Field) -> NameText<'static> {
    let text: &'static str = field.into();
    NameText::from(text)
}

/// Every role, in the order of their numbers.
pub(crate) fn fields() -> impl Iterator<Item = Field> {
    Field::iter()
}
