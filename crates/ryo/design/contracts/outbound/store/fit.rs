// Compile probes of outbound/store: its listed interface used the way the moved code uses it.
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};

use ryo_measure::{Instruments, InstrumentsOff};
use ryo_store::{ColumnPool, ColumnPoolService, PackedTable, PoolColumns, PreparedShape, Store, Stores, WorkerTable};
use ryo_table::{
    CarryNumbers, CellKind, CellWord, ColumnIndex, ColumnNumber, ColumnRead, Count, IndexKey, IndexSpare, InlineKey,
    MatchedRows, RowCount, RowHit, RowNumber, Shape, StoreFactory, TableError, TableFill, TableRead, TableWrite, Tables,
    WorkerShare,
};

/// The test `ColumnPool` of tests.tsv:37 as an adapter writes it: the share and every kept column behind one
/// `Arc<Mutex<..>>`, so `Clone + Send + Sync` hold in safe Rust (mirrors
/// `pub fn take_col(p: &mut ([Vec<Vec<u64>>; CLASSES], usize), n: usize) -> Vec<u64> {`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:192).
#[derive(Clone, Default)]
struct CountingPool {
    /// The kept columns by room and the calls counted, shared by every clone of the pool.
    kept: Arc<Mutex<PoolBook>>,
}

/// What the counting pool keeps: the columns given back and one count per call.
#[derive(Default)]
struct PoolBook {
    /// The columns given back, cleared, room kept.
    columns: Vec<Vec<CellWord>>,
    /// The calls made, by name.
    calls: HashMap<&'static str, usize>,
}

/// The counting pool's share guard: restores nothing, counts its drop.
struct CountedShare {
    /// The book the drop counts in.
    book: Arc<Mutex<PoolBook>>,
}

impl Drop for CountedShare {
    fn drop(&mut self) {
        if let Ok(mut book) = self.book.lock() {
            *book.calls.entry("restore").or_default() += 1;
        }
    }
}

impl ColumnPool for CountingPool {
    type Share = CountedShare;
    fn share(&self, _share: WorkerShare) -> Self::Share {
        if let Ok(mut book) = self.kept.lock() {
            *book.calls.entry("share").or_default() += 1;
        }
        CountedShare { book: Arc::clone(&self.kept) }
    }
    fn list(&self, columns: Count) -> PoolColumns {
        if let Ok(mut book) = self.kept.lock() {
            *book.calls.entry("list").or_default() += 1;
        }
        PoolColumns(Vec::with_capacity(columns.0))
    }
    fn take(&self, room: RowCount, columns: Count, into: &mut PoolColumns) {
        if let Ok(mut book) = self.kept.lock() {
            *book.calls.entry("take").or_default() += 1;
            for _ in 0..columns.0 {
                let mut column = book.columns.pop().unwrap_or_default();
                column.reserve(room.0);
                into.0.push(column);
            }
        }
    }
    fn give(&self, columns: PoolColumns) {
        if let Ok(mut book) = self.kept.lock() {
            *book.calls.entry("give").or_default() += 1;
            book.columns.extend(columns.0.into_iter().map(|mut column| {
                column.clear();
                column
            }));
        }
    }
}

/// Finding 11 and ledger L7 proof on the store's own types: the cross-file run hands the step's prepared shape, so the
/// store can refuse a piece of another shape and answer zero pieces with the step's columns (mirrors
/// `if !input.agrees(&sc.names,&sc.tys) {` @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:78).
fn carried_input<P: ColumnPool, I: Instruments>(
    store: &mut Store<P, I>,
    step: &PreparedShape,
    pieces: &[&PackedTable],
) -> Result<WorkerTable<P, I>, TableError> {
    store.population(step, pieces)
}

/// Ledger L7 proof: the table listing's form, instantiated at the store.
fn p<S: Tables>(s: &mut S, sh: &S::Prepared, k: &[&S::Packed]) -> Result<S::Table, TableError> {
    s.population(sh, k)
}

