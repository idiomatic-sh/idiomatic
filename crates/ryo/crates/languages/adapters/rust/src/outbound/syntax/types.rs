//! The types of the `syntax` port: plain data, public fields and derives, with no constructor and no inherent impl.

use ryo_language::{
    Count, ExpansionId, Flag, KindBits, NameText, Offset, Position, PropertyId, ReportText,
};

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

/// What an adapter writes the steps of its walk into: the table's writer of a caller.
pub(crate) trait Output {
    /// Whether decoded string values should be written.
    fn string_values(&self) -> Flag {
        Flag::Raised
    }

    /// Whether decoded numeric properties should be written.
    fn numeric_values(&self) -> Flag {
        Flag::Raised
    }

    /// Opens a syntax node of `kind` at `start`.
    fn enter(&mut self, kind: KindBits, start: Offset);

    /// Closes the open syntax node at `end`.
    fn leave(&mut self, end: Offset);

    /// Emits a token of `kind` over `start..end`, optionally with a parser-decoded value.
    fn token(&mut self, kind: KindBits, start: Offset, end: Offset, decoded: Option<NameText<'_>>);

    /// Emits a token of `kind` over `start..end`, decoding into a reusable scratch buffer when
    /// `write` returns `Flag::Raised` and omitting the decoded value when `Flag::Lowered`.
    fn token_decoded_with(
        &mut self,
        kind: KindBits,
        start: Offset,
        end: Offset,
        write: impl FnOnce(&mut TapeTexts) -> Flag,
    ) {
        let mut scratch = TapeTexts::default();
        let ok = write(&mut scratch);
        let decoded = (ok == Flag::Raised).then_some(NameText::from(scratch.0.as_str()));
        self.token(kind, start, end, decoded);
    }

    /// Records a scalar string property on the open node.
    fn property(&mut self, key: PropertyId, value: NameText<'_>);

    /// Formats a scalar property directly onto the open node.
    ///
    /// # Errors
    ///
    /// Returns any formatting error raised by `value`.
    fn formatted(&mut self, key: PropertyId, value: std::fmt::Arguments<'_>) -> std::fmt::Result;

    /// Records a parser diagnostic over `start..end`.
    fn diagnostic(&mut self, message: ReportText<'_>, start: Offset, end: Offset);

    /// Reopens `host` for appended macro expansion trees.
    fn adopt(&mut self, host: Position);

    /// Records that `at` originated from `expansion` at `host`.
    fn origin(&mut self, at: Position, host: Position, expansion: ExpansionId);

    /// Closes the current macro adoption block.
    fn release(&mut self);
}
