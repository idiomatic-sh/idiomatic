//! `Tables` implementation for `Store`.

use super::concepts::answer_rows::service as answer_service;
use super::concepts::answer_rows::types::{AnswerRows, AnswerRowsWriter};
use super::concepts::distinct::service::empty_distinct_keys;
use super::concepts::distinct::types::DistinctKeys;
use super::concepts::packed_table::types::PackedTable;
use super::concepts::population::service::{reach as population_reach, same_population};
use super::concepts::prepared_shape::service as prepared_service;
use super::concepts::prepared_shape::types::PreparedShape;
use super::concepts::store::types::Store;
use super::concepts::worker_reader::types::{RawFillReader, WorkerPieces, WorkerReader};
use super::concepts::worker_table::service::TableService;
use super::concepts::worker_table::types::{TableStorage, WorkerTable};
use super::concepts::worker_writer::types::{ValidatedFill, WorkerFiller, WorkerWriter};
use super::types::{StoreOutcome, StorePoint};
use crate::column_pool::interface::ColumnPool;
use instrumentation::Instruments;
use ryo_table::table::service::columns;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, FileRenumbering, KeyReach, PopulationEquality, RowCount,
    RowNumber, Shape, StoredRead, TableColumns, TableError, Tables, WordMap, WordRenumbering,
};
use std::rc::Rc;

impl<P: ColumnPool, I: Instruments> Tables for Store<P, I> {
    type Reader<'t>
        = WorkerReader<'t, P, I>
    where
        Self: 't;
    type Prepared = PreparedShape;
    type Writer = WorkerWriter<P, I>;
    type Filler = WorkerFiller<P, I>;
    type Answers = AnswerRows;
    type AnswerWriter = AnswerRowsWriter;
    type Pieces<'t>
        = WorkerPieces<'t, P, I>
    where
        Self: 't;
    type Validated = ValidatedFill<P, I>;
    type DistinctKeys = DistinctKeys;

