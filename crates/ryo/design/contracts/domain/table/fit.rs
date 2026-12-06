// Compile probes of domain/table: its listed interface used the way the moved code uses it.
use instrumentation::{Instruments, Off};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

use ryo_table::row_lookup::types::{ColumnIndex, IndexKey, IndexSpare};
use ryo_table::store_factory::{interface::StoreFactory, types::WorkerShare};
use ryo_table::table::{
    constants::NO_SPAN, errors::TableError,
    interface::{CarryNumbers, ColumnRead, StoredRead, TableFill, TableRead, TableWrite, Tables},
    schema::Shape,
    types::{ByteSpan, CellKind, CellWord, ColumnNumber, Count, MatchedRows, RowCount, RowHit, RowNumber},
};

/// One column's cells in a probe table, shared by every handle of the table.
type Cells = Arc<Vec<CellWord>>;

/// A store table as an adapter would hold it: the step's shared shape, the columns behind an `Arc` (a clone is a
/// handle), and one index per column built on the first keyed read (ledger L5; mirrors
/// `pub fn table_index(f: &mut File<'_>, tn: usize, t: &Table, cols: &[usize]) -> Rc<Index> {`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:3936): `rows_of` borrows that index from `&self`.
#[derive(Clone)]
struct ProbeTable {
    shape: Shape,
    columns: Arc<Vec<Cells>>,
    rows: RowCount,
    indexes: Arc<Vec<OnceLock<ColumnIndex>>>,
    spare: Arc<Mutex<IndexSpare>>,
    instruments: Off,
}

impl ProbeTable {
    fn of(shape: Shape, columns: Vec<Vec<CellWord>>) -> Self {
        let rows = RowCount::from(columns.first().map_or(0, Vec::len));
        let indexes = Arc::new(columns.iter().map(|_| OnceLock::new()).collect());
        Self {
            shape,
            columns: Arc::new(columns.into_iter().map(Arc::new).collect()),
            rows,
            indexes,
            spare: Arc::default(),
            instruments: Off,
        }
    }
}

/// A reader of a probe table: a borrow, so it is `Copy`.
#[derive(Clone, Copy)]
struct ProbeReader<'t> {
    table: &'t ProbeTable,
}

/// A cursor on one column: a borrowed slice, so it is `Copy`.
#[derive(Clone, Copy)]
struct ProbeCursor<'c> {
    cells: &'c [CellWord],
}

impl ColumnRead for ProbeCursor<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        self.cells
            .get(usize::try_from(u32::from(row)).unwrap_or(usize::MAX))
            .copied()
            .unwrap_or_default()
    }
}

fn slot(n: u32) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

impl StoredRead for ProbeTable {
    fn width(&self) -> Count {
        Count::from(ryo_table::table::service::columns(&self.shape).len())
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        ryo_table::table::service::columns(&self.shape)
            .get(slot(u32::from(column)))
            .map_or(CellKind::Number, |c| c.kind)
    }
    fn rows(&self) -> RowCount {
        self.rows
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.column(column).at(row)
    }
}

impl TableRead for ProbeTable {
    type Cursor<'c> = ProbeCursor<'c>;
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        ProbeCursor {
            cells: self
                .columns
                .get(slot(u32::from(column)))
                .map_or(&[][..], |c| c.as_slice()),
        }
    }
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>) {
        into.clear();
        into.extend_from_slice(self.rows_of(column, key).0);
    }
    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        let Some(once) = self.indexes.get(slot(u32::from(column))) else {
            return MatchedRows(&[]);
        };
        let index = once.get_or_init(|| {
            let cursor = self.column(column);
            let mut spare = self
                .spare
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            ryo_table::row_lookup::service::build(
                self.rows,
                |row| IndexKey::from(u64::from(cursor.at(row))),
                &mut spare,
                &self.instruments,
            )
        });
        ryo_table::row_lookup::service::get(index, IndexKey::from(u64::from(key)))
    }
    fn find(
        &self,
        column: ColumnNumber,
        key: CellWord,
        mut hit: impl FnMut(RowNumber) -> RowHit,
    ) -> RowHit {
        for row in self.rows_of(column, key).0 {
            if hit(*row) == RowHit::Hit {
                return RowHit::Hit;
            }
        }
        RowHit::Miss
    }
}

impl<'t> StoredRead for ProbeReader<'t> {
    fn width(&self) -> Count {
        self.table.width()
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        self.table.kind(column)
    }
    fn rows(&self) -> RowCount {
        self.table.rows()
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.table.cell(row, column)
    }
}

