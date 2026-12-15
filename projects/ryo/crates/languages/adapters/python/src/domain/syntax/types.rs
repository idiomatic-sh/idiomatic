//! The types of the `syntax` concept: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;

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
