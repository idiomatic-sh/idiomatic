//! The types of the `siblings` concept: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Position;

/// A structural child or a scanner token with no projected position.
#[derive(Clone, Copy, Debug)]
pub(super) struct Sibling {
    /// Only projected elements have an id.
    pub(super) id: Option<Position>,
    /// The syntax kind used for field classification.
    pub(super) kind: Kind,
}

/// Kind of the immediately preceding non-trivia sibling, or absent at the head.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PreviousSibling {
    /// Kind of the preceding non-trivia sibling.
    Present(Kind),
    /// No non-trivia sibling precedes this element.
    Absent,
}

impl From<Option<Kind>> for PreviousSibling {
    fn from(value: Option<Kind>) -> Self {
        match value {
            Some(kind) => Self::Present(kind),
            None => Self::Absent,
        }
    }
}

impl From<PreviousSibling> for Option<Kind> {
    fn from(value: PreviousSibling) -> Self {
        match value {
            PreviousSibling::Present(kind) => Some(kind),
            PreviousSibling::Absent => None,
        }
    }
}

/// Opening delimiter token of a field list, or absent when unenclosed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpeningToken {
    /// Opening delimiter token (`(`, `{`, or `[`).
    Present(Token),
    /// Field list has no opening delimiter token.
    Absent,
}

impl From<Option<Token>> for OpeningToken {
    fn from(value: Option<Token>) -> Self {
        match value {
            Some(token) => Self::Present(token),
            None => Self::Absent,
        }
    }
}

impl From<OpeningToken> for Option<Token> {
    fn from(value: OpeningToken) -> Self {
        match value {
            OpeningToken::Present(token) => Some(token),
            OpeningToken::Absent => None,
        }
    }
}
/// Which siblings are counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WantedSibling {
    /// Every node.
    Node,
    /// The nodes of one kind.
    NodeOf(Node),
    /// The tokens of one kind.
    Token(Token),
    /// The tokens that assign: `=`, `:=` and an operator with `=`.
    Assigning,
}

/// Whether an element is one a count wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Match {
    /// It is.
    Wanted,
    /// It is not.
    Other,
}

/// Whether an element is trivia, which no field of `go/ast` holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Triviality {
    /// A comment, white space or bytes the parser could not read.
    Trivia,
    /// Any other element.
    Significant,
}

/// Whether an element stands at an end of its siblings, trivia left out: the first, or the last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Standing {
    /// It does.
    Edge,
    /// It does not.
    Inside,
}

/// A child of a value specification before the initializer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeclarationPart {
    /// A binding at the head or after a comma.
    Name,
    /// The type following the name list.
    Type,
}