impl<'t> TableRead for ProbeReader<'t> {
    type Cursor<'c>
        = ProbeCursor<'c>
    where
        Self: 'c;
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        self.table.column(column)
    }
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>) {
        self.table.matching(column, key, into);
    }
    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        self.table.rows_of(column, key)
    }
    fn find(
        &self,
        column: ColumnNumber,
        key: CellWord,
        hit: impl FnMut(RowNumber) -> RowHit,
    ) -> RowHit {
        self.table.find(column, key, hit)
    }
}

/// A writer that keeps its columns and takes spares from the worker's pool (a `Mutex` the factory shares).
struct ProbeWriter {
    shape: Shape,
    room: usize,
    columns: Vec<Vec<CellWord>>,
    pool: Arc<Mutex<Vec<Vec<CellWord>>>>,
}

impl ProbeWriter {
    /// Withdraw the full width or the requested prefix under a single pool borrow (finish.rs:230–235).
    fn open(shape: Shape, room: usize, width: usize, pool: Arc<Mutex<Vec<Vec<CellWord>>>>) -> Self {
        let columns = {
            let mut free = pool.lock().unwrap();
            (0..width).map(|_| Self::take_buffer(&mut free, room)).collect()
        };
        Self { shape, room, columns, pool }
    }

    /// Keep a fitting allocation when clearing its previous payload.
    fn take_buffer(free: &mut Vec<Vec<CellWord>>, room: usize) -> Vec<CellWord> {
        let mut buffer = free.pop().unwrap_or_default();
        buffer.clear();
        buffer.reserve(room);
        buffer
    }
}

impl TableWrite for ProbeWriter {
    type Table = ProbeTable;
    fn row(&mut self, cells: &[CellWord]) {
        assert_eq!(self.columns.len(), cells.len());
        for (column, cell) in self.columns.iter_mut().zip(cells) {
            column.push(*cell);
        }
    }
    fn column(&mut self, cells: Vec<CellWord>) {
        self.columns.push(cells);
    }
    fn gather(&mut self, from: &impl TableRead, rows: &[RowNumber], columns: &[ColumnNumber]) {
        assert!(self.columns.len() >= columns.len());
        for (into, column) in self.columns.iter_mut().zip(columns) {
            let cursor = from.column(*column);
            into.extend(rows.iter().map(|row| cursor.at(*row)));
        }
    }
    fn append(&mut self, from: &impl TableRead) {
        let width = usize::from(from.width());
        assert!(self.columns.len() >= width);
        for (number, into) in (0u32..).zip(self.columns[..width].iter_mut()) {
            let cursor = from.column(ColumnNumber::from(number));
            into.extend(ordinals(from.rows()).map(|row| cursor.at(row)));
        }
    }
    fn finish(self) -> Self::Table {
        ProbeTable::of(self.shape, self.columns)
    }
}

impl TableFill for ProbeWriter {
    fn column(&mut self, cells: Vec<CellWord>) {
        self.columns.push(cells);
    }
    fn take(&mut self) -> Vec<CellWord> {
        Self::take_buffer(&mut self.pool.lock().unwrap(), self.room)
    }
}

/// Translate source paths and spellings in the destination world (frontier.rs:320,370-391).
struct TransferMapper<'s> {
    memo: &'s mut HashMap<CellWord, CellWord>,
    paths: &'s [String],
    source_words: &'s [String],
    files: &'s mut HashMap<String, CellWord>,
    words: &'s mut HashMap<String, CellWord>,
    source_absent: CellWord,
    destination_absent: Option<CellWord>,
}

impl CarryNumbers for TransferMapper<'_> {
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        let path = usize::try_from(u64::from(file))
            .ok()
            .and_then(|i| self.paths.get(i))
            .ok_or(TableError::UnboundFile { file })?;
        if let Some(existing) = self.files.get(path) {
            return Ok(*existing);
        }
        let id = CellWord::from(
            u64::try_from(self.files.len()).map_err(|_| TableError::UnboundFile { file })?,
        );
        self.files.insert(path.clone(), id);
        Ok(id)
    }
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        if word == self.source_absent {
            return self.destination_absent.ok_or(TableError::MissingPublicNull);
        }
        if let Some(id) = self.memo.get(&word) {
            return Ok(*id);
        }
        let text = usize::try_from(u64::from(word))
            .ok()
            .and_then(|i| self.source_words.get(i))
            .ok_or(TableError::UnboundWord { word })?;
        if let Some(existing) = self.words.get(text) {
            self.memo.insert(word, *existing);
            return Ok(*existing);
        }
        let id = CellWord::from(
            u64::try_from(self.words.len()).map_err(|_| TableError::UnboundWord { word })?,
        );
        self.words.insert(text.clone(), id);
        self.memo.insert(word, id);
        Ok(id)
    }
}