/// Finding 5 and ledger L5 proof: `contains_keys` reads each piece in hand and stops at the first full-key hit through
/// the store's `find` (mirrors `self.find(rk[key], left.cols[lk[key]][row], |_, t, r| {`
/// @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:544).
fn contains_keys<P: ColumnPool, I: Instruments>(
    store: &Store<P, I>,
    right: &WorkerTable<P, I>,
    keys: &[(ColumnNumber, CellWord)],
) -> bool {
    let Some(&(column, key)) = keys.first() else {
        return false;
    };
    for piece in store.pieces(right, column, key) {
        let hit = piece.find(column, key, |row| {
            if keys.iter().all(|(other, word)| piece.cell(row, *other) == *word) { RowHit::Hit } else { RowHit::Miss }
        });
        if hit == RowHit::Hit {
            return true;
        }
    }
    false
}

/// Findings 6 and 9 and ledger L5 proof: the select kernel's keyed read borrows the rows of a key from the store's
/// reader and gathers them, no list filled (mirrors `Some(ix) => match ix.get(&key) {`
/// @2a207464c:crates/ryo/crates/executor/src/finish/select_kernel.rs:970).
fn select_by_key<P: ColumnPool, I: Instruments>(
    store: &mut Store<P, I>,
    shape: &PreparedShape,
    table: &WorkerTable<P, I>,
    column: ColumnNumber,
    keys: &[CellWord],
) -> WorkerTable<P, I> {
    let mut out = store.write(shape, RowCount(0));
    let reader = store.read(table);
    for key in keys {
        let rows: MatchedRows<'_> = reader.rows_of(column, *key);
        out.gather(&reader, rows.0, &[column]);
    }
    out.finish()
}

/// Ledger L5 proof, at the store's reader.
fn first<R: TableRead>(r: &R, c: ColumnNumber, k: CellWord) -> usize {
    r.rows_of(c, k).0.len()
}

/// Finding 8 and ledger L8: `extend` gathers the source's columns into the writer, takes the next column the writer
/// holds through `TableFill::take`, fills it and moves it in whole (mirrors `out.push_const_col(x, from.n);`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:2083).
fn extend<P: ColumnPool, I: Instruments>(
    store: &mut Store<P, I>,
    shape: &PreparedShape,
    from: &WorkerTable<P, I>,
    value: CellWord,
) -> WorkerTable<P, I> {
    let reader = store.read(from);
    let mut out = store.write(shape, reader.rows());
    out.append(&reader);
    let mut column = TableFill::take(&mut out);
    column.resize(reader.rows().0, value);
    TableWrite::column(&mut out, column);
    out.finish()
}

/// Ledger L8 proof, at the store's writer.
fn w<W: TableWrite>(w: &mut W, c: Vec<CellWord>) {
    w.column(c)
}

/// Ledger L34 proof.
fn g(i: &ColumnIndex) -> usize {
    i.get(IndexKey(0)).0.len()
}

/// Ledger L71 proof.
fn k(spare: &mut IndexSpare) -> usize {
    spare.keys().len()
}

/// What every table of one worker store shares through one `Rc`: the index spare (build 139's thread-local
/// `IX_SCRATCH`/`IX_KEPT`, finish.rs:3796-3797) and each packed block's postings (ledger L36: build 139's
/// `local_blocks`, one per block for the shard's life, closed_workers.rs:268).
#[derive(Default)]
struct WorkerRoom {
    /// The kept index buffers, lent to each index built on this store.
    spare: RefCell<IndexSpare>,
    /// Each packed block met on this store, by the address of its packed columns, with its postings.
    blocks: RefCell<HashMap<usize, Rc<PieceBlock>>>,
}

/// A packed block as one worker store reads it: the block's sendable columns and the postings made on its first
/// probe, kept for the store's life (mirrors `pub postings: RefCell<FxHashMap<usize, Posting>>,`
/// @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:164).
struct PieceBlock {
    /// The packed columns, shared with the `PackedTable` that crossed.
    columns: Arc<Vec<Vec<CellWord>>>,
    /// The rows of each probed column in key order.
    postings: RefCell<HashMap<ColumnNumber, Vec<RowNumber>>>,
}

impl WorkerRoom {
    /// Finding 4 and ledger L36: the block of a packed table on this store, made once and shared by every population
    /// the store makes over it (mirrors `let piece = local.entry(*id).or_insert_with(|| self.blocks[*id].local(schemas));`
    /// @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:258).
    fn block(&self, columns: &Arc<Vec<Vec<CellWord>>>) -> Rc<PieceBlock> {
        let address = Arc::as_ptr(columns) as usize;
        let mut blocks = self.blocks.borrow_mut();
        Rc::clone(blocks.entry(address).or_insert_with(|| {
            Rc::new(PieceBlock { columns: Arc::clone(columns), postings: RefCell::new(HashMap::new()) })
        }))
    }
}

