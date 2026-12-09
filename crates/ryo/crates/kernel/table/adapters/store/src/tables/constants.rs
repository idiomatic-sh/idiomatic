//! Store pool capacities, sentinel words and measurement identifiers.

use instrumentation::{
    CountName, OutcomeName, PointName, count_literal, outcome_literal, point_literal,
};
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

/// Stable point name for `store.factory.worker`.
pub(crate) const POINT_FACTORY_WORKER: PointName = point_literal(b"store.factory.worker");
/// Stable point name for `store.tables.prepare`.
pub(crate) const POINT_TABLES_PREPARE: PointName = point_literal(b"store.tables.prepare");
/// Stable point name for `store.tables.write`.
pub(crate) const POINT_TABLES_WRITE: PointName = point_literal(b"store.tables.write");
/// Stable point name for `store.tables.write_retained`.
pub(crate) const POINT_TABLES_WRITE_RETAINED: PointName =
    point_literal(b"store.tables.write_retained");
/// Stable point name for `store.tables.write_filled`.
pub(crate) const POINT_TABLES_WRITE_FILLED: PointName = point_literal(b"store.tables.write_filled");
/// Stable point name for `store.tables.distinct`.
pub(crate) const POINT_TABLES_DISTINCT: PointName = point_literal(b"store.tables.distinct");
/// Stable point name for `store.tables.release`.
pub(crate) const POINT_TABLES_RELEASE: PointName = point_literal(b"store.tables.release");
/// Stable point name for `store.tables.pack`.
pub(crate) const POINT_TABLES_PACK: PointName = point_literal(b"store.tables.pack");
/// Stable point name for `store.tables.renumber`.
pub(crate) const POINT_TABLES_RENUMBER: PointName = point_literal(b"store.tables.renumber");
/// Stable point name for `store.tables.population`.
pub(crate) const POINT_TABLES_POPULATION: PointName = point_literal(b"store.tables.population");
/// Stable point name for `store.tables.answers`.
pub(crate) const POINT_TABLES_ANSWERS: PointName = point_literal(b"store.tables.answers");
/// Stable point name for `store.reader.translate`.
pub(crate) const POINT_READER_TRANSLATE: PointName = point_literal(b"store.reader.translate");
/// Stable point name for `store.reader.index`.
pub(crate) const POINT_READER_INDEX: PointName = point_literal(b"store.reader.index");
/// Stable point name for `store.population.postings`.
pub(crate) const POINT_POPULATION_POSTINGS: PointName = point_literal(b"store.population.postings");
/// Stable point name for `store.population.full`.
pub(crate) const POINT_POPULATION_FULL: PointName = point_literal(b"store.population.full");
/// Stable point name for `store.writer.column`.
pub(crate) const POINT_WRITER_COLUMN: PointName = point_literal(b"store.writer.column");
/// Stable point name for `store.writer.gather`.
pub(crate) const POINT_WRITER_GATHER: PointName = point_literal(b"store.writer.gather");
/// Stable point name for `store.writer.append`.
pub(crate) const POINT_WRITER_APPEND: PointName = point_literal(b"store.writer.append");
/// Stable point name for `store.writer.finish`.
pub(crate) const POINT_WRITER_FINISH: PointName = point_literal(b"store.writer.finish");
/// Stable point name for `store.fill.take`.
pub(crate) const POINT_FILL_TAKE: PointName = point_literal(b"store.fill.take");
/// Stable point name for `store.fill.column`.
pub(crate) const POINT_FILL_COLUMN: PointName = point_literal(b"store.fill.column");
/// Stable point name for `store.pool.take`.
pub(crate) const POINT_POOL_TAKE: PointName = point_literal(b"store.pool.take");
/// Stable point name for `store.pool.share`.
pub(crate) const POINT_POOL_SHARE: PointName = point_literal(b"store.pool.share");
/// Stable point name for `store.pool.list`.
pub(crate) const POINT_POOL_LIST: PointName = point_literal(b"store.pool.list");
/// Stable point name for `store.pool.give`.
pub(crate) const POINT_POOL_GIVE: PointName = point_literal(b"store.pool.give");
/// Stable point name for `store.tables.filled`.
pub(crate) const POINT_TABLES_FILLED: PointName = point_literal(b"store.tables.filled");
