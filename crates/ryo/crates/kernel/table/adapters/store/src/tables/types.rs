//! Store measurement point identifiers.

use instrumentation::{PointName, point_literal};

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
            StorePoint::FactoryWorker => const { point_literal(b"store.factory.worker") },
            StorePoint::TablesPrepare => const { point_literal(b"store.tables.prepare") },
            StorePoint::TablesWrite => const { point_literal(b"store.tables.write") },
            StorePoint::TablesWriteRetained => {
                const { point_literal(b"store.tables.write_retained") }
            }
            StorePoint::TablesWriteFilled => const { point_literal(b"store.tables.write_filled") },
            StorePoint::TablesDistinct => const { point_literal(b"store.tables.distinct") },
            StorePoint::TablesRelease => const { point_literal(b"store.tables.release") },
            StorePoint::TablesPack => const { point_literal(b"store.tables.pack") },
            StorePoint::TablesRenumber => const { point_literal(b"store.tables.renumber") },
            StorePoint::TablesPopulation => const { point_literal(b"store.tables.population") },
            StorePoint::TablesAnswers => const { point_literal(b"store.tables.answers") },
            StorePoint::ReaderTranslate => const { point_literal(b"store.reader.translate") },
            StorePoint::ReaderIndex => const { point_literal(b"store.reader.index") },
            StorePoint::PopulationPostings => const { point_literal(b"store.population.postings") },
            StorePoint::PopulationFull => const { point_literal(b"store.population.full") },
            StorePoint::WriterColumn => const { point_literal(b"store.writer.column") },
            StorePoint::WriterGather => const { point_literal(b"store.writer.gather") },
            StorePoint::WriterAppend => const { point_literal(b"store.writer.append") },
            StorePoint::WriterFinish => const { point_literal(b"store.writer.finish") },
            StorePoint::FillTake => const { point_literal(b"store.fill.take") },
            StorePoint::FillColumn => const { point_literal(b"store.fill.column") },
            StorePoint::PoolTake => const { point_literal(b"store.pool.take") },
            StorePoint::PoolShare => const { point_literal(b"store.pool.share") },
            StorePoint::PoolList => const { point_literal(b"store.pool.list") },
            StorePoint::PoolGive => const { point_literal(b"store.pool.give") },
            StorePoint::TablesFilled => const { point_literal(b"store.tables.filled") },
        }
    }
}
