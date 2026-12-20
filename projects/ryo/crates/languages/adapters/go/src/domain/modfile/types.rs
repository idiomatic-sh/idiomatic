//! The types of the `modfile` concept: what it reads a line of a `go.mod` file into.

use ryo_language::NameText;
use ryo_language::Offset;

/// Decoded spelling attached to a syntax token, or `Raw` when the raw slice is the spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecodedToken<'a> {
    /// Decoded token text supplied by the reader.
    Decoded(NameText<'a>),
    /// Token uses its raw source slice with no separate decoded text.
    Raw,
}

impl<'a> From<Option<NameText<'a>>> for DecodedToken<'a> {
    fn from(value: Option<NameText<'a>>) -> Self {
        match value {
            Some(text) => Self::Decoded(text),
            None => Self::Raw,
        }
    }
}

impl<'a> From<DecodedToken<'a>> for Option<NameText<'a>> {
    fn from(value: DecodedToken<'a>) -> Self {
        match value {
            DecodedToken::Decoded(text) => Some(text),
            DecodedToken::Raw => None,
        }
    }
}
/// What a piece of a line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PieceKind {
    /// Spaces, tabs and line ends.
    Space,
    /// A word: a verb, a module path or a version, quoted or not.
    Word,
    /// The `(` that opens a block.
    Open,
    /// The `)` that closes a block.
    Close,
    /// A `//` comment, to the end of its line.
    Comment,
}

/// A piece of a line: its kind and the bytes of the file it spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Piece {
    /// What it is.
    pub kind: PieceKind,
    /// Where it starts in the file.
    pub start: Offset,
    /// Where it ends in the file.
    pub end: Offset,
}

/// Whether a block is open after a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OpenedDirective {
    /// No block is open.
    Closed,
    /// A block is open, from where it starts: its lines follow, up to its `)`.
    Open(Offset),
}
