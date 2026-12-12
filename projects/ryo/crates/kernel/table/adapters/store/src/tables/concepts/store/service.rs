//! `PackTables` implementation and `PackService` for `Store`.

use super::types::{PackService, Store};
use crate::column_pool::interface::ColumnPool;
use crate::tables::concepts::answer_rows::service::AnswerService;
use crate::tables::concepts::distinct::service::DistinctService;
use crate::tables::concepts::packed_table::service::ReceiveService;
use crate::tables::concepts::packed_table::types::{HomeFile, PackedTable};
use crate::tables::concepts::packed_words::service as words_service;
use crate::tables::concepts::packed_words::types::{StoredWords, Words};
use crate::tables::concepts::population::service::PopulationService;
use crate::tables::concepts::prepared_shape::service::ShapeService;
use crate::tables::concepts::worker_column::service::translate_node;
use crate::tables::concepts::worker_reader::types::WorkerReader;
use crate::tables::concepts::worker_room::service::RoomService;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::concepts::worker_table::service::TableService;
use crate::tables::concepts::worker_table::types::{TableStorage, WorkerContext, WorkerTable};
use crate::tables::concepts::worker_writer::service::WriterService;
use crate::tables::constants::NULL_WORD;
use crate::tables::types::{StoreOutcome, StorePoint};
use instrumentation::Instruments;
use ryo_table::table::service::{WordTranslator, columns as shape_columns};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, PackTables, PackedColumn, RowCount, Shape,
    TableColumns, TableError,
};
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::Arc;

impl<I> PackService<I> {
    /// Constructs a table packing service from its worker room and population services.
    #[must_use = "discarding the pack service drops its room and population handles"]
    pub(crate) const fn new(
        encoder: words_service::WordEncoder<I>,
        translator: WordTranslator<I>,
        rooms: Rc<RoomService<I>>,
        population: Rc<PopulationService<I>>,
    ) -> Self {
        Self {
            translator,
            encoder,
            rooms,
            population,
        }
    }
}

impl<P: ColumnPool, I> Store<P, I> {
    /// Creates a worker-local `Store` constructing all sub-concept services once from its collaborators.
    #[must_use = "discarding the store drops its pool share guard"]
    pub(crate) fn from_parts(pool: P, instruments: I, room: Rc<WorkerRoom>, share: P::Share) -> Self
    where
        I: Instruments,
    {
        let context = Rc::new(WorkerContext::new(pool, instruments, room));
        let tables = TableService::new(Rc::clone(&context));
        let distinct = DistinctService::new(
            Rc::clone(&context),
            ryo_table::row_key::service::RowGrouping::new(context.instruments.clone()),
        );
        let writers = WriterService::new(Rc::clone(&context));
        let packs = PackService::new(
            words_service::WordEncoder::new(context.instruments.clone()),
            WordTranslator::new(context.instruments.clone()),
            Rc::clone(&context.rooms),
            Rc::clone(&context.population),
        );
        Self {
            shapes: ShapeService::new(context.instruments.clone()),
            answers: AnswerService::new(Rc::clone(&context.rooms)),
            receiver: ReceiveService::new(context.rooms.share_room(), context.instruments.clone()),
            context,
            distinct,
            writers,
            tables,
            packs,
            _share: share,
            _not_send: PhantomData,
        }
    }

    /// Prepare worker-local handles retaining the supplied schema.
    pub(crate) const fn shapes(&self) -> &ShapeService<I> {
        &self.shapes
    }

    /// Open the worker’s answer writer with space for located rows.
    pub(crate) const fn answers(&self) -> &AnswerService<I> {
        &self.answers
    }

    /// Apply file and word maps while receiving a packed block.
    pub(crate) const fn receiver(&self) -> &ReceiveService<I> {
        &self.receiver
    }

    /// Borrows the measuring adapter.
    pub(crate) fn instruments(&self) -> &I {
        &self.context.instruments
    }

