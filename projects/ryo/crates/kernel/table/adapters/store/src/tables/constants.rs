//! Store pool capacities, sentinel words and measurement identifiers.

use ryo_table::table::types::CellWord;

/// Upper bound on cells retained when returning a filled column to the column pool (256 KiB of 8-byte words).
pub(crate) const MAX_SPARE_COLUMN_CAP: usize = 32_768;

/// Lower floor on retained fill-column capacity per worker after dividing by `WorkerShare`.
pub(crate) const MIN_SPARE_COLUMN_CAP: usize = 4_096;

/// Maximum sorted key scratch vectors kept per worker room for a single worker.
pub(crate) const MAX_KEY_SCRATCH: usize = 16;

/// Lower floor on sorted key scratch vectors per worker room after dividing by `WorkerShare`.
pub(crate) const MIN_KEY_SCRATCH: usize = 2;

/// Maximum retained capacity of a single recycled key scratch vector for a single worker (512 KiB).
pub(crate) const MAX_KEY_SCRATCH_CAP: usize = 65_536;

/// Lower floor on recycled key scratch vector capacity after dividing by `WorkerShare` (32 KiB).
pub(crate) const MIN_KEY_SCRATCH_CAP: usize = 4_096;

/// Upper capacity bound for retained distinct scratch buffers for a single worker.
pub(crate) const MAX_DISTINCT_SCRATCH_CAP: usize = 65_536;

/// Lower floor on retained distinct scratch capacity after dividing by `WorkerShare`.
pub(crate) const MIN_DISTINCT_SCRATCH_CAP: usize = 4_096;

/// Maximum table row count whose `ColumnIndex` reuses the worker's `IndexSpare` for a single worker.
pub(crate) const MAX_INDEX_SPARE_ROWS: usize = 262_144;

/// Lower floor on `IndexSpare` reuse row bound after dividing by `WorkerShare`.
pub(crate) const MIN_INDEX_SPARE_ROWS: usize = 4_096;

/// Maximum cumulative four-byte cells retained in a worker's `IndexSpare` for a single worker.
pub(crate) const MAX_INDEX_RETAINED_CELLS: usize = 1 << 20;

/// Lower floor on cumulative retained `IndexSpare` cells per worker after dividing by `WorkerShare`.
pub(crate) const MIN_INDEX_RETAINED_CELLS: usize = 16_384;

/// Maximum number of recycled read-ask counter buffers retained per `WorkerColumnService`.
pub(crate) const MAX_SPARE_ASK_BUFFERS: usize = 16;

/// Sentinel word representing an absent cell.
pub(crate) const NULL: u64 = u64::MAX;

/// Sentinel `CellWord` representing an absent cell.
pub(crate) const NULL_WORD: CellWord = CellWord(u64::MAX);

/// Low-half mask extracting a node's file-local position from a 64-bit `Node` cell.
pub(crate) const NODE_LOW_MASK: u64 = 0xffff_ffff;

/// Bit shift placing a file ordinal in the high half of a 64-bit `Node` cell.
pub(crate) const NODE_FILE_SHIFT: u32 = 32;

/// Number of `cell()` asks multiplier before translating a lent column (`asked * 8 >= rows`).
pub(crate) const CELL_TRANSLATE_FACTOR: usize = 8;

/// Number of `column()` asks multiplier before translating a lent column (`asked * 4 >= rows`).
pub(crate) const COLUMN_TRANSLATE_FACTOR: usize = 4;

/// Wire name for `StorePoint::FactoryWorker`.
pub(crate) const POINT_FACTORY_WORKER: &[u8] = b"store.factory.worker";

/// Wire name for `StorePoint::TablesPrepare`.
pub(crate) const POINT_TABLES_PREPARE: &[u8] = b"store.tables.prepare";

/// Wire name for `StorePoint::TablesWrite`.
pub(crate) const POINT_TABLES_WRITE: &[u8] = b"store.tables.write";

/// Wire name for `StorePoint::TablesWriteRetained`.
pub(crate) const POINT_TABLES_WRITE_RETAINED: &[u8] = b"store.tables.write_retained";

/// Wire name for `StorePoint::TablesWriteFilled`.
pub(crate) const POINT_TABLES_WRITE_FILLED: &[u8] = b"store.tables.write_filled";

/// Wire name for `StorePoint::TablesDistinct`.
pub(crate) const POINT_TABLES_DISTINCT: &[u8] = b"store.tables.distinct";

