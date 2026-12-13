//! Grammar codes, names and field classification for the selected provider.
use super::interface::Syntax;
use super::types::{Field, Kind, Valueness};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{FieldCode, NameText, field_code_from_le_bytes};
use strum::IntoEnumIterator as _;

ryo_language::kinds!(pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Error));

/// The language's fixed grammar and its vocabulary recorder.
#[derive(Debug, Clone)]
pub(crate) struct SyntaxService<I> {
    /// Selected by the provider when linking the walk.
    instruments: I,
}

impl<I: ryo_language::Instruments> SyntaxService<I> {
    /// Use the root recorder for grammar enumeration.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> Syntax for SyntaxService<I> {
    fn names(&self) -> ryo_language::WalkKinds {
        kind_names(&self.instruments)
    }
    fn is_value(&self, kind: Kind) -> Valueness {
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

    fn field_bits(&self, field: Field) -> FieldCode {
        let raw: u16 = match field {
            Field::None => 0,
            Field::Name => 1,
            Field::Value => 2,
        };
        field_code_from_le_bytes(raw.to_le_bytes())
    }

    fn field_name(&self, field: Field) -> NameText<'static> {
        let text: &'static str = field.into();
        NameText::from(text)
    }

    fn fields(&self) -> impl Iterator<Item = Field> {
        Field::iter()
    }
}
