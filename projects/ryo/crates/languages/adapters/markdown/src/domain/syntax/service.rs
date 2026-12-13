//! Grammar codes, names and field classification for the selected provider.
use super::interface::Syntax;
use super::types::{Field, Kind};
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
    fn field_bits(&self, field: Field) -> FieldCode {
        let number: u16 = match field {
            Field::None => 0,
            Field::Children => 1,
            Field::Value => 2,
            Field::Checked => 3,
        };
        field_code_from_le_bytes(number.to_le_bytes())
    }

    fn field_name(&self, field: Field) -> NameText<'static> {
        NameText::from(<&'static str>::from(field))
    }

    fn fields(&self) -> impl Iterator<Item = Field> {
        Field::iter()
    }

    fn field_between(&self, parent: Kind, element: Kind) -> Field {
        match (parent, element) {
            (Kind::Node(Node::Code), Kind::Token(Token::CodeFlowValue))
            | (Kind::Node(Node::Html), Kind::Token(Token::HtmlFlowData)) => Field::Value,
            (
                Kind::Node(Node::ListItem),
                Kind::Extra(Extra::TaskChecked | Extra::TaskUnchecked),
            ) => Field::Checked,
            (
                _,
                Kind::Node(_)
                | Kind::Extra(
                    Extra::Yaml
                    | Extra::Toml
                    | Extra::Math
                    | Extra::InlineMath
                    | Extra::DefinitionList
                    | Extra::DefinitionListTitle
                    | Extra::DefinitionListDefinition
                    | Extra::Superscript
                    | Extra::Subscript,
                ),
            ) => Field::Children,
            (
                _,
                Kind::Token(_)
                | Kind::Extra(
                    Extra::Markup
                    | Extra::TaskChecked
                    | Extra::TaskUnchecked
                    | Extra::Error
                    | Extra::Section,
                ),
            ) => Field::None,
        }
    }
}
