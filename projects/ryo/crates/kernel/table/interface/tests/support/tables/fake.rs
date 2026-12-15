//! A worker-local fixture for executing the table port without a store dependency.

use super::super::stored_read::fake::{CountingAnswers, CountingPacked, slot};
use super::super::table_read::fake::{Contents, CountingPieces, CountingReader, LocalTable};
use super::super::table_write::fake::{CountingAnswerWriter, CountingWriter};
use super::recorder::Crossings;
use crate::subject::{
    pack_tables::interface::PackTablesServicePort, stored_read::interface::StoredReadServicePort,
    table::errors::TableError, table::schema::Shape, table::types::CellKind,
    table::types::CellWord, table::types::ColumnNumber, table::types::FileRenumbering,
    table::types::KeyReach, table::types::PackedColumn, table::types::PopulationEquality,
    table::types::RowCount, table::types::WordMap, table::types::WordRenumbering,
    table_columns::interface::TableColumnsServicePort,
    worker_tables::interface::WorkerTablesServicePort,
};
use std::rc::Rc;
use std::sync::Arc;

/// A sorted key traversal remains valid while a recursive consumer mutates the store.
#[derive(Clone)]
pub(crate) struct Keys {
    /// Independent immutable backing survives removal of the table.
    words: Rc<[CellWord]>,
    /// Next ordinal, independent on clone.
    next: usize,
}
impl Iterator for Keys {
    type Item = CellWord;
    fn next(&mut self) -> Option<Self::Item> {
        let word = self.words.get(self.next).copied()?;
        self.next += 1;
        Some(word)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.words.len() - self.next;
        (remaining, Some(remaining))
    }
}
impl ExactSizeIterator for Keys {}

/// Worker-local pool and crossing counters.
#[derive(Default)]
pub(crate) struct CountingStore {
    /// Observations for this worker.
    counters: Arc<Crossings>,
    /// Reusable owned columns.
    spare: Vec<Vec<CellWord>>,
    /// Reusable fill payloads retained by shape.
    fill_spares: Vec<(Shape, Vec<Vec<CellWord>>)>,
}

impl CountingStore {
    /// Read the six worker counters at a stable operation boundary.
    pub(crate) fn snapshot(&self) -> [usize; 6] {
        self.counters.snapshot()
    }
}

/// Overflow is checked at the logical row count before indexing.
pub(crate) fn sum_rows(left: usize, right: usize) -> Result<usize, TableError> {
    left.checked_add(right).ok_or(TableError::TooManyRows)
}

impl PackTablesServicePort for CountingStore {
    type Table = Rc<LocalTable>;
    type Packed = CountingPacked;
    fn packed<'a>(&self, packed: &'a Self::Packed) -> impl StoredReadServicePort + 'a + use<'a>
    where
        Self: 'a,
    {
        packed.clone()
    }
    fn columns<'t>(
        &self,
        table: &'t Self::Table,
    ) -> impl TableColumnsServicePort + Copy + 't + use<'t>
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
        CountingPacked::capture(
            usize::from(reader.rows()),
            |row, column| reader.word(row, column),
            &table.shape,
            origin,
            columns,
        )
    }
}

