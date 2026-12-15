//! Worker operations over the caller’s table and dictionary services.
use crate::tables::concepts::answer_rows::interface::AnswerRowsServicePort;

use crate::tables::concepts::distinct::interface::DistinctServicePort;
use crate::tables::concepts::distinct::types::DistinctKeys;
use crate::tables::concepts::packed_table::interface::PackedTableServicePort;
use crate::tables::concepts::packed_table::types::HomeFile;
use crate::tables::concepts::packed_table::types::PackedTable;

use crate::tables::concepts::packed_words::interface::PackedWordsServicePort;
use crate::tables::concepts::packed_words::types::{StoredWords, Words};
use crate::tables::concepts::population::interface::PopulationServicePort as _;

use crate::tables::concepts::prepared_shape::interface::PreparedShapeServicePort;
use crate::tables::concepts::worker_column::types::NodeWord;
use crate::tables::concepts::worker_reader::interface::WorkerReaderServicePort;
use crate::tables::concepts::worker_room::interface::WorkerRoomServicePort as _;
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort;
use crate::tables::concepts::worker_writer::interface::WorkerWriterServicePort;
use crate::tables::constants::NULL_WORD;
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::types::Count;
use ryo_table::table::types::PackedColumn;
use ryo_table::table::types::WordBinding;
use std::sync::Arc;

use crate::tables::concepts::prepared_shape::types::PreparedShape;

use crate::tables::concepts::worker_table::interface::WorkerTable;
use crate::tables::concepts::worker_table::types::TableStorage;
use crate::tables::concepts::worker_writer::types::ValidatedFill;
use crate::tables::types::{StoreOutcome, StorePoint};
use instrumentation::Instruments;

use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::FileRenumbering;
use ryo_table::table::types::KeyReach;
use ryo_table::table::types::PopulationEquality;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table::types::WordMap;
use ryo_table::table::types::WordRenumbering;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::rc::Rc;

use super::interface::{Operations, StoreServicePort, Transport};