/// Finding 1 and ledger L5: the select kernel's keyed read borrows the table's index per driver row and gathers those rows,
/// no list filled (mirrors `Some(ix) => match ix.get(&key) {` @2a207464c:crates/ryo/crates/executor/src/finish/select_kernel.rs:970).
fn select_by_key<S: Tables>(
    store: &mut S,
    shape: &S::Prepared,
    table: &S::Table,
    column: ColumnNumber,
    keys: &[CellWord],
) -> S::Table {
    let mut out = store.write(shape, RowCount::from(0));
    let reader = store.read(table);
    for key in keys {
        let rows = reader.rows_of(column, *key);
        out.gather(&reader, rows.0, &[column]);
    }
    out.finish()
}

/// Ledger L5 proof: the borrowed rows of a key (finish.rs:3901-3911).
fn posting_count<R: TableRead>(r: &R, c: ColumnNumber, k: CellWord) -> usize {
    r.rows_of(c, k).0.len()
}

/// Finding 1 and ledger L5: a population's antijoin probe reads each piece in hand and stops at the first full-key hit
/// (mirrors `pub fn find(&self, col: usize, key: u64, mut hit: impl FnMut(usize) -> bool) -> bool {`
/// @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:288): `find` takes a closure that reads the same piece.
fn contains_keys<S: Tables>(
    store: &S,
    table: &S::Table,
    keys: [(ColumnNumber, CellWord); 2],
) -> bool {
    let [(column, key), (second, other)] = keys;
    for piece in store.pieces(table, column, key) {
        let hit = piece.find(column, key, |row| {
            if piece.cell(row, second) == other {
                RowHit::Hit
            } else {
                RowHit::Miss
            }
        });
        if hit == RowHit::Hit {
            return true;
        }
    }
    false
}

/// Finding 3 and ledger L7 proof: the cross-file run hands the step's prepared shape; propagate its population result (session.rs:76-81).
fn prepared_population<S: Tables>(
    s: &mut S,
    sh: &S::Prepared,
    k: &[&S::Packed],
) -> Result<S::Table, TableError> {
    s.population(sh, k)
}

/// Finding 3: the step's population over the carried pieces, refused as build 139 refuses a schema that differs
/// (mirrors `if !input.agrees(&sc.names,&sc.tys) {` @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:78).
fn carried_input<S: Tables>(
    store: &mut S,
    step: &Shape,
    pieces: &[&S::Packed],
) -> Result<S::Table, TableError> {
    let prepared = store.prepare(step);
    store.population(&prepared, pieces)
}

/// Finding 4 and ledger L8: `extend` carries the source's columns, then moves each computed column in whole
/// (mirrors `out.push_const_col(x, from.n);` @2a207464c:crates/ryo/crates/executor/src/finish.rs:2083); the writer is
/// also a `TableFill`, so the call names its trait.
fn extend<S: Tables>(
    store: &mut S,
    shape: &S::Prepared,
    from: &S::Table,
    value: CellWord,
) -> S::Table {
    let reader = store.read(from);
    let mut out = store.write_prefix(shape, reader.rows(), reader.width());
    out.append(&reader);
    let mut tail = out.take();
    tail.resize(usize::from(reader.rows()), value);
    TableWrite::column(&mut out, tail);
    out.finish()
}

/// Ledger L8 proof: a whole column moved in (finish.rs:2268-2277).
fn move_column<W: TableWrite>(w: &mut W, c: Vec<CellWord>) {
    w.column(c)
}

/// Ledger L12 proof: the absent span beside its type (relations/constants.rs:181-184).
const ABSENT_SPAN: ByteSpan = NO_SPAN;

/// Ledger L34: operators' and the store's index over one or several columns, its buffers handed back to the worker's
/// spare (mirrors `pub fn index_of(t: &Table, cols: &[usize]) -> Index {`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:3928).
fn index_of<R: TableRead>(
    table: &R,
    columns: &[ColumnNumber],
    spare: &mut IndexSpare,
    kit: &impl Instruments,
) -> ColumnIndex {
    if let [column] = columns {
        let cursor = table.column(*column);
        return ryo_table::row_lookup::service::build(
            table.rows(),
            |row| IndexKey::from(u64::from(cursor.at(row))),
            spare,
            kit,
        );
    }
    ryo_table::row_lookup::service::build(
        table.rows(),
        |row| ryo_table::row_lookup::service::key_of(columns.iter().map(|column| table.cell(row, *column))),
        spare,
        kit,
    )
}

