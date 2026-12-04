// Compile probes of outbound/store: its listed interface used the way the moved code uses it.
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};

use ryo_measure::{Instruments, InstrumentsOff};
use ryo_measure::instruments::fixtures::recording_instruments::service::RecordingInstruments;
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
        PoolColumns(Vec::with_capacity(usize::from(columns)))
    }
    fn take(&self, room: RowCount, columns: Count, into: &mut PoolColumns) {
        if let Ok(mut book) = self.kept.lock() {
            *book.calls.entry("take").or_default() += 1;
            for _ in 0..usize::from(columns) {
                let mut column = book.columns.pop().unwrap_or_default();
                column.reserve(usize::from(room));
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

/// Prepared-step argument (finish/session.rs:78, input.agrees(&sc.names,&sc.tys)).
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

/// Borrowed hit rows (L5): the select kernel's keyed read borrows the rows of a key from the store's
/// reader and gathers them, no list filled (mirrors `Some(ix) => match ix.get(&key) {`
/// @2a207464c:crates/ryo/crates/executor/src/finish/select_kernel.rs:970).
fn select_by_key<P: ColumnPool, I: Instruments>(
    store: &mut Store<P, I>,
    shape: &PreparedShape,
    table: &WorkerTable<P, I>,
    column: ColumnNumber,
    keys: &[CellWord],
) -> WorkerTable<P, I> {
    let mut out = store.write(shape, RowCount::from(0));
    let reader = store.read(table);
    for key in keys {
        let rows: MatchedRows<'_> = reader.rows_of(column, *key);
        out.gather(&reader, rows.0, &[column]);
    }
    out.finish()
}

/// Borrow the hit list as in finish/select_kernel.rs:970, ix.get(&key).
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
    column.resize(usize::from(reader.rows()), value);
    TableWrite::column(&mut out, column);
    out.finish()
}

/// Adopt a tail as in finish.rs:2263, out.cols.push(col).
fn w<W: TableWrite>(w: &mut W, c: Vec<CellWord>) {
    w.column(c)
}

/// Borrow a posting as in finish.rs:3901, get(&self, k: &u64).
fn g(i: &ColumnIndex) -> usize {
    i.get(IndexKey::from(0)).0.len()
}

/// Acquire reusable key space for from_keys (finish.rs:3854, keys: Vec<u64>).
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
    /// Stable hit lists lent through rows_of.
    hits: OnceCell<Vec<OnceCell<ColumnIndex>>>,
}

impl PieceBlock {
    /// Borrow a stable posting for the specified key (finish.rs:3901).
    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        let Some(cells) = self.columns.get(slot(column)) else { return MatchedRows(&[]) };
        let slots = self.hits.get_or_init(|| (0..self.columns.len()).map(|_| OnceCell::new()).collect());
        let index = slots[slot(column)].get_or_init(|| {
            let mut spare = IndexSpare::default();
            let mut keys = spare.keys();
            keys.extend(cells.iter().map(|word| IndexKey::from(u64::from(*word))));
            ColumnIndex::from_keys(RowCount::from(cells.len()), keys, &mut spare)
        });
        index.get(IndexKey::from(u64::from(key)))
    }
}

