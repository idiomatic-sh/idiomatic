//! `Tables` implementation for `Store`.

use super::concepts::answer_rows::service as answer_service;
use super::concepts::answer_rows::types::{AnswerRows, AnswerRowsWriter};
use super::concepts::distinct::service::{distinct_keys_for, distinct_table};
use super::concepts::distinct::types::DistinctKeys;
use super::concepts::packed_table::service::renumber as renumber_block;
use super::concepts::packed_table::types::PackedTable;
use super::concepts::population::service::{assemble, reach as population_reach, same_population};
use super::concepts::prepared_shape::service as prepared_service;
use super::concepts::prepared_shape::types::PreparedShape;
use super::concepts::store::types::Store;
use super::concepts::worker_reader::service::{pieces_for, read_table};
use super::concepts::worker_reader::types::{RawFillReader, WorkerPieces, WorkerReader};
use super::concepts::worker_table::service::{
    from_filled, from_population, table_rows, table_shape,
};
use super::concepts::worker_table::types::{TableStorage, WorkerTable};
use super::concepts::worker_writer::service::{
    open_filler, open_pooled, open_prefix, open_retained, validate_fill,
};
use super::concepts::worker_writer::types::{ValidatedFill, WorkerFiller, WorkerWriter};
use super::constants::{OK, REFUSED, ROWS_IN, ROWS_OUT};
use super::types::StorePoint;
use crate::column_pool::interface::ColumnPool;
use instrumentation::{Instruments, MeasurementCount};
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
        read_table(table)
    }

    fn prepare(&mut self, shape: &Shape) -> PreparedShape {
        let start = self.instruments().enter(StorePoint::TablesPrepare.into());
        let prepared = prepared_service::prepare(shape);
        self.instruments().leave(start, &[]);
        prepared
    }

    fn write(&mut self, shape: &PreparedShape, room: RowCount) -> WorkerWriter<P, I> {
        let start = self.instruments().enter(StorePoint::TablesWrite.into());
        let writer = open_pooled(shape, room, self.pool(), self.instruments(), self.room());
        leave_rows(self.instruments(), start, room, room);
        writer
    }

    fn write_prefix(
        &mut self,
        shape: &PreparedShape,
        source: &impl StoredRead,
    ) -> WorkerWriter<P, I> {
        let rows = source.rows();
        let start = self.instruments().enter(StorePoint::TablesWrite.into());
        let writer = open_prefix(shape, source, self.pool(), self.instruments(), self.room());
        leave_rows(self.instruments(), start, rows, rows);
        writer
    }

    fn write_retained(&mut self, shape: &PreparedShape, room: RowCount) -> WorkerWriter<P, I> {
        let start = self
            .instruments()
            .enter(StorePoint::TablesWriteRetained.into());
        let writer = open_retained(shape, room, self.pool(), self.instruments(), self.room());
        leave_rows(self.instruments(), start, room, room);
        writer
    }

    fn write_filled(&mut self, shape: &PreparedShape) -> WorkerFiller<P, I> {
        let start = self
            .instruments()
            .enter(StorePoint::TablesWriteFilled.into());
        let filler = open_filler(shape, self.instruments());
        leave_rows(
            self.instruments(),
            start,
            RowCount::from(0),
            RowCount::from(0),
        );
        filler
    }

    fn filled(&mut self, fill: WorkerFiller<P, I>) -> Result<ValidatedFill<P, I>, TableError> {
        validate_fill(fill, self.pool(), self.instruments(), self.room())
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
        from_filled(
            Rc::clone(slot.inner()),
            slot.pool().clone(),
            slot.instruments().clone(),
            Rc::clone(slot.room()),
        )
    }

    fn distinct(&mut self, table: WorkerTable<P, I>) -> WorkerTable<P, I> {
        let rows_in = table_rows(&table);
        let start = self.instruments().enter(StorePoint::TablesDistinct.into());
        let result = distinct_table(table, self.pool(), self.instruments(), self.room());
        let rows_out = table_rows(&result);
        leave_rows(self.instruments(), start, rows_in, rows_out);
        result
    }

    fn each_key(&self, table: &WorkerTable<P, I>, column: ColumnNumber) -> DistinctKeys {
        distinct_keys_for(table, column, self.room())
    }

    fn same_rows(&self, left: &WorkerTable<P, I>, right: &WorkerTable<P, I>) -> PopulationEquality {
        let (Some(left_rc), Some(right_rc)) = (left.inner_rc(), right.inner_rc()) else {
            return if left.inner_rc().is_none() && right.inner_rc().is_none() {
                PopulationEquality::Same
            } else {
                PopulationEquality::Different
            };
        };
        if Rc::ptr_eq(left_rc, right_rc) {
            return PopulationEquality::Same;
        }
        match (&left_rc.storage, &right_rc.storage) {
            (TableStorage::Population(left_pop), TableStorage::Population(right_pop)) => {
                same_population(left_pop, right_pop)
            }
            _ => compare_tables_by_cells(left, right),
        }
    }

    fn release(&mut self, table: WorkerTable<P, I>) {
        let rows = table_rows(&table);
        let start = self.instruments().enter(StorePoint::TablesRelease.into());
        drop(table);
        leave_rows(self.instruments(), start, rows, RowCount::from(0));
    }

    fn renumber(
        &mut self,
        packed: PackedTable,
        files: FileRenumbering<'_>,
        words: WordRenumbering<'_>,
    ) -> PackedTable {
        let rows = packed.row_count();
        let start = self.instruments().enter(StorePoint::TablesRenumber.into());
        let remapped = renumber_block(&packed, files, words, &mut self.room().schemas.borrow_mut());
        leave_rows(self.instruments(), start, rows, remapped.row_count());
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
        let result = assemble(shape.shape(), pieces, self.room());
        match result {
            Ok(pop) => {
                let rows = pop.rows;
                self.instruments()
                    .outcome(StorePoint::TablesPopulation.into(), OK);
                leave_rows(self.instruments(), start, rows, rows);
                Ok(from_population(
                    pop,
                    self.pool().clone(),
                    self.instruments().clone(),
                    Rc::clone(self.room()),
                ))
            }
            Err(error) => {
                self.instruments()
                    .outcome(StorePoint::TablesPopulation.into(), REFUSED);
                leave_rows(
                    self.instruments(),
                    start,
                    RowCount::from(0),
                    RowCount::from(0),
                );
                Err(error)
            }
        }
    }

    fn write_answers(&mut self, shape: &PreparedShape, room: RowCount) -> AnswerRowsWriter {
        let start = self.instruments().enter(StorePoint::TablesAnswers.into());
        let writer = answer_service::writer(shape.shape().clone(), room);
        leave_rows(self.instruments(), start, room, room);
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
        pieces_for(table, column, key)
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

/// Compares non-population tables by shape, row count, and cell values.
fn compare_tables_by_cells<P, I>(
    left: &WorkerTable<P, I>,
    right: &WorkerTable<P, I>,
) -> PopulationEquality
where
    P: ColumnPool,
    I: Instruments,
{
    if table_shape(left) != table_shape(right) {
        return PopulationEquality::Different;
    }
    let left_reader = read_table(left);
    let right_reader = read_table(right);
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

/// Emits standard `rows_in` / `rows_out` counts on leaving a store instrumentation point.
#[inline]
fn leave_rows<I>(instruments: &I, start: I::Start, rows_in: RowCount, rows_out: RowCount)
where
    I: Instruments,
{
    instruments.leave(
        start,
        &[
            MeasurementCount {
                name: ROWS_IN,
                value: u64::try_from(usize::from(rows_in))
                    .unwrap_or(u64::MAX)
                    .into(),
            },
            MeasurementCount {
                name: ROWS_OUT,
                value: u64::try_from(usize::from(rows_out))
                    .unwrap_or(u64::MAX)
                    .into(),
            },
        ],
    );
}
