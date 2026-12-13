//! Intern derived spellings for the token collector.

use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::ByteSlice;
use ryo_relations::Symbol;
use ryo_table::NameText;

/// Intern derived spellings for the token collector.
pub trait DerivedSymbolServicePort {
    /// Return the existing or newly allocated symbol for this spelling.
    fn intern_derived(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        text: NameText<'_>,
    ) -> Symbol;
}