impl WorkerRoom {
    /// Finding 4 and ledger L36: the block of a packed table on this store, made once and shared by every population
    /// the store makes over it (mirrors `let piece = local.entry(*id).or_insert_with(|| self.blocks[*id].local(schemas));`
    /// @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:258).
    fn block(&self, columns: &Arc<Vec<Vec<CellWord>>>) -> Rc<PieceBlock> {
        let address = Arc::as_ptr(columns) as usize;
        let mut blocks = self.blocks.borrow_mut();
        Rc::clone(blocks.entry(address).or_insert_with(|| {
            Rc::new(PieceBlock { columns: Arc::clone(columns), postings: RefCell::new(HashMap::new()), hits: OnceCell::new() })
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
        self.cells.get(usize::try_from(u32::from(row)).unwrap_or(usize::MAX)).copied().unwrap_or_default()
    }
}

/// The slot of a column number.
fn slot(column: ColumnNumber) -> usize {
    usize::try_from(u32::from(column)).unwrap_or(usize::MAX)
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
    fn width(&self) -> Count {
        Count::from(self.block.columns.len())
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
    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        self.block.rows_of(column, key)
    }
    /// Sorted-posting branch only (population.rs:307-314): the block's postings are made on the first probe of a column and kept in the block
    /// for the store's life; the walk stops at the first row the closure answers `Hit` for (mirrors
    /// `let posting = indices.entry(col).or_insert_with(|| {`
    /// @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:307).
    fn find(&self, column: ColumnNumber, key: CellWord, mut hit: impl FnMut(RowNumber) -> RowHit) -> RowHit {
        let cursor = self.column(column);
        let mut postings = self.block.postings.borrow_mut();
        let posting = postings.entry(column).or_insert_with(|| {
            let mut rows: Vec<RowNumber> = (0..u32::try_from(usize::from(self.rows)).unwrap_or(u32::MAX)).map(RowNumber::from).collect();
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
            keys.extend(cells.iter().map(|cell| IndexKey::from(u64::from(*cell))));
            ColumnIndex::from_keys(RowCount::from(cells.len()), keys, &mut spare)
        });
        index.get(IndexKey::from(u64::from(key)))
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

/// A packed table allocates synchronized index slots only on its first keyed read, with temporary build scratch.
/// The type stays `Send + Sync` (mirrors `pub struct CarriedBlock {`
/// @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:572).
struct PackedIndexes {
    /// The packed columns.
    columns: Vec<Vec<CellWord>>,
    /// One index slot per column, filled on the first ask.
    indexes: OnceLock<Vec<OnceLock<ColumnIndex>>>,
}

impl PackedIndexes {
    /// The rows of a key, borrowed from the column's index.
    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        let Some(cells) = self.columns.get(slot(column)) else { return MatchedRows(&[]) };
        let indexes = self.indexes.get_or_init(|| (0..self.columns.len()).map(|_| OnceLock::new()).collect());
        let Some(once) = indexes.get(slot(column)) else {
            return MatchedRows(&[]);
        };
        let index = once.get_or_init(|| {
            let mut spare = IndexSpare::default();
            let mut keys = spare.keys();
            keys.extend(cells.iter().map(|cell| IndexKey::from(u64::from(*cell))));
            ColumnIndex::from_keys(RowCount::from(cells.len()), keys, &mut spare)
        });
        index.get(IndexKey::from(u64::from(key)))
    }
}

/// Note 11: the packed form with its indexes crosses threads.
fn crosses<T: Send + Sync>() {}

/// Note 11 at the store's listed types.
fn packed_crosses() {
    crosses::<PackedIndexes>();
    crosses::<PackedTable>();
    crosses::<ryo_store::AnswerRows>();
    crosses::<Stores<ColumnPoolService, InstrumentsOff>>();
}

/// Note 13: a writer bounded on the pool can give an unfinished table's columns back on drop (rustc E0367 needs the
/// bound on the struct; mirrors `impl Drop for Table {` @2a207464c:crates/ryo/crates/executor/src/finish.rs:209).
struct BoundWriter<P: ColumnPool> {
    /// The pool the columns came from.
    pool: P,
    /// The columns acquired while filling the copied prefix.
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
fn distinct_rows<R: TableRead>(table: &R) -> Vec<RowNumber> {
    let width = u32::try_from(usize::from(table.width())).unwrap_or(u32::MAX);
    let mut seen = std::collections::HashSet::new();
    let mut kept = Vec::new();
    let mut row = Vec::new();
    for at in 0..u32::try_from(usize::from(table.rows())).unwrap_or(u32::MAX) {
        row.clear();
        row.extend((0..width).map(|column| table.cell(RowNumber::from(at), ColumnNumber::from(column))));
        if !seen.contains(&row[..]) {
            let key = InlineKey::of(&row);
            let cells: &[CellWord] = core::borrow::Borrow::borrow(&key);
            assert_eq!(cells, &row[..]);
            seen.insert(key);
            kept.push(RowNumber::from(at));
        }
    }
    kept
}

/// The edge's composition and one worker's round over the store's listed calls: open, write, pack, population, keyed
/// reads (mirrors `let _budget = finish::PoolBudget::for_workers(shards.len());`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:194).
fn worker_round(step: &Shape, wider: &Shape, key: CellWord, mapper: &mut impl CarryNumbers) -> Result<usize, TableError> {
    let stores = Stores::new(CountingPool::default(), InstrumentsOff::new());
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let prepared = store.prepare(step);
    let mut writer = store.write(&prepared, RowCount::from(1));
    writer.row(&[key]);
    let table = writer.finish();
    let picked = select_by_key(&mut store, &prepared, &table, ColumnNumber::from(0), &[key]);
    let packed = store.pack(&picked, key, &[ColumnNumber::from(0)], mapper)?;
    let joined = carried_input(&mut store, &prepared, &[&packed])?;
    let again = p(&mut store, &prepared, &[&packed])?;
    let wider = store.prepare(wider);
    let extended = extend(&mut store, &wider, &joined, key);
    let found = usize::from(contains_keys(&store, &again, &[(ColumnNumber::from(0), key)]));
    let reader = store.read(&extended);
    let mut writer = store.write(&prepared, RowCount::from(0));
    w(&mut writer, vec![key]);
    store.release(writer.finish());
    Ok(found + first(&reader, ColumnNumber::from(0), key) + distinct_rows(&reader).len())
}

/// Pack must propagate a missing reserved mapping before coordinator renumbering (frontier.rs:377-379).
/// The input is a nonempty table whose observed Symbol column contains the source absent ID.
fn missing_absent<S: Tables>(store: &mut S, input: &S::Table, symbol: ColumnNumber, home: CellWord) {
    /// A source file with a valid home but no public absent mapping.
    struct MissingAbsent {
        /// The source home that this mapper can resolve.
        home: CellWord,
    }
    impl CarryNumbers for MissingAbsent {
        fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
            if file == self.home { Ok(CellWord::from(0)) } else { Err(TableError::UnboundFile { file }) }
        }
        fn word(&mut self, _: CellWord) -> Result<CellWord, TableError> {
            Err(TableError::MissingPublicNull)
        }
    }
    assert!(matches!(store.pack(input, home, &[symbol], &mut MissingAbsent { home }), Err(TableError::MissingPublicNull)));
}

/// The returned schema fault carries both original descriptions (population.rs:398-403, session.rs:77-80).
fn provider_fault<S: Tables>(store: &mut S, step: &S::Prepared, left: &S::Packed, right: &S::Packed)
    -> Result<(), TableError>
{
    match store.population(step, &[left, right]) {
        Err(TableError::ProviderShapesDiffer { existing, incoming }) => Err(TableError::ProviderShapesDiffer { existing, incoming }),
        Err(error) => Err(error),
        Ok(_) => Ok(()),
    }
}

/// A language fills the relation spare, then the caller binds and passes the snapshot (packet.rs:103-120,231-240).
fn finish_slot<S: Tables>(store: &mut S, shape: &S::Prepared, word: CellWord, bind: impl FnOnce() -> ryo_table::WordMap)
    -> Result<S::Table, TableError>
{
    let mut filler = store.write_filled(shape, RowCount::from(1));
    let mut column = filler.take();
    column.push(word);
    filler.column(column);
    let snapshot = bind();
    store.filled(filler, &snapshot)
}

/// A table with a one-column source can fill a three-column destination (finish.rs:2256-2263).
fn append_tails<S: Tables>(store: &mut S, wider: &S::Prepared, source: &S::Table, tails: [Vec<CellWord>; 2]) -> S::Table {
    let reader = store.read(source);
    assert_eq!(usize::from(reader.width()), 1);
    let mut writer = store.write(wider, reader.rows());
    writer.append(&reader);
    for tail in tails {
        TableWrite::column(&mut writer, tail);
    }
    let table = writer.finish();
    assert_eq!(usize::from(store.read(&table).width()), 3);
    table
}

/// Compare retained inputs and charge the original saturated cost (population.rs:430-448).
fn repeat<S: Tables>(store: &S, a: &S::Table, b: &S::Table) -> (ryo_table::PopulationEquality, Count) {
    (store.same_rows(a, b), store.cells(a))
}

/// Finish typing directly into the published row (finish/answer.rs:333-337).
fn publish(writer: &mut ryo_store::AnswerRowsWriter, words: Vec<CellWord>, line: u32, col: u32) {
    let place = ryo_table::AnswerLocation { line: ryo_table::Half::from(line), column: ryo_table::Half::from(col) };
    ryo_table::AnswerWrite::answer(writer, words.into_boxed_slice(), place);
}

/// Collect distinct left keys before probing the right side (finish/antijoin_kernel.rs:129-138).
fn left_keys<S: Tables>(store: &S, left: &S::Table, col: ColumnNumber, keys: &mut Vec<CellWord>) {
    keys.clear();
    store.each_key(left, col, |key| keys.push(key));
}

/// Multi-column pool batch (finish.rs:231-235): record the point, verify its event and read the fixture crossing.
fn recorded(shape: &Shape, row: &[CellWord], fixture: &ryo_table::tables::fixtures::store::CountingStore) -> Count {
    const TAKE: ryo_measure::PointName = ryo_measure::PointName::literal(b"store.pool.take");
    let kit = RecordingInstruments::new();
    let factory = Stores::new(ColumnPoolService::new(), kit.clone());
    let mut store = factory.worker(WorkerShare(Count::from(1)));
    let prepared = store.prepare(shape);
    let mut writer = store.write(&prepared, RowCount::from(1));
    writer.row(row);
    store.release(writer.finish());
    let point: ryo_measure::PointName = ryo_store::StorePoint::PoolTake.into();
    assert_eq!(point, TAKE);
    ryo_measure::reports_every_point(&kit.events(), &[point]);
    fixture.crossings().fact_cell
}

/// Diagnostic context and the reserved map input (finish.rs:277; reader_run/packet.rs:104-120).
fn contexts(name: ryo_table::ColumnName, shape: Shape, absent: CellWord) -> (TableError, ryo_table::ReservedWords) {
    (TableError::NoSuchColumn { name, shape }, ryo_table::ReservedWords::new(absent))
}
