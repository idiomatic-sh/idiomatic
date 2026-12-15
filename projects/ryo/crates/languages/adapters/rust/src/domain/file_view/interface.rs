//! Contract for splitting a walked Rust file view, iterating its positions, and converting cells.

use super::types::{FileParts, RustFile, VisitScope};
use ryo_language::{ByteSlice, Dictionary, Elements, Position, Symbol, Symbols};

/// Operations over a walked Rust file view.
pub(crate) trait FileViewServicePort {
    /// Release the per-file entries through the selected symbol table.
    fn clear_symbols(&self, symbols: &mut Symbols);

    /// Splits `file` into independent borrows of its tree, symbols and model.
    fn split<'a>(&self, file: &'a mut RustFile<'_>) -> FileParts<'a>;

    /// Iterates element positions in preorder according to `scope`.
    fn visited(&self, elements: &Elements, scope: VisitScope) -> impl Iterator<Item = Position>;

    /// Record derived text using the same symbol table that resolves the resulting cell.
    fn intern_derived(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        text: ryo_language::NameText<'_>,
    ) -> Symbol;

    /// Read source or derived spelling from this worker's symbol table.
    fn text_of<'a>(
        &self,
        symbols: &'a Symbols,
        source: ByteSlice<'a>,
        value: Symbol,
    ) -> ryo_language::SymbolText<'a>;

    /// Intern the source text of a symbol in the per-file dictionary.
    fn cell(
        &self,
        value: Symbol,
        symbols: &Symbols,
        source: ByteSlice<'_>,
        words: &mut Dictionary,
    ) -> Symbol;

    /// Lend a split view to one relation and measure its lifetime through the last row.
    #[must_use = "hold the relation scope until the last row has been written"]
    fn fill_relation<'a>(
        &'a self,
        file: &'a mut RustFile<'_>,
    ) -> impl RelationScopeServicePort + 'a;
}

/// The split data cannot outlive the measured scope that lends it.
pub(crate) trait RelationScopeServicePort {
    /// Reborrow the file for the duration of the relation read.
    fn parts(&mut self) -> FileParts<'_>;
}
