//! Contract for assembling derived symbol names from pieces and inspecting symbol pools.

use super::types::NameStart;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{ByteSlice, Bytes};
use ryo_relations::{NamePlace, Symbol};
use ryo_table::{Count, NameText, Offset};

/// Builds composite names inside a file's `Symbols` buffer without temporary string allocations.
pub trait Names: NameCompletion {
    /// Marks the current end of derived bytes as the start of a composite name.
    fn begin_name(&self, symbols: &Symbols) -> NameStart;

    /// Borrows the derived byte buffer owned by `symbols`.
    fn derived_of<'s>(&self, symbols: &'s Symbols) -> &'s Bytes;

    /// Total number of symbols (source and derived) interned in `symbols`.
    fn name_count(&self, symbols: &Symbols) -> Count;

    /// Borrows the exported name places logged on `symbols`.
    fn places_of<'s>(&self, symbols: &'s Symbols) -> &'s [NamePlace];

    /// Appends the bytes of an existing `symbol` to the composite name being built.
    fn push_name(&self, symbols: &mut Symbols, source: ByteSlice<'_>, symbol: Symbol);

    /// Appends the source byte range `start..end` to the composite name being built.
    fn push_span(&self, symbols: &mut Symbols, source: ByteSlice<'_>, start: Offset, end: Offset);

    /// Appends literal UTF-8 `text` to the composite name being built.
    fn push_text(&self, symbols: &mut Symbols, text: NameText<'_>);
}

/// Complete the pending symbol spelling.
pub trait NameCompletion {
    /// Finishes the composite name begun at `from`, reusing an existing symbol if already interned.
    fn end_name(&self, symbols: &mut Symbols, source: ByteSlice<'_>, from: NameStart) -> Symbol;
}
