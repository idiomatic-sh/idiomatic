//! The types of the `syntax` port: plain data, public fields and derives, with no constructor and no inherent impl.

use ryo_language::{Count, KindBits, Offset, Position, PropertyId};

/// The names of the built-in macros whose arguments are never code (`stringify!`, `concat!`, `env!`, `cfg!`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OpaqueMacros<'a>(pub &'a [&'a str]);

/// Rust source, as the bytes of a file, borrowed: what the port reads into a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SyntaxSource<'a>(pub &'a [u8]);

/// Byte range in the tape's text buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TextRange {
    /// Inclusive start offset.
    pub(crate) from: Count,
    /// Exclusive end offset.
    pub(crate) to: Count,
}

/// Concatenated text buffer owned by a syntax `Tape`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TapeTexts(pub(crate) String);

/// One step the parser took, as the table's writer is told of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TapeStep {
    /// A node begins at the offset.
    Enter(KindBits, Offset),
    /// The node last entered ends at the offset.
    Leave(Offset),
    /// A token spans the offsets and has the text at the byte range in the tape's texts, if decoded.
    Token(KindBits, Offset, Offset, Option<TextRange>),
    /// The node last entered has a property with the text at the byte range.
    Property(PropertyId, TextRange),
    /// The parser could not read the span; its message is the text at the byte range.
    Diagnostic(TextRange, Offset, Offset),
    /// What follows is the expansion of the call at the position.
    Adopt(Position),
    /// What follows is no longer an expansion.
    Release,
}

/// The parser's steps for one file and the texts they carry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tape {
    /// The steps in order.
    pub(crate) steps: Vec<TapeStep>,
    /// The texts the steps carry, end to end.
    pub(crate) texts: TapeTexts,
}