/// Read the posting length for key zero (finish.rs:3901-3911); callers can supply an index containing zero.
fn zero_key_postings(i: &ColumnIndex) -> usize {
    ryo_table::row_lookup::service::get(i, IndexKey::from(0)).0.len()
}

/// Ledger L34: an index built from keys a caller filled, read, then its buffers given back
/// (mirrors `pub fn from_keys(n: usize, keys: Vec<u64>, mut fill: Vec<u32>, mut order: Vec<(u64, u32)>) -> Index {`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:3854).
fn recycled(rows: RowCount, keys: Vec<IndexKey>, spare: &mut IndexSpare, kit: &impl Instruments) -> usize {
    let index = ryo_table::row_lookup::service::from_keys(rows, keys, spare, kit);
    let found = ryo_table::row_lookup::service::get(&index, IndexKey::from(1)).0.len();
    ryo_table::row_lookup::service::give_back(index, spare);
    found
}

/// Convert each indexed ordinal, preserving the last row of a full u32 address space (finish.rs:3854).
fn ordinals(count: RowCount) -> impl DoubleEndedIterator<Item = RowNumber> {
    (0..usize::from(count))
        .map(|i| RowNumber::from(u32::try_from(i).expect("indexed row exceeds u32")))
}

/// Check the final ordinal without allocating its preceding rows.
#[test]
#[cfg(target_pointer_width = "64")]
fn last_row() {
    assert_eq!(
        ordinals(RowCount::from(u32::MAX as usize + 1)).next_back(),
        Some(RowNumber::from(u32::MAX))
    );
}

/// Mirror the retained seen/idx/kept scratch of table_store.rs:151-187.
fn distinct_rows<R: TableRead>(
    table: &R,
    width: u32,
    seen: &mut HashSet<CellWord>,
    idx: &mut Vec<RowNumber>,
    kept: &mut Vec<RowNumber>,
) {
    kept.clear();
    if width == 1 {
        seen.clear();
        kept.extend(
            ordinals(table.rows()).filter(|r| seen.insert(table.cell(*r, ColumnNumber::from(0)))),
        );
        return;
    }
    let compare = |a: &RowNumber, b: &RowNumber| {
        (0..width)
            .map(|c| ColumnNumber::from(c))
            .map(|c| table.cell(*a, c).cmp(&table.cell(*b, c)))
            .find(|o| !o.is_eq())
            .unwrap_or(std::cmp::Ordering::Equal)
    };
    idx.clear();
    idx.extend(ordinals(table.rows()));
    idx.sort_unstable_by(|a, b| compare(a, b).then(a.cmp(b)));
    for (i, r) in idx.iter().enumerate() {
        if i == 0 || !compare(&idx[i - 1], r).is_eq() {
            kept.push(*r);
        }
    }
    kept.sort_unstable();
}

/// Ledger L5, L7, L8 and the factory together: a worker store runs select and carry calls (frontier.rs:320-391).
fn worker_round<F: StoreFactory>(
    stores: &F,
    step: &Shape,
    key: CellWord,
    mapper: &mut impl CarryNumbers,
) -> Result<usize, TableError> {
    let factory = ProbeStores(|share| stores.worker(share));
    let mut store = factory.worker(WorkerShare(Count::from(1)));
    let prepared = store.prepare(step);
    let mut writer = store.write(&prepared, RowCount::from(2));
    writer.row(&[key]);
    writer.row(&[key]);
    let table = writer.finish();
    let picked = select_by_key(&mut store, &prepared, &table, ColumnNumber::from(0), &[key]);
    let packed = store.pack(&picked, CellWord::from(0), &[ColumnNumber::from(0)], mapper)?;
    let joined = carried_input(&mut store, step, &[&packed])?;
    let reader = store.read(&joined);
    let found = usize::from(contains_keys(
        &store,
        &joined,
        [(ColumnNumber::from(0), key); 2],
    ));
    Ok(found + posting_count(&reader, ColumnNumber::from(0), key))
}

