//! Python grammar `Kind` vocabulary mapping nodes, tokens, and extras to dense `KindBits`.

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
