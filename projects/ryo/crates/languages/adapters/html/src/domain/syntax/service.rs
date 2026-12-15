//! The `syntax` service: free functions named by verb over the domain's types, with no IO and no
//! ports. It maps a kind to the number the node table holds and back, says its name, and says the role a node of a kind has under its
//! parent.

use super::constants::{
    ACTION, ANCHOR, AREA, AUDIO, BASE, BLOCKQUOTE, BUTTON, CITE, DATA, DEL, EMBED, EMPTY, FORM,
    FORMACTION, HREF, HTML_NAMESPACE, IFRAME, IMG, INLINE_QUOTE, INPUT, INS, LINK, OBJECT, POSTER,
    SCRIPT, SOURCE, SRC, SVG_NAMESPACE, TRACK, VIDEO, XLINK_NAMESPACE,
};
use super::types::{Field, Kind, Property, Reference, kind_name, kinds};
use crate::domain::nodes::types::Node;
use ryo_language::{FieldCode, NameText, PropertyId};
use strum::IntoEnumIterator as _;

ryo_language::kinds!(@names pub(crate));

/// Whether the attribute `attribute` of the element `element`, each given as its namespace then its local name, holds a URL: the
/// attributes HTML defines as URLs, and an SVG `href`.
#[must_use = "returns whether the attribute holds a URL reference"]
pub(crate) fn url_valued(element: [NameText<'_>; 2], attribute: [NameText<'_>; 2]) -> Reference {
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

/// The stable scalar-property number exposed by this language.
#[must_use = "returns the stable scalar property identifier"]
pub(crate) const fn property_id(property: Property) -> PropertyId {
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

/// The node a DOM scalar property is written as under the node it belongs to.
#[must_use = "returns the DOM node kind representing this scalar property"]
pub(crate) const fn property_node(property: Property) -> Node {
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

/// The number the element table holds for a role.
#[must_use = "returns the encoded field code stored in the file tree"]
pub(crate) const fn field_bits(field: Field) -> FieldCode {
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

/// A role's name, in kebab case: text that leaves the engine.
#[must_use = "returns the kebab-case field name"]
pub(crate) fn field_name(field: Field) -> NameText<'static> {
    let name: &'static str = field.into();
    NameText::from(name)
}

/// Every role, in the order of their numbers.
pub(crate) fn fields() -> impl Iterator<Item = Field> {
    Field::iter()
}

/// The role an element of `kind` has under its parent: the role is the kind's alone.
#[must_use = "returns the structural field role for this syntax kind"]
pub(crate) const fn field_of_kind(kind: Kind) -> Field {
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

use ryo_language::walk::interface::SyntaxServicePort;
use ryo_language::{ByteSlice, FileColumns, FileId, Instruments, NodeId, Position};
/// Builds the ordered names under the registering worker's instruments.
#[derive(Clone)]
pub(super) struct SyntaxService<I, C, Q> {
    /// Encoder selected for this provider.
    cells: C,
    /// Resolves the element form in the published file.
    lookup: Q,
    /// Measures collection of the kind names.
    instruments: I,
}

impl<Q: ryo_language::TreeLookup, I: Instruments, C: ryo_language::Cells> SyntaxService<I, C, Q> {
    /// Bind the registering worker.
    pub(super) const fn new(instruments: I, cells: C, lookup: Q) -> Self {
        Self {
            cells,
            lookup,
            instruments,
        }
    }
}

impl<Q: ryo_language::TreeLookup, I: Instruments, C: ryo_language::Cells> SyntaxServicePort
    for SyntaxService<I, C, Q>
{
    fn node(&self, file: FileId, at: Position) -> NodeId {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxService.node)
            )
            .into(),
            || self.cells.node_id(file, at),
        )
    }

    fn kind(&self, table: &FileColumns, at: Position) -> NameText<'static> {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxService.kind)
            )
            .into(),
            || {
                kind_name(super::types::kind_of(
                    ryo_language::Element::from((table, at)).kind,
                ))
            },
        )
    }

    fn token_text<'a>(
        &self,
        table: &FileColumns,
        source: ByteSlice<'a>,
        at: Position,
    ) -> ByteSlice<'a> {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxService.token_text)
            )
            .into(),
            || {
                if self.lookup.form_of(table, at) != ryo_language::ElementForm::Token {
                    return ByteSlice::default();
                }
                let span = ryo_language::Element::from((table, at)).span;
                let (Ok(from), Ok(to)) = (
                    usize::try_from(u32::from(span.start)),
                    usize::try_from(u32::from(span.end)),
                ) else {
                    return ByteSlice::default();
                };
                let bytes = <&[u8]>::from(source);
                ByteSlice::from(bytes.get(from..to).unwrap_or_default())
            },
        )
    }

    fn vocabulary(&self) -> ryo_language::WalkVocabulary {
        ryo_language::WalkVocabulary {
            kinds: kind_names(&self.instruments),
            fields: ryo_language::FieldNames(fields().map(field_name).collect()),
            fixed: ryo_language::FixedNames(Vec::new()),
        }
    }
}
