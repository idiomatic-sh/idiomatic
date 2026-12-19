//! Store measurement point, outcome, and count identifiers.
use super::constants;
use instrumentation::{self as timing, CountName, OutcomeName, PointName};

/// The store's measuring points; each converts to its stable `store.<area>.<name>` identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorePoint {
    /// `store.factory.worker`.
    FactoryWorker,
    /// `store.tables.prepare`, per step.
    TablesPrepare,
    /// `store.tables.write`.
    TablesWrite,
    /// `store.tables.write_retained`.
    TablesWriteRetained,
    /// `store.tables.write_filled`.
    TablesWriteFilled,
    /// `store.tables.distinct`.
    TablesDistinct,
    /// `store.tables.release`.
    TablesRelease,
    /// `store.tables.pack`.
    TablesPack,
    /// `store.tables.renumber`.
    TablesRenumber,
    /// `store.tables.population`.
    TablesPopulation,
    /// `store.tables.answers`.
    TablesAnswers,
    /// `store.reader.translate`.
    ReaderTranslate,
    /// `store.reader.index`.
    ReaderIndex,
    /// `store.population.postings`.
    PopulationPostings,
    /// `store.population.full`.
    PopulationFull,
    /// `store.writer.column`.
    WriterColumn,
    /// `store.writer.gather`.
    WriterGather,
    /// `store.writer.append`.
    WriterAppend,
    /// `store.writer.finish`.
    WriterFinish,
    /// `store.fill.take`.
    FillTake,
    /// `store.fill.column`.
    FillColumn,
    /// `store.pool.take`.
    PoolTake,
    /// `store.pool.share`.
    PoolShare,
    /// `store.pool.list`.
    PoolList,
    /// `store.pool.give`.
    PoolGive,
    /// `store.tables.filled`.
    TablesFilled,
    /// Collect matching row ordinals for a keyed probe.
    ReaderMatching,
    /// Lend a reader to a worker.
    ReaderOpen,
    /// Open shared packed columns.
    PackedOpen,
    /// Open the answer writer.
    AnswerWriterOpen,
    /// Open the answer reader.
    AnswerReaderOpen,
    /// Compact one borrowed column for a worker handover.
    PackSlice,
    /// Allocate the worker table handle, identity and lazy index slots for completed columns.
    TableOwned,
}

impl From<StorePoint> for PointName {
    fn from(point: StorePoint) -> Self {
        match point {
            StorePoint::TableOwned => const { timing::point_literal(constants::POINT_TABLE_OWNED) },
            StorePoint::PackSlice => const { timing::point_literal(constants::POINT_PACK_SLICE) },
            StorePoint::AnswerReaderOpen => {
                const { timing::point_literal(constants::POINT_ANSWER_READER_OPEN) }
            }
            StorePoint::AnswerWriterOpen => {
                const { timing::point_literal(constants::POINT_ANSWER_WRITER_OPEN) }
            }
            StorePoint::PackedOpen => const { timing::point_literal(constants::POINT_PACKED_OPEN) },
            StorePoint::ReaderOpen => const { timing::point_literal(constants::POINT_READER_OPEN) },
            StorePoint::ReaderMatching => {
                const { timing::point_literal(constants::POINT_READER_MATCHING) }
            }
            StorePoint::FactoryWorker => {
                const { timing::point_literal(constants::POINT_FACTORY_WORKER) }
            }
            StorePoint::TablesPrepare => {
                const { timing::point_literal(constants::POINT_TABLES_PREPARE) }
            }
            StorePoint::TablesWrite => {
                const { timing::point_literal(constants::POINT_TABLES_WRITE) }
            }
            StorePoint::TablesWriteRetained => {
                const { timing::point_literal(constants::POINT_TABLES_WRITE_RETAINED) }
            }
            StorePoint::TablesWriteFilled => {
                const { timing::point_literal(constants::POINT_TABLES_WRITE_FILLED) }
            }
            StorePoint::TablesDistinct => {
                const { timing::point_literal(constants::POINT_TABLES_DISTINCT) }
            }
            StorePoint::TablesRelease => {
                const { timing::point_literal(constants::POINT_TABLES_RELEASE) }
            }
            StorePoint::TablesPack => const { timing::point_literal(constants::POINT_TABLES_PACK) },
            StorePoint::TablesRenumber => {
                const { timing::point_literal(constants::POINT_TABLES_RENUMBER) }
            }
            StorePoint::TablesPopulation => {
                const { timing::point_literal(constants::POINT_TABLES_POPULATION) }
            }
            StorePoint::TablesAnswers => {
                const { timing::point_literal(constants::POINT_TABLES_ANSWERS) }
            }
            StorePoint::ReaderTranslate => {
                const { timing::point_literal(constants::POINT_READER_TRANSLATE) }
            }
            StorePoint::ReaderIndex => {
                const { timing::point_literal(constants::POINT_READER_INDEX) }
            }
            StorePoint::PopulationPostings => {
                const { timing::point_literal(constants::POINT_POPULATION_POSTINGS) }
            }
            StorePoint::PopulationFull => {
                const { timing::point_literal(constants::POINT_POPULATION_FULL) }
            }
            StorePoint::WriterColumn => {
                const { timing::point_literal(constants::POINT_WRITER_COLUMN) }
            }
            StorePoint::WriterGather => {
                const { timing::point_literal(constants::POINT_WRITER_GATHER) }
            }
            StorePoint::WriterAppend => {
                const { timing::point_literal(constants::POINT_WRITER_APPEND) }
            }
            StorePoint::WriterFinish => {
                const { timing::point_literal(constants::POINT_WRITER_FINISH) }
            }
            StorePoint::FillTake => const { timing::point_literal(constants::POINT_FILL_TAKE) },
            StorePoint::FillColumn => const { timing::point_literal(constants::POINT_FILL_COLUMN) },
            StorePoint::PoolTake => const { timing::point_literal(constants::POINT_POOL_TAKE) },
            StorePoint::PoolShare => const { timing::point_literal(constants::POINT_POOL_SHARE) },
            StorePoint::PoolList => const { timing::point_literal(constants::POINT_POOL_LIST) },
            StorePoint::PoolGive => const { timing::point_literal(constants::POINT_POOL_GIVE) },
            StorePoint::TablesFilled => {
                const { timing::point_literal(constants::POINT_TABLES_FILLED) }
            }
        }
    }
}

/// Closed vocabulary of fallible store operation outcomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StoreOutcome {
    /// Operation succeeded.
    Ok,
    /// Operation refused invalid input.
    Refused,
}

impl From<StoreOutcome> for OutcomeName {
    fn from(outcome: StoreOutcome) -> Self {
        match outcome {
            StoreOutcome::Ok => const { timing::outcome_literal(constants::OUTCOME_OK) },
            StoreOutcome::Refused => const { timing::outcome_literal(constants::OUTCOME_REFUSED) },
        }
    }
}

/// Closed vocabulary of count names recorded at store points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StoreCount {
    /// Input-row or input-item count.
    RowsIn,
    /// Output-row or output-item count.
    RowsOut,
}

impl From<StoreCount> for CountName {
    fn from(count: StoreCount) -> Self {
        match count {
            StoreCount::RowsIn => const { timing::count_literal(constants::COUNT_ROWS_IN) },
            StoreCount::RowsOut => const { timing::count_literal(constants::COUNT_ROWS_OUT) },
        }
    }
}