/// Ledger L71: the store's one-pass index over a lent column fills the spare's key list and hands it to `from_keys`, so
/// a fitting warm request reuses its retained key list (mirrors `let (mut keys, fill, order) = IX_SCRATCH.with(|b| std::mem::take(&mut *b.borrow_mut()));`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:3848).
fn build_column<R: TableRead>(
    table: &R,
    column: ColumnNumber,
    spare: &mut IndexSpare,
    kit: &impl Instruments,
) -> ColumnIndex {
    let mut keys = ryo_table::row_lookup::service::take_keys(spare);
    let cursor = table.column(column);
    keys.extend(ordinals(table.rows()).map(|row| IndexKey::from(u64::from(cursor.at(row)))));
    ryo_table::row_lookup::service::from_keys(table.rows(), keys, spare, kit)
}

/// Findings 1 and 14: exercise one-to-three append and read all cells (finish.rs:2072-2089).
#[test]
fn append_three_columns() {
    let columns: Vec<_> = ["one", "two", "three"]
        .into_iter()
        .map(|name| ryo_table::ShapeColumn {
            name: ryo_table::ColumnName::from(String::from(name)),
            kind: CellKind::Number,
        })
        .collect();
    let source = ProbeTable::of(
        Shape::from(columns[..1].to_vec()),
        vec![vec![CellWord::from(1)]],
    );
    let mut writer = ProbeWriter::open(Shape::from(columns), 1, usize::from(source.width()), Arc::default());
    writer.append(&ProbeReader { table: &source });
    assert_eq!(writer.columns.len(), 1);
    for value in [2, 3] {
        TableWrite::column(&mut writer, vec![CellWord::from(value)]);
    }
    let result = writer.finish();
    assert_eq!(usize::from(result.width()), 3);
    for (i, expected) in (0..3).zip([1, 2, 3]) {
        assert_eq!(
            result.cell(RowNumber::from(0), ColumnNumber::from(i)),
            CellWord::from(expected)
        );
    }
}

/// Finding 2: hit a repeated wide key by borrowed slice and emit its stored cells (finish.rs:2019-2030).
fn group_wide(cells: [CellWord; 5]) {
    use std::borrow::Borrow;
    let mut groups = HashMap::from([(ryo_table::row_key::service::from_cells(&cells), 1_usize)]);
    if let Some(count) = groups.get_mut(&cells[..]) {
        *count += 1;
    }
    let mut output = Vec::new();
    for (key, count) in groups {
        let stored: &[CellWord] = key.borrow();
        output.extend_from_slice(stored);
        assert_eq!(count, 2);
    }
    assert_eq!(output, cells);
}

/// Visit selected pieces in order, matching the population visitor (population.rs:511-525).
fn selected<S: Tables>(store: &S, table: &S::Table, column: ColumnNumber, key: CellWord, expected: &[RowCount]) {
    let sizes: Vec<_> = store.pieces(table, column, key).map(|piece| piece.rows()).collect();
    assert_eq!(sizes, expected);
}

/// Count one origin's scalar reads while delegating to its actual reader (spike table_store.rs:13-32).
struct ReadCounter<R> {
    reader: R,
    cells: std::cell::Cell<usize>,
    cursor_reads: std::cell::Cell<usize>,
}

impl<R: TableRead> ReadCounter<R> {
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.cells.set(self.cells.get() + 1);
        self.reader.cell(row, column)
    }

    fn at(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.cursor_reads.set(self.cursor_reads.get() + 1);
        self.reader.column(column).at(row)
    }
}

/// Check the four deltas on fact and owned readers of the same single cell (spike table_store.rs:13-32).
fn counter_origins<F: TableRead, O: TableRead>(fact: F, owned: O, expected: CellWord) {
    let fact = ReadCounter { reader: fact, cells: Default::default(), cursor_reads: Default::default() };
    let owned = ReadCounter { reader: owned, cells: Default::default(), cursor_reads: Default::default() };
    let row = RowNumber::from(0);
    let col = ColumnNumber::from(0);
    assert_eq!(fact.cell(row, col), expected);
    for _ in 0..2 { assert_eq!(fact.at(row, col), expected); }
    assert_eq!((owned.cells.get(), owned.cursor_reads.get()), (0, 0));
    for _ in 0..3 { assert_eq!(owned.cell(row, col), expected); }
    for _ in 0..4 { assert_eq!(owned.at(row, col), expected); }
    assert_eq!((fact.cells.get(), fact.cursor_reads.get()), (1, 2));
    assert_eq!((owned.cells.get(), owned.cursor_reads.get()), (3, 4));
}

