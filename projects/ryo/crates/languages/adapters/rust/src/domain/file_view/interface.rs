//! Contract for splitting a walked Rust file view, iterating its positions, and converting cells.
use super::types::{FileParts, RustFile, VisitScope};
use ryo_language::Dictionary;
use ryo_language::NameText;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::author::concepts::element_reads::types::Elements;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;

/// A relation measurement scope holding mutable access to the split file view.
pub(crate) trait RelationScopeServicePort<'a>: AsMut<FileParts<'a>> {
    /// Borrow the mutable split view held inside this relation measurement scope.
    fn parts_mut(&mut self) -> &mut FileParts<'a>;
}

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
        text: NameText<'_>,
    ) -> Symbol;

    /// Read source or derived spelling from this worker's symbol table.
    fn text_of<'a>(
        &self,
        symbols: &'a Symbols,
        source: ByteSlice<'a>,
        value: Symbol,
    ) -> SymbolText<'a>;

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
    ) -> impl RelationScopeServicePort<'a> + 'a;
}
