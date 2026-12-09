//! Store pool capacities, sentinel words and measurement identifiers.

use instrumentation::{CountName, OutcomeName, count_literal, outcome_literal};
use ryo_table::CellWord;

/// Maximum pooled cell words kept per thread (32 MiB of 8-byte words).
pub(crate) const POOL_CELLS: usize = 1 << 22;

/// Maximum capacity of a single pooled column (`POOL_CELLS / 16`).
pub(crate) const POOL_COLUMN_CAP: usize = POOL_CELLS / 16;

/// Number of power-of-two size classes (`2^0..2^19` cells).
pub(crate) const CLASSES: usize = 20;

/// Maximum cached outer column lists per thread.
pub(crate) const KEEP: usize = 1 << 14;

/// Maximum outer column-list capacity retained in `COLS`.
pub(crate) const COLUMN_LIST_CAP: usize = 64;

/// Highest size class consulted when opening a column with unknown (`0`) row count.
pub(crate) const UNKNOWN_ROOM_MAX_CLASS: usize = 8;

/// Sentinel word representing an absent cell.
pub(crate) const NULL: u64 = u64::MAX;

/// Sentinel `CellWord` representing an absent cell.
pub(crate) const NULL_WORD: CellWord =
    ryo_table::table::service::cell_word_from_le_bytes(u64::MAX.to_le_bytes());

/// Low-half mask extracting a node's file-local position from a 64-bit `Node` cell.
pub(crate) const NODE_LOW_MASK: u64 = 0xffff_ffff;

/// Bit shift placing a file ordinal in the high half of a 64-bit `Node` cell.
pub(crate) const NODE_FILE_SHIFT: u32 = 32;

/// Number of `cell()` asks multiplier before translating a lent column (`asked * 8 >= rows`).
pub(crate) const CELL_TRANSLATE_FACTOR: usize = 8;

/// Number of `column()` asks multiplier before translating a lent column (`asked * 4 >= rows`).
pub(crate) const COLUMN_TRANSLATE_FACTOR: usize = 4;

/// Outcome recorded when a fallible store operation succeeds.
pub(crate) const OK: OutcomeName = outcome_literal(b"ok");

/// Outcome recorded when a fallible store operation refuses invalid input.
pub(crate) const REFUSED: OutcomeName = outcome_literal(b"refused");

/// Input-row or input-item count name recorded at store points.
pub(crate) const ROWS_IN: CountName = count_literal(b"rows_in");

/// Output-row or output-item count name recorded at store points.
pub(crate) const ROWS_OUT: CountName = count_literal(b"rows_out");
