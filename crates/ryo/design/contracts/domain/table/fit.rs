// Compile probes of domain/table: its listed interface used the way the moved code uses it.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

use ryo_table::{
    ByteSpan, CarryNumbers, CellKind, CellWord, ColumnIndex, ColumnNumber, ColumnRead, Count, FileRenumbering, IndexKey,
    IndexSpare, InlineKey, KeyReach, MatchedRows, NO_SPAN, RowCount, RowHit, RowNumber, Shape, StoreFactory, TableError,
    TableFill, TableRead, TableWrite, Tables, WordMap, WordRenumbering, WorkerShare,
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
}

impl ProbeTable {
    fn of(shape: Shape, columns: Vec<Vec<CellWord>>) -> Self {
        let rows = RowCount(columns.first().map_or(0, Vec::len));
        let indexes = Arc::new(columns.iter().map(|_| OnceLock::new()).collect());
        Self { shape, columns: Arc::new(columns.into_iter().map(Arc::new).collect()), rows, indexes }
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
        self.cells.get(usize::try_from(row.0).unwrap_or(usize::MAX)).copied().unwrap_or_default()
    }
}

fn slot(n: u32) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

impl TableRead for ProbeTable {
    type Cursor<'c> = ProbeCursor<'c>;
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        ProbeCursor { cells: self.columns.get(slot(column.0)).map_or(&[][..], |c| c.as_slice()) }
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        self.shape.columns().get(slot(column.0)).map_or(CellKind::Number, |c| c.kind)
    }
    fn rows(&self) -> RowCount {
        self.rows
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.column(column).at(row)
    }
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>) {
        into.clear();
        into.extend_from_slice(self.rows_of(column, key).0);
    }
    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        let Some(once) = self.indexes.get(slot(column.0)) else {
            return MatchedRows(&[]);
        };
        let index = once.get_or_init(|| {
            let cursor = self.column(column);
            let mut spare = IndexSpare::default();
            ColumnIndex::build(self.rows, |row| IndexKey(cursor.at(row).0), &mut spare)
        });
        index.get(IndexKey(key.0))
    }
    fn find(&self, column: ColumnNumber, key: CellWord, mut hit: impl FnMut(RowNumber) -> RowHit) -> RowHit {
        for row in self.rows_of(column, key).0 {
            if hit(*row) == RowHit::Hit {
                return RowHit::Hit;
            }
        }
        RowHit::Miss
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
    fn kind(&self, column: ColumnNumber) -> CellKind {
        self.table.kind(column)
    }
    fn rows(&self) -> RowCount {
        self.table.rows()
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.table.cell(row, column)
    }
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>) {
        self.table.matching(column, key, into);
    }
    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        self.table.rows_of(column, key)
    }
    fn find(&self, column: ColumnNumber, key: CellWord, hit: impl FnMut(RowNumber) -> RowHit) -> RowHit {
        self.table.find(column, key, hit)
    }
}

/// A writer that keeps its columns and takes spares from the worker's pool (a `Mutex` the factory shares).
struct ProbeWriter {
    shape: Shape,
    columns: Vec<Vec<CellWord>>,
    pool: Arc<Mutex<Vec<Vec<CellWord>>>>,
}