/// A population's piece reader: a borrow of the store's block (so `Copy`).
#[derive(Clone, Copy)]
struct PieceReader<'t> {
    /// The block on this store.
    block: &'t PieceBlock,
    /// The block's rows.
    rows: RowCount,
}

/// A cursor over one packed column.
#[derive(Clone, Copy)]
struct PieceCursor<'c> {
    /// The column's cells.
    cells: &'c [CellWord],
}

impl ColumnRead for PieceCursor<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        self.cells.get(usize::try_from(row.0).unwrap_or(usize::MAX)).copied().unwrap_or_default()
    }
}

/// The slot of a column number.
fn slot(column: ColumnNumber) -> usize {
    usize::try_from(column.0).unwrap_or(usize::MAX)
}

impl TableRead for PieceReader<'_> {
    type Cursor<'c>
        = PieceCursor<'c>
    where
        Self: 'c;
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        PieceCursor { cells: self.block.columns.get(slot(column)).map_or(&[][..], Vec::as_slice) }
    }
    fn kind(&self, _column: ColumnNumber) -> CellKind {
        CellKind::Node
    }
    fn rows(&self) -> RowCount {
        self.rows
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.column(column).at(row)
    }
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>) {
        into.clear();
        self.find(column, key, |row| {
            into.push(row);
            RowHit::Miss
        });
    }
    fn rows_of(&self, _column: ColumnNumber, _key: CellWord) -> MatchedRows<'_> {
        MatchedRows(&[])
    }
    /// Finding 4 and 5, ledger L36: the block's postings are made on the first probe of a column and kept in the block
    /// for the store's life; the walk stops at the first row the closure answers `Hit` for (mirrors
    /// `let posting = indices.entry(col).or_insert_with(|| {`
    /// @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:307).
    fn find(&self, column: ColumnNumber, key: CellWord, mut hit: impl FnMut(RowNumber) -> RowHit) -> RowHit {
        let cursor = self.column(column);
        let mut postings = self.block.postings.borrow_mut();
        let posting = postings.entry(column).or_insert_with(|| {
            let mut rows: Vec<RowNumber> = (0..u32::try_from(self.rows.0).unwrap_or(u32::MAX)).map(RowNumber).collect();
            rows.sort_unstable_by_key(|row| (cursor.at(*row), *row));
            rows
        });
        let start = posting.partition_point(|row| cursor.at(*row) < key);
        for row in posting.iter().skip(start) {
            if cursor.at(*row) != key {
                break;
            }
            if hit(*row) == RowHit::Hit {
                return RowHit::Hit;
            }
        }
        RowHit::Miss
    }
}

/// Finding 3 and ledger L71: a computed or filled table's index over one column, built on the first keyed read through
/// `&self` from the store's spare (one pass into `IndexSpare::keys`, then `from_keys`) and kept with the table (mirrors
/// `pub fn build_column(n: usize, column: fact_view::Column<'_>) -> Index {`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:3847).
struct KeptIndexes {
    /// The store's room, shared by every table of the store.
    room: Rc<WorkerRoom>,
    /// The table's columns.
    columns: Vec<Vec<CellWord>>,
    /// One index slot per column, filled on the first ask.
    indexes: Vec<OnceCell<ColumnIndex>>,
}

impl KeptIndexes {
    /// The rows of a key, borrowed from the column's kept index.
    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        let (Some(once), Some(cells)) = (self.indexes.get(slot(column)), self.columns.get(slot(column))) else {
            return MatchedRows(&[]);
        };
        let index = once.get_or_init(|| {
            let mut spare = self.room.spare.borrow_mut();
            let mut keys = spare.keys();
            keys.extend(cells.iter().map(|cell| IndexKey(cell.0)));
            ColumnIndex::from_keys(RowCount(cells.len()), keys, &mut spare)
        });
        index.get(IndexKey(key.0))
    }
}

impl Drop for KeptIndexes {
    /// The kept indexes' buffers go back to the store's spare when the table goes (mirrors
    /// `pub fn recycle_index(mut r: Rc<Index>) {` @2a207464c:crates/ryo/crates/executor/src/finish.rs:3979).
    fn drop(&mut self) {
        let mut spare = self.room.spare.borrow_mut();
        for once in self.indexes.drain(..) {
            if let Some(index) = once.into_inner() {
                index.give_back(&mut spare);
            }
        }
    }
}

