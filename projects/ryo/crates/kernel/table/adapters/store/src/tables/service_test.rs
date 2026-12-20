//! Unit tests for `WorkerTablesServicePort` population routing, `same_rows`, `each_key`, empty pack caching, and compact access.
use super::concepts::packed_table::types::PackedTable;
use super::constants::NULL_WORD;
use super::types::StorePoint;
use super::types_test;
use crate::tables::concepts::prepared_shape::types::PreparedShape;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_table::answer_write::interface::AnswerWriteServicePort;
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::RowBuffer;
use ryo_table::table::types::{
    CellKind, CellWord, Count, KeyReach, PackedColumn, PopulationEquality, RowCount, RowNumber,
};
use ryo_table::table_read::interface::TableReadServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::vec::IntoIter;

/// Lying `ExactSizeIterator` that reports `claimed_len` while yielding `items`.
struct LyingDescriptorIter {
    /// Actual descriptors yielded.
    items: IntoIter<PackedColumn>,
    /// Claimed length returned by `ExactSizeIterator::len`.
    claimed_len: usize,
}

impl Iterator for LyingDescriptorIter {
    type Item = PackedColumn;

    fn next(&mut self) -> Option<Self::Item> {
        self.items.next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.claimed_len, Some(self.claimed_len))
    }
}

impl ExactSizeIterator for LyingDescriptorIter {
    fn len(&self) -> usize {
        self.claimed_len
    }
}

/// Shared observations of worker allocation and block reading.
#[derive(Default)]
struct Events {
    postings: AtomicUsize,
    workers: AtomicUsize,
    readers: AtomicUsize,
}

/// Local instruments counter observing worker and population activity.
#[derive(Clone, Default)]
struct LocalCounter(Arc<Events>);

impl LocalCounter {
    /// Returns how many times `PopulationPostings` was entered.
    fn postings(&self) -> usize {
        self.0.postings.load(Ordering::Relaxed)
    }
}

