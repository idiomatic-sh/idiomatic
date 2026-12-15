//! The `syntax` service: free functions named by verb over the domain's types, with no IO and no
//! ports. It maps a kind to the number the file tree holds and back, says its name, and says the role a node of a kind has under
//! its parent.

use super::types::{Field, Kind, kind_name, kinds};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{FieldCode, NameText};
use strum::IntoEnumIterator as _;

ryo_language::kinds!(@names pub(crate));

/// The number the file tree holds for a role.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) const fn field_bits(field: Field) -> FieldCode {
    let number: u16 = match field {
        Field::None => 0,
        Field::Children => 1,
        Field::Value => 2,
        Field::Checked => 3,
    };
    FieldCode(number)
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
