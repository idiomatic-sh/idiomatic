//! Grammar vocabulary and role classification.
use super::constants::{
    ACTION, ANCHOR, AREA, AUDIO, BASE, BLOCKQUOTE, BUTTON, CITE, DATA, DEL, EMBED, EMPTY, FORM,
    FORMACTION, HREF, HTML_NAMESPACE, IFRAME, IMG, INLINE_QUOTE, INPUT, INS, LINK, OBJECT, POSTER,
    SCRIPT, SOURCE, SRC, SVG_NAMESPACE, TRACK, VIDEO, XLINK_NAMESPACE,
};
use super::interface::{Attributes, Properties, Syntax};
use super::types::{Field, Kind, Property, Reference};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{
    FieldCode, NameText, PropertyId, field_code_from_le_bytes, property_id_from_le_bytes,
};
use ryo_language::{FileCompleteness, KindBits, SyntaxCompleteness, TextCarriage};
use strum::IntoEnumIterator as _;

ryo_language::kinds!(pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Error));

/// The grammar reader bound to the provider kit.
#[derive(Clone, Debug)]
pub(crate) struct SyntaxService<I> {
    /// Instruments for vocabulary construction.
    instruments: I,
}

impl<I: ryo_language::Instruments> SyntaxService<I> {
    /// Select the provider's instruments.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> Syntax for SyntaxService<I> {
    fn field_name(&self, field: Field) -> NameText<'static> {
        let name: &'static str = field.into();
        NameText::from(name)
    }
    fn fields(&self) -> impl Iterator<Item = Field> {
        Field::iter()
    }
    fn names(&self) -> ryo_language::WalkKinds {
        kind_names(&self.instruments)
    }
    fn completeness(&self, errors: ryo_language::Count) -> FileCompleteness {
        // Every diagnostic of the parser says its syntax was recovered, and a recovered tree leaves its token stream in part too.
        let wholeness = if usize::from(errors) == 0 {
            SyntaxCompleteness::Complete
        } else {
            SyntaxCompleteness::Incomplete
        };
        FileCompleteness {
            syntax: wholeness,
            lexical: wholeness,
        }
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        // The tokens and extras of the file, and the properties the tree holds as leaves of their own: each has its text for a word.
        match kind_of(kind) {
            Kind::Token(_)
            | Kind::Extra(_)
            | Kind::Node(
                Node::Name
                | Node::Namespace
                | Node::Prefix
                | Node::Value
                | Node::PublicId
                | Node::SystemId
                | Node::DocumentMode,
            ) => TextCarriage::Carries,
            Kind::Node(
                Node::SourceFile
                | Node::Document
                | Node::DocumentType
                | Node::Element
                | Node::Attribute
                | Node::Text
                | Node::Comment
                | Node::DocumentFragment,
            ) => TextCarriage::Omitted,
        }
    }
}

impl<I: ryo_language::Instruments> Attributes for SyntaxService<I> {
    fn url_valued(&self, element: [NameText<'_>; 2], attribute: [NameText<'_>; 2]) -> Reference {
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

impl<I: ryo_language::Instruments> Properties for SyntaxService<I> {
    fn field_bits(&self, field: Field) -> FieldCode {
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
        field_code_from_le_bytes(raw.to_le_bytes())
    }
    fn property_id(&self, property: Property) -> PropertyId {
        let raw: u16 = match property {
            Property::Name => 1,
            Property::Namespace => 2,
            Property::Prefix => 3,
            Property::Value => 4,
            Property::PublicId => 5,
            Property::SystemId => 6,
            Property::DocumentMode => 7,
        };
        property_id_from_le_bytes(raw.to_le_bytes())
    }
    fn property_node(&self, property: Property) -> Node {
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
    fn field_of_kind(&self, kind: Kind) -> Field {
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
