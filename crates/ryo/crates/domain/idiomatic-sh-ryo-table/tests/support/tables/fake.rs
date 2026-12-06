//! A worker-local fixture for executing the table port without a store dependency.
use ryo_table::table::service as table;

mod packed {
    //! Sendable blocks and located answer rows for the local table fixture.
    use super::{CountingReader, NULL, ordinal, slot};
    use ryo_table::table::service as table;
    use ryo_table::{
        AnswerLocation, CarryNumbers, CellKind, CellWord, ColumnIndex, ColumnNumber, Count,
        FileRenumbering, RowCount, RowNumber, Shape, StoredRead, TableError, WordRenumbering,
    };
    use std::sync::{Arc, OnceLock};

    /// A cheaply cloned packed block.
    #[derive(Debug, Clone)]
    pub(crate) struct CountingPacked(pub Arc<Block>);
    /// Payload for one crossing.
    #[derive(Debug)]
    pub(crate) struct Block {
        /// Original schema.
        pub shape: Shape,
        /// Mapped source file.
        pub home: CellWord,
        /// Row count independent of shape width.
        pub rows: usize,
        /// Retained columns, with absent columns represented by None.
        pub payload: Vec<Option<Vec<CellWord>>>,
        /// Reusable postings.
        pub indexes: Vec<OnceLock<ColumnIndex>>,
    }
    impl PartialEq for CountingPacked {
        fn eq(&self, other: &Self) -> bool {
            Arc::ptr_eq(&self.0, &other.0)
                || (self.0.home == other.0.home
                    && self.0.shape == other.0.shape
                    && self.0.rows == other.0.rows
                    && self.0.payload == other.0.payload)
        }
    }
    impl CountingPacked {
        /// Map the source cells and home exactly once while capturing the block.
        pub(super) fn capture(
            reader: CountingReader<'_>,
            shape: &Shape,
            home: CellWord,
            retained: &[ColumnNumber],
            numbers: &mut impl CarryNumbers,
        ) -> Result<Self, TableError> {
            let origin = numbers.file(home)?;
            let rows = usize::from(reader.rows());
            let mut payload = Vec::with_capacity(table::columns(shape).len());
            for (column, descriptor) in table::columns(shape).iter().enumerate() {
                if !retained.contains(&ordinal(column).into()) {
                    payload.push(None);
                    continue;
                }
                let mut cells = Vec::with_capacity(rows);
                for row in 0..rows {
                    let word = reader.word(row, column);
                    let bits = u64::from(word);
                    let mapped = match descriptor.kind {
                        _ if bits == NULL => word,
                        CellKind::File if word == home => origin,
                        CellKind::File => numbers.file(word)?,
                        CellKind::Symbol => numbers.word(word)?,
                        CellKind::Node => {
                            let at = u32::try_from(bits)
                                .map_err(|_overflow| TableError::UnboundNode { node: word })?;
                            ((u64::from(origin) << 32_i32) | u64::from(at)).into()
                        }
                        CellKind::Span | CellKind::Number | CellKind::Flag => word,
                    };
                    cells.push(mapped);
                }
                payload.push(Some(cells));
            }
            Ok(Self(Arc::new(Block {
                shape: shape.clone(),
                home: origin,
                rows,
                payload,
                indexes: table::columns(shape)
                    .iter()
                    .map(|_| OnceLock::new())
                    .collect(),
            })))
        }
        /// Change transfer ids into the receiving worker's ids.
        pub(super) fn remap(self, files: FileRenumbering<'_>, words: WordRenumbering<'_>) -> Self {
            let get = |map: &[ryo_table::Half], index: u64| {
                u64::from(u32::from(
                    map[usize::try_from(index).expect("fixture index")],
                ))
            };
            let mut block = Arc::try_unwrap(self.0).expect("exclusive packed block on receipt");
            for (col, data) in table::columns(&block.shape).iter().zip(&mut block.payload) {
                for word in data.iter_mut().flatten() {
                    let bits = u64::from(*word);
                    if bits == NULL {
                        continue;
                    }
                    *word = match col.kind {
                        CellKind::File => get(files.0, bits),
                        CellKind::Node => {
                            (get(files.0, bits >> 32_i32) << 32_i32) | (bits & u64::from(u32::MAX))
                        }
                        CellKind::Symbol => get(words.0, bits),
                        CellKind::Span | CellKind::Number | CellKind::Flag => bits,
                    }
                    .into();
                }
            }
            block.home = if block.rows == 0 {
                0
            } else {
                get(files.0, u64::from(block.home))
            }
            .into();
            Self(Arc::new(block))
        }
    }
    impl StoredRead for CountingPacked {
        fn width(&self) -> Count {
            table::columns(&self.0.shape).len().into()
        }
        fn kind(&self, column: ColumnNumber) -> CellKind {
            table::columns(&self.0.shape)[slot(u32::from(column))].kind
        }
        fn rows(&self) -> RowCount {
            self.0.rows.into()
        }
        fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
            self.0.payload[slot(u32::from(column))]
                .as_ref()
                .map_or_else(|| NULL.into(), |col| col[slot(u32::from(row))])
        }
    }
    /// Each kept row owns its box of payload words and location.
    pub(crate) struct CountingAnswers {
        /// Payload columns without coordinates.
        pub shape: Shape,
        /// The writer's boxes in admission order.
        pub data: Vec<(Box<[CellWord]>, AnswerLocation)>,
    }
    impl StoredRead for CountingAnswers {
        fn width(&self) -> Count {
            (table::columns(&self.shape).len() + 2).into()
        }
        fn kind(&self, column: ColumnNumber) -> CellKind {
            table::columns(&self.shape)
                .get(slot(u32::from(column)))
                .map_or(CellKind::Number, |left_value| left_value.kind)
        }
        fn rows(&self) -> RowCount {
            self.data.len().into()
        }
        fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
            let (words, at) = &self.data[slot(u32::from(row))];
            let column = slot(u32::from(column));
            words.get(column).copied().unwrap_or_else(|| {
                u64::from(u32::from(if column == words.len() {
                    at.line
                } else {
                    at.column
                }))
                .into()
            })
        }
    }
}
mod reader {
    //! Borrowed reads, cursor dispatch and ordered piece selection.
    use super::crossings::add;
    use super::packed::CountingPacked;
    use super::{Contents, Crossings, LocalTable, NULL, ordinal, slot};
    use ryo_table::row_lookup::service as row_lookup;
    use ryo_table::table::service as table;
    use ryo_table::{
        CellKind, CellWord, ColumnNumber, ColumnRead, Count, IndexSpare, KeyReach, MatchedRows,
        RowCount, RowHit, RowNumber, StoredRead, TableRead,
    };
    use std::cmp::Ordering;

