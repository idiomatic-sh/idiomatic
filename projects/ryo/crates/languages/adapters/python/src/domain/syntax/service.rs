//! Python syntax kinds and their standard categories.

use super::interface::Syntax;
use super::types::Kind;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::{Category, Node};
use crate::domain::tokens::types::Token;

ryo_language::kinds!(pub Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Token(Token::Errortoken));

/// Python's standard syntax classification.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SyntaxService;

impl SyntaxService {
    /// Select the standard grammar.
    pub(crate) const fn new() -> Self {
        Self
    }
}

impl Syntax for SyntaxService {
    fn category_of(&self, kind: Kind) -> Category {
        match kind {
            Kind::Node(each) => Category::from(each),
            Kind::Token(_) | Kind::Extra(_) => Category::Other,
        }
    }
}
