//! `PackTables` and `Tables` implementations for the worker-local pooled test [`Store`].
use super::{
    Contents, ContentsKind, CrossingCounter, DistinctKeys, FakeAnswers, FakePacked, FakePieces,
    LocalTable, NULL, PackedBlock, Store, TestReader, TestTable, TestWriter,
};
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::stored_read::interface::StoredReadServicePort as StoredRead;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, Count, FileRenumbering, KeyReach, PackedColumn, PopulationEquality,
    RowCount, WordBinding, WordMap, WordRenumbering,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

/// Adds two row counts, returning [`TableError::TooManyRows`] on overflow.
fn sum_rows(left: usize, right: usize) -> Result<usize, TableError> {
    left.checked_add(right).ok_or(TableError::TooManyRows)
}

impl<C> PackTables for Store<C>
where
    C: CrossingCounter,
{
    type Table = TestTable<C>;
    type Packed = FakePacked;
    fn packed<'a>(&self, packed: &'a Self::Packed) -> impl StoredRead + 'a + use<'a, C>
    where
        Self: 'a,
    {
        packed.clone()
    }

    fn columns<'t>(&self, table: &'t Self::Table) -> impl TableColumns + Copy + 't + use<'t, C>
    where
        Self: 't,
    {
        self.read(table)
    }

    fn pack(
        &mut self,
        table: &Self::Table,
        origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<Self::Packed, TableError> {
        let reader = self.read(table);
        FakePacked::capture(
            usize::from(reader.rows()),
            |row, col| reader.word(row, col),
            table.shape(),
            origin,
            columns,
        )
    }
}

impl<C: CrossingCounter> FillWriterServicePort for TestWriter<C> {
    type Validated = TestTable<C>;
    fn filled(self) -> Result<Self::Validated, TableError> {
        self.validate()
    }
}

