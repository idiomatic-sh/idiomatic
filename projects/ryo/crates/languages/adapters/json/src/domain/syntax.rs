//! The `syntax` domain concept: JSON tree kinds, fields, dialects, and vocabulary conversions.

pub(crate) mod constants;
pub(crate) mod factory;
mod service;

/// The grammar vocabulary published when a worker registers.
pub(crate) trait SyntaxServicePort: Send + Sync + 'static {
    /// Kind and field names in tree code order.
    fn vocabulary(&self) -> ryo_language::WalkVocabulary;
}

pub(crate) mod types;

use self::types::{Field, Kind, Valueness};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{FieldCode, NameText, field_code_from_le_bytes};

impl From<Kind> for ryo_language::KindBits {
    fn from(kind: Kind) -> Self {
        service::kind_bits(kind)
    }
}

impl From<ryo_language::KindBits> for Kind {
    fn from(bits: ryo_language::KindBits) -> Self {
        service::kind_of(bits)
    }
}

impl From<Kind> for NameText<'static> {
    fn from(kind: Kind) -> Self {
        service::kind_name(kind)
    }
}

impl From<Kind> for Valueness {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Token(
                Token::String | Token::Number | Token::True | Token::False | Token::Null,
            )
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
            | Kind::Extra(Extra::Error | Extra::LineComment | Extra::BlockComment) => {
                Valueness::Other
            }
        }
    }
}

impl From<Field> for FieldCode {
    fn from(field: Field) -> Self {
        let raw: u16 = match field {
            Field::None => 0,
            Field::Name => 1,
            Field::Value => 2,
        };
        field_code_from_le_bytes(raw.to_le_bytes())
    }
}

impl From<Field> for NameText<'static> {
    fn from(field: Field) -> Self {
        let text: &'static str = field.into();
        Self::from(text)
    }
}
#[cfg(test)]
mod service_test;
