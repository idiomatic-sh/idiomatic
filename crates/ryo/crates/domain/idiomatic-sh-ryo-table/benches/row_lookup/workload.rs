//! Keys supplied to each index build.

use ryo_table::row_lookup::service::key_of;
use ryo_table::{CellWord, IndexKey, RowNumber};

/// Dense, one-cell key equal to the source row ordinal.
pub(super) fn ordinal_key(row: RowNumber) -> IndexKey {
    u64::from(u32::from(row)).into()
}

/// Two adjacent cell words form an ordered composite key.
pub(super) fn adjacent_key(ordinal: u32) -> IndexKey {
    key_of(
        [ordinal, ordinal + 1]
            .map(|value| CellWord::from(u64::from(value)))
            .into_iter(),
    )
}
