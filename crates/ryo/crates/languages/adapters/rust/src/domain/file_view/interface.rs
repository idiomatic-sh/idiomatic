//! Contract for splitting a walked Rust file view, iterating its positions, and converting cells.

use super::types::{FileCell, FileParts, RustFile, VisitScope};
use ryo_language::{ByteSlice, Dictionary, Elements, Position, Symbols};

/// Operations over a walked Rust file view.
pub(crate) trait FileView {
    /// Splits `file` into independent borrows of its tree, symbols, model, and finished `FileTree`.
    fn split<'a>(&self, file: &'a mut RustFile<'_>) -> FileParts<'a>;

    /// Iterates element positions in preorder according to `scope`.
    fn visited(&self, elements: &Elements, scope: VisitScope) -> impl Iterator<Item = Position>;

    /// Converts a typed row value into its per-file dictionary representation.
    fn cell<T>(
        &self,
        value: T,
        symbols: &Symbols,
        source: ByteSlice<'_>,
        words: &mut Dictionary,
    ) -> T
    where
        T: FileCell;
}
