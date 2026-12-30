//! Haskell `Kind` vocabulary mapping nodes, tokens, and extras to dense `KindBits`.

use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;

/// Every element kind in a Haskell syntax tree: AST production, lexical token, or extra trivia.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// Concrete AST production.
    Node(Node),
    /// Lexical token or comment trivia.
    Token(Token),
    /// Whitespace trivia separating tokens.
    Extra(Extra),
}

ryo_language::kinds!(@codes pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Token(Token::ErrorLex));