    /// Underlying borrowed storage.
    #[derive(Clone, Copy)]
    enum Source<'a> {
        /// A worker table and whether its words are raw.
        Local(&'a LocalTable, bool),
        /// A population piece borrowed in place.
        Piece(&'a CountingPacked),
    }
    /// A copyable cursor factory that retains no cells.
    #[derive(Clone, Copy)]
    pub(crate) struct CountingReader<'a> {
        source: Source<'a>,
        counters: &'a Crossings,
    }
    impl<'a> CountingReader<'a> {
        /// Read the raw language namespace or translated table.
        pub(super) fn local(table: &'a LocalTable, raw: bool) -> Self {
            Self {
                source: Source::Local(table, raw),
                counters: &table.counters,
            }
        }
        /// Translate a language cell without allocating.
        fn translate(table: &LocalTable, column: usize, value: CellWord) -> CellWord {
            match table::columns(&table.shape)[column].kind {
                CellKind::Node if u64::from(value) != NULL => {
                    (u64::from(value) & u64::from(u32::MAX)).into()
                }
                CellKind::Symbol => table
                    .words
                    .get()
                    .map_or(value, |mapping| table::run_word(mapping, value)),
                CellKind::Node
                | CellKind::File
                | CellKind::Span
                | CellKind::Number
                | CellKind::Flag => value,
            }
        }
        /// Read the underlying logical word without incrementing interface counters.
        pub(super) fn word(self, row: usize, column: usize) -> CellWord {
            match self.source {
                Source::Piece(piece) => piece.cell(ordinal(row).into(), ordinal(column).into()),
                Source::Local(table, raw) => match &table.data {
                    Contents::Written(cols) => cols[column][row],
                    Contents::Filled(cols) if raw => cols[column][row],
                    Contents::Filled(cols) => table.columns[column].translated.get().map_or_else(
                        || Self::translate(table, column, cols[column][row]),
                        |cells| cells[row],
                    ),
                    Contents::Population(pieces) => {
                        let mut row = row;
                        for piece in pieces {
                            if row < piece.0.rows {
                                return piece.cell(ordinal(row).into(), ordinal(column).into());
                            }
                            row -= piece.0.rows;
                        }
                        panic!("population row out of range");
                    }
                },
            }
        }
        /// Shared scalar/cursor ask threshold for a filled translated column.
        fn ask(self, column: usize, weight: usize) {
            let Source::Local(table, false) = self.source else {
                return;
            };
            let Contents::Filled(cols) = &table.data else {
                return;
            };
            if !matches!(
                table::columns(&table.shape)[column].kind,
                CellKind::Node | CellKind::Symbol
            ) {
                return;
            }
            let cache = &table.columns[column];
            if cache.translated.get().is_some() {
                return;
            }
            let asked = cache.asked.get().saturating_add(1);
            cache.asked.set(asked);
            if asked.saturating_mul(weight) >= table.rows {
                let _translated = cache.translated.get_or_init(|| {
                    cols[column]
                        .iter()
                        .map(|&word| Self::translate(table, column, word))
                        .collect()
                });
            }
        }
        /// Mark one access at the actual scalar or cursor boundary.
        fn count(self, cursor: bool) {
            let fact = matches!(
                self.source,
                Source::Local(
                    LocalTable {
                        data: Contents::Filled(_),
                        ..
                    },
                    _
                )
            );
            let counter = match (fact, cursor) {
                (true, true) => &self.counters.fact_at,
                (true, false) => &self.counters.fact_cell,
                (false, true) => &self.counters.owned_at,
                (false, false) => &self.counters.owned_cell,
            };
            add(counter, 1);
        }
        /// Lexicographic ordering for distinct.
        pub(super) fn compare_rows(self, first: usize, second: usize) -> Ordering {
            (0..usize::from(self.width()))
                .map(|column| self.word(first, column).cmp(&self.word(second, column)))
                .find(|order| !order.is_eq())
                .unwrap_or(Ordering::Equal)
        }
    }
    impl StoredRead for CountingReader<'_> {
        fn width(&self) -> Count {
            match self.source {
                Source::Local(table, _) => table::columns(&table.shape).len().into(),
                Source::Piece(schema) => schema.width(),
            }
        }
        fn kind(&self, column: ColumnNumber) -> CellKind {
            match self.source {
                Source::Local(table, _) => {
                    table::columns(&table.shape)[slot(u32::from(column))].kind
                }
                Source::Piece(schema) => schema.kind(column),
            }
        }
        fn rows(&self) -> RowCount {
            match self.source {
                Source::Local(table, _) => table.rows.into(),
                Source::Piece(schema) => schema.rows(),
            }
        }
        fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
            self.count(false);
            let column = slot(u32::from(column));
            self.ask(column, 8);
            self.word(slot(u32::from(row)), column)
        }
    }
    /// Cursor to one borrowed column.
    #[derive(Clone, Copy)]
    pub(crate) struct CountingColumn<'a> {
        reader: CountingReader<'a>,
        column: usize,
    }
    impl ColumnRead for CountingColumn<'_> {
        fn at(&self, row: RowNumber) -> CellWord {
            self.reader.count(true);
            self.reader.word(slot(u32::from(row)), self.column)
        }
    }
    impl TableRead for CountingReader<'_> {
        type Cursor<'c>
            = CountingColumn<'c>
        where
            Self: 'c;
        fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
            let column = slot(u32::from(column));
            self.ask(column, 4);
            CountingColumn {
                reader: *self,
                column,
            }
        }
        fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>) {
            into.clear();
            into.extend_from_slice(self.rows_of(column, key).0);
        }
        fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
            let column = slot(u32::from(column));
            let build = || {
                row_lookup::build(
                    self.rows(),
                    |row| u64::from(self.word(slot(u32::from(row)), column)).into(),
                    &mut IndexSpare::default(),
                    &ryo_measure::instruments::service::off(),
                )
            };
            let index = match self.source {
                Source::Local(table, _) => table.columns[column].index.get_or_init(build),
                Source::Piece(schema) => schema.0.indexes[column].get_or_init(build),
            };
            row_lookup::get(index, u64::from(key).into())
        }
        fn find(
            &self,
            column: ColumnNumber,
            key: CellWord,
            mut hit: impl FnMut(RowNumber) -> RowHit,
        ) -> RowHit {
            let column = slot(u32::from(column));
            for row in 0..usize::from(self.rows()) {
                if self.word(row, column) == key && hit(ordinal(row).into()) == RowHit::Hit {
                    return RowHit::Hit;
                }
            }
            RowHit::Miss
        }
    }
    /// Ordered in-place view over selected blocks, or a standalone table.
    pub(crate) struct CountingPieces<'a> {
        table: &'a LocalTable,
        next: usize,
        home: Option<u64>,
    }
    impl<'a> CountingPieces<'a> {
        /// Select by the high half of a Node key.
        pub(super) fn new(table: &'a LocalTable, reach: KeyReach, key: CellWord) -> Self {
            let bits = u64::from(key);
            Self {
                table,
                next: 0,
                home: (reach == KeyReach::FilePieces && bits != NULL).then_some(bits >> 32),
            }
        }
    }
    impl<'a> Iterator for CountingPieces<'a> {
        type Item = CountingReader<'a>;
        fn next(&mut self) -> Option<Self::Item> {
            if let Contents::Population(pieces) = &self.table.data {
                for piece in pieces.get(self.next..)? {
                    self.next += 1;
                    if self.home.is_none_or(|home| home == u64::from(piece.0.home)) {
                        return Some(CountingReader {
                            source: Source::Piece(piece),
                            counters: &self.table.counters,
                        });
                    }
                }
                return None;
            }
            if self.next == 0 {
                self.next = 1;
                return Some(CountingReader::local(self.table, false));
            }
            None
        }
    }
}
mod writer {
    //! Row, column and answer writers for the private table fixture.
    use super::crossings::add;
    use super::packed::CountingAnswers;
    use super::{Contents, Crossings, LocalTable, ordinal};
    use ryo_table::table::service as table;
    use ryo_table::{
        AnswerLocation, AnswerWrite, CellWord, ColumnNumber, ColumnRead as _, RowNumber, Shape,
        TableError, TableFill, TableRead, TableWrite,
    };
    use std::rc::Rc;
    use std::sync::Arc;