/// Pack selected columns of a worker table.
pub(super) struct StoreService<C, I, D, W, E, T, B, S, A, R, H>
where
    C: WorkerTableServicePort<Kit = I>,
    I: Instruments,
    D: DistinctServicePort<C, Table = WorkerTable<C>>,
    W: WorkerWriterServicePort<C>,
    E: PackedWordsServicePort,
    T: TableServicePort,
    B: PackedTableServicePort,
    S: PreparedShapeServicePort,
    A: AnswerRowsServicePort,
    R: WorkerReaderServicePort<C, Table = WorkerTable<C>>,
{
    /// Injected context.
    context: Rc<C>,
    /// Injected instruments.
    instruments: I,
    /// Injected distinct.
    distinct: D,
    /// Injected writers.
    writers: W,
    /// Injected encoder.
    encoder: E,
    /// Injected translator.
    translator: T,
    /// Injected receiver.
    receiver: B,
    /// Injected shapes.
    shapes: S,
    /// Injected answers.
    answers: A,
    /// Injected readers.
    readers: R,
    /// Injected share.
    share: Option<H>,
}
impl<C, I, D, W, E, T, B, S, A, R, H> Drop for StoreService<C, I, D, W, E, T, B, S, A, R, H>
where
    C: WorkerTableServicePort<Kit = I>,
    I: Instruments,
    D: DistinctServicePort<C, Table = WorkerTable<C>>,
    W: WorkerWriterServicePort<C>,
    E: PackedWordsServicePort,
    T: TableServicePort,
    B: PackedTableServicePort,
    S: PreparedShapeServicePort,
    A: AnswerRowsServicePort,
    R: WorkerReaderServicePort<C, Table = WorkerTable<C>>,
{
    fn drop(&mut self) {
        drop(self.share.take());
    }
}
impl<C, I, D, W, E, T, B, S, A, R, H> StoreService<C, I, D, W, E, T, B, S, A, R, H>
where
    C: WorkerTableServicePort<Kit = I>,
    I: Instruments,
    D: DistinctServicePort<C, Table = WorkerTable<C>>,
    W: WorkerWriterServicePort<C>,
    E: PackedWordsServicePort,
    T: TableServicePort,
    B: PackedTableServicePort,
    S: PreparedShapeServicePort,
    A: AnswerRowsServicePort,
    R: WorkerReaderServicePort<C, Table = WorkerTable<C>>,
{
    /// Retain this worker's configured inputs.
    pub(super) fn new(
        context: Rc<C>,
        instruments: I,
        Operations {
            distinct,
            shapes,
            readers,
            writers,
            answers,
        }: Operations<D, S, R, W, A>,
        Transport {
            encoder,
            receiver,
            translator,
        }: Transport<E, B, T>,
        share: H,
    ) -> Self {
        Self {
            context,
            instruments,
            distinct,
            writers,
            encoder,
            translator,
            receiver,
            shapes,
            answers,
            readers,
            share: Some(share),
        }
    }
    /// Wraps newly encoded `words` in an `Arc<StoredWords>` carrying a fresh `WordsId`.
    fn store_words(&self, words: Words) -> Arc<StoredWords> {
        Arc::new(StoredWords {
            id: self.context.rooms().next_words_id(),
            words,
        })
    }

    /// Adopts an existing `Arc<StoredWords>` backing when `storage` already holds compatible immutable storage,
    /// or encodes a flat column on first transfer.
    fn pack_original_column(
        &self,
        storage: &TableStorage,
        column: ColumnNumber,
        rows: RowCount,
    ) -> Arc<StoredWords> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let row_len = usize::from(rows);
        match storage {
            TableStorage::Population(pop) if pop.pieces.len() == 1 => pop
                .pieces
                .first()
                .and_then(|piece| piece.columns.get(col_idx))
                .map_or_else(|| self.store_words(Words::Constant(NULL_WORD)), Arc::clone),
            TableStorage::Population(pop) => {
                let full = self.context.population().materialize(pop);
                full.columns.get(col_idx).map_or_else(
                    || self.store_words(Words::Constant(NULL_WORD)),
                    |col| self.store_words(self.encoder.encode(col.get(..row_len).unwrap_or(col))),
                )
            }
            TableStorage::Owned(owned) => owned.columns.get(col_idx).map_or_else(
                || self.store_words(Words::Constant(NULL_WORD)),
                |col| self.store_words(self.encoder.encode(col.get(..row_len).unwrap_or(col))),
            ),
            TableStorage::Filled(filled) => {
                let Some(col) = filled.columns.get(col_idx) else {
                    return self.store_words(Words::Constant(NULL_WORD));
                };
                let kind = filled
                    .shape
                    .as_ref()
                    .get(col_idx)
                    .map_or(CellKind::Number, |decl| decl.kind);
                match kind {
                    CellKind::Node => {
                        let translated: Vec<CellWord> = col
                            .iter()
                            .take(row_len)
                            .copied()
                            .map(|word| CellWord::from(NodeWord(word)))
                            .collect();
                        self.store_words(Words::from(translated))
                    }
                    CellKind::Symbol => match filled.word_map.get() {
                        Some(map) => {
                            let translated = self
                                .translator
                                .translate(map, col.get(..row_len).unwrap_or(col));
                            self.store_words(Words::from(translated))
                        }
                        None => {
                            self.store_words(self.encoder.encode(col.get(..row_len).unwrap_or(col)))
                        }
                    },
                    CellKind::File | CellKind::Span | CellKind::Number | CellKind::Flag => {
                        self.store_words(self.encoder.encode(col.get(..row_len).unwrap_or(col)))
                    }
                }
            }
        }
    }
}
impl<C, I, D, W, E, T, B, S, A, R, H> StoreServicePort
    for StoreService<C, I, D, W, E, T, B, S, A, R, H>
