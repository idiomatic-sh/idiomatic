//! Bind a module parser to the tree being written.

use super::types::DecodedToken;
use crate::domain::syntax::types::Kind;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::author::types::ByteSlice;
/// Where a file's syntax is written as its elements come. What writes a tree writes it once, through this.
pub(crate) trait TreeOutputServicePort {
    /// Opens a node of `kind` at `start`.
    fn enter(&mut self, kind: Kind, start: Offset);
    /// Writes a token of `kind` from `start` to `end`, with the text its library decoded from it when it has one.
    fn emit_token(&mut self, kind: Kind, start: Offset, end: Offset, decoded: DecodedToken<'_>);
    /// Closes the innermost node at `end`.
    fn leave(&mut self, end: Offset);
    /// Records what is said of the file at a place.
    fn report(&mut self, message: NameText<'_>, start: Offset, end: Offset);
}

/// Bind each concrete syntax destination before reading the file.
pub(crate) trait ModfileServicePort {
    /// Measurement policy for the entire bound read.
    type Recorder: Instruments;
    /// Measurement policy of the selected module reader.
    fn instruments(&self) -> &Self::Recorder;
    /// Stream the module directly into the selected tree.
    type Reader<'a, Out: TreeOutputServicePort + 'a>: From<(&'a Self, &'a mut Out)>
        + ModuleReadServicePort
    where
        Self: 'a;
}
/// A module parser bound to its current destination.
pub(crate) trait ModuleReadServicePort {
    /// Tokenize module lines and record unclosed blocks.
    fn read(&mut self, text: ByteSlice<'_>);
}