impl WorkerTablesServicePort for CountingStore {
    type Reader<'t> = CountingReader<'t>;
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t>
    where
        Self: 't,
    {
        CountingReader::local(table, false)
    }
    type Prepared = Shape;
    type Writer = CountingWriter;
    type Filler = CountingWriter;
    type Validated = Rc<LocalTable>;
    type Answers = CountingAnswers;
    type AnswerWriter = CountingAnswerWriter;
    type DistinctKeys = Keys;
    type Pieces<'t> = CountingPieces<'t>;
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared {
        shape.clone()
    }
    fn raw<'t>(
        &self,
        slot: &'t Self::Validated,
    ) -> impl TableColumnsServicePort + Copy + 't + use<'t>
    where
        Self: 't,
    {
        CountingReader::local(slot, true)
    }
    fn bound(&self, slot: &Self::Validated) -> Self::Table {
        Rc::clone(slot)
    }
    fn words_bound(&self, slot: &Self::Validated) -> ryo_table::table::types::WordBinding {
        use ryo_table::table::types::WordBinding;
        if slot.words.get().is_some() {
            WordBinding::Bound
        } else {
            WordBinding::Unbound
        }
    }
    fn bind_words(&mut self, slot: &Self::Validated, map: WordMap) {
        if slot.rows != 0
            && slot
                .shape
                .as_ref()
                .iter()
                .any(|column| column.kind == CellKind::Symbol)
        {
            let _map = slot.words.get_or_init(|| map);
        }
    }
    fn write(&mut self, shape: &Shape, room: RowCount) -> CountingWriter {
        CountingWriter::new(
            shape,
            usize::from(room),
            shape.as_ref().len(),
            &mut self.spare,
            &self.counters,
        )
    }
    fn write_prefix(
        &mut self,
        shape: &Shape,
        width: ryo_table::table::types::Count,
        rows: RowCount,
    ) -> CountingWriter {
        CountingWriter::new(
            shape,
            usize::from(rows),
            usize::from(width),
            &mut self.spare,
            &self.counters,
        )
    }
    fn write_retained(&mut self, shape: &Shape, room: RowCount) -> CountingWriter {
        CountingWriter::new(
            shape,
            usize::from(room),
            shape.as_ref().len(),
            &mut Vec::new(),
            &self.counters,
        )
    }
    fn write_filled(&mut self, shape: &Shape) -> CountingWriter {
        let mut writer = CountingWriter::new(shape, 0, 0, &mut Vec::new(), &self.counters);
        if let Some(index) = self
            .fill_spares
            .iter()
            .position(|(store, _)| store == shape)
        {
            writer.adopt_spares(self.fill_spares.swap_remove(index).1);
        }
        writer
    }

    fn distinct(&mut self, table: Self::Table) -> Self::Table {
        let mut order: Vec<_> = (0..table.rows).collect();
        let reader = self.read(&table);
        order.sort_unstable_by(|&first, &second| {
            reader.compare_rows(first, second).then(first.cmp(&second))
        });
        order.dedup_by(|first, second| reader.compare_rows(*first, *second).is_eq());
        if order.len() == table.rows {
            return table;
        }
        order.sort_unstable();
        let columns = (0..table.shape.as_ref().len())
            .map(|column| order.iter().map(|&row| reader.word(row, column)).collect())
            .collect();
        LocalTable::new(
            table.shape.clone(),
            order.len(),
            Contents::Written(columns),
            Arc::clone(&self.counters),
        )
    }
    fn each_key(&self, table: &Self::Table, column: ColumnNumber) -> Keys {
        let column = slot(u32::from(column));
        let reader = self.read(table);
        let words = table.columns[column].keys.get_or_init(|| {
            let mut words: Vec<_> = (0..table.rows)
                .map(|row| reader.word(row, column))
                .collect();
            words.sort_unstable();
            words.dedup();
            Rc::from(words)
        });
        Keys {
            words: Rc::clone(words),
            next: 0,
        }
    }
    fn release(&mut self, table: Self::Table) {
        if let Ok(local) = Rc::try_unwrap(table) {
            match local.data {
                Contents::Written(mut cols) => {
                    for col in &mut cols {
                        col.clear();
                    }
                    self.spare.append(&mut cols);
                }
                Contents::Filled(mut cols) => {
                    for col in &mut cols {
                        col.clear();
                    }
                    self.fill_spares.push((local.shape, cols));
                }
                Contents::Population(_) => {}
            }
        }
    }
    fn renumber(
        &mut self,
        packed: Self::Packed,
        files: FileRenumbering<'_>,
        words: WordRenumbering<'_>,
    ) -> Self::Packed {
        packed.remap(files, words)
    }
    fn population(
        &mut self,
        shape: &Shape,
        pieces: &[&Self::Packed],
    ) -> Result<Self::Table, TableError> {
        let mut rows = 0;
        if let Some(first) = pieces.first() {
            for piece in pieces {
                if piece.0.shape != first.0.shape {
                    return Err(TableError::ProviderShapesDiffer {
                        existing: first.0.shape.clone(),
                        incoming: piece.0.shape.clone(),
                    });
                }
                rows = sum_rows(rows, usize::from(piece.rows()))?;
            }
            if shape != &first.0.shape {
                return Err(TableError::ShapesDiffer);
            }
        }
        Ok(LocalTable::new(
            shape.clone(),
            rows,
            Contents::Population(pieces.iter().map(|piece| (*piece).clone()).collect()),
            Arc::clone(&self.counters),
        ))
    }
    fn same_rows(&self, left: &Self::Table, right: &Self::Table) -> PopulationEquality {
        if left.shape == right.shape
            && (match (&left.data, &right.data) {
                (Contents::Population(left_value), Contents::Population(right_value)) => {
                    left_value == right_value
                }
                (Contents::Population(_), _) | (_, Contents::Population(_)) => false,
                _ => {
                    left.rows == right.rows
                        && (0..left.rows).all(|row| {
                            (0..left.shape.as_ref().len()).all(|column| {
                                self.read(left).word(row, column)
                                    == self.read(right).word(row, column)
                            })
                        })
                }
            })
        {
            PopulationEquality::Same
        } else {
            PopulationEquality::Different
        }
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
        CountingPieces::new(table, self.reach(table, column), key)
    }
    fn reach(&self, table: &Self::Table, column: ColumnNumber) -> KeyReach {
        if matches!(table.data, Contents::Population(_))
            && table.shape.as_ref()[slot(u32::from(column))].kind == CellKind::Node
        {
            KeyReach::FilePieces
        } else {
            KeyReach::EveryPiece
        }
    }
    fn write_answers(&mut self, shape: &Shape, room: RowCount) -> CountingAnswerWriter {
        CountingAnswerWriter::new(shape, usize::from(room))
    }
}
