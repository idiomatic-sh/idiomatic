//! The types of the `syntax` concept: plain data, public fields and derives, with no constructor and no inherent impl. A kind is a
//! node of the standard's parsing results, a token of its tokenizer, or one of the few things the tree keeps that the standard
//! does not name; the element table holds its number.

use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::FieldCode;
use ryo_language::NameText;

/// What an element of a CSS syntax tree is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// A node of CSS Syntax Level 3's parsing results.
    Node(Node),
    /// A token of CSS Syntax Level 3's tokenizer.
    Token(Token),
    /// What the tree keeps so that its tokens spell the file, which the standard does not name.
    Extra(Extra),
}

ryo_language::kinds!(@codes pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Error));

/// The role of an element under its parent: under a declaration, its name, each component value of its value, and the `important`
/// of its `!important`; every other edge has none. `syntax_child.field` names it.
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
    /// The name of a declaration, the property it sets: `color` of `color: red`.
    Name,
    /// A component value of a declaration's value: `red` of `color: red`.
    Value,
    /// The keyword of a declaration's `!important`.
    Important,
}

/// Whether a declaration ends with `!important`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Importance {
    /// Ends with `!important`.
    Important,
    /// Does not end with `!important`.
    Regular,
}

/// Whether a declaration starts with an identifier property name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NamePresence {
    /// First non-trivia word is an ident token.
    Present,
    /// First non-trivia word is not an ident token.
    Absent,
}

/// Whether a declaration has a colon separating name from value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ColonPresence {
    /// Second non-trivia word is a colon token.
    Present,
    /// No colon token follows the property name.
    Absent,
}

/// Zero-based index of a non-trivia word inside a declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WordPosition(pub(crate) usize);

/// Total count of non-trivia words inside a declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WordTotal(pub(crate) usize);

/// A word of a declaration: a part of it that is no white space and no comment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Word<'a> {
    /// What it is.
    pub kind: Kind,
    /// The text of it as it is written; none for a node.
    pub spelled: NameText<'a>,
    /// What the library decoded of it.
    pub decoded: Option<NameText<'a>>,
}

impl From<Field> for FieldCode {
    fn from(field: Field) -> Self {
        let raw: u16 = match field {
            Field::None => 0_u16,
            Field::Name => 1_u16,
            Field::Value => 2_u16,
            Field::Important => 3_u16,
        };
        FieldCode(raw)
    }
}

impl From<Field> for NameText<'static> {
    fn from(field: Field) -> Self {
        Self::from(<&'static str>::from(field))
    }
}