/// Note 11: a packed table's keyed read from `&self` on any thread: a `OnceLock` per column built with the table's
/// own spare, so the type stays `Send + Sync` (mirrors `pub struct CarriedBlock {`
/// @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:572).
struct PackedIndexes {
    /// The packed columns.
    columns: Vec<Vec<CellWord>>,
    /// One index slot per column, filled on the first ask.
    indexes: Vec<OnceLock<ColumnIndex>>,
}

impl PackedIndexes {
    /// The rows of a key, borrowed from the column's index.
    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        let (Some(once), Some(cells)) = (self.indexes.get(slot(column)), self.columns.get(slot(column))) else {
            return MatchedRows(&[]);
        };
        let index = once.get_or_init(|| {
            let mut spare = IndexSpare::default();
            let mut keys = spare.keys();
            keys.extend(cells.iter().map(|cell| IndexKey(cell.0)));
            ColumnIndex::from_keys(RowCount(cells.len()), keys, &mut spare)
        });
        index.get(IndexKey(key.0))
    }
}

/// Note 11: the packed form with its indexes crosses threads.
fn crosses<T: Send + Sync>() {}

/// Note 11 at the store's listed types.
fn packed_crosses() {
    crosses::<PackedIndexes>();
    crosses::<PackedTable>();
    crosses::<Stores<ColumnPoolService, InstrumentsOff>>();
}

/// Note 13: a writer bounded on the pool can give an unfinished table's columns back on drop (rustc E0367 needs the
/// bound on the struct; mirrors `impl Drop for Table {` @2a207464c:crates/ryo/crates/executor/src/finish.rs:209).
struct BoundWriter<P: ColumnPool> {
    /// The pool the columns came from.
    pool: P,
    /// The columns taken at `write`.
    columns: PoolColumns,
}

impl<P: ColumnPool> Drop for BoundWriter<P> {
    fn drop(&mut self) {
        self.pool.give(std::mem::take(&mut self.columns));
    }
}

/// Finding 2 and ledger L35: the store's `distinct` of three or more columns keys its set by the table's one
/// `InlineKey` (mirrors `seen.insert(inline_key::Key::of(&row));`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:3741).
fn distinct_rows<R: TableRead>(table: &R, width: u32) -> Vec<RowNumber> {
    let mut seen = std::collections::HashSet::new();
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

/// application/project's hand-over numbers as `pack` reads them (mirrors `pub fn file(&mut self, path: &str) -> u32 {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:274).
struct Handover {
    /// Files numbered on first sight.
    files: HashMap<CellWord, CellWord>,
}

impl CarryNumbers for Handover {
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        let next = CellWord(u64::try_from(self.files.len()).unwrap_or(u64::MAX));
        Ok(*self.files.entry(file).or_insert(next))
    }
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        Ok(word)
    }
}

/// The edge's composition and one worker's round over the store's listed calls: open, write, pack, population, keyed
/// reads (mirrors `let _budget = finish::PoolBudget::for_workers(workers);`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:194).
fn worker_round(step: &Shape, key: CellWord) -> Result<usize, TableError> {
    let stores = Stores::new(CountingPool::default(), InstrumentsOff::new());
    let mut store = stores.worker(WorkerShare(Count(1)));
    let prepared = store.prepare(step);
    let mut writer = store.write(&prepared, RowCount(1));
    writer.row(&[key]);
    let table = writer.finish();
    let picked = select_by_key(&mut store, &prepared, &table, ColumnNumber(0), &[key]);
    let packed = store.pack(&picked, key, &[ColumnNumber(0)], &mut Handover { files: HashMap::new() })?;
    let joined = carried_input(&mut store, &prepared, &[&packed])?;
    let again = p(&mut store, &prepared, &[&packed])?;
    let extended = extend(&mut store, &prepared, &joined, key);
    let found = usize::from(contains_keys(&store, &again, &[(ColumnNumber(0), key)]));
    let reader = store.read(&extended);
    let mut writer = store.write(&prepared, RowCount(0));
    w(&mut writer, vec![key]);
    store.release(writer.finish());
    Ok(found + first(&reader, ColumnNumber(0), key) + distinct_rows(&reader, 1).len())
}
