//! The types of the `syntax` concept: plain data, public fields and derives, with no constructor
//! and no inherent impl. A kind of node or token is a node, a token or an extra, named in kebab case (`keyval`,
//! `basic-string`, `ws`); the element table holds its number.

use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::FieldCode;
use ryo_language::NameText;
use ryo_language::ValueKind;

/// What a node or a token of a TOML syntax tree is: a node or a token of `toml.abnf`, or an extra the standard lacks. The element table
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

/// The role of an element under its parent, named by the element of `toml.abnf` it is in its parent's rule: a key-value's `key` and
/// `val` (`keyval = key keyval-sep val`), a table header's `key` (`std-table = std-table-open key std-table-close`, `array-table` the
/// same), each `simple-key` of a key (`dotted-key = simple-key 1*( dot-sep simple-key )`), and each `val` of an array
/// (`array-values`). Every other edge has none: punctuation and white space, which their kinds name, and the key-values of a table or an
/// inline table, which are the whole of what their rule repeats. `syntax_child.field` names it.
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
    /// The key of a key-value or of a table header: `a.b` of `a.b = 1` and of `[a.b]`.
    Key,
    /// The value of a key-value, or an element of an array: `1` of `a = 1`, each of `[1, 2]`.
    Val,
    /// One part of a key: `a` and `b` of `a.b`.
    SimpleKey,
}

impl From<Field> for FieldCode {
    fn from(field: Field) -> Self {
        let raw = match field {
            Field::None => 0_u16,
            Field::Key => 1_u16,
            Field::Val => 2_u16,
            Field::SimpleKey => 3_u16,
        };
        FieldCode(raw)
    }
}

impl From<Field> for NameText<'static> {
    fn from(field: Field) -> Self {
        NameText::from(<&'static str>::from(field))
    }
}

impl From<(Kind, Kind)> for Field {
    fn from((parent, element): (Kind, Kind)) -> Self {
        match parent {
            Kind::Node(Node::Keyval) if element == Kind::Node(Node::Key) => Field::Key,
            Kind::Node(Node::Keyval | Node::Array)
                if Option::<ValueKind>::from(element).is_some() =>
            {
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

impl From<Kind> for Option<ValueKind> {
    fn from(kind: Kind) -> Self {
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
