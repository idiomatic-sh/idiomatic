// Compile probes of outbound/store: its listed interface used the way the moved code uses it.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ryo_measure::Instruments;
use ryo_measure::instruments::types::{OutcomeName, PointName, RowsIn, RowsOut};
use ryo_store::domain::column_pool::{interface::ColumnPool, types::PoolColumns};
use ryo_store::{ColumnPoolService, PackedTable, PreparedShape, Store, Stores, WorkerTable};
use ryo_table::{
    CarryNumbers, CellKind, CellWord, ColumnNumber, Count, StoredRead,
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
    columns: PoolColumns,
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
        PoolColumns::with_capacity(columns)
    }
    fn take(&self, room: RowCount, columns: Count, into: &mut PoolColumns) {
        if let Ok(mut book) = self.kept.lock() {
            *book.calls.entry("take").or_default() += 1;
            into.take_from(&mut book.columns, room, columns);
        }
    }
    fn give(&self, columns: PoolColumns) {
        if let Ok(mut book) = self.kept.lock() {
            *book.calls.entry("give").or_default() += 1;
            book.columns = columns;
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
    let mut out = store.write_prefix(shape, reader.rows(), reader.width());
    out.append(&reader);
    let mut column = TableFill::take(&mut out);
    column.extend(std::iter::repeat_n(value, usize::from(reader.rows())));
    TableWrite::column(&mut out, column);
    out.finish()
}

/// Adopt a tail as in finish.rs:2263, out.cols.push(col).
fn w<W: TableWrite>(w: &mut W, cells: impl Iterator<Item = CellWord>) {
    w.column(cells.collect())
}

/// Require the thread-safe handoff used by packed blocks and answers in finish/population.rs:572-576.
fn crosses<T: Send + Sync>() {}

/// Note 11 at the store's listed types.
fn packed_crosses() {

    crosses::<PackedTable>();
    crosses::<ryo_store::AnswerRows>();
    crosses::<Stores<ColumnPoolService<LocalInstruments>, LocalInstruments>>();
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

/// The edge's composition and one worker's round over the store's listed calls: open, write, pack, population, keyed
/// reads (mirrors `let _budget = finish::PoolBudget::for_workers(shards.len());`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:194).
fn worker_round(step: &Shape, wider: &Shape, key: CellWord, mapper: &mut impl CarryNumbers) -> Result<usize, TableError> {
    let stores = Stores::new(CountingPool::default(), LocalInstruments::default());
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
    w(&mut writer, std::iter::once(key));
    store.release(writer.finish());
    let distinct = store.distinct(extended.clone());
    Ok(found + first(&reader, ColumnNumber::from(0), key) + usize::from(store.read(&distinct).rows()))
}

/// Transfer files in encounter order and resolve the source absent identity separately (frontier.rs:356,378).
struct Transfer<'a> {
    /// Names from the source world.
    source: &'a [&'a str],
    /// Destination numbers are positions in this ordered list.
    paths: Vec<&'a str>,
    /// Source absent word and its optional destination identity.
    absent: (CellWord, Destination),
}

/// Destination reserved identity at pack time.
enum Destination {
    /// Destination has no public null mapping.
    Missing,
    /// The mapped public null word.
    Known(CellWord),
}

impl CarryNumbers for Transfer<'_> {
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        let path = usize::try_from(u64::from(file)).ok().and_then(|i| self.source.get(i))
            .ok_or(TableError::UnboundFile { file })?;
        let index = self.paths.iter().position(|p| p == path).unwrap_or_else(|| {
            self.paths.push(path);
            self.paths.len() - 1
        });
        Ok(CellWord::from(index as u64))
    }
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        if word != self.absent.0 { return Ok(word); }
        match self.absent.1 {
            Destination::Known(mapped) => Ok(mapped),
            Destination::Missing => Err(TableError::MissingPublicNull),
        }
    }
}

