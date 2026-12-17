//! The types of the `syntax` concept: plain data, public fields and derives, with no constructor
//! and no inherent impl. A kind of node or token is a node, a token or an extra, named in kebab case; the element table holds its number.
use crate::domain::extras::types::Extra;
use crate::domain::language::constants::{
    COMMENTED_DOTFILES, COMMENTED_EXTENSION, COMMENTED_PREFIXES, EXTENSION, WORKSPACE_EXTENSION,
};
use crate::domain::language::types::FileName;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::FieldCode;
use ryo_language::KindBits;
use ryo_language::NameText;
use ryo_language::author::types::SourcePath;

/// What a node or a token of a json syntax tree is: a node or a token of the standard, or an extra the standard lacks. The element table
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

/// Whether a string is the name of a member, a key, or a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Keyness {
    /// The name of a member.
    Key,
    /// A value, or no string.
    Other,
}

/// How the text of a file is read: the grammar of the standard alone, or the grammar of JSON with comments, which also accepts
/// comments and a comma after the last member or value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dialect {
    /// JSON as RFC 8259 defines it.
    Strict,
    /// JSON with comments, as the configuration files of TypeScript and VS Code are written.
    Jsonc,
}

impl From<SourcePath<'_>> for Dialect {
    fn from(path: SourcePath<'_>) -> Self {
        let raw = <&str>::from(path);
        let FileName(name) = FileName::from(path);
        let extended = name.ends_with(EXTENSION)
            && COMMENTED_PREFIXES
                .iter()
                .any(|prefix| name.starts_with(prefix));
        if raw.ends_with(COMMENTED_EXTENSION)
            || raw.ends_with(WORKSPACE_EXTENSION)
            || COMMENTED_DOTFILES.contains(&name)
            || extended
        {
            Dialect::Jsonc
        } else {
            Dialect::Strict
        }
    }
}

/// Whether an element is a value of the grammar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Valueness {
    /// A string, a number, a literal, an object or an array.
    Value,
    /// Anything else.
    Other,
}

/// The role of an element under its parent, named by the part of RFC 8259's grammar it is: a member's `name` and `value`
/// (`member = string name-separator value`, ECMA-404's name and value), each `value` of an array
/// (`array = begin-array [ value *( value-separator value ) ] end-array`) and the `value` of the document (`JSON-text = ws value ws`).
/// Every other edge has none: punctuation, white space and comments, which their kinds name, and the members of an object, the whole
/// of what its rule repeats. `syntax_child.field` names it.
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
    /// The name of a member: `"a"` of `"a": 1`.
    Name,
    /// The value of a member, an element of an array, or the document's value: `1` of `"a": 1`, each of `[1, 2]`.
    Value,
}

ryo_language::kinds!(@codes pub(super) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Error));

impl From<Kind> for KindBits {
    fn from(kind: Kind) -> Self {
        kind_bits(kind)
    }
}

impl From<KindBits> for Kind {
    fn from(bits: KindBits) -> Self {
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