impl TableWrite for ProbeWriter {
    type Table = ProbeTable;
    fn row(&mut self, cells: &[CellWord]) {
        self.columns.resize_with(cells.len().max(self.columns.len()), Vec::new);
        for (column, cell) in self.columns.iter_mut().zip(cells) {
            column.push(*cell);
        }
    }
    fn column(&mut self, cells: Vec<CellWord>) {
        self.columns.push(cells);
    }
    fn gather(&mut self, from: &impl TableRead, rows: &[RowNumber], columns: &[ColumnNumber]) {
        self.columns.resize_with(columns.len().max(self.columns.len()), Vec::new);
        for (into, column) in self.columns.iter_mut().zip(columns) {
            let cursor = from.column(*column);
            into.extend(rows.iter().map(|row| cursor.at(*row)));
        }
    }
    fn append(&mut self, from: &impl TableRead) {
        let width = self.shape.columns().len();
        self.columns.resize_with(width.max(self.columns.len()), Vec::new);
        for (number, into) in (0u32..).zip(self.columns.iter_mut()) {
            let cursor = from.column(ColumnNumber(number));
            into.extend((0..u32::try_from(from.rows().0).unwrap_or(u32::MAX)).map(|row| cursor.at(RowNumber(row))));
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
        self.pool.lock().map_or_else(|_| Vec::new(), |mut pool| pool.pop().unwrap_or_default())
    }
}

/// The step's prepared shape: a clone of the shared `Shape` (REQ-TABLE-07).
struct ProbePrepared {
    shape: Shape,
}

/// A worker's store as an adapter writes it: the pool shared with its factory behind `Arc<Mutex<..>>`
/// (mirrors `pub fn take_col(p: &mut ([Vec<Vec<u64>>; CLASSES], usize), n: usize) -> Vec<u64> {`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:192).
struct ProbeStore {
    pool: Arc<Mutex<Vec<Vec<CellWord>>>>,
}

impl ProbeStore {
    fn writer(&self, shape: &ProbePrepared) -> ProbeWriter {
        ProbeWriter { shape: shape.shape.clone(), columns: Vec::new(), pool: Arc::clone(&self.pool) }
    }
}

impl Tables for ProbeStore {
    type Table = ProbeTable;
    type Reader<'t> = ProbeReader<'t>;
    type Prepared = ProbePrepared;
    type Writer = ProbeWriter;
    type Filler = ProbeWriter;
    type Packed = ProbeTable;
    type Pieces<'t> = std::vec::IntoIter<ProbeReader<'t>>;
    type Answers = ProbeTable;
    type AnswerWriter = ProbeWriter;
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared {
        ProbePrepared { shape: shape.clone() }
    }
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t>
    where
        Self: 't,
    {
        ProbeReader { table }
    }
    fn write(&mut self, shape: &Self::Prepared, _room: RowCount) -> Self::Writer {
        self.writer(shape)
    }
    fn write_retained(&mut self, shape: &Self::Prepared, _room: RowCount) -> Self::Writer {
        self.writer(shape)
    }
    fn write_filled(&mut self, shape: &Self::Prepared, _room: RowCount) -> Self::Filler {
        self.writer(shape)
    }
    fn filled(&mut self, fill: Self::Filler, words: &WordMap) -> Result<Self::Table, TableError> {
        let shape = fill.shape.clone();
        if !fill.columns.is_empty() && fill.columns.len() != shape.columns().len() {
            return Err(TableError::WrongColumnCount {
                filled: Count(fill.columns.len()),
                shape: Count(shape.columns().len()),
            });
        }
        let columns = fill
            .columns
            .into_iter()
            .zip(shape.columns())
            .map(|(cells, column)| match column.kind {
                CellKind::Symbol => cells.into_iter().map(|cell| words.run_word(cell)).collect(),
                _ => cells,
            })
            .collect();
        Ok(ProbeTable::of(shape, columns))
    }
    fn distinct(&mut self, table: Self::Table) -> Self::Table {
        table
    }
    fn release(&mut self, table: Self::Table) {
        if let (Ok(columns), Ok(mut pool)) = (Arc::try_unwrap(table.columns), self.pool.lock()) {
            pool.extend(columns.into_iter().filter_map(|cells| Arc::try_unwrap(cells).ok()));
        }
    }
    fn pack<N: CarryNumbers>(
        &mut self,
        table: &Self::Table,
        home: CellWord,
        read: &[ColumnNumber],
        numbers: &mut N,
    ) -> Result<Self::Packed, TableError> {
        let file = numbers.file(home)?;
        let mut columns = Vec::new();
        for (number, column) in (0u32..).zip(table.shape.columns()) {
            let cells = table.column(ColumnNumber(number));
            let mut packed = Vec::with_capacity(table.rows.0);
            for row in 0..u32::try_from(table.rows.0).unwrap_or(u32::MAX) {
                let cell = cells.at(RowNumber(row));
                packed.push(match column.kind {
                    _ if !read.contains(&ColumnNumber(number)) => CellWord(u64::MAX),
                    CellKind::File => numbers.file(cell)?,
                    CellKind::Symbol => numbers.word(cell)?,
                    CellKind::Node => CellWord((file.0 << 32) | (cell.0 & 0xffff_ffff)),
                    _ => cell,
                });
            }
            columns.push(packed);
        }
        Ok(ProbeTable::of(table.shape.clone(), columns))
    }
    fn renumber(&mut self, packed: Self::Packed, files: FileRenumbering<'_>, words: WordRenumbering<'_>) -> Self::Packed {
        let through = |map: &[CellWord], cell: CellWord| {
            usize::try_from(cell.0).ok().and_then(|at| map.get(at)).copied().unwrap_or(cell)
        };
        let columns = packed
            .shape
            .columns()
            .iter()
            .zip(packed.columns.iter())
            .map(|(column, cells)| match column.kind {
                CellKind::File => cells.iter().map(|cell| through(files.0, *cell)).collect(),
                CellKind::Symbol => cells.iter().map(|cell| through(words.0, *cell)).collect(),
                _ => cells.to_vec(),
            })
            .collect();
        ProbeTable::of(packed.shape.clone(), columns)
    }
    fn population(&mut self, shape: &Self::Prepared, pieces: &[&Self::Packed]) -> Result<Self::Table, TableError> {
        let mut writer = self.writer(shape);
        for piece in pieces {
            if piece.shape != shape.shape {
                return Err(TableError::ShapesDiffer);
            }
            writer.append(*piece);
        }
        Ok(writer.finish())
    }
    fn pieces<'t>(&self, table: &'t Self::Table, _column: ColumnNumber, _key: CellWord) -> Self::Pieces<'t>
    where
        Self: 't,
    {
        vec![ProbeReader { table }].into_iter()
    }
    fn reach(&self, _table: &Self::Table, _column: ColumnNumber) -> KeyReach {
        KeyReach::EveryPiece
    }
    fn write_answers(&mut self, shape: &Self::Prepared, _room: RowCount) -> Self::AnswerWriter {
        self.writer(shape)
    }
}