    /// Owns a set of output columns while a fixture operation writes.
    pub(crate) struct CountingWriter {
        /// Prepared logical shape.
        shape: Shape,
        /// Columns adopted in schema order.
        cols: Vec<Vec<CellWord>>,
        /// Number of logical rows.
        rows: usize,
        /// Pool available for moved columns.
        spare: Vec<Vec<CellWord>>,
        /// The original worker's counters.
        counters: Arc<Crossings>,
    }
    impl CountingWriter {
        /// Reattach spare buffers for the next fill of this shape.
        pub(super) fn adopt_spares(&mut self, spares: Vec<Vec<CellWord>>) {
            self.spare = spares;
        }
        /// Reserve only the prefix copied by this writer.
        pub(super) fn new(
            shape: &Shape,
            room: usize,
            prefix: usize,
            pool: &mut Vec<Vec<CellWord>>,
            counters: &Arc<Crossings>,
        ) -> Self {
            let mut cols = Vec::with_capacity(table::columns(shape).len());
            for _ in 0..prefix {
                let mut cells = pool.pop().unwrap_or_default();
                cells.reserve(room);
                cols.push(cells);
            }
            Self {
                shape: shape.clone(),
                cols,
                rows: 0,
                spare: std::mem::take(pool),
                counters: Arc::clone(counters),
            }
        }
        /// Validate the language provider's output dimensions before binding its words.
        pub(super) fn validate(mut self) -> Result<Rc<LocalTable>, TableError> {
            let width = table::columns(&self.shape).len();
            if self.cols.is_empty() {
                self.cols.resize_with(width, Vec::new);
            }
            if self.cols.len() != width {
                return Err(TableError::WrongColumnCount {
                    filled: self.cols.len().into(),
                    shape: width.into(),
                });
            }
            let rows = self.cols.first().map_or(0, Vec::len);
            if self.cols.iter().any(|column| column.len() != rows) {
                return Err(TableError::UnequalColumnLengths);
            }
            Ok(LocalTable::new(
                self.shape,
                rows,
                Contents::Filled(self.cols),
                self.counters,
            ))
        }
        /// Copy selected rows through a single cursor per selected column.
        fn copy<R>(
            &mut self,
            from: &impl TableRead,
            rows: &R,
            columns: impl Iterator<Item = ColumnNumber>,
            count: usize,
        ) where
            R: Iterator<Item = RowNumber> + Clone,
        {
            add(&self.counters.set_calls, 1);
            for (dst, column) in self.cols.iter_mut().zip(columns) {
                let cursor = from.column(column);
                dst.extend(rows.clone().map(|row| cursor.at(row)));
                add(&self.counters.gathered_cells, count);
            }
            self.rows += count;
        }
    }
    impl TableFill for CountingWriter {
        fn column(&mut self, cells: Vec<CellWord>) {
            self.cols.push(cells);
        }
        fn take(&mut self) -> Vec<CellWord> {
            self.spare.pop().unwrap_or_default()
        }
    }
    impl TableWrite for CountingWriter {
        type Table = Rc<LocalTable>;
        fn row(&mut self, cells: &[CellWord]) {
            assert_eq!(
                cells.len(),
                self.cols.len(),
                "input row matches written prefix"
            );
            for (col, &word) in self.cols.iter_mut().zip(cells) {
                col.push(word);
            }
            self.rows += 1;
        }
        fn column(&mut self, cells: Vec<CellWord>) {
            assert_eq!(self.rows, cells.len(), "adopted column dimensions");
            self.cols.push(cells);
        }
        fn gather(&mut self, from: &impl TableRead, rows: &[RowNumber], columns: &[ColumnNumber]) {
            self.copy(
                from,
                &rows.iter().copied(),
                columns.iter().copied(),
                rows.len(),
            );
        }
        fn append(&mut self, from: &impl TableRead) {
            let count = usize::from(from.rows());
            self.copy(
                from,
                &(0..count).map(|row| ordinal(row).into()),
                (0..usize::from(from.width())).map(|column| ordinal(column).into()),
                count,
            );
        }
        fn finish(self) -> Self::Table {
            assert_eq!(
                self.cols.len(),
                table::columns(&self.shape).len(),
                "all columns installed"
            );
            LocalTable::new(
                self.shape,
                self.rows,
                Contents::Written(self.cols),
                self.counters,
            )
        }
    }