impl<C> Tables for Store<C>
where
    C: CrossingCounter,
{
    type Reader<'t>
        = TestReader<'t, C>
    where
        Self: 't;
    type Prepared = Shape;
    type Writer = TestWriter<C>;
    type Filler = TestWriter<C>;
    type Validated = TestTable<C>;
    type Answers = FakeAnswers;
    type AnswerWriter = TestWriter<C>;
    type DistinctKeys = DistinctKeys;
    type Pieces<'t>
        = FakePieces<'t, C>
    where
        Self: 't;

    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t>
    where
        Self: 't,
    {
        TestReader::local(table.inner(), false)
    }

    fn prepare(&mut self, shape: &Shape) -> Self::Prepared {
        shape.clone()
    }

    fn write(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer {
        TestWriter::new(
            shape,
            usize::from(room),
            shape.as_ref().len(),
            Arc::clone(&self.pool),
            true,
            self.counter.clone(),
        )
    }

    fn write_prefix(
        &mut self,
        shape: &Self::Prepared,
        width: Count,
        rows: RowCount,
    ) -> Self::Writer {
        TestWriter::new(
            shape,
            usize::from(rows),
            usize::from(width),
            Arc::clone(&self.pool),
            true,
            self.counter.clone(),
        )
    }

    fn write_retained(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer {
        TestWriter::new(
            shape,
            usize::from(room),
            shape.as_ref().len(),
            Arc::clone(&self.pool),
            false,
            self.counter.clone(),
        )
    }

    fn write_filled(&mut self, shape: &Self::Prepared) -> Self::Filler {
        let mut writer = TestWriter::new(
            shape,
            0_usize,
            0_usize,
            Arc::clone(&self.pool),
            false,
            self.counter.clone(),
        );
        let spares = self.pool.lock().ok().and_then(|mut guard| {
            guard
                .fill_spares
                .iter()
                .position(|(cached, _)| cached == shape)
                .map(|idx| guard.fill_spares.swap_remove(idx).1)
        });
        if let Some(buffers) = spares {
            writer.adopt_spares(buffers);
        }
        writer
    }

    fn raw<'t>(&self, slot: &'t Self::Validated) -> impl TableColumns + Copy + 't + use<'t, C>
    where
        Self: 't,
    {
        TestReader::local(slot.inner(), true)
    }

    fn words_bound(&self, slot: &Self::Validated) -> WordBinding {
        if slot.inner().words.get().is_some() {
            WordBinding::Bound
        } else {
            WordBinding::Unbound
        }
    }
    fn bind_words(&mut self, slot: &Self::Validated, map: WordMap) {
        let inner = slot.inner();
        if inner.rows != 0_usize
            && inner
                .shape
                .as_ref()
                .iter()
                .any(|col| col.kind == CellKind::Symbol)
        {
            let _map = inner.words.get_or_init(|| map);
        }
    }

    fn bound(&self, slot: &Self::Validated) -> Self::Table {
        slot.clone()
    }

    fn distinct(&mut self, table: Self::Table) -> Self::Table {
        let row_count = table.inner().rows;
        let mut order: Vec<usize> = (0_usize..row_count).collect();
        let reader = self.read(&table);
        order.sort_unstable_by(|&first, &second| {
            reader.compare_rows(first, second).then(first.cmp(&second))
        });
        order.dedup_by(|first, second| reader.compare_rows(*first, *second).is_eq());
        if order.len() == row_count {
            return table;
        }
        order.sort_unstable();
        let width = table.shape().as_ref().len();
        let columns: Vec<Vec<CellWord>> = (0_usize..width)
            .map(|col| order.iter().map(|&row| reader.word(row, col)).collect())
            .collect();
        TestTable::new(LocalTable::new(
            table.shape().clone(),
            order.len(),
            Store::written_contents(columns),
            self.counter.clone(),
        ))
    }

    fn each_key(&self, table: &Self::Table, column: ColumnNumber) -> Self::DistinctKeys {
        let col_idx = super::slot_index(u32::from(column));
        let reader = self.read(table);
        let words = table.inner().columns.get(col_idx).map_or_else(
            || Rc::from(Vec::new()),
            |cache| {
                let cached = cache.keys.get_or_init(|| {
                    let mut vals: Vec<CellWord> = (0_usize..table.inner().rows)
                        .map(|row| reader.word(row, col_idx))
                        .collect();
                    vals.sort_unstable();
                    vals.dedup();
                    Rc::from(vals)
                });
                Rc::clone(cached)
            },
        );
        DistinctKeys {
            words,
            next: 0_usize,
        }
    }

    fn same_rows(&self, left: &Self::Table, right: &Self::Table) -> PopulationEquality {
        let (left_in, right_in) = (left.inner(), right.inner());
        let equal = left_in.shape == right_in.shape
            && match (&left_in.data.kind, &right_in.data.kind) {
                (ContentsKind::Population, ContentsKind::Population) => {
                    left_in.data.population == right_in.data.population
                }
                (ContentsKind::Population, _) | (_, ContentsKind::Population) => false,
                _ => {
                    let width = left_in.shape.as_ref().len();
                    left_in.rows == right_in.rows
                        && (0_usize..left_in.rows).all(|row| {
                            (0_usize..width).all(|col| {
                                self.read(left).word(row, col) == self.read(right).word(row, col)
                            })
                        })
                }
            };
        if equal {
            PopulationEquality::Same
        } else {
            PopulationEquality::Different
        }
    }

    fn release(&mut self, table: Self::Table) {
        if let Some(local) = table.into_unique()
            && let Ok(mut guard) = self.pool.lock()
        {
            match local.data.kind {
                ContentsKind::Written => {
                    let mut cols = local.data.columns;
                    for col in &mut cols {
                        col.clear();
                    }
                    guard.columns.append(&mut cols);
                }
                ContentsKind::Filled => {
                    let mut cols = local.data.columns;
                    for col in &mut cols {
                        col.clear();
                    }
                    guard.fill_spares.push((local.shape, cols));
                }
                ContentsKind::Population
                | ContentsKind::Pool
                | ContentsKind::PackedConstant(_)
                | ContentsKind::PackedSequence(_)
                | ContentsKind::PackedOffsets(..)
                | ContentsKind::PackedWords
                | ContentsKind::Answers => {}
            }
        }
    }

    fn renumber(
        &mut self,
        packed: Self::Packed,
        files: FileRenumbering<'_>,
        words: WordRenumbering<'_>,
    ) -> Self::Packed {
        let mut block = PackedBlock {
            shape: packed.0.shape.clone(),
            home: packed.0.home,
            rows: packed.0.rows,
            payload: packed.0.payload.clone(),
            indexes: Vec::new(),
        };
        for (col_decl, data) in block.shape.as_ref().iter().zip(block.payload.iter_mut()) {
            if block.rows == 0_usize
                || !matches!(
                    col_decl.kind,
                    CellKind::File | CellKind::Node | CellKind::Symbol
                )
            {
                continue;
            }
            *data = match &data.kind {
                ContentsKind::PackedConstant(word) => {
                    Contents::packed_constant(super::remap_word(col_decl.kind, *word, files, words))
                }
                ContentsKind::PackedSequence(_)
                | ContentsKind::PackedOffsets(..)
                | ContentsKind::PackedWords => Store::packed_owned(
                    (0_usize..block.rows)
                        .map(|row| super::remap_word(col_decl.kind, data.at(row), files, words))
                        .collect(),
                ),
                ContentsKind::Written
                | ContentsKind::Filled
                | ContentsKind::Population
                | ContentsKind::Pool
                | ContentsKind::Answers => continue,
            };
        }
        block.home = if block.rows == 0_usize {
            0_u64.into()
        } else {
            super::mapped_half(files.0, u64::from(block.home)).into()
        };
        block.indexes = block
            .shape
            .as_ref()
            .iter()
            .map(|_| OnceLock::new())
            .collect();
        FakePacked(Arc::new(block))
    }

    fn population(
        &mut self,
        shape: &Self::Prepared,
        pieces: &[&Self::Packed],
    ) -> Result<Self::Table, TableError> {
        let mut rows = 0_usize;
        if let Some(first) = pieces.first() {
            for piece in pieces {
                if piece.shape() != first.shape() {
                    return Err(TableError::ProviderShapesDiffer {
                        existing: first.shape().clone(),
                        incoming: piece.shape().clone(),
                    });
                }
                rows = sum_rows(rows, usize::from(piece.rows()))?;
            }
            if shape != first.shape() {
                return Err(TableError::ShapesDiffer);
            }
        }
        let retained: Vec<FakePacked> = pieces
            .iter()
            .filter(|piece| usize::from(piece.rows()) > 0_usize)
            .map(|piece| (*piece).clone())
            .collect();
        Ok(TestTable::new(LocalTable::new(
            shape.clone(),
            rows,
            Contents::population(retained),
            self.counter.clone(),
        )))
    }

    fn write_answers(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::AnswerWriter {
        TestWriter::for_answers(
            shape,
            usize::from(room),
            Arc::clone(&self.pool),
            self.counter.clone(),
        )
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
        let col_idx = super::slot_index(u32::from(column));
        let col_kind = table
            .shape()
            .as_ref()
            .get(col_idx)
            .map_or(CellKind::Number, |decl| decl.kind);
        let reach = self.reach(table, column);
        let home = (reach == KeyReach::FilePieces && u64::from(key) != NULL).then(|| {
            let bits = u64::from(key);
            if col_kind == CellKind::Node {
                bits >> u32::BITS
            } else {
                bits
            }
        });
        FakePieces::new(table.inner(), home)
    }

    fn reach(&self, table: &Self::Table, column: ColumnNumber) -> KeyReach {
        if table.inner().data.kind != ContentsKind::Population {
            return KeyReach::EveryPiece;
        }
        let pieces = &table.inner().data.population;
        let col_idx = super::slot_index(u32::from(column));
        let Some(decl) = table.shape().as_ref().get(col_idx) else {
            return KeyReach::EveryPiece;
        };
        match decl.kind {
            CellKind::Node => KeyReach::FilePieces,
            CellKind::File => {
                let all_local = pieces
                    .iter()
                    .all(|piece| piece.is_home_file_column(col_idx));
                if all_local {
                    KeyReach::FilePieces
                } else {
                    KeyReach::EveryPiece
                }
            }
            CellKind::Symbol | CellKind::Span | CellKind::Number | CellKind::Flag => {
                KeyReach::EveryPiece
            }
        }
    }
}