/// The adapter's factory: one pool budget shared by every worker store (`Sync`); mirrors
/// `pub fn for_workers(workers: usize) -> Self {` @2a207464c:crates/ryo/crates/executor/src/finish.rs:175.
struct ProbeStores {
    pools: Arc<Mutex<HashMap<usize, Arc<Mutex<Vec<Vec<CellWord>>>>>>>,
}

impl StoreFactory for ProbeStores {
    type Store = ProbeStore;
    fn worker(&self, share: WorkerShare) -> Self::Store {
        let pool = self
            .pools
            .lock()
            .map(|mut pools| Arc::clone(pools.entry(share.0.0).or_default()))
            .unwrap_or_default();
        ProbeStore { pool }
    }
}

/// application/project's hand-over numbers (`FileHandover`) as an implementation of `CarryNumbers`: files and words
/// numbered on first sight in maps it owns (mirrors `pub fn file(&mut self, path: &str) -> u32 {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:274).
struct Handover {
    files: HashMap<CellWord, CellWord>,
    words: HashMap<CellWord, CellWord>,
    known: HashSet<CellWord>,
}

impl CarryNumbers for Handover {
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        if !self.known.contains(&file) {
            return Err(TableError::UnboundFile { file });
        }
        let next = CellWord(u64::try_from(self.files.len()).unwrap_or(u64::MAX));
        Ok(*self.files.entry(file).or_insert(next))
    }
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        let next = CellWord(u64::try_from(self.words.len()).unwrap_or(u64::MAX));
        Ok(*self.words.entry(word).or_insert(next))
    }
}

/// Finding 1 and ledger L5: the select kernel's keyed read borrows the table's index per driver row and gathers those rows,
/// no list filled (mirrors `Some(ix) => match ix.get(&key) {` @2a207464c:crates/ryo/crates/executor/src/finish/select_kernel.rs:970).
fn select_by_key<S: Tables>(store: &mut S, shape: &S::Prepared, table: &S::Table, column: ColumnNumber, keys: &[CellWord]) -> S::Table {
    let mut out = store.write(shape, RowCount(0));
    let reader = store.read(table);
    for key in keys {
        let rows = reader.rows_of(column, *key);
        out.gather(&reader, rows.0, &[column]);
    }
    out.finish()
}

/// Ledger L5 proof: the borrowed rows of a key.
fn first<R: TableRead>(r: &R, c: ColumnNumber, k: CellWord) -> usize {
    r.rows_of(c, k).0.len()
}

/// Finding 1 and ledger L5: a population's antijoin probe reads each piece in hand and stops at the first full-key hit
/// (mirrors `pub fn find(&self, col: usize, key: u64, mut hit: impl FnMut(usize) -> bool) -> bool {`
/// @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:288): `find` takes a closure that reads the same piece.
fn contains_keys<S: Tables>(store: &S, table: &S::Table, keys: [(ColumnNumber, CellWord); 2]) -> bool {
    let [(column, key), (second, other)] = keys;
    for piece in store.pieces(table, column, key) {
        let hit = piece.find(column, key, |row| if piece.cell(row, second) == other { RowHit::Hit } else { RowHit::Miss });
        if hit == RowHit::Hit {
            return true;
        }
    }
    false
}

/// Finding 3 and ledger L7 proof: the cross-file run hands the step's prepared shape; zero pieces still answer a table.
fn p<S: Tables>(s: &mut S, sh: &S::Prepared, k: &[&S::Packed]) -> Result<S::Table, TableError> {
    s.population(sh, k)
}

/// Finding 3: the step's population over the carried pieces, refused as build 139 refuses a schema that differs
/// (mirrors `if !input.agrees(&sc.names,&sc.tys) {` @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:78).
fn carried_input<S: Tables>(store: &mut S, step: &Shape, pieces: &[&S::Packed]) -> Result<S::Table, TableError> {
    let prepared = store.prepare(step);
    store.population(&prepared, pieces)
}