/// Wire name for `StorePoint::TablesRelease`.
pub(crate) const POINT_TABLES_RELEASE: &[u8] = b"store.tables.release";

/// Wire name for `StorePoint::TablesPack`.
pub(crate) const POINT_TABLES_PACK: &[u8] = b"store.tables.pack";

/// Wire name for `StorePoint::TablesRenumber`.
pub(crate) const POINT_TABLES_RENUMBER: &[u8] = b"store.tables.renumber";

/// Wire name for `StorePoint::TablesPopulation`.
pub(crate) const POINT_TABLES_POPULATION: &[u8] = b"store.tables.population";

/// Wire name for `StorePoint::TablesAnswers`.
pub(crate) const POINT_TABLES_ANSWERS: &[u8] = b"store.tables.answers";

/// Wire name for `StorePoint::ReaderTranslate`.
pub(crate) const POINT_READER_TRANSLATE: &[u8] = b"store.reader.translate";

/// Wire name for `StorePoint::ReaderIndex`.
pub(crate) const POINT_READER_INDEX: &[u8] = b"store.reader.index";

/// Wire name for `StorePoint::PopulationPostings`.
pub(crate) const POINT_POPULATION_POSTINGS: &[u8] = b"store.population.postings";

/// Wire name for `StorePoint::PopulationFull`.
pub(crate) const POINT_POPULATION_FULL: &[u8] = b"store.population.full";

/// Wire name for `StorePoint::WriterColumn`.
pub(crate) const POINT_WRITER_COLUMN: &[u8] = b"store.writer.column";

/// Wire name for `StorePoint::WriterGather`.
pub(crate) const POINT_WRITER_GATHER: &[u8] = b"store.writer.gather";

/// Wire name for `StorePoint::WriterAppend`.
pub(crate) const POINT_WRITER_APPEND: &[u8] = b"store.writer.append";

/// Wire name for `StorePoint::WriterFinish`.
pub(crate) const POINT_WRITER_FINISH: &[u8] = b"store.writer.finish";

/// Wire name for `StorePoint::FillTake`.
pub(crate) const POINT_FILL_TAKE: &[u8] = b"store.fill.take";

/// Wire name for `StorePoint::FillColumn`.
pub(crate) const POINT_FILL_COLUMN: &[u8] = b"store.fill.column";

/// Wire name for `StorePoint::PoolTake`.
pub(crate) const POINT_POOL_TAKE: &[u8] = b"store.pool.take";

/// Wire name for `StorePoint::PoolShare`.
pub(crate) const POINT_POOL_SHARE: &[u8] = b"store.pool.share";

/// Wire name for `StorePoint::PoolList`.
pub(crate) const POINT_POOL_LIST: &[u8] = b"store.pool.list";

/// Wire name for `StorePoint::PoolGive`.
pub(crate) const POINT_POOL_GIVE: &[u8] = b"store.pool.give";

/// Wire name for `StorePoint::TablesFilled`.
pub(crate) const POINT_TABLES_FILLED: &[u8] = b"store.tables.filled";

/// Wire name for `StoreOutcome::Ok`.
pub(crate) const OUTCOME_OK: &[u8] = b"ok";

/// Wire name for `StoreOutcome::Refused`.
pub(crate) const OUTCOME_REFUSED: &[u8] = b"refused";

/// Wire name for `StoreCount::RowsIn`.
pub(crate) const COUNT_ROWS_IN: &[u8] = b"rows_in";

/// Wire name for `StoreCount::RowsOut`.
pub(crate) const COUNT_ROWS_OUT: &[u8] = b"rows_out";

/// Allocate the worker table handle, identity and lazy index slots for completed columns.
pub(crate) const POINT_TABLE_OWNED: &[u8] = b"store.table.owned";

/// Compact one borrowed column for a worker handover.
pub(crate) const POINT_PACK_SLICE: &[u8] = b"store.pack.slice";

/// Collect matching row ordinals for a keyed probe.
pub(crate) const POINT_READER_MATCHING: &[u8] = b"store.reader.matching";

/// Lend a reader to a worker.
pub(crate) const POINT_READER_OPEN: &[u8] = b"store.reader.open";

/// Acquire a read-only view over shared packed cells.
pub(crate) const POINT_PACKED_OPEN: &[u8] = b"store.packed.open";

/// Open the answer reader.
pub(crate) const POINT_ANSWER_READER_OPEN: &[u8] = b"store.answer_reader.open";

/// Open the answer writer.
pub(crate) const POINT_ANSWER_WRITER_OPEN: &[u8] = b"store.answer_writer.open";