    /// Answer writer retains the caller's boxed row and its location.
    pub(crate) struct CountingAnswerWriter(CountingAnswers);
    impl CountingAnswerWriter {
        /// Reserve the kept rows.
        pub(super) fn new(shape: &Shape, count: usize) -> Self {
            Self(CountingAnswers {
                shape: shape.clone(),
                data: Vec::with_capacity(count),
            })
        }
    }
    impl TableWrite for CountingAnswerWriter {
        type Table = CountingAnswers;
        fn row(&mut self, cells: &[CellWord]) {
            self.answer(
                cells.into(),
                AnswerLocation {
                    line: 0.into(),
                    column: 0.into(),
                },
            );
        }
        fn column(&mut self, cells: Vec<CellWord>) {
            assert_eq!(
                self.0.data.len(),
                cells.len(),
                "one answer per supplied word"
            );
            for ((row, _), word) in self.0.data.iter_mut().zip(cells) {
                let mut expanded = std::mem::take(row).into_vec();
                expanded.push(word);
                *row = expanded.into_boxed_slice();
            }
        }
        fn gather(&mut self, from: &impl TableRead, rows: &[RowNumber], columns: &[ColumnNumber]) {
            for &row in rows {
                let words = columns
                    .iter()
                    .map(|&column| from.column(column).at(row))
                    .collect();
                self.answer(
                    words,
                    AnswerLocation {
                        line: 0.into(),
                        column: 0.into(),
                    },
                );
            }
        }
        fn append(&mut self, from: &impl TableRead) {
            let columns: Vec<_> = (0..usize::from(from.width()))
                .map(|column| ordinal(column).into())
                .collect();
            let rows: Vec<_> = (0..usize::from(from.rows()))
                .map(|row| ordinal(row).into())
                .collect();
            self.gather(from, &rows, &columns);
        }
        fn finish(self) -> Self::Table {
            self.0
        }
    }
    impl AnswerWrite for CountingAnswerWriter {
        fn answer(&mut self, words: Box<[CellWord]>, location: AnswerLocation) {
            self.0.data.push((words, location));
        }
    }
}

