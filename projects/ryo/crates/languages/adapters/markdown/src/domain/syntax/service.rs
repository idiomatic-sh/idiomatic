//! The `syntax` service: free functions named by verb over the domain's types, with no IO and no
//! ports. It maps a kind to the number the file tree holds and back, says its name, and says the role a node of a kind has under
//! its parent.

use super::types::{Field, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{FieldCode, NameText, field_code_from_le_bytes};
use strum::IntoEnumIterator as _;

ryo_language::kinds!(pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Error));

/// The number the file tree holds for a role.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) const fn field_bits(field: Field) -> FieldCode {
    let number: u16 = match field {
        Field::None => 0,
        Field::Children => 1,
        Field::Value => 2,
        Field::Checked => 3,
    };
    field_code_from_le_bytes(number.to_le_bytes())
}

/// A role's name, in kebab case: text that leaves the engine.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn field_name(field: Field) -> NameText<'static> {
    NameText::from(<&'static str>::from(field))
}

/// Every role, in the order of their numbers.
pub(crate) fn fields() -> impl Iterator<Item = Field> {
    Field::iter()
}

/// The role of an element of `element` kind under a parent of `parent` kind, by the property of mdast's node that holds it.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn field_between(parent: Kind, element: Kind) -> Field {
    match (parent, element) {
        (Kind::Node(Node::Code), Kind::Token(Token::CodeFlowValue))
        | (Kind::Node(Node::Html), Kind::Token(Token::HtmlFlowData)) => Field::Value,
        (Kind::Node(Node::ListItem), Kind::Extra(Extra::TaskChecked | Extra::TaskUnchecked)) => {
            Field::Checked
        }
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
