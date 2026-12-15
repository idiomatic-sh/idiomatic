//! The `syntax` service: free functions named by verb over the domain's types, with no IO and no
//! ports. It maps a kind to the number the element table holds and back, says its name, and moves
//! about a file's syntax tree: a position is an element of the table; its kind is the language's own.

use super::types::{Field, Kind, kind_name, kinds};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{FieldCode, NameText, ValueKind};
use strum::IntoEnumIterator as _;

ryo_language::kinds!(@names pub(crate));

/// What a value of `kind` is; nothing for an element that is no value.
#[must_use = "returns the TOML value kind for a syntax element kind"]
pub(crate) fn value_kind(kind: Kind) -> Option<ValueKind> {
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
        Kind::Node(Node::Toml | Node::StdTable | Node::ArrayTable | Node::Keyval | Node::Key)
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

/// The number the element table holds for a role.
#[must_use = "returns the numeric field code for a TOML role"]
pub(crate) const fn field_bits(field: Field) -> FieldCode {
    let raw = match field {
        Field::None => 0_u16,
        Field::Key => 1_u16,
        Field::Val => 2_u16,
        Field::SimpleKey => 3_u16,
    };
    FieldCode(raw)
}

/// A role's name, in kebab case: text that leaves the engine.
#[must_use = "returns the kebab-case name for a TOML field role"]
pub(crate) fn field_name(field: Field) -> NameText<'static> {
    NameText::from(<&'static str>::from(field))
}

/// Every role, in the order of their numbers.
pub(crate) fn fields() -> impl Iterator<Item = Field> {
    Field::iter()
}

/// The role of an element of `element` kind under a parent of `parent` kind, by the element of `toml.abnf` it is in its parent's rule.
#[must_use = "returns the child role under the parent kind"]
pub(crate) fn field_between(parent: Kind, element: Kind) -> Field {
    match parent {
        Kind::Node(Node::Keyval) if element == Kind::Node(Node::Key) => Field::Key,
        Kind::Node(Node::Keyval | Node::Array) if value_kind(element).is_some() => Field::Val,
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
