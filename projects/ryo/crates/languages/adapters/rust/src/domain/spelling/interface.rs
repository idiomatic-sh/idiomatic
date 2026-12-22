//! Assemble a derived name without interning it.
use super::types::{Names, RustNameStart, RustSpelling};
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::types::ByteSlice;
use ryo_language::{NameText, Offset};

/// Assemble and resolve names scoped to the current file.
pub(crate) trait SpellingServicePort {
    /// Mark the start of a composite spelling.
    fn begin_name(&self, names: &Names) -> RustNameStart;
    /// Finish the marked spelling.
    fn end_name(&self, names: &Names, from: RustNameStart) -> RustSpelling;
    /// Append an existing spelling.
    fn push_name(&self, names: &mut Names, source: ByteSlice<'_>, name: RustSpelling);
    /// Append text from the original source.
    fn push_span(&self, names: &mut Names, source: ByteSlice<'_>, start: Offset, end: Offset);
    /// Append generated text.
    fn push_text(&self, names: &mut Names, text: NameText<'_>);
    /// Store one generated spelling.
    fn derived(&self, names: &mut Names, text: NameText<'_>) -> RustSpelling;
    /// Read a source or composite spelling.
    fn text_of<'a>(
        &self,
        names: &'a Names,
        source: ByteSlice<'a>,
        name: RustSpelling,
    ) -> SymbolText<'a>;
}
