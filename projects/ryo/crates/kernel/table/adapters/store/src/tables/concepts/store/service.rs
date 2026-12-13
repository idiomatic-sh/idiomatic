//! `PackTables` implementation and `PackService` for `Store`.

use super::interface::PackColumns;
use crate::tables::concepts::worker_table::interface::TableHandles;
use crate::tables::service::StoreService;

use crate::tables::concepts::packed_table::types::{HomeFile, PackedTable};
use crate::tables::concepts::packed_words::service as words_service;
use crate::tables::concepts::packed_words::types::{StoredWords, Words};
use crate::tables::concepts::population::interface::Populations;
use crate::tables::concepts::worker_column::interface::NodeWord;
use crate::tables::concepts::worker_reader::interface::{TableLookup as _, TableView as _};
use crate::tables::concepts::worker_reader::types::WorkerReader;
use crate::tables::concepts::worker_room::interface::RowMeasurement as _;
use crate::tables::concepts::worker_room::interface::WorkerRooms;

use crate::tables::concepts::worker_table::types::{TableStorage, WorkerTable};
use crate::tables::constants::NULL_WORD;
use crate::tables::types::{StoreOutcome, StorePoint};
use instrumentation::Instruments;
use ryo_table::table::service::{WordTranslator, columns as shape_columns};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, PackTables, PackedColumn, RowCount, Shape,
    TableColumns, TableError,
};

use std::rc::Rc;
use std::sync::Arc;

/// Encode worker tables into immutable blocks.
#[derive(Debug)]
pub struct PackService<I, R, M> {
    /// Translate file-local symbols.
    translator: WordTranslator<I>,
    /// Encode borrowed columns.
    encoder: words_service::WordEncoder<I>,
    /// Mint identifiers and intern shapes.
    rooms: Rc<R>,
    /// Materialize packed populations.
    population: Rc<M>,
    /// Recorder for packing attempts and row counts.
    instruments: I,
}
impl<I: Instruments, R, M> PackService<I, R, M> {
    /// Bind the shared room and population operations.
    #[must_use = "the worker needs this service to perform table operations"]
    pub fn new(
        rooms: Rc<R>,
        population: Rc<M>,
        translator: WordTranslator<I>,
        encoder: words_service::WordEncoder<I>,
        instruments: I,
    ) -> Self {
        Self {
            translator,
            encoder,
            rooms,
            population,
            instruments,
        }
    }
    /// Wraps newly encoded `words` in an `Arc<StoredWords>` carrying a fresh `WordsId`.
    fn store_words(&self, words: Words) -> Arc<StoredWords>
    where
        R: WorkerRooms<I>,
        M: Populations,
    {
        Arc::new(StoredWords::new(self.rooms.next_words_id(), words))
    }

    /// Adopts an existing `Arc<StoredWords>` backing when `storage` already holds compatible immutable storage,
    /// or encodes a flat column on first transfer.
    fn pack_original_column(
        &self,
        storage: &TableStorage,
        column: ColumnNumber,
        rows: RowCount,
    ) -> Arc<StoredWords>
    where
        R: WorkerRooms<I>,
        M: Populations,
    {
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
                            .map(NodeWord::local_node)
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

    /// Packs one descriptor per column of `storage`, checking actual consumed descriptor count and lengths.
    fn pack_columns(
        &self,
        storage: &TableStorage,
        shape: &Shape,
        width: Count,
        rows: RowCount,
        origin: CellWord,
        descriptors: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<PackedTable, TableError>
    where
        R: WorkerRooms<I>,
        M: Populations,
    {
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
}

impl<C: TableHandles, I: Instruments, D, W, B: PackColumns<C>, S, A, R> PackTables
    for StoreService<C, I, D, W, B, S, A, R>
{
    type Table = WorkerTable<C>;
    type Packed = PackedTable;

    fn columns<'t>(
        &self,
        table: &'t WorkerTable<C>,
    ) -> impl TableColumns + Copy + 't + use<'t, C, I, D, W, B, S, A, R>
    where
        Self: 't,
    {
        WorkerReader::of_table(table)
    }

    fn pack(
        &mut self,
        table: &WorkerTable<C>,
        origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<PackedTable, TableError> {
        self.parts.packs.pack(table, origin, columns)
    }
}

impl<C: TableHandles, I: Instruments, R: WorkerRooms<I>, M: Populations> PackColumns<C>
    for PackService<I, R, M>
{
    fn pack(
        &self,
        table: &WorkerTable<C>,
        origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<PackedTable, TableError> {
        let start = self.instruments.enter(StorePoint::TablesPack.into());
        let rows = table.row_count();
        let Some(inner) = table.inner() else {
            self.instruments
                .outcome(StorePoint::TablesPack.into(), StoreOutcome::Refused.into());
            self.instruments
                .leave_rows(start, RowCount::from(0), RowCount::from(0));
            return Err(TableError::WrongColumnCount {
                filled: Count::from(0),
                shape: Count::from(0),
            });
        };
        let shape = inner.shape();
        let width = Count::from(shape_columns(shape).len());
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
        self.instruments.leave_rows(start, rows, rows_out);
        result
    }
}