/// Findings 4 and 17: retain shapes for provider and lookup diagnostics (population.rs:398-401; finish.rs:277).
fn diagnostic(err: TableError) -> Vec<Shape> {
    match err {
        TableError::ProviderShapesDiffer { existing, incoming } => vec![existing, incoming],
        TableError::NoSuchColumn { name: _, shape } => vec![shape],
        _ => vec![],
    }
}

/// Answer publication transfers its boxed row and both location components (answer.rs:333-337).
fn publish<S: Tables>(
    store: &mut S,
    shape: &S::Prepared,
    words: Vec<CellWord>,
    raw: u32,
) -> S::Answers {
    use ryo_table::AnswerWrite;
    let mut writer = store.write_answers(shape, RowCount::from(1));
    let place = ryo_table::AnswerLocation {
        line: ryo_table::Half::from(raw),
        column: ryo_table::Half::from(1),
    };
    writer.answer(words.into_boxed_slice(), place);
    writer.finish()
}

/// Pass all sorted keys to one recursive probe with the worker still mutable (antijoin_kernel.rs:130-133).
fn repeat<S: Tables>(
    store: &mut S,
    left: &S::Table,
    column: ColumnNumber,
    probe: impl FnOnce(&mut S, S::DistinctKeys),
) {
    let keys = store.each_key(left, column);
    let mut preview = keys.clone();
    let mut previous = preview.next();
    for word in preview {
        assert!(previous < Some(word));
        previous = Some(word);
    }
    probe(store, keys);
}

/// Bind reserved words using the public root type (packet.rs:117-119).
fn reserved(absent: CellWord, file: CellWord, run: CellWord) -> CellWord {
    let mut reserved = ryo_table::table::service::reserved_words(absent);
    ryo_table::table::service::reserve(&mut reserved, file, run);
    ryo_table::table::service::run_word(&ryo_table::table::service::word_map(ryo_table::WordRenumbering(&[]), reserved), file)
}

/// File byte endpoints use one Offset type (relations/types.rs:166-173).
fn file_span() -> ByteSpan {
    ByteSpan {
        start: 1_u32.into(),
        end: 3_u32.into(),
    }
}

/// Build a validated slot without constructing a dictionary snapshot (packet.rs:234–241).
fn fill_slot<S: Tables>(
    store: &mut S,
    step: &S::Prepared,
    columns: &[&[CellWord]],
) -> Result<S::Validated, TableError> {
    let mut filler =
        store.write_filled(step, RowCount::from(columns.first().map_or(0, |c| c.len())));
    for source in columns {
        let mut payload = filler.take();
        payload.extend_from_slice(source);
        filler.column(payload);
    }
    store.filled(filler)
}

/// Validate raw extents at their catalog position before publishing a whole answered slot (packet.rs:99–137).
fn bind_slot<S: Tables>(
    store: &mut S,
    slot: &S::Validated,
    whole_answer: bool,
    mut make: impl FnMut() -> ryo_table::WordMap,
    mut check: impl FnMut(CellKind, CellWord) -> Result<(), TableError>,
) -> Result<Option<S::Table>, TableError> {
    if !whole_answer {
        return Ok(None);
    }
    let raw = store.raw(slot);
    for i in 0..usize::from(raw.width()) {
        let c = ColumnNumber::from(u32::try_from(i).unwrap());
        let kind = raw.kind(c);
        match kind {
            CellKind::Symbol if usize::from(raw.rows()) > 0 => store.bind_words(slot, &mut make),
            CellKind::Node | CellKind::Span | CellKind::File => {
                for r in ordinals(raw.rows()) {
                    check(kind, raw.cell(r, c))?;
                }
            }
            _ => {}
        }
    }
    Ok(Some(store.bound(slot)))
}

/// Exercise validation, partial, empty and repeated whole binds on one Symbol column (packet.rs:99–120).
fn counted_bind<S: Tables>(store: &mut S, shape: &S::Prepared) -> Result<(), TableError> {
    let calls = std::cell::Cell::new(0);
    let make = || {
        calls.set(calls.get() + 1);
        ryo_table::table::service::word_map(
            ryo_table::WordRenumbering(&[ryo_table::Half::from(7)]),
            ryo_table::table::service::reserved_words(CellWord::from(99)),
        )
    };
    let word = [CellWord::from(0)];
    assert!(fill_slot(store, shape, &[&word, &word]).is_err());
    let empty = fill_slot(store, shape, &[&[]])?;
    bind_slot(store, &empty, true, make, |_, _| Ok(()))?;
    let slot = fill_slot(store, shape, &[&word])?;
    assert!(bind_slot(store, &slot, false, make, |_, _| Ok(()))?.is_none());
    assert_eq!(calls.get(), 0);
    for slot in [&slot, &slot.clone()] {
        let bound = bind_slot(store, slot, true, make, |_, _| Ok(()))?.unwrap();
        assert_eq!(
            store
                .read(&bound)
                .cell(RowNumber::from(0), ColumnNumber::from(0)),
            CellWord::from(7)
        );
    }
    assert_eq!(calls.get(), 1);
    Ok(())
}

