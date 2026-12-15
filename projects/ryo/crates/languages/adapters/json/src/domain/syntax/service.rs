//! Assemble the JSON vocabulary and convert between grammar and tree codes.

use super::types::{Field, Kind, Valueness};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::FieldCode;
use ryo_language::NameText;
use ryo_language::walk::interface::SyntaxServicePort;
use ryo_language::{ByteSlice, FileColumns, FileId, Instruments, NodeId, Position};
use strum::IntoEnumIterator as _;

ryo_language::kinds!(pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Error));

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
            || kind_name(kind_of(ryo_language::Element::from((table, at)).kind)),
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
            fields: ryo_language::FieldNames(Field::iter().map(NameText::from).collect()),
            fixed: ryo_language::FixedNames(Vec::new()),
        }
    }
}

impl From<Kind> for ryo_language::KindBits {
    fn from(kind: Kind) -> Self {
        kind_bits(kind)
    }
}

impl From<ryo_language::KindBits> for Kind {
    fn from(bits: ryo_language::KindBits) -> Self {
        kind_of(bits)
    }
}

impl From<Kind> for NameText<'static> {
    fn from(kind: Kind) -> Self {
        kind_name(kind)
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
        FieldCode(raw)
    }
}

impl From<Field> for NameText<'static> {
    fn from(field: Field) -> Self {
        let text: &'static str = field.into();
        Self::from(text)
    }
}
