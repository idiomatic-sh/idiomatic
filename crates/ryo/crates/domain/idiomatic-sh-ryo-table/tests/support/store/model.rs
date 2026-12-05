//! A worker-local fixture for executing the table port without a store dependency.
use ryo_table::table::schema as table_schema;

mod packed;
mod reader;
mod writer;

use super::super::crossings::Crossings;
use packed::{CountingAnswers, CountingPacked};
use reader::{CountingPieces, CountingReader};
use ryo_table::{
    CarryNumbers, CellKind, CellWord, ColumnIndex, ColumnNumber, Count, FileRenumbering, KeyReach,
    PopulationEquality, RowCount, Shape, StoreFactory, StoredRead as _, TableError, Tables,
    WordMap, WordRenumbering, WorkerShare,
};
use std::cell::{Cell, OnceCell};
use std::rc::Rc;
use std::sync::Arc;
use writer::{CountingAnswerWriter, CountingWriter};

/// Convert a fixture column or row to the table's 32-bit ordinal.
fn ordinal(count: usize) -> u32 {
    u32::try_from(count).expect("fixture fits indexed rows")
}
/// Convert a public ordinal to a fixture offset.
fn slot(count: u32) -> usize {
    usize::try_from(count).expect("ordinal fits address space")
}
/// Raw null word in a carried table.
const NULL: u64 = u64::MAX;

/// Schema and row data shared by local handles.
#[derive(Debug)]
pub(crate) struct LocalTable {
    /// Original prepared shape.
    shape: Shape,
    /// Logical row count (including zero-width rows).
    rows: usize,
    /// Owned, filled or shared population storage.
    data: Contents,
    /// One cache per logical column.
    columns: Vec<ColumnCache>,
    /// First installed dictionary.
    words: OnceCell<WordMap>,
    /// Worker observations available through a standalone reader.
    counters: Arc<Crossings>,
}

/// Access paths cached independently for each ordinal.
#[derive(Debug, Default)]
struct ColumnCache {
    /// Scalar and cursor asks for translation.
    asked: Cell<usize>,
    /// Translated payload, installed only on reaching the threshold.
    translated: OnceCell<Vec<CellWord>>,
    /// Posting list built on the first keyed read.
    index: OnceCell<ColumnIndex>,
    /// Owned sorted key backing shared across repeated batch probes.
    keys: OnceCell<Rc<[CellWord]>>,
}

/// Distinguishes the underlying cell namespaces.
#[derive(Debug)]
enum Contents {
    /// Ordinary logical cells.
    Written(Vec<Vec<CellWord>>),
    /// Language-owned cell words.
    Filled(Vec<Vec<CellWord>>),
    /// Retained pieces in original order.
    Population(Vec<CountingPacked>),
}

impl LocalTable {
    /// Finish one handle, retaining all caller-owned buffers.
    fn new(shape: Shape, rows: usize, data: Contents, counters: Arc<Crossings>) -> Rc<Self> {
        let columns = table_schema::columns(&shape)
            .iter()
            .map(|_| ColumnCache::default())
            .collect();
        Rc::new(Self {
            shape,
            rows,
            data,
            columns,
            words: OnceCell::new(),
            counters,
        })
    }
    /// Whether the raw language payload was adopted.
    pub(crate) fn translated(&self, column: usize) -> bool {
        self.columns[column].translated.get().is_some()
    }
    /// Pointer and retained capacity of one owned payload.
    pub(crate) fn payload(&self, column: usize) -> (*const CellWord, usize) {
        match &self.data {
            Contents::Written(cols) | Contents::Filled(cols) => {
                (cols[column].as_ptr(), cols[column].capacity())
            }
            Contents::Population(_) => panic!("population borrows its pieces"),
        }
    }
}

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

/// Opens an independent fixture on the caller's worker.
pub(crate) struct Factory;
impl StoreFactory for Factory {
    type Store = CountingStore;
    fn worker(&self, _share: WorkerShare) -> CountingStore {
        CountingStore::default()
    }
}

/// Overflow is checked at the logical row count before indexing.
pub(crate) fn sum_rows(left: usize, right: usize) -> Result<usize, TableError> {
    left.checked_add(right).ok_or(TableError::TooManyRows)
}
/// Logical retention charge, including zero-width tables.
pub(crate) fn charge(rows: usize, width: usize) -> usize {
    rows.saturating_mul(width.max(1))
}

impl Tables for CountingStore {
    type Table = Rc<LocalTable>;
    type Reader<'t> = CountingReader<'t>;
    type Prepared = Shape;
    type Writer = CountingWriter;
    type Filler = CountingWriter;
    type Validated = Rc<LocalTable>;
    type Packed = CountingPacked;
    type Answers = CountingAnswers;
    type AnswerWriter = CountingAnswerWriter;
    type DistinctKeys = Keys;
    type Pieces<'t> = CountingPieces<'t>;
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared {
        shape.clone()
    }
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t>
    where
        Self: 't,
    {
        CountingReader::local(table, false)
    }
    fn raw<'t>(&self, slot: &'t Self::Validated) -> Self::Reader<'t>
    where
        Self: 't,
    {
        CountingReader::local(slot, true)
    }
    fn bound(&self, slot: &Self::Validated) -> Self::Table {
        Rc::clone(slot)
    }
    fn bind_words(&mut self, slot: &Self::Validated, make: impl FnOnce() -> WordMap) {
        if slot.rows != 0
            && table_schema::columns(&slot.shape)
                .iter()
                .any(|column| column.kind == CellKind::Symbol)
        {
            let _map = slot.words.get_or_init(make);
        }
    }
    fn write(&mut self, shape: &Shape, room: RowCount) -> CountingWriter {
        self.write_prefix(shape, room, table_schema::columns(shape).len().into())
    }
    fn write_prefix(&mut self, shape: &Shape, room: RowCount, prefix: Count) -> CountingWriter {
        CountingWriter::new(
            shape,
            usize::from(room),
            usize::from(prefix),
            &mut self.spare,
            &self.counters,
        )
    }
    fn write_retained(&mut self, shape: &Shape, room: RowCount) -> CountingWriter {
        CountingWriter::new(
            shape,
            usize::from(room),
            table_schema::columns(shape).len(),
            &mut Vec::new(),
            &self.counters,
        )
    }
    fn write_filled(&mut self, shape: &Shape, _n: RowCount) -> CountingWriter {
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
    fn filled(&mut self, fill: CountingWriter) -> Result<Self::Validated, TableError> {
        fill.validate()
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
        let columns = (0..table_schema::columns(&table.shape).len())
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
    fn pack<N>(
        &mut self,
        table: &Self::Table,
        home: CellWord,
        read: &[ColumnNumber],
        numbers: &mut N,
    ) -> Result<Self::Packed, TableError>
    where
        N: CarryNumbers,
    {
        CountingPacked::capture(self.read(table), &table.shape, home, read, numbers)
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
                            (0..table_schema::columns(&left.shape).len()).all(|column| {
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
    fn cells(&self, table: &Self::Table) -> Count {
        charge(table.rows, table_schema::columns(&table.shape).len()).into()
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
            && table_schema::columns(&table.shape)[slot(u32::from(column))].kind == CellKind::Node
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
