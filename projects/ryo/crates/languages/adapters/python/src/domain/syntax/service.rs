//! Python syntax kinds and their standard categories.

use super::interface::Syntax;
use super::types::Kind;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::{Category, Node};
use crate::domain::tokens::types::Token;

ryo_language::kinds!(pub Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Token(Token::Errortoken));

/// Python's standard syntax classification.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SyntaxService<I> {
    /// Recorder selected at provider construction.
    instruments: I,
}

impl<I: ryo_language::Instruments> SyntaxService<I> {
    /// Select the standard grammar.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> Syntax for SyntaxService<I> {
    fn names(&self) -> ryo_language::WalkKinds {
        kind_names(&self.instruments)
    }

    fn category_of(&self, bits: ryo_language::KindBits) -> Category {
        match kind_of(bits) {
            Kind::Node(each) => Category::from(each),
            Kind::Token(_) | Kind::Extra(_) => Category::Other,
        }
    }
}