where
    C: WorkerTableServicePort<Kit = I>,
    I: Instruments,
    D: DistinctServicePort<C, Table = WorkerTable<C>>,
    W: WorkerWriterServicePort<C>,
    E: PackedWordsServicePort,
    T: TableServicePort,
    B: PackedTableServicePort,
    S: PreparedShapeServicePort,
    A: AnswerRowsServicePort,
    R: WorkerReaderServicePort<C, Table = WorkerTable<C>>,
{
    fn pack_columns(
        &self,
        storage: &TableStorage,
        shape: &Shape,
        width: Count,
        rows: RowCount,
        origin: CellWord,
        descriptors: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<PackedTable, TableError> {
        let expected_width = usize::from(width);
        let row_len = usize::from(rows);
        let mut iter = descriptors.into_iter();
        if row_len == 0 {
            let mut consumed = 0_usize;
            for descriptor in iter {
                consumed += 1;
                if let PackedColumn::Translated(values) = descriptor
                    && !values.is_empty()
                {
                    return Err(TableError::UnequalColumnLengths);
                }
            }
            if consumed != expected_width {
                return Err(TableError::WrongColumnCount {
                    filled: Count::from(consumed),
                    shape: width,
                });
            }
            return Ok(self.context.rooms().empty_packed(shape));
        }

        let mut packed_columns: Vec<Arc<StoredWords>> = Vec::with_capacity(expected_width);
        for col_idx in 0..expected_width {
            let Some(descriptor) = iter.next() else {
                return Err(TableError::WrongColumnCount {
                    filled: Count::from(col_idx),
                    shape: width,
                });
            };
            let col_num = ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX));
            let column_words = match descriptor {
                PackedColumn::Constant(word) => self.store_words(Words::Constant(word)),
                PackedColumn::Translated(values) => {
                    if values.len() != row_len {
                        return Err(TableError::UnequalColumnLengths);
                    }
                    self.store_words(Words::from(values))
                }
                PackedColumn::Original => self.pack_original_column(storage, col_num, rows),
            };
            packed_columns.push(column_words);
        }

        let extra = iter.count();
        if extra > 0 {
            return Err(TableError::WrongColumnCount {
                filled: Count::from(expected_width.saturating_add(extra)),
                shape: width,
            });
        }

        let canonical_shape = self.context.rooms().intern_shape(shape);
        let home = HomeFile(u32::try_from(u64::from(origin)).unwrap_or(0));
        Ok(PackedTable::from_parts_with_id(
            self.context.rooms().next_packed_id(),
            canonical_shape,
            rows,
            home,
            Arc::from(packed_columns),
        ))
    }
}
impl<C, I, D, W, E, T, B, S, A, R, H> PackTablesServicePort
    for StoreService<C, I, D, W, E, T, B, S, A, R, H>
where
    C: WorkerTableServicePort<Kit = I>,
    I: Instruments,
    D: DistinctServicePort<C, Table = WorkerTable<C>>,
    W: WorkerWriterServicePort<C>,
    E: PackedWordsServicePort,
    T: TableServicePort,
    B: PackedTableServicePort,
    S: PreparedShapeServicePort,
    A: AnswerRowsServicePort,
    R: WorkerReaderServicePort<C, Table = WorkerTable<C>>,
{
    type Table = WorkerTable<C>;
    type Packed = PackedTable;
    fn packed<'a>(
        &self,
        packed: &'a Self::Packed,
    ) -> impl StoredReadServicePort + 'a + use<'a, C, I, D, W, E, T, B, S, A, R, H>
    where
        Self: 'a,
    {
        self.receiver.inspect(packed)
    }

    fn columns<'t>(
        &self,
        table: &'t Self::Table,
    ) -> impl TableColumnsServicePort + Copy + 't + use<'t, C, I, D, W, E, T, B, S, A, R, H>
    where
        Self: 't,
    {
        self.readers.open(table)
    }

    fn pack(
        &mut self,
        table: &Self::Table,
        origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<PackedTable, TableError> {
        let start = self.instruments.enter(StorePoint::TablesPack.into());
        let rows = RowCount::from(table);
        let Some(inner) = table.inner.as_deref() else {
            self.instruments
                .outcome(StorePoint::TablesPack.into(), StoreOutcome::Refused.into());
            self.context
                .rooms()
                .leave_rows(start, RowCount::from(0), RowCount::from(0));
            return Err(TableError::WrongColumnCount {
                filled: Count::from(0),
                shape: Count::from(0),
            });
        };
        let shape = inner.as_ref();
        let width = Count::from(shape.as_ref().len());
        let result = self.pack_columns(&inner.storage, shape, width, rows, origin, columns);
        let outcome = if result.is_ok() {
            StoreOutcome::Ok
        } else {
            StoreOutcome::Refused
        };
        let rows_out = if result.is_ok() {
            rows
        } else {
            RowCount::from(0)
        };
        self.instruments
            .outcome(StorePoint::TablesPack.into(), outcome.into());
        self.context.rooms().leave_rows(start, rows, rows_out);
        result
    }
}

