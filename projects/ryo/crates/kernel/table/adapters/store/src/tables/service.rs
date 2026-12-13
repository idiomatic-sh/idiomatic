//! `Tables` implementation for `Store`.

use super::concepts::answer_rows::types::{AnswerRows, AnswerRowsWriter};
use super::concepts::distinct::interface::Distinct;
use super::concepts::distinct::types::DistinctKeys;
use super::concepts::packed_table::types::PackedTable;
use super::concepts::population::service::{reach as population_reach, same_population};
use crate::tables::concepts::answer_rows::interface::Answers;
use crate::tables::concepts::population::interface::Populations as _;
use crate::tables::concepts::prepared_shape::interface::PrepareShape;
use crate::tables::concepts::worker_reader::interface::{TableLookup as _, TableView as _};
use crate::tables::concepts::worker_room::interface::RowMeasurement as _;
use crate::tables::concepts::worker_table::interface::TableHandles;

use super::concepts::packed_table::interface::Receive;
use super::concepts::prepared_shape::types::PreparedShape;
use super::concepts::store::interface::PackColumns;
use super::concepts::store::types::StoreParts;
use super::concepts::stores::types::WorkerLease;
use super::concepts::worker_reader::types::{RawFillReader, WorkerPieces, WorkerReader};
use super::concepts::worker_table::interface::FillColumns;
use super::concepts::worker_table::types::FilledInner;
use super::concepts::worker_table::types::{TableStorage, WorkerTable};
use super::concepts::worker_writer::interface::{FilledSlot as _, Writers};
use super::concepts::worker_writer::types::{ValidatedFill, WorkerFiller, WorkerWriter};
use super::types::{StoreOutcome, StorePoint};
use crate::column_pool::interface::ColumnPool;

use instrumentation::Instruments;
use ryo_table::table::service::columns;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, FileRenumbering, KeyReach, PopulationEquality, RowCount,
    RowNumber, Shape, StoredRead, TableColumns, TableError, Tables, WordMap, WordRenumbering,
};

/// Worker-local table operations, retaining the worker's pool share.
pub struct StoreService<C: FillColumns, I, D, W, B, S, A, R> {
    /// Operations bound at worker creation.
    pub(in crate::tables) parts: StoreParts<C, D, W, B, S, A, R>,
    /// Recorder for store-level measurements.
    pub(in crate::tables) instruments: I,
    /// Release the active budget after all worker operations have dropped.
    share: <C::Pool as ColumnPool>::Share,
}
impl<C: FillColumns, I: Instruments, D, W, B, S, A, R> StoreService<C, I, D, W, B, S, A, R> {
    /// Retain all worker-local operations and the share guard.
    #[must_use = "the worker needs this service to perform table operations"]
    pub fn new(
        worker: WorkerLease<C::Pool>,
        instruments: I,
        bind: impl FnOnce(C::Pool) -> StoreParts<C, D, W, B, S, A, R>,
    ) -> Self {
        Self {
            parts: bind(worker.pool),
            instruments,
            share: worker.share,
        }
    }
}
impl<
    C: FillColumns + core::fmt::Debug,
    I,
    D: core::fmt::Debug,
    W: core::fmt::Debug,
    B: core::fmt::Debug,
    S,
    A,
    R,
> core::fmt::Debug for StoreService<C, I, D, W, B, S, A, R>
where
    <C::Pool as ColumnPool>::Share: core::fmt::Debug,
{
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        use super::constants::{
            DEBUG_FIELD_CONTEXT, DEBUG_FIELD_DISTINCT, DEBUG_FIELD_PACKS, DEBUG_FIELD_SHARE,
            DEBUG_FIELD_WRITERS, DEBUG_STORE,
        };
        f.debug_struct(DEBUG_STORE)
            .field(DEBUG_FIELD_CONTEXT, &self.parts.context)
            .field(DEBUG_FIELD_DISTINCT, &self.parts.distinct)
            .field(DEBUG_FIELD_WRITERS, &self.parts.writers)
            .field(DEBUG_FIELD_PACKS, &self.parts.packs)
            .field(DEBUG_FIELD_SHARE, &self.share)
            .finish_non_exhaustive()
    }
}