use crossings::Crossings;
use packed::{CountingAnswers, CountingPacked};
use reader::{CountingPieces, CountingReader};
use ryo_table::{
    CarryNumbers, CellKind, CellWord, ColumnIndex, ColumnNumber, Count, FileRenumbering, KeyReach,
    PopulationEquality, RowCount, Shape, StoredRead as _, TableError, Tables, WordMap,
    WordRenumbering,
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
        let columns = table::columns(&shape)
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
            && table::columns(&slot.shape)
                .iter()
                .any(|column| column.kind == CellKind::Symbol)
        {
            let _map = slot.words.get_or_init(make);
        }
    }
    fn write(&mut self, shape: &Shape, room: RowCount) -> CountingWriter {
        self.write_prefix(shape, room, table::columns(shape).len().into())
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
            table::columns(shape).len(),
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
        let columns = (0..table::columns(&table.shape).len())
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
                            (0..table::columns(&left.shape).len()).all(|column| {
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
        charge(table.rows, table::columns(&table.shape).len()).into()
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
            && table::columns(&table.shape)[slot(u32::from(column))].kind == CellKind::Node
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

mod crossings {
    //! Observations made at the fixture's reading and writing boundaries.
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Counts actual boundary calls made against a worker's tables.
    #[derive(Debug, Default)]
    pub(crate) struct Crossings {
        /// Scalar reads of language cells.
        pub fact_cell: AtomicUsize,
        /// Cursor reads of language cells.
        pub fact_at: AtomicUsize,
        /// Scalar reads of owned cells.
        pub owned_cell: AtomicUsize,
        /// Cursor reads of owned cells.
        pub owned_at: AtomicUsize,
        /// Gather and append operations.
        pub set_calls: AtomicUsize,
        /// Cells appended through cursors.
        pub gathered_cells: AtomicUsize,
    }
    /// Read counters in fixture order.
    impl Crossings {
        pub(crate) fn snapshot(&self) -> [usize; 6] {
            [
                &self.fact_cell,
                &self.fact_at,
                &self.owned_cell,
                &self.owned_at,
                &self.set_calls,
                &self.gathered_cells,
            ]
            .map(|counter| counter.load(Ordering::Relaxed))
        }
    }
    /// Add the observed number of calls or cells.
    pub(crate) fn add(counter: &AtomicUsize, value: usize) {
        let _previous = counter.fetch_add(value, Ordering::Relaxed);
    }
}

pub(crate) mod input {
    use super::{CountingStore, LocalTable};
    use ryo_table::table::service as table;
    use ryo_table::{
        CarryNumbers, CellKind, CellWord, ColumnNumber, Half, Shape, ShapeColumn, StoredRead,
        TableError, TableFill, TableWrite as _, Tables, WordMap, WordRenumbering,
    };
    use std::rc::Rc;

    /// Fixture ordinal that fits a table's typed row or column.
    pub(crate) fn ord(index: usize) -> u32 {
        u32::try_from(index).expect("fixture ordinal")
    }
    /// Only test fixture columns receive generated names.
    pub(crate) fn shape(kinds: &[CellKind]) -> Shape {
        Shape::from(
            kinds
                .iter()
                .enumerate()
                .map(|(index, &kind)| ShapeColumn {
                    name: format!("c{index}").into(),
                    kind,
                })
                .collect::<Vec<_>>(),
        )
    }
    /// Build concrete words from the sample.
    pub(crate) fn numbers(raw: &[u64]) -> Vec<CellWord> {
        raw.iter().copied().map(CellWord::from).collect()
    }
    /// Write a numbered first column for allocation checks.
    pub(crate) fn written(
        store: &mut CountingStore,
        schema: &Shape,
        count: usize,
    ) -> Rc<LocalTable> {
        let mut writer = store.write(schema, count.into());
        let mut row = vec![CellWord::default(); table::columns(schema).len()];
        for index in 0..count {
            row.fill(u64::from(ord(index)).into());
            writer.row(&row);
        }
        writer.finish()
    }
    /// Write exactly the supplied logical rows.
    pub(crate) fn rows(
        store: &mut CountingStore,
        schema: &Shape,
        input: &[&[u64]],
    ) -> Rc<LocalTable> {
        let mut writer = store.write(schema, input.len().into());
        for row in input {
            writer.row(&numbers(row));
        }
        writer.finish()
    }
    /// Transfer whole columns through a fresh filler.
    pub(crate) fn fill(
        store: &mut CountingStore,
        schema: &Shape,
        cols: &[Vec<CellWord>],
    ) -> Result<Rc<LocalTable>, TableError> {
        let mut writer = store.write_filled(schema, cols.first().map_or(0, Vec::len).into());
        for col in cols {
            let mut data = TableFill::take(&mut writer);
            data.extend_from_slice(col);
            TableFill::column(&mut writer, data);
        }
        store.filled(writer)
    }
    /// Read and compare the whole table through the port.
    pub(crate) fn assert_rows(read: &impl StoredRead, expected: &[&[u64]]) {
        assert_eq!(usize::from(read.rows()), expected.len(), "row count");
        for (ri, row) in expected.iter().enumerate() {
            assert_eq!(usize::from(read.width()), row.len(), "logical width");
            for (ci, &word) in row.iter().enumerate() {
                assert_eq!(
                    read.cell(ord(ri).into(), ord(ci).into()),
                    word.into(),
                    "cell ({ri},{ci})"
                );
            }
        }
    }
    /// Simple run dictionary containing base, own, reserved and absent ids.
    pub(crate) fn dictionary() -> WordMap {
        let mut reserved = table::reserved_words(999.into());
        table::reserve(&mut reserved, 0xffff_0017.into(), 88.into());
        let mut map = table::word_map(WordRenumbering(&[11, 22, 33].map(Half::from)), reserved);
        table::own(&mut map, 3.into(), 77.into());
        map
    }
    /// A source mapper with independently assigned destination ids.
    #[derive(Default)]
    pub(crate) struct Numbers {
        pub(crate) files: usize,
        pub(crate) words: usize,
    }
    impl CarryNumbers for Numbers {
        fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
            self.files += 1;
            match u64::from(file) {
                0..=9 => Ok((u64::from(file) + 2).into()),
                _ => Err(TableError::UnboundFile { file }),
            }
        }
        fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
            self.words += 1;
            match u64::from(word) {
                0..=9 => Ok((u64::from(word) + 4).into()),
                17 => Err(TableError::MissingPublicNull),
                _ => Err(TableError::UnboundWord { word }),
            }
        }
    }
    /// Create one real packed piece from a sample.
    pub(crate) fn piece(
        store: &mut CountingStore,
        schema: &Shape,
        home: u64,
        sample: &[&[u64]],
    ) -> <CountingStore as Tables>::Packed {
        let table = rows(store, schema, sample);
        let kept: Vec<_> = (0..ord(table::columns(schema).len()))
            .map(ColumnNumber::from)
            .collect();
        store
            .pack(&table, home.into(), &kept, &mut Numbers::default())
            .expect("fixture carry")
    }
}