impl<C, I, D, W, E, T, B, S, A, R, H> WorkerTablesServicePort
    for StoreService<C, I, D, W, E, T, B, S, A, R, H>
where
    C: WorkerTableServicePort<Kit = I>,
    I: Instruments,
    D: DistinctServicePort<C, Table = WorkerTable<C>>,
    W: WorkerWriterServicePort<C>,
    E: PackedWordsServicePort,
    T: TableServicePort,
    B: PackedTableServicePort,
    S: PreparedShapeServicePort,
    A: AnswerRowsServicePort,
    R: WorkerReaderServicePort<C, Table = WorkerTable<C>>,
{
    type Reader<'t>
        = R::Reader<'t>
    where
        Self: 't;
    type Prepared = PreparedShape;
    type Writer = W::Writer;
    type Filler = W::Filler;
    type Answers = A::Answers;
    type AnswerWriter = A::Writer;
    type Pieces<'t>
        = R::Pieces<'t>
    where
        Self: 't;
    type Validated = ValidatedFill<C>;
    type DistinctKeys = DistinctKeys;

    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t>
    where
        Self: 't,
    {
        self.readers.open(table)
    }

    fn prepare(&mut self, shape: &Shape) -> PreparedShape {
        self.shapes.open(shape)
    }

    fn write(&mut self, shape: &PreparedShape, room: RowCount) -> Self::Writer {
        self.writers.open_pooled(shape, room)
    }

    fn write_prefix(
        &mut self,
        shape: &PreparedShape,
        width: Count,
        rows: RowCount,
    ) -> Self::Writer {
        let start = self.instruments.enter(StorePoint::TablesWrite.into());
        let writer = self.writers.open_prefix(shape, width, rows);
        self.context.rooms().leave_rows(start, rows, rows);
        writer
    }

    fn write_retained(&mut self, shape: &PreparedShape, room: RowCount) -> Self::Writer {
        let start = self
            .instruments
            .enter(StorePoint::TablesWriteRetained.into());
        let writer = self.writers.open_retained(shape, room);
        self.context.rooms().leave_rows(start, room, room);
        writer
    }

    fn write_filled(&mut self, shape: &PreparedShape) -> Self::Filler {
        let start = self.instruments.enter(StorePoint::TablesWriteFilled.into());
        let filler = self.writers.open_filler(shape);
        self.context
            .rooms()
            .leave_rows(start, RowCount::from(0), RowCount::from(0));
        filler
    }

    fn raw<'t>(
        &self,
        slot: &'t Self::Validated,
    ) -> impl TableColumnsServicePort + Copy + 't + use<'t, C, I, D, W, E, T, B, S, A, R, H>
    where
        Self: 't,
    {
        self.readers.raw(&slot.inner)
    }

    fn words_bound(&self, slot: &Self::Validated) -> WordBinding {
        if slot.inner.word_map.get().is_some() {
            WordBinding::Bound
        } else {
            WordBinding::Unbound
        }
    }
    fn bind_words(&mut self, slot: &Self::Validated, map: WordMap) {
        let inner = &slot.inner;
        let stale_symbol_cache = inner.shape.as_ref().iter().enumerate().any(|(idx, decl)| {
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
            let _map = inner.word_map.get_or_init(|| map);
        }
    }

    fn bound(&self, slot: &Self::Validated) -> WorkerTable<C> {
        slot.context.wrap_filled(Rc::clone(&slot.inner))
    }

    fn distinct(&mut self, table: Self::Table) -> WorkerTable<C> {
        self.distinct.distinct(table)
    }

    fn each_key(&self, table: &Self::Table, column: ColumnNumber) -> DistinctKeys {
        match table.inner.as_deref() {
            Some(inner) => self.distinct.distinct_keys_for(&inner.storage, column),
            None => DistinctKeys::default(),
        }
    }

    fn same_rows(&self, left: &Self::Table, right: &Self::Table) -> PopulationEquality {
        let (Some(left_inner), Some(right_inner)) = (left.inner.as_deref(), right.inner.as_deref())
        else {
            return if left.inner.as_deref().is_none() && right.inner.as_deref().is_none() {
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
            return self
                .context
                .population()
                .same_population(left_pop, right_pop);
        }
        if left_inner.as_ref() != right_inner.as_ref() {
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
                if ryo_table::column_read::interface::ColumnReadServicePort::at(
                    &left_col,
                    RowNumber::from(row_ord),
                ) != ryo_table::column_read::interface::ColumnReadServicePort::at(
                    &right_col,
                    RowNumber::from(row_ord),
                ) {
                    return PopulationEquality::Different;
                }
            }
        }
        PopulationEquality::Same
    }

    fn release(&mut self, table: Self::Table) {
        let rows = RowCount::from(&table);
        let start = self.instruments.enter(StorePoint::TablesRelease.into());
        drop(table);
        self.context
            .rooms()
            .leave_rows(start, rows, RowCount::from(0));
    }

    fn renumber(
        &mut self,
        packed: PackedTable,
        files: FileRenumbering<'_>,
        words: WordRenumbering<'_>,
    ) -> PackedTable {
        self.receiver.receive(&packed, files, words)
    }

    fn population(
        &mut self,
        shape: &PreparedShape,
        pieces: &[&PackedTable],
    ) -> Result<WorkerTable<C>, TableError> {
        let start = self.instruments.enter(StorePoint::TablesPopulation.into());
        let result = self.context.population().assemble(&shape.shape, pieces);
        match result {
            Ok(pop) => {
                let rows = pop.rows;
                self.instruments
                    .outcome(StorePoint::TablesPopulation.into(), StoreOutcome::Ok.into());
                self.context.rooms().leave_rows(start, rows, rows);
                Ok(self.context.wrap_population(pop))
            }
            Err(error) => {
                self.instruments.outcome(
                    StorePoint::TablesPopulation.into(),
                    StoreOutcome::Refused.into(),
                );
                self.context
                    .rooms()
                    .leave_rows(start, RowCount::from(0), RowCount::from(0));
                Err(error)
            }
        }
    }

    fn write_answers(&mut self, shape: &PreparedShape, room: RowCount) -> Self::AnswerWriter {
        self.answers.open(&shape.shape, room)
    }

    fn pieces<'t>(
        &self,
        table: &'t Self::Table,
        column: ColumnNumber,
        key: CellWord,
    ) -> Self::Pieces<'t>
    where
        Self: 't,
    {
        self.readers.pieces(table, column, key)
    }

    fn reach(&self, table: &Self::Table, column: ColumnNumber) -> KeyReach {
        let Some(inner) = table.inner.as_deref() else {
            return KeyReach::EveryPiece;
        };
        let TableStorage::Population(pop) = &inner.storage else {
            return KeyReach::EveryPiece;
        };
        self.context.population().reach(pop, column)
    }
}
