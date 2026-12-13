//! Contract for the `modfile` domain concept.

use crate::domain::syntax::types::Kind;
use ryo_language::ByteSlice;
use ryo_language::{NameText, Offset};

/// Operations for reading a `go.mod` file into a Go syntax tree `Output`.
pub(crate) trait Modfile {
    /// Reads `text` as a `go.mod` file and emits its `ModFile`/`ModLine`/`ModLineBlock` tree into `out`.
    fn read(&self, text: ByteSlice<'_>, out: &mut impl Output);
}

/// Where a file's syntax is written as its elements come. What writes a tree writes it once, through this.
pub(crate) trait Output {
    /// Opens a node of `kind` at `start`.
    fn enter(&mut self, kind: Kind, start: Offset);
    /// Writes a token of `kind` from `start` to `end`, with the text its library decoded from it when it has one.
    fn token(&mut self, kind: Kind, start: Offset, end: Offset, decoded: Option<NameText<'_>>);
    /// Closes the innermost node at `end`.
    fn leave(&mut self, end: Offset);
    /// Records what is said of the file at a place.
    fn diagnose(&mut self, message: NameText<'_>, start: Offset, end: Offset);
}