/// Submit retained ordinals to pack and receive into the coordinator’s numbering (frontier.rs:320-391).
fn transfer<S: Tables>(
    store: &mut S,
    table: &S::Table,
    home: CellWord,
    width: usize,
    needed: &[bool],
    numbers: &mut impl CarryNumbers,
    files: &[ryo_table::Half],
    words: &[ryo_table::Half],
) -> Result<S::Packed, TableError> {
    let retained: Vec<_> = (0u32..)
        .take(width)
        .filter(|i| needed.get(slot(*i)) != Some(&false))
        .map(ColumnNumber::from)
        .collect();
    let packed = store.pack(table, home, &retained, numbers)?;
    Ok(store.renumber(
        packed,
        ryo_table::FileRenumbering(files),
        ryo_table::WordRenumbering(words),
    ))
}

/// Finding 6: source absent, missing destination absent and unknown spelling are distinct (frontier.rs:370-389).
fn handoff_errors() {
    let absent = CellWord::from(17);
    let mut mapper = TransferMapper {
        memo: &mut HashMap::from([(CellWord::from(0), CellWord::from(97))]),
        paths: &[],
        source_words: &["equal".into(), "equal".into()],
        files: &mut HashMap::new(),
        words: &mut HashMap::new(),
        source_absent: absent,
        destination_absent: None,
    };
    assert_eq!(mapper.word(absent), Err(TableError::MissingPublicNull));
    assert_eq!(mapper.word(CellWord::from(0)), Ok(CellWord::from(97)));
    let ordinary = mapper.word(CellWord::from(1)).unwrap();
    assert_ne!(ordinary, CellWord::from(97));
    mapper.source_words = &[];
    assert_eq!(mapper.word(CellWord::from(1)), Ok(ordinary));
    let unknown = CellWord::from(13);
    assert_eq!(
        mapper.word(unknown),
        Err(TableError::UnboundWord { word: unknown })
    );
    mapper.destination_absent = Some(CellWord::from(71));
    assert_eq!(mapper.word(absent), Ok(CellWord::from(71)));
}

/// Finding 14: integer byte constructors and reciprocal conversions used by constant fixtures (relations/types.rs:23-59).
const fn fixture_coordinates() -> (
    ryo_table::Position,
    ryo_table::NameText<'static>,
) {
    (
        ryo_table::table::service::position_from_le_bytes(2_u32.to_le_bytes()),
        ryo_table::table::service::name_literal(b"column"),
    )
}

/// Finding 5: population row accumulation has the address-space bound (population.rs:403).
fn sum_rows(left: RowCount, right: RowCount) -> Result<RowCount, TableError> {
    usize::from(left)
        .checked_add(usize::from(right))
        .map(RowCount::from)
        .ok_or(TableError::TooManyRows)
}

/// A fixture factory opens a worker-local store for a typed share (finish.rs:170-184).
struct ProbeStores<F>(F);

impl<S: Tables, F: Fn(WorkerShare) -> S + Sync> StoreFactory for ProbeStores<F> {
    type Store = S;
    fn worker(&self, share: WorkerShare) -> Self::Store {
        (self.0)(share)
    }
}

/// The sink keeps transfer numbering between packs (frontier.rs:274-281,320-391).
#[derive(Default)]
struct TransferSink {
    files: HashMap<String, CellWord>,
    words: HashMap<String, CellWord>,
}

impl TransferSink {
    /// Lend a mapper over this source and the sink’s destination numbering for one pack.
    fn numbers<'a>(
        &'a mut self,
        memo: &'a mut HashMap<CellWord, CellWord>,
        paths: &'a [String],
        words: &'a [String],
        absent: CellWord,
        destination_absent: Option<CellWord>,
    ) -> impl CarryNumbers + 'a {
        TransferMapper {
            memo,
            paths,
            source_words: words,
            files: &mut self.files,
            words: &mut self.words,
            source_absent: absent,
            destination_absent,
        }
    }
}

