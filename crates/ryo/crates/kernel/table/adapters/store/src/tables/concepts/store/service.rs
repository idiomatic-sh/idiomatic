//! `PackTables` implementation and `PackService` for `Store`.

use super::types::{PackService, Store};
use crate::column_pool::interface::ColumnPool;
use crate::tables::concepts::packed_table::types::{HomeFile, PackedTable};
use crate::tables::concepts::packed_words::service as words_service;
use crate::tables::concepts::packed_words::types::Words;
use crate::tables::concepts::worker_column::service::translate_node;
use crate::tables::concepts::worker_reader::service::read_table;
use crate::tables::concepts::worker_table::service::{table_rows, table_shape};
use crate::tables::concepts::worker_table::types::{TableStorage, WorkerTable};
use crate::tables::constants::{NULL_WORD, OK, REFUSED};
use crate::tables::types::StorePoint;
use instrumentation::Instruments;
use ryo_table::table::service::{columns as shape_columns, run_word};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, PackTables, PackedColumn, RowCount, Shape,
    TableColumns, TableError,
};
use std::sync::Arc;

impl<I> PackService<I> {
    /// Packs one descriptor per column of `table`, checking actual consumed descriptor count and lengths.
    pub(crate) fn pack_columns<P>(
        &self,
        table: &WorkerTable<P, I>,
        shape: &Shape,
        width: Count,
        rows: RowCount,
        origin: CellWord,
        descriptors: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<PackedTable, TableError>
    where
        P: ColumnPool,
        I: Instruments,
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

        let mut packed_columns: Vec<Arc<Words>> = Vec::with_capacity(expected_width);
        for col_idx in 0..expected_width {
            let Some(descriptor) = iter.next() else {
                return Err(TableError::WrongColumnCount {
                    filled: Count::from(col_idx),
                    shape: width,
                });
            };
            let col_num = ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX));
            let column_words = match descriptor {
                PackedColumn::Constant(word) => Arc::new(Words::Constant(word)),
                PackedColumn::Translated(values) => {
                    if values.len() != row_len {
                        return Err(TableError::UnequalColumnLengths);
                    }
                    Arc::new(words_service::pack_owned(values))
                }
                PackedColumn::Original => self.pack_original_column(table, col_num, rows),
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
        Ok(PackedTable::from_parts(
            canonical_shape,
            rows,
            home,
            Arc::from(packed_columns),
        ))
    }

    /// Adopts an existing `Arc<Words>` backing when `table` already holds compatible immutable storage,
    /// or encodes a flat column on first transfer.
    fn pack_original_column<P>(
        &self,
        table: &WorkerTable<P, I>,
        column: ColumnNumber,
        rows: RowCount,
    ) -> Arc<Words>
    where
        P: ColumnPool,
        I: Instruments,
    {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let row_len = usize::from(rows);
        let Some(inner) = table.inner() else {
            return Arc::new(Words::Constant(NULL_WORD));
        };
        match &inner.storage {
            TableStorage::Population(pop) if pop.pieces.len() == 1 => pop
                .pieces
                .first()
                .and_then(|piece| piece.columns.get(col_idx))
                .map_or_else(|| Arc::new(Words::Constant(NULL_WORD)), Arc::clone),
            TableStorage::Population(pop) => {
                let full = self.population.materialize(pop);
                full.columns.get(col_idx).map_or_else(
                    || Arc::new(Words::Constant(NULL_WORD)),
                    |col| Arc::new(words_service::pack_slice(col.get(..row_len).unwrap_or(col))),
                )
            }
            TableStorage::Owned(owned) => owned.columns.get(col_idx).map_or_else(
                || Arc::new(Words::Constant(NULL_WORD)),
                |col| Arc::new(words_service::pack_slice(col.get(..row_len).unwrap_or(col))),
            ),
            TableStorage::Filled(filled) => {
                let Some(col) = filled.columns.get(col_idx) else {
                    return Arc::new(Words::Constant(NULL_WORD));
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
                        Arc::new(words_service::pack_owned(translated))
                    }
                    CellKind::Symbol => match filled.word_map.get() {
                        Some(map) => {
                            let translated: Vec<CellWord> = col
                                .iter()
                                .take(row_len)
                                .copied()
                                .map(|word| run_word(map, word))
                                .collect();
                            Arc::new(words_service::pack_owned(translated))
                        }
                        None => {
                            Arc::new(words_service::pack_slice(col.get(..row_len).unwrap_or(col)))
                        }
                    },
                    CellKind::File | CellKind::Span | CellKind::Number | CellKind::Flag => {
                        Arc::new(words_service::pack_slice(col.get(..row_len).unwrap_or(col)))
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
        read_table(table)
    }

    fn pack(
        &mut self,
        table: &WorkerTable<P, I>,
        origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<PackedTable, TableError> {
        let start = self.instruments().enter(StorePoint::TablesPack.into());
        let rows = table_rows(table);
        let Some(shape) = table_shape(table) else {
            self.instruments()
                .outcome(StorePoint::TablesPack.into(), REFUSED);
            self.room_service()
                .leave_rows(start, RowCount::from(0), RowCount::from(0));
            return Err(TableError::WrongColumnCount {
                filled: Count::from(0),
                shape: Count::from(0),
            });
        };
        let width = Count::from(shape_columns(shape).len());
        let result = self
            .pack_service()
            .pack_columns(table, shape, width, rows, origin, columns);
        let outcome = if result.is_ok() { OK } else { REFUSED };
        let rows_out = if result.is_ok() {
            rows
        } else {
            RowCount::from(0)
        };
        self.instruments()
            .outcome(StorePoint::TablesPack.into(), outcome);
        self.room_service().leave_rows(start, rows, rows_out);
        result
    }
}
