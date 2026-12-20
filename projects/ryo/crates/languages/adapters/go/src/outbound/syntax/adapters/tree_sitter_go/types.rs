//! The types of the `tree_sitter_go` adapter: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::grammar::types::{ByteIndex, Index, RawNodes};
use crate::domain::pieces::types::AstPieces;
use crate::domain::syntax::types::Kind;
use crate::domain::tree_shapes::types::ShapeVisitStack;
use ryo_language::Offset;
use ryo_language::author::types::ByteSlice;
use ryo_language::{ByteSpan, ChildOrdinal, Count, Position};
use std::ops::Range;
use tree_sitter::Parser;
/// A spelling the language has no token for: the text the library names an anonymous node by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Unspelled<'a>(pub &'a str);

/// A kind of node the adapter has no form for: the library's name for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Unrecognized<'a>(pub &'a str);

/// How far into the file the text the library reads starts: after a byte order mark, which `go/scanner` skips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Base(pub usize);

/// What the library says about a place of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Report {
    /// Where it starts.
    pub start: ByteIndex,
    /// Where it ends.
    pub end: ByteIndex,
    /// What is said.
    pub said: Said,
}

/// What a report says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Said {
    /// Text the parser could not read.
    Unreadable,
    /// A token the parser expected.
    Missing,
    /// A statement outside a function.
    OutsideFunction,
    /// A list that needs a comma before its line break.
    NeedsComma,
    /// A string with no closing quote.
    Unterminated,
}

/// What the library says of a node it reads in a place Go does not allow, which the library does not call an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Misreading {
    /// A statement outside a function.
    Statement,
    /// A list that ends with a line break after its last element and has no comma there.
    Comma,
    /// Nothing: the node is where Go has it.
    Fits,
}

/// Whether a list lacks a required trailing comma before its closing delimiter on a new line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CommaState {
    /// Missing trailing comma before newline.
    Missing,
    /// Trailing comma present or not required.
    Present,
}

/// Cursor tracking the emitted token boundary and readable length while streaming a tree into an `Output`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WriteCursor<'b> {
    /// Where the last token written ends.
    pub end: Offset,
    /// How many bytes of the file the library read.
    pub readable: Count,
    /// The file's bytes.
    pub bytes: ByteSlice<'b>,
}

/// Per-worker reusable parser and bounded-capacity scratch buffers for `SyntaxTreeSitterGoAdapter`.
#[derive(Default)]
pub(crate) struct TreeSitterBuffers {
    /// Lazily initialized tree-sitter Go parser reused across files.
    pub(crate) parser: Option<Parser>,
    /// Reusable concrete syntax node table (retained up to a bounded high-water mark).
    pub(crate) nodes: RawNodes,
    /// Reusable cursor parent stack during concrete tree construction.
    pub(crate) open_concrete: Vec<Index>,
    /// Reusable parser diagnostics buffer.
    pub(crate) reports: Vec<Report>,
    /// Reusable arranged AST pieces buffer (retained up to a bounded high-water mark).
    pub(crate) pieces: AstPieces,
    /// Reusable DFS stack for `domain::shapes::service::find_into`.
    pub(crate) pending: ShapeVisitStack,
    /// Reusable open-node end-offset stack during tree emission.
    pub(crate) open_write: Vec<Container>,
    /// Scanner boundaries for field classification without a token suffix.
    pub(crate) ranges: Vec<Range<usize>>,
    /// Positions of skipped illegal runs in the node-only lexical sequence.
    pub(crate) illegal: Vec<usize>,
    /// Native token ranges between structural siblings.
    pub(crate) runs: Vec<TokenRun>,
    /// Leaf counts already projected for each container.
    pub(crate) counts: Vec<ChildOrdinal>,
}

/// A live Go AST parent.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Container {
    /// Absolute node id.
    pub id: Position,
    /// End of this construct.
    pub end: Offset,
    /// Structural child count.
    pub children: ChildOrdinal,
}

/// A contiguous slice of native lexemes belonging to a single parent.
pub(crate) struct TokenRun {
    /// The parent and preceding node count.
    pub owner: Container,
    /// Source interval including any intervening gaps.
    pub span: ByteSpan,
    /// Go scanner lexemes in this interval.
    pub tokens: Range<Count>,
}

/// One Go token or an uncovered source interval between native tokens.
pub(super) struct SourcePiece {
    /// Grammar or trivia kind.
    pub kind: Kind,
    /// Byte range in the original file.
    pub span: ByteSpan,
}