impl Instruments for LocalCounter {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        if point == PointName::from(StorePoint::PopulationPostings) {
            let _prev = self.0.postings.fetch_add(1, Ordering::Relaxed);
        }
        if point == PointName::from(StorePoint::FactoryWorker) {
            let _prev = self.0.workers.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        if point == PointName::from(StorePoint::PackedOpen) {
            let _prev = self.0.readers.fetch_add(1, Ordering::Relaxed);
        }
        operation()
    }

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Packs one piece of `(file: File, node: Node, sym: Symbol, num: Number)` rows.
fn pack_piece(
    store: &mut impl WorkerTablesServicePort<Packed = PackedTable, Prepared = PreparedShape>,
    prepared: &PreparedShape,
    home: u64,
    rows: &[(u64, CellWord, u64, u64)],
) -> PackedTable {
    let mut writer = store.write(prepared, RowCount::from(rows.len()));
    for &(file_val, node_val, sym_val, num_val) in rows {
        writer.row(&[
            CellWord::from(file_val),
            node_val,
            CellWord::from(sym_val),
            CellWord::from(num_val),
        ]);
    }
    let table = writer.finish();
    match store.pack(
        &table,
        CellWord::from(home),
        [
            PackedColumn::Original,
            PackedColumn::Original,
            PackedColumn::Original,
            PackedColumn::Original,
        ],
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack piece failed: {error:?}"),
    }
}

#[test]
fn compact_packed_blocks_decode_rows_and_random_access() {
    let stores = types_test::stores(types_test::pool::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = types_test::test_shape(&[
        ("file", CellKind::File),
        ("node", CellKind::Node),
        ("sym", CellKind::Symbol),
        ("num", CellKind::Number),
    ]);
    let prepared = store.prepare(&shape);
    let piece_a = pack_piece(
        &mut store,
        &prepared,
        1,
        &[
            (1, types_test::test_node(1, 10), 100, 5),
            (1, types_test::test_node(1, 11), 200, 500),
            (1, types_test::test_node(1, 12), 300, 100_000),
        ],
    );
    let piece_b = pack_piece(
        &mut store,
        &prepared,
        2,
        &[
            (2, types_test::test_node(2, 1), 900, 0),
            (2, types_test::test_node(2, 2), 901, u64::MAX),
        ],
    );

    assert_eq!(
        crate::tables::concepts::packed_reader::factory::new(&piece_a, &Off)
            .cell(RowNumber::from(2), ColumnNumber::from(3)),
        CellWord::from(100_000_u64)
    );
    assert_eq!(
        crate::tables::concepts::packed_reader::factory::new(&piece_b, &Off)
            .cell(RowNumber::from(1), ColumnNumber::from(2)),
        CellWord::from(901_u64)
    );
    assert_eq!(
        crate::tables::concepts::packed_reader::factory::new(&piece_b, &Off)
            .cell(RowNumber::from(1), ColumnNumber::from(3)),
        NULL_WORD
    );
}

/// Shorthand `CellWord` constructor for compact test assertions.
fn word(value: u64) -> CellWord {
    CellWord::from(value)
}

/// Checks `same_rows`, `each_key`, and lying-descriptor count rejection on `store`.
fn assert_population_equality_and_descriptor_checks<S>(
    store: &mut S,
    prepared: &PreparedShape,
    pieces: (&PackedTable, &PackedTable, &PackedTable),
    pop: &S::Table,
    pop_again: &S::Table,
) where
    S: WorkerTablesServicePort<Packed = PackedTable, Prepared = PreparedShape>,
{
    assert_eq!(store.same_rows(pop, pop_again), PopulationEquality::Same);
    let p3_alt_home = pack_piece(
        store,
        prepared,
        9,
        &[(3, types_test::test_node(3, 1), 30, 1)],
    );
    let pop_alt_home = store
        .population(prepared, &[pieces.0, pieces.1, &p3_alt_home])
        .expect("alt pop");
    assert_eq!(
        store.same_rows(pop, &pop_alt_home),
        PopulationEquality::Different
    );

    let empty_zero_pieces = store.population(prepared, &[]).expect("empty pop");
    let empty_packed = pack_piece(store, prepared, 0, &[]);
    let empty_one_piece = store
        .population(prepared, &[&empty_packed])
        .expect("empty 1 pop");
    assert_eq!(
        store.same_rows(&empty_zero_pieces, &empty_one_piece),
        PopulationEquality::Different
    );

    let keys: Vec<CellWord> = store.each_key(pop, ColumnNumber::from(2)).collect();
    assert_eq!(keys, vec![word(10), word(20), word(30)]);

    let mut one_row_w = store.write(prepared, RowCount::from(1));
    one_row_w.row(&[word(1), word(2), word(3), word(4)]);
    let one_row_table = one_row_w.finish();
    for actual in [2_usize, 5_usize] {
        let iter = LyingDescriptorIter {
            items: core::iter::repeat_with(|| PackedColumn::Original)
                .take(actual)
                .collect::<Vec<_>>()
                .into_iter(),
            claimed_len: 4,
        };
        assert_eq!(
            store.pack(&one_row_table, word(1), iter).err(),
            Some(TableError::WrongColumnCount {
                filled: Count::from(actual),
                shape: Count::from(4)
            })
        );
    }
}

/// Checks `reach` and `pieces` pruning on local-file and foreign-file populations.
fn assert_reach_and_pruning<S>(
    store: &mut S,
    prepared: &PreparedShape,
    p1: &PackedTable,
    pop: &S::Table,
) where
    S: WorkerTablesServicePort<Packed = PackedTable, Prepared = PreparedShape>,
{
    assert_eq!(
        store.reach(pop, ColumnNumber::from(0)),
        KeyReach::FilePieces
    );
    assert_eq!(
        store.reach(pop, ColumnNumber::from(1)),
        KeyReach::FilePieces
    );
    assert_eq!(
        store.reach(pop, ColumnNumber::from(2)),
        KeyReach::EveryPiece
    );
    assert_eq!(
        store.reach(pop, ColumnNumber::from(3)),
        KeyReach::EveryPiece
    );
    let foreign_piece = pack_piece(
        store,
        prepared,
        4,
        &[(99, types_test::test_node(4, 1), 10, 1)],
    );
    let foreign_pop = match store.population(prepared, &[p1, &foreign_piece]) {
        Ok(table) => table,
        Err(error) => panic!("foreign population failed: {error:?}"),
    };
    assert_eq!(
        store.reach(&foreign_pop, ColumnNumber::from(0)),
        KeyReach::EveryPiece
    );
    let node_key_f2 = types_test::test_node(2, 2);
    assert_eq!(
        store
            .pieces(pop, ColumnNumber::from(1), node_key_f2)
            .count(),
        1
    );
    assert_eq!(
        store.pieces(pop, ColumnNumber::from(1), NULL_WORD).count(),
        3
    );
    assert_eq!(
        store
            .pieces(pop, ColumnNumber::from(2), CellWord::from(20_u64))
            .count(),
        3
    );
}

#[test]
fn a_population_hands_its_pieces_in_hand() {
    let kit = LocalCounter::default();
    let stores = types_test::stores(types_test::pool::new(kit.clone()), kit.clone());
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = types_test::test_shape(&[
        ("file", CellKind::File),
        ("node", CellKind::Node),
        ("sym", CellKind::Symbol),
        ("num", CellKind::Number),
    ]);
    let prepared = store.prepare(&shape);

    let p1 = pack_piece(
        &mut store,
        &prepared,
        1,
        &[
            (1, types_test::test_node(1, 1), 10, 5),
            (1, types_test::test_node(1, 2), 20, 3),
        ],
    );
    let p2 = pack_piece(
        &mut store,
        &prepared,
        2,
        &[
            (2, types_test::test_node(2, 1), 20, 9),
            (2, types_test::test_node(2, 2), 10, 9),
            (2, types_test::test_node(2, 3), 20, 7),
        ],
    );
    let p3 = pack_piece(
        &mut store,
        &prepared,
        3,
        &[(3, types_test::test_node(3, 1), 30, 1)],
    );

    let pop = match store.population(&prepared, &[&p1, &p2, &p3]) {
        Ok(table) => table,
        Err(error) => panic!("population failed: {error:?}"),
    };
    assert_reach_and_pruning(&mut store, &prepared, &p1, &pop);
    let node_key_f2 = types_test::test_node(2, 2);

    let mut visited = 0_usize;
    let piece_2 = store
        .pieces(&pop, ColumnNumber::from(1), node_key_f2)
        .next()
        .expect("piece 2");
    let hit = piece_2
        .find(ColumnNumber::from(2), CellWord::from(20_u64))
        .inspect(|_| visited += 1)
        .next();
    assert_eq!(hit, Some(RowNumber::from(0)));
    assert_eq!(visited, 1);
    let postings_after_first = kit.postings();
    assert_eq!(postings_after_first, 1);

    let pop_again = match store.population(&prepared, &[&p1, &p2, &p3]) {
        Ok(table) => table,
        Err(error) => panic!("second population failed: {error:?}"),
    };
    let mut rows_out = RowBuffer(vec![RowNumber::from(999)]);
    store
        .read(&pop_again)
        .matching(ColumnNumber::from(0), CellWord::from(2_u64), &mut rows_out);
    assert_eq!(
        rows_out.0,
        vec![RowNumber::from(2), RowNumber::from(3), RowNumber::from(4)]
    );
    let piece_2_again = store
        .pieces(&pop_again, ColumnNumber::from(1), node_key_f2)
        .next()
        .expect("piece 2 again");
    assert_eq!(
        piece_2_again
            .find(ColumnNumber::from(2), CellWord::from(20_u64))
            .next(),
        Some(RowNumber::from(0))
    );
    assert_eq!(kit.postings(), postings_after_first);

    assert_population_equality_and_descriptor_checks(
        &mut store,
        &prepared,
        (&p1, &p2, &p3),
        &pop,
        &pop_again,
    );
}

#[test]
fn pack_interns_a_new_path_before_absent_refusal() {
    let stores = types_test::stores(types_test::pool::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = types_test::test_shape(&[("file", CellKind::File), ("sym", CellKind::Symbol)]);
    let prepared = store.prepare(&shape);

    let mut writer = store.write(&prepared, RowCount::from(2));
    writer.row(&[CellWord::from(1_u64), CellWord::from(10_u64)]);
    writer.row(&[CellWord::from(1_u64), CellWord::from(11_u64)]);
    let table = writer.finish();

    // Valid pack interns the canonical schema; unequal translated length refuses cleanly.
    let valid = match store.pack(
        &table,
        CellWord::from(1_u64),
        [PackedColumn::Original, PackedColumn::Original],
    ) {
        Ok(block) => block,
        Err(error) => panic!("valid pack failed: {error:?}"),
    };
    assert_eq!(
        crate::tables::concepts::packed_reader::factory::new(&valid, &Off).rows(),
        RowCount::from(2)
    );

    let mismatched = store.pack(
        &table,
        CellWord::from(1_u64),
        [
            PackedColumn::Original,
            PackedColumn::Translated(vec![CellWord::from(10_u64)]),
        ],
    );
    assert_eq!(mismatched.err(), Some(TableError::UnequalColumnLengths));
}

#[test]
fn factory_and_published_forms_cross_threads() {
    fn require_send_sync<T>(_: &T)
    where
        T: Send + Sync,
    {
    }
    let table = types_test::table();
    let stores = types_test::graph::bind(
        types_test::pool::new(Off),
        table.clone().row_key(),
        table.clone().row_lookup(),
        table,
        Off,
    );
    require_send_sync(&stores);
    let mut worker = stores.clone().worker(WorkerShare(1.into()));
    let shape = types_test::test_shape(&[("key", CellKind::Number)]);
    let prepared = worker.prepare(&shape);
    let mut writer = worker.write(&prepared, 1.into());
    writer.row(&[CellWord::from(13_u64)]);
    let source = writer.finish();
    let packed = worker
        .pack(&source, CellWord::from(1_u64), [PackedColumn::Original])
        .expect("valid column");
    require_send_sync(&packed);
    let answers = AnswerWriteServicePort::finish(worker.write_answers(&prepared, 0.into()));
    require_send_sync(&answers);
    std::thread::scope(|scope| {
        let _receiver = scope.spawn(move || {
            let receiver = stores.worker(WorkerShare(1.into()));
            assert_eq!(
                receiver.packed(&packed).cell(0.into(), 0.into()),
                CellWord::from(13_u64)
            );
            assert_eq!(answers.rows(), RowCount::from(0));
        });
    });
}

#[test]
fn shared_reader_lends_encoded_columns_without_opening_a_worker() {
    let kit = LocalCounter::default();
    let stores = types_test::stores(types_test::pool::new(Off), kit.clone());
    let packed = {
        let mut producer = stores.worker(WorkerShare(1.into()));
        let shape = types_test::test_shape(&[("n", CellKind::Number)]);
        let prepared = producer.prepare(&shape);
        let mut writer = producer.write(&prepared, 2.into());
        writer.row(&[11_u64.into()]);
        writer.row(&[19_u64.into()]);
        let table = writer.finish();
        producer
            .pack(&table, 1_u64.into(), [PackedColumn::Original])
            .expect("one column")
    };
    assert_eq!(kit.0.workers.load(Ordering::Relaxed), 1);
    let handles = Arc::strong_count(&packed.columns);
    std::thread::scope(|scope| {
        let shared = stores.clone();
        let block = &packed;
        let _reader = scope.spawn(move || {
            let view = shared.packed(block);
            assert_eq!(view.rows(), RowCount::from(2));
            assert_eq!(view.width(), Count::from(1));
            assert_eq!(view.kind(0.into()), CellKind::Number);
            assert_eq!(view.cell(1.into(), 0.into()), CellWord::from(19_u64));
            assert_eq!(Arc::strong_count(&block.columns), handles + 1);
        });
    });
    assert_eq!(Arc::strong_count(&packed.columns), handles);
    assert_eq!(kit.0.readers.load(Ordering::Relaxed), 1);
    assert_eq!(kit.0.workers.load(Ordering::Relaxed), 1);
}

#[test]
fn worker_opens_independent_storage_for_a_shape() {
    let selected = types_test::stores(types_test::pool::new(Off), Off);
    check(&super::factory::new(
        move |share| selected.worker(share),
        |block| super::concepts::packed_reader::factory::new(block, &Off),
        Off,
    ));
}

fn check(
    service: &impl TablesServicePort<Store: WorkerTablesServicePort<Prepared = PreparedShape>>,
) {
    let shape = types_test::test_shape(&[("v", CellKind::Number)]);
    assert_eq!(
        service.worker(WorkerShare(2.into())).prepare(&shape).shape,
        shape
    );
    let mut first = service.worker(WorkerShare(2.into()));
    let mut second = service.worker(WorkerShare(2.into()));
    let prepared = first.prepare(&shape);
    let mut writer = first.write(&prepared, 1.into());
    writer.row(&[42_u64.into()]);
    let table = writer.finish();
    let packed = first
        .pack(&table, CellWord::from(1_u64), [PackedColumn::Original])
        .expect("one original column");
    assert_eq!(
        service.packed(&packed).cell(0.into(), 0.into()),
        CellWord::from(42_u64)
    );
    let other = second.prepare(&shape);
    let empty = second.write(&other, 0.into()).finish();
    assert_eq!(
        first.read(&table).cell(0.into(), 0.into()),
        CellWord::from(42_u64)
    );
    assert_eq!(second.read(&empty).rows(), RowCount::from(0));
}

/// The outer factory must preserve both the share and the caller's choice of reader.
#[test]
fn cloned_factory_forwards_shares_and_opens_the_selected_reader_without_a_worker() {
    let workers = types_test::stores(types_test::pool::new(Off), Off);
    let opened = AtomicUsize::new(0);
    let inspected = AtomicUsize::new(0);
    let stores = crate::factory::new(
        |share| {
            let _previous = opened.fetch_add(usize::from(share.0), Ordering::Relaxed);
            workers.worker(share)
        },
        |block| {
            let _previous = inspected.fetch_add(1, Ordering::Relaxed);
            super::concepts::packed_reader::factory::new(block, &Off)
        },
        Off,
    );
    let cloned = stores.clone();
    let mut worker = cloned.worker(WorkerShare(3.into()));
    let shape = types_test::test_shape(&[("value", CellKind::Number)]);
    let prepared = worker.prepare(&shape);
    let mut writer = worker.write(&prepared, 1.into());
    writer.row(&[17_u64.into()]);
    let table = writer.finish();
    let packed = worker
        .pack(&table, 1_u64.into(), [PackedColumn::Original])
        .expect("one column");
    assert_eq!(inspected.load(Ordering::Relaxed), 0);
    assert_eq!(opened.load(Ordering::Relaxed), 3);
    let reader = stores.packed(&packed);
    assert_eq!(reader.cell(0.into(), 0.into()), CellWord::from(17_u64));
    assert_eq!(inspected.load(Ordering::Relaxed), 1);
    assert_eq!(opened.load(Ordering::Relaxed), 3);
    let _other = stores.worker(WorkerShare(7.into()));
    assert_eq!(opened.load(Ordering::Relaxed), 10);
    assert_eq!(inspected.load(Ordering::Relaxed), 1);
}