    /// Borrows the worker room service.
    pub(crate) fn room_service(&self) -> &RoomService<I> {
        &self.context.rooms
    }

    /// Borrows the row deduplication and distinct-key service.
    pub(crate) const fn distinct_service(&self) -> &DistinctService<P, I> {
        &self.distinct
    }

    /// Borrows the writer, filler, and fill-validation service.
    pub(crate) const fn writer_service(&self) -> &WriterService<P, I> {
        &self.writers
    }

    /// Borrows the population assembly and materialization service.
    pub(crate) fn population_service(&self) -> &PopulationService<I> {
        &self.context.population
    }

    /// Borrows the table constructor service.
    pub(crate) const fn table_service(&self) -> &TableService<P, I> {
        &self.tables
    }

    /// Borrows the table packing service.
    pub(crate) const fn pack_service(&self) -> &PackService<I> {
        &self.packs
    }
}

impl<I: Instruments> PackService<I> {
    /// Packs one descriptor per column of `storage`, checking actual consumed descriptor count and lengths.
    pub(crate) fn pack_columns(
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
            return Ok(self.rooms.empty_packed(shape));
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
                    self.store_words(words_service::pack_owned(values))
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

        let canonical_shape = self.rooms.intern_shape(shape);
        let home = HomeFile(u32::try_from(u64::from(origin)).unwrap_or(0));
        Ok(PackedTable::from_parts_with_id(
            self.rooms.next_packed_id(),
            canonical_shape,
            rows,
            home,
            Arc::from(packed_columns),
        ))
    }

    /// Wraps newly encoded `words` in an `Arc<StoredWords>` carrying a fresh `WordsId`.
    fn store_words(&self, words: Words) -> Arc<StoredWords> {
        Arc::new(StoredWords::new(self.rooms.next_words_id(), words))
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
                let full = self.population.materialize(pop);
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
                let kind = shape_columns(&filled.shape)
                    .get(col_idx)
                    .map_or(CellKind::Number, |decl| decl.kind);
                match kind {
                    CellKind::Node => {
                        let translated: Vec<CellWord> = col
                            .iter()
                            .take(row_len)
                            .copied()
                            .map(translate_node)
                            .collect();
                        self.store_words(words_service::pack_owned(translated))
                    }
                    CellKind::Symbol => match filled.word_map.get() {
                        Some(map) => {
                            let translated = self
                                .translator
                                .translate(map, col.get(..row_len).unwrap_or(col));
                            self.store_words(words_service::pack_owned(translated))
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

impl<P: ColumnPool, I: Instruments> PackTables for Store<P, I> {
    type Table = WorkerTable<P, I>;
    type Packed = PackedTable;

    fn columns<'t>(
        &self,
        table: &'t WorkerTable<P, I>,
    ) -> impl TableColumns + Copy + 't + use<'t, P, I>
    where
        Self: 't,
    {
        WorkerReader::of_table(table)
    }

    fn pack(
        &mut self,
        table: &WorkerTable<P, I>,
        origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<PackedTable, TableError> {
        let start = self.instruments().enter(StorePoint::TablesPack.into());
        let rows = table.row_count();
        let Some(inner) = table.inner() else {
            self.instruments()
                .outcome(StorePoint::TablesPack.into(), StoreOutcome::Refused.into());
            self.room_service()
                .leave_rows(start, RowCount::from(0), RowCount::from(0));
            return Err(TableError::WrongColumnCount {
                filled: Count::from(0),
                shape: Count::from(0),
            });
        };
        let shape = inner.shape();
        let width = Count::from(shape_columns(shape).len());
        let result =
            self.pack_service()
                .pack_columns(&inner.storage, shape, width, rows, origin, columns);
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
        self.instruments()
            .outcome(StorePoint::TablesPack.into(), outcome.into());
        self.room_service().leave_rows(start, rows, rows_out);
        result
    }
}
