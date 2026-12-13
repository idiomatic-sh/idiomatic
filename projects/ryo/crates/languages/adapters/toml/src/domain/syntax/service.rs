//! The TOML grammar, field codes and value classification.
use super::interface::{Syntax, Values, Vocabulary};
use super::types::{Field, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{FieldCode, NameText, ValueKind};
use strum::IntoEnumIterator as _;

ryo_language::kinds!(pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Error));

/// The grammar used for both writing and reading the provider's tree.
#[derive(Clone, Debug)]
pub(crate) struct SyntaxService<I> {
    /// Kit used to collect the grammar names.
    instruments: I,
}
impl<I: ryo_language::Instruments> SyntaxService<I> {
    /// Bind the provider's kit.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: ryo_language::Instruments> Values for SyntaxService<I> {
    /// What a value of `kind` is; nothing for an element that is no value.
    fn value_kind(&self, kind: Kind) -> Option<ValueKind> {
        match kind {
            Kind::Token(
                Token::BasicString
                | Token::LiteralString
                | Token::MlBasicString
                | Token::MlLiteralString,
            ) => Some(ValueKind::String),
            Kind::Token(Token::Integer) => Some(ValueKind::Integer),
            Kind::Token(Token::Float) => Some(ValueKind::Float),
            Kind::Token(Token::Boolean) => Some(ValueKind::Boolean),
            Kind::Token(Token::DateTime) => Some(ValueKind::Datetime),
            Kind::Node(Node::Array) => Some(ValueKind::Sequence),
            Kind::Node(Node::InlineTable) => Some(ValueKind::InlineMapping),
            Kind::Node(
                Node::Toml | Node::StdTable | Node::ArrayTable | Node::Keyval | Node::Key,
            )
            | Kind::Token(
                Token::UnquotedKey
                | Token::Comment
                | Token::Ws
                | Token::Newline
                | Token::KeyvalSep
                | Token::DotSep
                | Token::ArraySep
                | Token::InlineTableSep
                | Token::StdTableOpen
                | Token::StdTableClose
                | Token::ArrayOpen
                | Token::ArrayClose
                | Token::ArrayTableOpen
                | Token::ArrayTableClose
                | Token::InlineTableOpen
                | Token::InlineTableClose,
            )
            | Kind::Extra(Extra::Error) => None,
        }
    }
}
impl<I: ryo_language::Instruments> Syntax for SyntaxService<I> {
    /// The number the element table holds for a role.
    fn field_bits(&self, field: Field) -> FieldCode {
        let raw = match field {
            Field::None => 0_u16,
            Field::Key => 1_u16,
            Field::Val => 2_u16,
            Field::SimpleKey => 3_u16,
        };
        ryo_language::field_code_from_le_bytes(raw.to_le_bytes())
    }

    /// The role of an element of `element` kind under a parent of `parent` kind, by the element of `toml.abnf` it is in its parent's rule.
    fn field_between(&self, parent: Kind, element: Kind) -> Field {
        match parent {
            Kind::Node(Node::Keyval) if element == Kind::Node(Node::Key) => Field::Key,
            Kind::Node(Node::Keyval | Node::Array) if self.value_kind(element).is_some() => {
                Field::Val
            }
            Kind::Node(Node::StdTable | Node::ArrayTable) if element == Kind::Node(Node::Key) => {
                Field::Key
            }
            Kind::Node(Node::Key)
                if matches!(
                    element,
                    Kind::Token(Token::UnquotedKey | Token::BasicString | Token::LiteralString)
                ) =>
            {
                Field::SimpleKey
            }
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => Field::None,
        }
    }
}
impl<I: ryo_language::Instruments> Vocabulary for SyntaxService<I> {
    fn names(&self) -> ryo_language::WalkKinds {
        kind_names(&self.instruments)
    }
    fn spells(&self, kind: ryo_language::KindBits) -> ryo_language::TextCarriage {
        if matches!(kind_of(kind), Kind::Token(_) | Kind::Extra(_)) {
            ryo_language::TextCarriage::Carries
        } else {
            ryo_language::TextCarriage::Omitted
        }
    }
    /// A role's name, in kebab case: text that leaves the engine.
    fn field_name(&self, field: Field) -> NameText<'static> {
        NameText::from(<&'static str>::from(field))
    }

    /// Every role, in the order of their numbers.
    fn fields(&self) -> impl Iterator<Item = Field> {
        Field::iter()
    }
}
