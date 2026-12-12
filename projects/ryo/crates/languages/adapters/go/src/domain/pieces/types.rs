//! The types of the `pieces` concept: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::grammar::types::{ByteIndex, Index};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;

/// Where a piece was found among the nodes, so that of two nodes over the same bytes the one found first holds the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PieceOrder(pub u32);

/// A node of `go/ast` found in the library's tree: its kind and the bytes it spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Placed {
    /// What it is.
    pub kind: Node,
    /// Where it starts.
    pub start: ByteIndex,
    /// Where it ends.
    pub end: ByteIndex,
    /// Where it was found.
    pub order: PieceOrder,
}

/// A token of `go/token` and its half-open source byte range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Lexeme {
    /// What it is.
    pub kind: Token,
    /// Exactly the bytes written, including delimiters and escapes.
    pub span: std::ops::Range<ByteIndex>,
}

/// What the reading of one file finds: the nodes and the tokens, and the pointer types of the
/// library's tree that are the `*` of a conversion in `go/ast`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AstPieces {
    /// The nodes of `go/ast`.
    pub nodes: Vec<Placed>,
    /// The tokens of `go/token`, in the order of the file.
    pub lexemes: Vec<Lexeme>,
    /// The pointer types read as the `*` of a conversion.
    pub consumed: Vec<Index>,
}

/// Orders the pieces of a completed file.
#[derive(Debug)]
pub(crate) struct PieceArranger<I> {
    /// Kit selected by the provider.
    pub(crate) instruments: I,
}
