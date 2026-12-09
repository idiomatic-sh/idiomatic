//! Store measurement point identifiers.

use super::constants::{
    POINT_FACTORY_WORKER, POINT_FILL_COLUMN, POINT_FILL_TAKE, POINT_POOL_GIVE, POINT_POOL_LIST,
    POINT_POOL_SHARE, POINT_POOL_TAKE, POINT_POPULATION_FULL, POINT_POPULATION_POSTINGS,
    POINT_READER_INDEX, POINT_READER_TRANSLATE, POINT_TABLES_ANSWERS, POINT_TABLES_DISTINCT,
    POINT_TABLES_FILLED, POINT_TABLES_PACK, POINT_TABLES_POPULATION, POINT_TABLES_PREPARE,
    POINT_TABLES_RELEASE, POINT_TABLES_RENUMBER, POINT_TABLES_WRITE, POINT_TABLES_WRITE_FILLED,
    POINT_TABLES_WRITE_RETAINED, POINT_WRITER_APPEND, POINT_WRITER_COLUMN, POINT_WRITER_FINISH,
    POINT_WRITER_GATHER,
};
use instrumentation::PointName;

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
}

impl From<StorePoint> for PointName {
    fn from(point: StorePoint) -> Self {
        match point {
            StorePoint::FactoryWorker => POINT_FACTORY_WORKER,
            StorePoint::TablesPrepare => POINT_TABLES_PREPARE,
            StorePoint::TablesWrite => POINT_TABLES_WRITE,
            StorePoint::TablesWriteRetained => POINT_TABLES_WRITE_RETAINED,
            StorePoint::TablesWriteFilled => POINT_TABLES_WRITE_FILLED,
            StorePoint::TablesDistinct => POINT_TABLES_DISTINCT,
            StorePoint::TablesRelease => POINT_TABLES_RELEASE,
            StorePoint::TablesPack => POINT_TABLES_PACK,
            StorePoint::TablesRenumber => POINT_TABLES_RENUMBER,
            StorePoint::TablesPopulation => POINT_TABLES_POPULATION,
            StorePoint::TablesAnswers => POINT_TABLES_ANSWERS,
            StorePoint::ReaderTranslate => POINT_READER_TRANSLATE,
            StorePoint::ReaderIndex => POINT_READER_INDEX,
            StorePoint::PopulationPostings => POINT_POPULATION_POSTINGS,
            StorePoint::PopulationFull => POINT_POPULATION_FULL,
            StorePoint::WriterColumn => POINT_WRITER_COLUMN,
            StorePoint::WriterGather => POINT_WRITER_GATHER,
            StorePoint::WriterAppend => POINT_WRITER_APPEND,
            StorePoint::WriterFinish => POINT_WRITER_FINISH,
            StorePoint::FillTake => POINT_FILL_TAKE,
            StorePoint::FillColumn => POINT_FILL_COLUMN,
            StorePoint::PoolTake => POINT_POOL_TAKE,
            StorePoint::PoolShare => POINT_POOL_SHARE,
            StorePoint::PoolList => POINT_POOL_LIST,
            StorePoint::PoolGive => POINT_POOL_GIVE,
            StorePoint::TablesFilled => POINT_TABLES_FILLED,
        }
    }
}
