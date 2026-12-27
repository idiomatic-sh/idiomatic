//! Ordered spelling batches.
use super::types::{TokenWordSink, TokenWordSpelling};
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort;
use crate::author::types::ByteSlice;
use ryo_relations::terms::types::Symbol;
/// Intern one spelling per numbered element in the reader's reusable buffer.
pub trait TokenWordsServicePort {
    /// The policy used by this collector and the linked manifest reader.
    /// Cloning the policy retains only the vocabulary and recorder. Symbols
    /// and the interned text stay in the caller's per-request storage.
    type Table: SymbolTableServicePort;
    /// Carry the selected spelling policy into the paired manifest worker at registration.
    fn manifest_symbols(&self) -> Self::Table;

    /// The returned slice borrows the filled buffer, including every omitted slot.
    fn collect_words<'s, 'out>(
        &self,
        sink: TokenWordSink<'_, 'out>,
        source: ByteSlice<'_>,
        spellings: impl ExactSizeIterator<Item = TokenWordSpelling<'s>>,
    ) -> &'out [Symbol];
}