/// Finding 4 and ledger L8: `extend` carries the source's columns, then moves each computed column in whole
/// (mirrors `out.push_const_col(x, from.n);` @2a207464c:crates/ryo/crates/executor/src/finish.rs:2083); the writer is
/// also a `TableFill`, so the call names its trait.
fn extend<S: Tables>(store: &mut S, shape: &S::Prepared, from: &S::Table, value: CellWord) -> S::Table {
    let reader = store.read(from);
    let mut out = store.write(shape, reader.rows());
    out.append(&reader);
    TableWrite::column(&mut out, vec![value; reader.rows().0]);
    out.finish()
}

/// Ledger L8 proof: a whole column moved in.
fn w<W: TableWrite>(w: &mut W, c: Vec<CellWord>) {
    w.column(c)
}

/// Ledger L12 proof: the absent span beside its type.
const S: ByteSpan = NO_SPAN;

/// Ledger L34: operators' and the store's index over one or several columns, its buffers handed back to the worker's
/// spare (mirrors `pub fn index_of(t: &Table, cols: &[usize]) -> Index {`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:3928).
fn index_of<R: TableRead>(table: &R, columns: &[ColumnNumber], spare: &mut IndexSpare) -> ColumnIndex {
    if let [column] = columns {
        let cursor = table.column(*column);
        return ColumnIndex::build(table.rows(), |row| IndexKey(cursor.at(row).0), spare);
    }
    ColumnIndex::build(table.rows(), |row| ColumnIndex::key_of(columns.iter().map(|column| table.cell(row, *column))), spare)
}

/// Ledger L34 proof: an absent key answers the empty slice.
fn g(i: &ColumnIndex) -> usize {
    i.get(IndexKey(0)).0.len()
}

/// Ledger L34: an index built from keys a caller filled, read, then its buffers given back
/// (mirrors `pub fn from_keys(n: usize, keys: Vec<u64>, mut fill: Vec<u32>, mut order: Vec<(u64, u32)>) -> Index {`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:3854).
fn recycled(rows: RowCount, keys: Vec<IndexKey>, spare: &mut IndexSpare) -> usize {
    let index = ColumnIndex::from_keys(rows, keys, spare);
    let found = index.get(IndexKey(1)).0.len();
    index.give_back(spare);
    found
}

/// Ledger L35: the store's `distinct` of three or more columns keys a set by the row's inline key
/// (mirrors `seen.insert(inline_key::Key::of(&row));` @2a207464c:crates/ryo/crates/executor/src/finish.rs:3741).
fn distinct_rows<R: TableRead>(table: &R, width: u32) -> Vec<RowNumber> {
    let mut seen = HashSet::new();
    let mut kept = Vec::new();
    let mut row = Vec::new();
    for at in 0..u32::try_from(table.rows().0).unwrap_or(u32::MAX) {
        row.clear();
        row.extend((0..width).map(|column| table.cell(RowNumber(at), ColumnNumber(column))));
        if seen.insert(InlineKey::of(&row)) {
            kept.push(RowNumber(at));
        }
    }
    kept
}

/// Ledger L5, L7, L8 and the factory together: a worker store opened from the factory runs the moved calls.
fn worker_round(stores: &ProbeStores, step: &Shape, key: CellWord) -> Result<usize, TableError> {
    let mut store = stores.worker(WorkerShare(Count(1)));
    let prepared = store.prepare(step);
    let table = ProbeTable::of(step.clone(), vec![vec![key, key]]);
    let picked = select_by_key(&mut store, &prepared, &table, ColumnNumber(0), &[key]);
    let packed = store.pack(&picked, key, &[ColumnNumber(0)], &mut Handover {
        files: HashMap::new(),
        words: HashMap::new(),
        known: HashSet::from([key]),
    })?;
    let joined = carried_input(&mut store, step, &[&packed])?;
    let found = usize::from(contains_keys(&store, &joined, [(ColumnNumber(0), key), (ColumnNumber(0), key)]));
    Ok(found + first(&joined, ColumnNumber(0), key))
}

/// Ledger L71: the store's one-pass index over a lent column fills the spare's key list and hands it to `from_keys`, so
/// no key list is allocated per index (mirrors `let (mut keys, fill, order) = IX_SCRATCH.with(|b| std::mem::take(&mut *b.borrow_mut()));`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:3848).
fn build_column<R: TableRead>(table: &R, column: ColumnNumber, spare: &mut IndexSpare) -> ColumnIndex {
    let mut keys = spare.keys();
    let cursor = table.column(column);
    keys.extend((0..u32::try_from(table.rows().0).unwrap_or(u32::MAX)).map(|row| IndexKey(cursor.at(RowNumber(row)).0)));
    ColumnIndex::from_keys(table.rows(), keys, spare)
}
