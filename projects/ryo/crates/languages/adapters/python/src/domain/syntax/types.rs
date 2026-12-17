//! The types of the `syntax` concept: plain data, public fields and derives, with no constructor and no inherent impl.

use super::constants::{MODULE_FUTURE_ANNOTATIONS_DISABLED, MODULE_FUTURE_ANNOTATIONS_ENABLED};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::{Category, Node};
use crate::domain::tokens::types::Token;
use ryo_language::{Flag, PropertyText, TextCarriage};

/// What an element of a Python syntax tree is: a node of the standard, a token of the standard, or an extra no standard names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// A node, by `CPython`'s `ast` name.
    Node(Node),
    /// A token, by the name of Python's `token` module.
    Token(Token),
    /// An element no standard names.
    Extra(Extra),
}

ryo_language::kinds!(@codes pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Token(Token::Errortoken));

/// Whether a string, an f-string or a t-string interpolates a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Interpolation {
    /// It does: its value is made when it runs.
    Interpolates,
    /// It does not: its value is the text written.
    Static,
}

impl From<Kind> for Category {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Node(each) => Category::from(each),
            Kind::Token(_) | Kind::Extra(_) => Category::Other,
        }
    }
}
/// Explicit future-annotation flag, absent if the property is missing or invalid.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RecordedAnnotations(pub Option<Flag>);
impl From<PropertyText<'_>> for RecordedAnnotations {
    fn from(mode: PropertyText<'_>) -> Self {
        Self(match mode {
            PropertyText::Recorded(text) => match <&str>::from(text) {
                MODULE_FUTURE_ANNOTATIONS_ENABLED => Some(Flag::Raised),
                MODULE_FUTURE_ANNOTATIONS_DISABLED => Some(Flag::Lowered),
                _ => None,
            },
            PropertyText::Unrecorded => None,
        })
    }
}

/// Shared token spelling carriage rule.
impl From<Kind> for TextCarriage {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Token(_) | Kind::Extra(Extra::Whitespace) => TextCarriage::Carries,
            Kind::Node(_)
            | Kind::Extra(
                Extra::Identifier
                | Extra::Decorator
                | Extra::ElifElseClause
                | Extra::CallArguments
                | Extra::ParameterWithDefault
                | Extra::TypeParams
                | Extra::PatternArguments
                | Extra::PatternKeyword
                | Extra::StringPart
                | Extra::BytesPart
                | Extra::FStringPart
                | Extra::TStringPart
                | Extra::IpyEscapeCommand,
            ) => TextCarriage::Omitted,
        }
    }
}
