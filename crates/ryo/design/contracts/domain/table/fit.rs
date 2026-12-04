// Compile probes of domain/table: its listed interface used the way the moved code uses it.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

use ryo_table::{
    ByteSpan, CarryNumbers, CellKind, CellWord, ColumnIndex, ColumnNumber, ColumnRead, Count, IndexKey, IndexSpare,
    InlineKey, MatchedRows, NO_SPAN, RowCount, RowHit, RowNumber, Shape, StoreFactory, TableError, TableFill,
    TableRead, TableWrite, Tables, WorkerShare,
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

impl TableRead for ProbeTable {
    type Cursor<'c> = ProbeCursor<'c>;
    fn width(&self) -> Count {
        Count::from(self.shape.columns().len())
    }
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        ProbeCursor {
            cells: self
                .columns
                .get(slot(u32::from(column)))
                .map_or(&[][..], |c| c.as_slice()),
        }
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        self.shape
            .columns()
            .get(slot(u32::from(column)))
            .map_or(CellKind::Number, |c| c.kind)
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
        let Some(once) = self.indexes.get(slot(u32::from(column))) else {
            return MatchedRows(&[]);
        };
        let index = once.get_or_init(|| {
            let cursor = self.column(column);
            let mut spare = self.spare.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            ColumnIndex::build(self.rows, |row| IndexKey::from(u64::from(cursor.at(row))), &mut spare)
        });
        index.get(IndexKey::from(u64::from(key)))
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
    fn width(&self) -> Count {
        self.table.width()
    }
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
        self.columns
            .resize_with(columns.len().max(self.columns.len()), Vec::new);
        for (into, column) in self.columns.iter_mut().zip(columns) {
            let cursor = from.column(*column);
            into.extend(rows.iter().map(|row| cursor.at(*row)));
        }
    }
    fn append(&mut self, from: &impl TableRead) {
        let width = usize::from(from.width());
        self.columns.resize_with(width.max(self.columns.len()), Vec::new);
        for (number, into) in (0u32..).zip(self.columns[..width].iter_mut()) {
            let cursor = from.column(ColumnNumber::from(number));
            into.extend(
                (0..u32::try_from(usize::from(from.rows())).unwrap_or(u32::MAX))
                    .map(|row| cursor.at(RowNumber::from(row))),
            );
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
        self.pool
            .lock()
            .map_or_else(|_| Vec::new(), |mut pool| pool.pop().unwrap_or_default())
    }
}

/// Translate source paths and spellings in the destination world (frontier.rs:320,370-391).
struct TransferMapper<'s> {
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
        let id = CellWord::from(u64::try_from(self.files.len()).map_err(|_| TableError::UnboundFile { file })?);
        self.files.insert(path.clone(), id);
        Ok(id)
    }
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        if word == self.source_absent {
            return self.destination_absent.ok_or(TableError::MissingPublicNull);
        }
        let text = usize::try_from(u64::from(word))
            .ok()
            .and_then(|i| self.source_words.get(i))
            .ok_or(TableError::UnboundWord { word })?;
        if let Some(existing) = self.words.get(text) {
            return Ok(*existing);
        }
        let id = CellWord::from(u64::try_from(self.words.len()).map_err(|_| TableError::UnboundWord { word })?);
        self.words.insert(text.clone(), id);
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
fn contains_keys<S: Tables>(store: &S, table: &S::Table, keys: [(ColumnNumber, CellWord); 2]) -> bool {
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
fn prepared_population<S: Tables>(s: &mut S, sh: &S::Prepared, k: &[&S::Packed]) -> Result<S::Table, TableError> {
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
    TableWrite::column(&mut out, vec![value; usize::from(reader.rows())]);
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
fn index_of<R: TableRead>(table: &R, columns: &[ColumnNumber], spare: &mut IndexSpare) -> ColumnIndex {
    if let [column] = columns {
        let cursor = table.column(*column);
        return ColumnIndex::build(table.rows(), |row| IndexKey::from(u64::from(cursor.at(row))), spare);
    }
    ColumnIndex::build(
        table.rows(),
        |row| ColumnIndex::key_of(columns.iter().map(|column| table.cell(row, *column))),
        spare,
    )
}

/// Read the posting length for key zero (finish.rs:3901-3911); callers can supply an index containing zero.
fn zero_key_postings(i: &ColumnIndex) -> usize {
    i.get(IndexKey::from(0)).0.len()
}

/// Ledger L34: an index built from keys a caller filled, read, then its buffers given back
/// (mirrors `pub fn from_keys(n: usize, keys: Vec<u64>, mut fill: Vec<u32>, mut order: Vec<(u64, u32)>) -> Index {`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:3854).
fn recycled(rows: RowCount, keys: Vec<IndexKey>, spare: &mut IndexSpare) -> usize {
    let index = ColumnIndex::from_keys(rows, keys, spare);
    let found = index.get(IndexKey::from(1)).0.len();
    index.give_back(spare);
    found
}

/// Ledger L35: the store's `distinct` of three or more columns keys a set by the row's inline key
/// (mirrors `seen.insert(inline_key::Key::of(&row));` @2a207464c:crates/ryo/crates/executor/src/finish.rs:3741).
fn distinct_rows<R: TableRead>(table: &R, width: u32) -> Vec<RowNumber> {
    let mut seen = HashSet::new();
    let mut kept = Vec::new();
    let mut row = Vec::new();
    for at in 0..u32::try_from(usize::from(table.rows())).unwrap_or(u32::MAX) {
        row.clear();
        row.extend((0..width).map(|column| table.cell(RowNumber::from(at), ColumnNumber::from(column))));
        if !seen.contains(row.as_slice()) {
            seen.insert(InlineKey::of(&row));
            kept.push(RowNumber::from(at));
        }
    }
    kept
}

/// Ledger L5, L7, L8 and the factory together: a worker store runs select and carry calls (frontier.rs:320-391).
fn worker_round<F: StoreFactory>(
    stores: &F,
    step: &Shape,
    key: CellWord,
    mapper: &mut impl CarryNumbers,
) -> Result<usize, TableError> {
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let prepared = store.prepare(step);
    let mut writer = store.write(&prepared, RowCount::from(2));
    writer.row(&[key]);
    writer.row(&[key]);
    let table = writer.finish();
    let picked = select_by_key(&mut store, &prepared, &table, ColumnNumber::from(0), &[key]);
    let packed = store.pack(&picked, CellWord::from(0), &[ColumnNumber::from(0)], mapper)?;
    let joined = carried_input(&mut store, step, &[&packed])?;
    let reader = store.read(&joined);
    let found = usize::from(contains_keys(&store, &joined, [(ColumnNumber::from(0), key); 2]));
    Ok(found + posting_count(&reader, ColumnNumber::from(0), key))
}

/// Ledger L71: the store's one-pass index over a lent column fills the spare's key list and hands it to `from_keys`, so
/// a fitting warm request reuses its retained key list (mirrors `let (mut keys, fill, order) = IX_SCRATCH.with(|b| std::mem::take(&mut *b.borrow_mut()));`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:3848).
fn build_column<R: TableRead>(table: &R, column: ColumnNumber, spare: &mut IndexSpare) -> ColumnIndex {
    let mut keys = spare.keys();
    let cursor = table.column(column);
    keys.extend(
        (0..u32::try_from(usize::from(table.rows())).unwrap_or(u32::MAX))
            .map(|row| IndexKey::from(u64::from(cursor.at(RowNumber::from(row))))),
    );
    ColumnIndex::from_keys(table.rows(), keys, spare)
}

/// Findings 1 and 14: exercise one-to-three append and read all cells (finish.rs:2072-2089).
#[test]
fn append_three_columns() {
    let columns: Vec<_> = ["one", "two", "three"]
        .into_iter()
        .map(|name| ryo_table::ShapeColumn {
            name: ryo_table::ColumnName(name.into()),
            kind: CellKind::Number,
        })
        .collect();
    let source = ProbeTable::of(Shape::from(columns[..1].to_vec()), vec![vec![CellWord::from(1)]]);
    let mut writer = ProbeWriter {
        shape: Shape::from(columns),
        columns: vec![],
        pool: Arc::default(),
    };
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
    let mut groups = HashMap::from([(InlineKey::of(&cells), 1_usize)]);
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

/// Findings 3 and 27: observe selected pieces and separate counter origins (population.rs:511-517; spike table_store.rs:15).
fn selected(
    s: &ryo_table::CountingStore,
    table: &ryo_table::CountingTable,
    c: ColumnNumber,
    key: CellWord,
) -> (Vec<RowCount>, [Count; 4]) {
    let sizes = s.pieces(table, c, key).map(|piece| piece.rows()).collect();
    let counts = s.crossings();
    (
        sizes,
        [counts.fact_cell, counts.fact_at, counts.owned_cell, counts.owned_at],
    )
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
fn publish<S: Tables>(store: &mut S, shape: &S::Prepared, words: Vec<CellWord>, raw: u32) -> S::Answers {
    use ryo_table::AnswerWrite;
    let mut writer = store.write_answers(shape, RowCount::from(1));
    let place = ryo_table::AnswerLocation {
        line: ryo_table::Half::from(raw),
        column: ryo_table::Half::from(1),
    };
    writer.answer(words.into_boxed_slice(), place);
    writer.finish()
}

/// Read distinct keys and compare the actual populations for repeat admission (population.rs:430-448).
fn repeat<S: Tables>(
    store: &S,
    a: &S::Table,
    b: &S::Table,
    col: ColumnNumber,
) -> (Vec<CellWord>, Count, ryo_table::PopulationEquality) {
    let mut keys = vec![];
    store.each_key(a, col, |key| keys.push(key));
    (keys, store.cells(a), store.same_rows(a, b))
}

/// Bind reserved words using the public root type (packet.rs:117-119).
fn reserved(absent: CellWord, file: CellWord, run: CellWord) -> CellWord {
    let mut reserved = ryo_table::ReservedWords::new(absent);
    reserved.reserve(file, run);
    ryo_table::WordMap::new(ryo_table::WordRenumbering(&[]), reserved).run_word(file)
}

/// File byte endpoints use one Offset type (relations/types.rs:166-173).
fn file_span() -> ByteSpan {
    ByteSpan {
        start: 1_u32.into(),
        end: 3_u32.into(),
    }
}

/// Bind after provider return; opening a fill needs no borrow of the map (packet.rs:93,104-120,231-240).
fn fill_slot<S: Tables>(
    store: &mut S,
    step: &S::Prepared,
    source: &[CellWord],
    bind: impl FnOnce() -> ryo_table::WordMap,
) -> Result<S::Table, TableError> {
    let mut filler = store.write_filled(step, RowCount::from(source.len()));
    let mut payload = filler.take();
    payload.extend_from_slice(source);
    filler.column(payload);
    store.filled(filler, &bind())
}

/// Submit retained ordinals to pack and receive into the coordinator’s numbering (frontier.rs:320-391).
fn transfer<S: Tables>(
    store: &mut S,
    table: &S::Table,
    home: CellWord,
    width: usize,
    needed: &[bool],
    numbers: &mut impl CarryNumbers,
    files: &[CellWord],
    words: &[CellWord],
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
        paths: &[],
        source_words: &[],
        files: &mut HashMap::new(),
        words: &mut HashMap::new(),
        source_absent: absent,
        destination_absent: None,
    };
    assert_eq!(mapper.word(absent), Err(TableError::MissingPublicNull));
    let unknown = CellWord::from(13);
    assert_eq!(mapper.word(unknown), Err(TableError::UnboundWord { word: unknown }));
    mapper.destination_absent = Some(CellWord::from(71));
    assert_eq!(mapper.word(absent), Ok(CellWord::from(71)));
}

/// Finding 14: integer byte constructors and reciprocal conversions used by constant fixtures (relations/types.rs:23-59).
const fn fixture_coordinates() -> (
    ryo_table::Position,
    ryo_table::Offset,
    ryo_table::Half,
    ryo_table::NameText<'static>,
) {
    (
        ryo_table::Position::from_le_bytes(2_u32.to_le_bytes()),
        ryo_table::Offset::from_le_bytes(3_u32.to_le_bytes()),
        ryo_table::Half::from_le_bytes(4_u32.to_le_bytes()),
        ryo_table::NameText::literal(b"column"),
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
struct ProbeStores {
    inner: ryo_table::CountingStore,
}

impl StoreFactory for ProbeStores {
    type Store = ryo_table::CountingStore;
    fn worker(&self, share: WorkerShare) -> Self::Store {
        self.inner.worker(share)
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
        paths: &'a [String],
        words: &'a [String],
        absent: CellWord,
        destination_absent: Option<CellWord>,
    ) -> impl CarryNumbers + 'a {
        TransferMapper {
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
    paths: &[String],
    words: &[String],
    absent: CellWord,
) -> Result<S::Packed, TableError> {
    let packed = {
        let mut mapper = sink.numbers(paths, words, absent, Some(absent));
        store.pack(table, home, retained, &mut mapper)?
    };
    let index = usize::try_from(u64::from(home)).map_err(|_| TableError::UnboundFile { file: home })?;
    assert!(sink.files.contains_key(&paths[index]));
    Ok(packed)
}
