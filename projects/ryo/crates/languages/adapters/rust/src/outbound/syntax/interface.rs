//! What the `syntax` port asks of the outside: Rust source text in, the element table of its syntax tree out.

use super::types::{SyntaxSource, TapeTexts};
use ryo_language::{
    ExpansionId, Flag, KindBits, NameText, Offset, Position, PropertyId, ReportText, SourceWords,
    WalkError,
};

/// What every `syntax` adapter implements.
pub(crate) trait SyntaxPort: Send + Sync {
    /// Returns the source-word screening metadata owned by this parser adapter.
    fn source_words(&self) -> SourceWords;

    /// Walks Rust text into `out`, step by step, in preorder; macro arguments are read again under their call.
    ///
    /// # Errors
    ///
    /// Returns `WalkError::Library` if the syntax adapter refuses the file.
    fn read(&self, text: SyntaxSource<'_>, out: &mut impl Output) -> Result<(), WalkError>;
}

/// What an adapter writes the steps of its walk into: the table's writer of a caller.
pub(crate) trait Output {
    /// Whether decoded string values should be written.
    fn string_values(&self) -> Flag;

    /// Whether decoded numeric properties should be written.
    fn numeric_values(&self) -> Flag;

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
    );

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