/// W12: pack through a lent mapper, then access the same sink after the mapper expires (frontier.rs:320-391).
fn pack_with_lent_mapper<S: Tables>(
    store: &mut S,
    table: &S::Table,
    home: CellWord,
    retained: &[ColumnNumber],
    sink: &mut TransferSink,
    source_memo: &mut HashMap<CellWord, CellWord>,
    paths: &[String],
    words: &[String],
    absent: CellWord,
) -> Result<S::Packed, TableError> {
    let packed = {
        let mut mapper = sink.numbers(source_memo, paths, words, absent, Some(absent));
        store.pack(table, home, retained, &mut mapper)?
    };
    let index =
        usize::try_from(u64::from(home)).map_err(|_| TableError::UnboundFile { file: home })?;
    assert!(sink.files.contains_key(&paths[index]));
    Ok(packed)
}

/// The captured prefix wins over a reserved mapping, and a wide word cannot alias a reserved ID (fact_view.rs:40).
fn prefix_before_reserved() {
    let mut reserved = ryo_table::table::service::reserved_words(CellWord::from(99));
    ryo_table::table::service::reserve(&mut reserved, CellWord::from(0), CellWord::from(17));
    let map = ryo_table::table::service::word_map(
        ryo_table::WordRenumbering(&[ryo_table::Half::from(7)]),
        reserved,
    );
    assert_eq!(ryo_table::table::service::run_word(&map, CellWord::from(0)), CellWord::from(7));
    assert_eq!(ryo_table::table::service::run_word(&map, CellWord::from(1u64 << 32)), CellWord::from(99));
}

/// Decode both coordinates through the sendable reader alone (answer.rs:333–337).
fn answer_coordinates<S: Tables>(
    answers: &S::Answers,
    row: RowNumber,
    payload: u32,
) -> [CellWord; 2] {
    assert!(usize::from(StoredRead::rows(answers)) > slot(u32::from(row)));
    assert_eq!(usize::from(answers.width()), slot(payload) + 2);
    [payload, payload + 1].map(|i| {
        let c = ColumnNumber::from(i);
        assert_eq!(answers.kind(c), CellKind::Number);
        answers.cell(row, c)
    })
}

/// Compare populations with independently allocated pieces and charge their logical width (population.rs:430–448).
fn repeat_admission<S: Tables>(store: &S, original: &S::Table, equivalent: &S::Table, other_home: &S::Table) {
    use ryo_table::PopulationEquality::{Different, Same};
    assert_eq!(store.same_rows(original, equivalent), Same);
    assert_eq!(store.same_rows(original, other_home), Different);
    let read = store.read(original);
    let charge = usize::from(read.rows()).saturating_mul(usize::from(read.width()).max(1));
    assert_eq!(usize::from(store.cells(original)), charge);
}

/// Check the public sentinel's endpoints (relations/constants.rs:181-184).
fn absent_span_endpoints() {
    assert_eq!(u32::from(ABSENT_SPAN.start), u32::MAX);
    assert_eq!(u32::from(ABSENT_SPAN.end), 0);
}

/// A provider fault before the first Symbol prevents binding; a fault after it retains the snapshot (packet.rs:99–132).
fn ordered_bind_fault<S: Tables>(
    store: &mut S,
    node_then_symbol: &S::Prepared,
    symbol_then_node: &S::Prepared,
    number_only: &S::Prepared,
    make: impl Fn() -> ryo_table::WordMap,
) -> Result<(), TableError> {
    let node = CellWord::from((3u64 << 32) | 1);
    let symbol = CellWord::from(1);
    let calls = std::cell::Cell::new(0);
    let counted = || { calls.set(calls.get()+1); make() };
    let check = |kind, word| {
        assert_eq!(kind, CellKind::Node);
        assert_eq!(word, node);
        Err(TableError::UnboundNode { node: word })
    };
    let first = fill_slot(store, node_then_symbol, &[&[node], &[symbol]])?;
    assert!(matches!(bind_slot(store, &first, true, counted, check),
                     Err(TableError::UnboundNode { node: bad }) if bad == node));
    assert_eq!(calls.get(), 0);
    let ordinary = fill_slot(store, number_only, &[&[node]])?;
    bind_slot(store, &ordinary, true, counted, check)?;
    assert_eq!(calls.get(), 0);
    let last = fill_slot(store, symbol_then_node, &[&[symbol], &[node]])?;
    for _ in 0..2 {
        assert!(matches!(bind_slot(store, &last, true, counted, check),
                         Err(TableError::UnboundNode { node: bad }) if bad == node));
        assert_eq!(calls.get(), 1);
    }
    Ok(())
}
