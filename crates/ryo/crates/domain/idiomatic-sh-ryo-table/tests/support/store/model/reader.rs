//! Borrowed reads, cursor dispatch and ordered piece selection.
use super::super::super::crossings::add;
use super::packed::CountingPacked;
use super::{Contents, Crossings, LocalTable, NULL, ordinal, slot};
use ryo_table::row_lookup::service as row_lookup;
use ryo_table::table::schema as table_schema;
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
        match table_schema::columns(&table.shape)[column].kind {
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
            table_schema::columns(&table.shape)[column].kind,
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
            Source::Local(table, _) => table_schema::columns(&table.shape).len().into(),
            Source::Piece(schema) => schema.width(),
        }
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        match self.source {
            Source::Local(table, _) => {
                table_schema::columns(&table.shape)[slot(u32::from(column))].kind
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
