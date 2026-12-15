//! The types of the `syntax` concept: plain data, public fields and derives, with no constructor
//! and no inherent impl. A kind of node or token is a node, a token or an extra, named in kebab case; the element table holds its number.

use super::constants::{
    ACTION, ANCHOR, AREA, AUDIO, BASE, BLOCKQUOTE, BUTTON, CITE, DATA, DEL, EMBED, EMPTY, FORM,
    FORMACTION, HREF, HTML_NAMESPACE, IFRAME, IMG, INLINE_QUOTE, INPUT, INS, LINK, OBJECT, POSTER,
    SCRIPT, SOURCE, SRC, SVG_NAMESPACE, TRACK, VIDEO, XLINK_NAMESPACE,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Position;
use ryo_language::{FieldCode, NameText, PropertyId};

/// What a node or a token of a html syntax tree is: a node or a token of the standard, or an extra the standard lacks. The element table
/// holds its number: the nodes first, then the tokens, then the extras, each in the order of its enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// A node.
    Node(Node),
    /// A token.
    Token(Token),
    /// A kind the standard lacks.
    Extra(Extra),
}

ryo_language::kinds!(@codes pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Error));

/// Whether a syntax position is the document root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rootness {
    /// Document root.
    Root,
    /// A descendant.
    Inner,
}

/// Native DOM scalar properties, distinct from source tokens and child edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Property {
    /// Local name.
    Name,
    /// Namespace URI.
    Namespace,
    /// Namespace prefix.
    Prefix,
    /// Decoded text or attribute value.
    Value,
    /// Doctype public identifier.
    PublicId,
    /// Doctype system identifier.
    SystemId,
    /// Document quirks mode.
    DocumentMode,
}

/// The role of an element under its parent: a DOM scalar property's node is in the role of its property, an attribute in the role
/// `attribute` under its element, and every other edge has none. `syntax_child.field` names it.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Hash,
    strum::EnumIter,
    strum::IntoStaticStr,
    strum::FromRepr,
    strum::EnumCount,
)]
#[strum(serialize_all = "kebab-case")]
#[repr(u16)]
pub(crate) enum Field {
    /// The edge has no role.
    #[default]
    None,
    /// An attribute of an element.
    Attribute,
    /// A local name.
    Name,
    /// A namespace URI.
    Namespace,
    /// A namespace prefix.
    Prefix,
    /// A decoded value.
    Value,
    /// A doctype's public identifier.
    PublicId,
    /// A doctype's system identifier.
    SystemId,
    /// The document's quirks mode.
    DocumentMode,
}

/// The result of the section classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    /// The matching form.
    Section,
    /// Any other form.
    Other,
}

/// What an element or attribute defines: a titled section, named by the heading that is its title, or an anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Defined {
    /// A sectioning element with a heading: the heading's element.
    Section(Position),
    /// An `id`, or the `name` of an anchor element.
    Label,
    /// Nothing.
    Nothing,
}

/// The result of the readability classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Readability {
    /// The matching form.
    Prose,
    /// Any other form.
    Excluded,
}

/// Whether an element continues the run of text around it or holds a run of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Flow {
    /// The element is part of the run around it (a link, emphasis).
    Inline,
    /// The element holds a run of its own (a paragraph, a heading, a cell).
    Block,
}

/// The result of the anchor classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Anchor {
    /// The matching form.
    Definition,
    /// Any other form.
    Other,
}

/// The result of the reference classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reference {
    /// The matching form.
    Url,
    /// Any other form.
    Other,
}

/// Whether a title has a word yet: the next word is a space after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wording {
    /// No word yet.
    Silent,
    /// A word.
    Words,
}

impl From<Field> for FieldCode {
    fn from(field: Field) -> Self {
        let raw: u16 = match field {
            Field::None => 0,
            Field::Attribute => 1,
            Field::Name => 2,
            Field::Namespace => 3,
            Field::Prefix => 4,
            Field::Value => 5,
            Field::PublicId => 6,
            Field::SystemId => 7,
            Field::DocumentMode => 8,
        };
        FieldCode(raw)
    }
}

impl From<Field> for NameText<'static> {
    fn from(field: Field) -> Self {
        let name: &'static str = field.into();
        NameText::from(name)
    }
}

impl From<Property> for PropertyId {
    fn from(property: Property) -> Self {
        let raw: u16 = match property {
            Property::Name => 1,
            Property::Namespace => 2,
            Property::Prefix => 3,
            Property::Value => 4,
            Property::PublicId => 5,
            Property::SystemId => 6,
            Property::DocumentMode => 7,
        };
        PropertyId(raw)
    }
}

impl From<Property> for Node {
    fn from(property: Property) -> Self {
        match property {
            Property::Name => Node::Name,
            Property::Namespace => Node::Namespace,
            Property::Prefix => Node::Prefix,
            Property::Value => Node::Value,
            Property::PublicId => Node::PublicId,
            Property::SystemId => Node::SystemId,
            Property::DocumentMode => Node::DocumentMode,
        }
    }
}

impl From<Kind> for Field {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Node(Node::Name) => Field::Name,
            Kind::Node(Node::Namespace) => Field::Namespace,
            Kind::Node(Node::Prefix) => Field::Prefix,
            Kind::Node(Node::Value) => Field::Value,
            Kind::Node(Node::PublicId) => Field::PublicId,
            Kind::Node(Node::SystemId) => Field::SystemId,
            Kind::Node(Node::DocumentMode) => Field::DocumentMode,
            Kind::Node(Node::Attribute) => Field::Attribute,
            Kind::Node(
                Node::SourceFile
                | Node::Document
                | Node::DocumentType
                | Node::Element
                | Node::Text
                | Node::Comment
                | Node::DocumentFragment,
            )
            | Kind::Token(_)
            | Kind::Extra(_) => Field::None,
        }
    }
}

impl From<([NameText<'_>; 2], [NameText<'_>; 2])> for Reference {
    fn from((element, attribute): ([NameText<'_>; 2], [NameText<'_>; 2])) -> Self {
        let [element_namespace, tag] = element.map(<&str>::from);
        let [namespace, name] = attribute.map(<&str>::from);
        let matches = match element_namespace {
            HTML_NAMESPACE if namespace.is_empty() => match name {
                HREF => matches!(tag, ANCHOR | AREA | BASE | LINK),
                SRC => matches!(
                    tag,
                    AUDIO | EMBED | IFRAME | IMG | INPUT | SCRIPT | SOURCE | TRACK | VIDEO
                ),
                ACTION => tag == FORM,
                POSTER => tag == VIDEO,
                CITE => matches!(tag, BLOCKQUOTE | DEL | INS | INLINE_QUOTE),
                DATA => tag == OBJECT,
                FORMACTION => matches!(tag, BUTTON | INPUT),
                _ => false,
            },
            SVG_NAMESPACE => name == HREF && matches!(namespace, EMPTY | XLINK_NAMESPACE),
            _ => false,
        };
        if matches {
            Reference::Url
        } else {
            Reference::Other
        }
    }
}