impl<C, I, D, W, B, S, A, R, H> Tables for StoreService<C, I, D, W, B, S, A, R>
where
    C: TableHandles<Table = WorkerTable<C>, Filled = FilledInner>,
    I: Instruments,
    D: Distinct<C, Scratch = H>,
    H: super::concepts::worker_room::interface::KeyScratch,
    W: Writers<C, Slot = ValidatedFill<C>>,
    B: PackColumns<C>,
    S: PrepareShape,
    A: Answers,
    R: Receive,
{
    type Reader<'t>
        = WorkerReader<'t, C>
    where
        Self: 't;
    type Prepared = PreparedShape;
    type Writer = WorkerWriter<C>;
    type Filler = WorkerFiller<C>;
    type Answers = AnswerRows;
    type AnswerWriter = AnswerRowsWriter;
    type Pieces<'t>
        = WorkerPieces<'t, C>
    where
        Self: 't;
    type Validated = ValidatedFill<C>;
    type DistinctKeys = DistinctKeys<H>;

    fn read<'t>(&self, table: &'t WorkerTable<C>) -> WorkerReader<'t, C>
    where
        Self: 't,
    {
        WorkerReader::of_table(table)
    }

    fn prepare(&mut self, shape: &Shape) -> PreparedShape {
        self.parts.shapes.open(shape)
    }

    fn write(&mut self, shape: &PreparedShape, room: RowCount) -> WorkerWriter<C> {
        let start = self.instruments.enter(StorePoint::TablesWrite.into());
        let writer = self.parts.writers.open_pooled(shape, room);
        self.instruments.leave_rows(start, room, room);
        writer
    }

    fn write_prefix(&mut self, shape: &PreparedShape, source: &impl StoredRead) -> WorkerWriter<C> {
        let rows = source.rows();
        let prefix_width = source.width();
        let start = self.instruments.enter(StorePoint::TablesWrite.into());
        let writer = self.parts.writers.open_prefix(shape, prefix_width, rows);
        self.instruments.leave_rows(start, rows, rows);
        writer
    }

    fn write_retained(&mut self, shape: &PreparedShape, room: RowCount) -> WorkerWriter<C> {
        let start = self
            .instruments
            .enter(StorePoint::TablesWriteRetained.into());
        let writer = self.parts.writers.open_retained(shape, room);
        self.instruments.leave_rows(start, room, room);
        writer
    }

    fn write_filled(&mut self, shape: &PreparedShape) -> WorkerFiller<C> {
        let start = self.instruments.enter(StorePoint::TablesWriteFilled.into());
        let filler = self.parts.writers.open_filler(shape);
        self.instruments
            .leave_rows(start, RowCount::from(0), RowCount::from(0));
        filler
    }

    fn filled(&mut self, fill: WorkerFiller<C>) -> Result<ValidatedFill<C>, TableError> {
        self.parts.writers.validate_fill(fill)
    }

    fn raw<'t>(
        &self,
        slot: &'t ValidatedFill<C>,
    ) -> impl TableColumns + Copy + 't + use<'t, C, I, D, W, B, S, A, R, H>
    where
        Self: 't,
    {
        RawFillReader {
            filled: slot.inner(),
        }
    }

    fn bind_words(&mut self, slot: &ValidatedFill<C>, make: impl FnOnce() -> WordMap) {
        let inner = slot.inner();
        let stale_symbol_cache = columns(&inner.shape).iter().enumerate().any(|(idx, decl)| {
            decl.kind == CellKind::Symbol
                && (inner
                    .indexes
                    .slots
                    .get(idx)
                    .is_some_and(|cell| cell.get().is_some())
                    || inner
                        .cache
                        .cells
                        .get(idx)
                        .is_some_and(|cell| cell.get().is_some()))
        });
        debug_assert!(
            inner.word_map.get().is_some() || !stale_symbol_cache,
            "bind_words called after Symbol column cache or index was built on an unbound fill"
        );
        if !stale_symbol_cache {
            let _map = inner.word_map.get_or_init(make);
        }
    }

    fn bound(&self, slot: &ValidatedFill<C>) -> WorkerTable<C> {
        slot.bound()
    }

    fn distinct(&mut self, table: WorkerTable<C>) -> WorkerTable<C> {
        self.parts.distinct.distinct(table)
    }

    fn each_key(&self, table: &WorkerTable<C>, column: ColumnNumber) -> DistinctKeys<H> {
        match table.inner() {
            Some(inner) => self
                .parts
                .distinct
                .distinct_keys_for(&inner.storage, column),
            None => DistinctKeys::default(),
        }
    }

    fn same_rows(&self, left: &WorkerTable<C>, right: &WorkerTable<C>) -> PopulationEquality {
        let (Some(left_inner), Some(right_inner)) = (left.inner(), right.inner()) else {
            return if left.inner().is_none() && right.inner().is_none() {
                PopulationEquality::Same
            } else {
                PopulationEquality::Different
            };
        };
        if left_inner.id == right_inner.id {
            return PopulationEquality::Same;
        }
        if let (TableStorage::Population(left_pop), TableStorage::Population(right_pop)) =
            (&left_inner.storage, &right_inner.storage)
        {
            return same_population(left_pop, right_pop);
        }
        if left_inner.shape() != right_inner.shape() {
            return PopulationEquality::Different;
        }
        let left_reader = self.read(left);
        let right_reader = self.read(right);
        let rows = usize::from(left_reader.rows());
        let width = usize::from(left_reader.width());
        if rows != usize::from(right_reader.rows()) || width != usize::from(right_reader.width()) {
            return PopulationEquality::Different;
        }
        for col in 0..width {
            let Ok(col_ord) = u32::try_from(col) else {
                return PopulationEquality::Different;
            };
            let left_col = left_reader.column(ColumnNumber::from(col_ord));
            let right_col = right_reader.column(ColumnNumber::from(col_ord));
            for row in 0..rows {
                let Ok(row_ord) = u32::try_from(row) else {
                    return PopulationEquality::Different;
                };
                if ryo_table::ColumnRead::at(&left_col, RowNumber::from(row_ord))
                    != ryo_table::ColumnRead::at(&right_col, RowNumber::from(row_ord))
                {
                    return PopulationEquality::Different;
                }
            }
        }
        PopulationEquality::Same
    }

    fn release(&mut self, table: WorkerTable<C>) {
        let rows = table.row_count();
        let start = self.instruments.enter(StorePoint::TablesRelease.into());
        drop(table);
        self.instruments.leave_rows(start, rows, RowCount::from(0));
    }

    fn renumber(
        &mut self,
        packed: PackedTable,
        files: FileRenumbering<'_>,
        words: WordRenumbering<'_>,
    ) -> PackedTable {
        self.parts.receiver.receive(&packed, files, words)
    }

    fn population(
        &mut self,
        shape: &PreparedShape,
        pieces: &[&PackedTable],
    ) -> Result<WorkerTable<C>, TableError> {
        let start = self.instruments.enter(StorePoint::TablesPopulation.into());
        let result = self
            .parts
            .context
            .population()
            .assemble(shape.as_ref(), pieces);
        match result {
            Ok(pop) => {
                let rows = pop.rows;
                self.instruments
                    .outcome(StorePoint::TablesPopulation.into(), StoreOutcome::Ok.into());
                self.instruments.leave_rows(start, rows, rows);
                Ok(self.parts.context.wrap_population(pop))
            }
            Err(error) => {
                self.instruments.outcome(
                    StorePoint::TablesPopulation.into(),
                    StoreOutcome::Refused.into(),
                );
                self.instruments
                    .leave_rows(start, RowCount::from(0), RowCount::from(0));
                Err(error)
            }
        }
    }

    fn write_answers(&mut self, shape: &PreparedShape, room: RowCount) -> AnswerRowsWriter {
        self.parts.answers.open(shape.as_ref(), room)
    }

    fn pieces<'t>(
        &self,
        table: &'t WorkerTable<C>,
        column: ColumnNumber,
        key: CellWord,
    ) -> WorkerPieces<'t, C>
    where
        Self: 't,
    {
        WorkerPieces::for_table(table, column, key)
    }

    fn reach(&self, table: &WorkerTable<C>, column: ColumnNumber) -> KeyReach {
        let Some(inner) = table.inner() else {
            return KeyReach::EveryPiece;
        };
        let TableStorage::Population(pop) = &inner.storage else {
            return KeyReach::EveryPiece;
        };
        population_reach(pop, column)
    }
}