    fn read<'t>(&self, table: &'t WorkerTable<P, I>) -> WorkerReader<'t, P, I>
    where
        Self: 't,
    {
        WorkerReader::of_table(table)
    }

    fn prepare(&mut self, shape: &Shape) -> PreparedShape {
        let start = self.instruments().enter(StorePoint::TablesPrepare.into());
        let prepared = prepared_service::prepare(shape);
        self.instruments().leave(start, &[]);
        prepared
    }

    fn write(&mut self, shape: &PreparedShape, room: RowCount) -> WorkerWriter<P, I> {
        let start = self.instruments().enter(StorePoint::TablesWrite.into());
        let writer = self.writer_service().open_pooled(shape, room);
        self.room_service().leave_rows(start, room, room);
        writer
    }

    fn write_prefix(
        &mut self,
        shape: &PreparedShape,
        source: &impl StoredRead,
    ) -> WorkerWriter<P, I> {
        let rows = source.rows();
        let prefix_width = source.width();
        let start = self.instruments().enter(StorePoint::TablesWrite.into());
        let writer = self.writer_service().open_prefix(shape, prefix_width, rows);
        self.room_service().leave_rows(start, rows, rows);
        writer
    }

    fn write_retained(&mut self, shape: &PreparedShape, room: RowCount) -> WorkerWriter<P, I> {
        let start = self
            .instruments()
            .enter(StorePoint::TablesWriteRetained.into());
        let writer = self.writer_service().open_retained(shape, room);
        self.room_service().leave_rows(start, room, room);
        writer
    }

    fn write_filled(&mut self, shape: &PreparedShape) -> WorkerFiller<P, I> {
        let start = self
            .instruments()
            .enter(StorePoint::TablesWriteFilled.into());
        let filler = self.writer_service().open_filler(shape);
        self.room_service()
            .leave_rows(start, RowCount::from(0), RowCount::from(0));
        filler
    }

    fn filled(&mut self, fill: WorkerFiller<P, I>) -> Result<ValidatedFill<P, I>, TableError> {
        self.writer_service().validate_fill(fill.into_parts())
    }

    fn raw<'t>(
        &self,
        slot: &'t ValidatedFill<P, I>,
    ) -> impl TableColumns + Copy + 't + use<'t, P, I>
    where
        Self: 't,
    {
        RawFillReader {
            filled: slot.inner(),
        }
    }

    fn bind_words(&mut self, slot: &ValidatedFill<P, I>, make: impl FnOnce() -> WordMap) {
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

    fn bound(&self, slot: &ValidatedFill<P, I>) -> WorkerTable<P, I> {
        TableService::new(Rc::clone(slot.context())).wrap_filled(Rc::clone(slot.inner()))
    }

    fn distinct(&mut self, table: WorkerTable<P, I>) -> WorkerTable<P, I> {
        let rows_in = table.row_count();
        let start = self.instruments().enter(StorePoint::TablesDistinct.into());
        let result = match table.inner() {
            Some(inner) => self
                .distinct_service()
                .deduplicate_storage(&inner.storage)
                .unwrap_or(table),
            None => table,
        };
        let rows_out = result.row_count();
        self.room_service().leave_rows(start, rows_in, rows_out);
        result
    }

    fn each_key(&self, table: &WorkerTable<P, I>, column: ColumnNumber) -> DistinctKeys {
        match table.inner() {
            Some(inner) => self
                .distinct_service()
                .distinct_keys_for(&inner.storage, column),
            None => empty_distinct_keys(),
        }
    }

    fn same_rows(&self, left: &WorkerTable<P, I>, right: &WorkerTable<P, I>) -> PopulationEquality {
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

    fn release(&mut self, table: WorkerTable<P, I>) {
        let rows = table.row_count();
        let start = self.instruments().enter(StorePoint::TablesRelease.into());
        drop(table);
        self.room_service()
            .leave_rows(start, rows, RowCount::from(0));
    }

    fn renumber(
        &mut self,
        packed: PackedTable,
        files: FileRenumbering<'_>,
        words: WordRenumbering<'_>,
    ) -> PackedTable {
        let rows = packed.row_count();
        let start = self.instruments().enter(StorePoint::TablesRenumber.into());
        let remapped = self.room_service().renumber(&packed, files, words);
        self.room_service()
            .leave_rows(start, rows, remapped.row_count());
        remapped
    }

    fn population(
        &mut self,
        shape: &PreparedShape,
        pieces: &[&PackedTable],
    ) -> Result<WorkerTable<P, I>, TableError> {
        let start = self
            .instruments()
            .enter(StorePoint::TablesPopulation.into());
        let result = self.population_service().assemble(shape.shape(), pieces);
        match result {
            Ok(pop) => {
                let rows = pop.rows;
                self.instruments()
                    .outcome(StorePoint::TablesPopulation.into(), StoreOutcome::Ok.into());
                self.room_service().leave_rows(start, rows, rows);
                Ok(self.table_service().wrap_population(pop))
            }
            Err(error) => {
                self.instruments().outcome(
                    StorePoint::TablesPopulation.into(),
                    StoreOutcome::Refused.into(),
                );
                self.room_service()
                    .leave_rows(start, RowCount::from(0), RowCount::from(0));
                Err(error)
            }
        }
    }

    fn write_answers(&mut self, shape: &PreparedShape, room: RowCount) -> AnswerRowsWriter {
        let start = self.instruments().enter(StorePoint::TablesAnswers.into());
        let writer = answer_service::writer(shape.shape().clone(), room);
        self.room_service().leave_rows(start, room, room);
        writer
    }

    fn pieces<'t>(
        &self,
        table: &'t WorkerTable<P, I>,
        column: ColumnNumber,
        key: CellWord,
    ) -> WorkerPieces<'t, P, I>
    where
        Self: 't,
    {
        WorkerPieces::for_table(table, column, key)
    }

    fn reach(&self, table: &WorkerTable<P, I>, column: ColumnNumber) -> KeyReach {
        let Some(inner) = table.inner() else {
            return KeyReach::EveryPiece;
        };
        let TableStorage::Population(pop) = &inner.storage else {
            return KeyReach::EveryPiece;
        };
        population_reach(pop, column)
    }
}
