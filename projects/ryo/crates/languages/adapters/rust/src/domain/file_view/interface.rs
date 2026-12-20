//! Contract for splitting a walked Rust file view, iterating its positions, and converting cells.
use super::types::{FileParts, RustFile, VisitScope};
use crate::domain::spelling::types::Names as NameBuffer;
use crate::domain::spelling::types::RustSpelling;
use ryo_language::Dictionary;
use ryo_language::FileColumns;
use ryo_language::NameText;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::types::ByteSlice;

/// A relation measurement scope holding mutable access to the split file view.
pub(crate) trait RelationScopeServicePort<'a>: AsMut<FileParts<'a>> {
    /// Borrow the mutable split view held inside this relation measurement scope.
    fn parts_mut(&mut self) -> &mut FileParts<'a>;
}

/// Operations over a walked Rust file view.
pub(crate) trait FileViewServicePort {
    /// Clear the derived name buffer and declaration index for the next file.
    fn clear_symbols(&self, symbols: &mut NameBuffer);

    /// Splits `file` into independent borrows of its tree, symbols and model.
    fn split<'a>(&self, file: &'a mut RustFile<'_>) -> FileParts<'a>;

    /// Visit the node prefix and token suffix of each segment selected by `scope`.
    fn visited(&self, elements: &FileColumns, scope: VisitScope) -> impl Iterator<Item = Position>;

    /// Borrow a derived spelling for a dictionary cell.
    fn derived(&self, names: &mut NameBuffer, text: NameText<'_>) -> RustSpelling;

    /// Encode a standalone spelling directly in the caller's dictionary.
    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol;

    /// Borrow text from the original source or the derived name buffer.
    fn text_of<'a>(
        &self,
        symbols: &'a NameBuffer,
        source: ByteSlice<'a>,
        value: RustSpelling,
    ) -> SymbolText<'a>;

    /// Intern the source text of a symbol in the per-file dictionary.
    fn cell(
        &self,
        value: RustSpelling,
        symbols: &NameBuffer,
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
