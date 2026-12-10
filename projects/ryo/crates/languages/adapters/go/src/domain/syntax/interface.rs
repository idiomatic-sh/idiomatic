//! The `syntax` concept's output trait: where a file's syntax is written as its elements come.

use super::types::Kind;
use ryo_language::{NameText, Offset};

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