/// Pack one File/Symbol row with a new path and absent word, then retry with its destination (frontier.rs:353–379).
fn transfer<S: Tables>(store: &mut S, shape: &S::Prepared) -> Result<(), TableError> {
    let home = CellWord::from(0);
    let absent = CellWord::from(7);
    let mut writer = store.write(shape, RowCount::from(1));
    writer.row(&[CellWord::from(1), absent]);
    let table = writer.finish();
    let cols = [ColumnNumber::from(0), ColumnNumber::from(1)];
    let mut mapper = Transfer { source: &["home", "other"], paths: vec![], absent: (absent, Destination::Missing) };
    assert!(matches!(store.pack(&table, home, &cols, &mut mapper), Err(TableError::MissingPublicNull)));
    assert_eq!(mapper.paths, ["home", "other"]);
    mapper.absent.1 = Destination::Known(CellWord::from(8));
    let packed = store.pack(&table, home, &cols, &mut mapper)?;
    assert_eq!(mapper.paths, ["home", "other"]);
    assert_eq!(packed.cell(RowNumber::from(0), cols[1]), CellWord::from(8));
    let files = [ryo_table::Half::from(4u32), ryo_table::Half::from(5u32)];
    let words = [ryo_table::Half::from(9u32); 9];
    let received = store.renumber(packed, ryo_table::FileRenumbering(&files), ryo_table::WordRenumbering(&words));
    assert_eq!(received.cell(RowNumber::from(0), cols[0]), CellWord::from(5));
    Ok(())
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

/// Keep both file halves intact on raw reads of validated slots (packet.rs:124-129).
fn delayed_bind<S: Tables>(store: &mut S, shape: &S::Prepared, make: impl Fn() -> ryo_table::WordMap)
    -> Result<(), TableError>
{
    let col = ColumnNumber::from(1);
    let row = RowNumber::from(0);
    let mut slots = Vec::new();
    for file in [4_u64, 5] {
        let node = CellWord::from((file << 32) | 3);
        let mut filler = store.write_filled(shape, RowCount::from(1));
        filler.column([CellWord::from(0)].into_iter().collect());
        filler.column([node].into_iter().collect());
        slots.push((store.filled(filler)?, node));
    }
    for (slot, node) in slots.into_iter().rev() {
        assert_eq!(store.raw(&slot).cell(row, col), node);
        let calls = std::cell::Cell::new(0);
        for _ in 0..2 {
            store.bind_words(&slot, || {
                calls.set(calls.get() + 1);
                make()
            });
        }
        assert_eq!(calls.get(), 1);
        assert_eq!(store.raw(&slot).cell(row, col), node);
        let bound = store.bound(&slot);
        assert_eq!(store.read(&bound).cell(row, col), CellWord::from(3));
    }
    Ok(())
}

/// A table with a one-column source can fill a three-column destination (finish.rs:2256-2263).
fn append_tails<S: Tables>(store: &mut S, wider: &S::Prepared, source: &S::Table, tails: [impl Iterator<Item = CellWord>; 2]) -> S::Table {
    let reader = store.read(source);
    assert_eq!(usize::from(reader.width()), 1);
    let mut writer = store.write_prefix(wider, reader.rows(), reader.width());
    writer.append(&reader);
    for tail in tails {
        TableWrite::column(&mut writer, tail.collect());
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
fn publish(writer: &mut ryo_store::AnswerRowsWriter, words: impl Iterator<Item = CellWord>, line: u32, col: u32) {
    let place = ryo_table::AnswerLocation { line: ryo_table::Half::from(line), column: ryo_table::Half::from(col) };
    ryo_table::AnswerWrite::answer(writer, words.collect(), place);
}

/// Hand all sorted distinct keys to one mutable recursive probe (antijoin_kernel.rs:129-138).
fn left_keys<S: Tables>(store: &mut S, left: &S::Table, col: ColumnNumber, probe: impl FnOnce(&mut S, S::DistinctKeys)) {
    let keys = store.each_key(left, col);
    assert!(keys.clone().zip(keys.clone().skip(1)).all(|(a, b)| a < b));
    probe(store, keys);
}

/// Sequential answer cells include line and column (answer.rs:101-105).
fn coordinates(answers: &ryo_store::AnswerRows, line: CellWord, column: CellWord) {
    assert!(usize::from(answers.rows()) > 0);
    let width = u32::try_from(usize::from(answers.width())).unwrap();
    assert_eq!(answers.cell(RowNumber::from(0), ColumnNumber::from(width - 2)), line);
    assert_eq!(answers.cell(RowNumber::from(0), ColumnNumber::from(width - 1)), column);
}

/// Counts entries and completed scopes per point in this probe only.
#[derive(Clone, Default)]
struct LocalInstruments {
    /// Clones of the injected handle observe both the pool and store calls.
    calls: Arc<Mutex<HashMap<PointName, (usize, usize)>>>,
}

impl Instruments for LocalInstruments {
    type Start = PointName;

    fn enter(&self, point: PointName) -> PointName {
        self.calls.lock().unwrap().entry(point).or_default().0 += 1;
        point
    }

    fn leave(&self, point: PointName, _: RowsIn, _: RowsOut) {
        self.calls.lock().unwrap().entry(point).or_default().1 += 1;
    }

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

/// Multi-column pool batch (finish.rs:231-235): record the point, verify its event and check one completed store pool crossing.
fn recorded(shape: &Shape, row: &[CellWord]) {
    const TAKE: ryo_measure::PointName = ryo_measure::instruments::service::point_literal(b"store.pool.take");
    let kit = LocalInstruments::default();
    let factory = Stores::new(ColumnPoolService::new(kit.clone()), kit.clone());
    let mut store = factory.worker(WorkerShare(Count::from(1)));
    let prepared = store.prepare(shape);
    let mut writer = store.write(&prepared, RowCount::from(1));
    writer.row(row);
    store.release(writer.finish());
    let point: ryo_measure::PointName = ryo_store::domain::tables::types::StorePoint::PoolTake.into();
    assert_eq!(point, TAKE);
    assert!(row.len() > 1);
    assert_eq!(kit.calls.lock().unwrap().get(&point), Some(&(1, 1)));
}

/// Concrete Symbol/Node slot: delayed reads retain the submitted words (packet.rs:99-137).
fn bind_cases() -> Result<(), TableError> {
    let kit = LocalInstruments::default();
    let stores = Stores::new(ColumnPoolService::new(kit.clone()), kit);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = Shape::from(vec![
        ryo_table::ShapeColumn { name: "s".to_owned().into(), kind: CellKind::Symbol },
        ryo_table::ShapeColumn { name: "n".to_owned().into(), kind: CellKind::Node },
    ]);
    let step = store.prepare(&shape);
    let make = || ryo_table::table::service::word_map(
        ryo_table::WordRenumbering(&[ryo_table::Half::from(17)]),
        ryo_table::table::service::reserved_words(CellWord::from(9)),
    );
    delayed_bind(&mut store, &step, make)?;
    let mut unequal = store.write_filled(&step, RowCount::from(0));
    unequal.column([].into_iter().collect());
    unequal.column([CellWord::from(1)].into_iter().collect());
    assert!(matches!(store.filled(unequal), Err(TableError::UnequalColumnLengths)));
    let mut narrow = store.write_filled(&step, RowCount::from(1));
    narrow.column([CellWord::from(1)].into_iter().collect());
    assert!(matches!(store.filled(narrow), Err(TableError::WrongColumnCount { .. })));
    Ok(())
}

/// Distinct keys cross a mutable store borrow once and share traversal backing (antijoin_kernel.rs:129-138).
fn batch_cases<S: Tables>(store: &mut S, shape: &S::Prepared) {
    let col = ColumnNumber::from(0);
    for input in [[2, 0, 1], [2, 2, 0]] {
        let mut writer = store.write(shape, RowCount::from(3));
        for value in input {
            writer.row(&[CellWord::from(value)]);
        }
        let left = writer.finish();
        left_keys(store, &left, col, |store, keys| {
            let copy = keys.clone();
            let right = store.distinct(left.clone());
            assert_eq!(keys.len(), usize::from(store.read(&right).rows()));
            for key in keys {
                assert_eq!(store.read(&right).rows_of(col, key).0.len(), 1);
            }
            assert!(copy.is_sorted());
        });
    }
}
