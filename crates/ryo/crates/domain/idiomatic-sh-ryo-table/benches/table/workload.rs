//! Schema and file dictionary inputs.

use ryo_table::table::service as table;
use ryo_table::{CellKind, CellWord, ShapeColumn, WordMap, WordRenumbering};

/// Construct a schema with a distinct owned name for every column.
pub(super) fn columns(count: u32) -> Vec<ShapeColumn> {
    (0..count)
        .map(|ordinal| ShapeColumn {
            name: ordinal.to_string().into(),
            kind: CellKind::Number,
        })
        .collect()
}

/// Logical cell containing one ordinal.
pub(super) fn word(ordinal: u32) -> CellWord {
    u64::from(ordinal).into()
}

/// A fresh mapping for a file without reserved names.
pub(super) fn empty_map() -> WordMap {
    table::word_map(WordRenumbering(&[]), table::reserved_words(word(u32::MAX)))
}
