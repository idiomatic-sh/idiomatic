//! Unit tests for `Store` (`PackTables` + `Tables`) lifecycle, packing, release, and cross-worker reads.

use crate::column_pool::service::ColumnPoolService;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, PackTables as _, PackedColumn, RowCount, RowNumber,
    Shape, StoreFactory as _, StoredRead as _, TableFill as _, TableWrite as _, Tables as _,
    WorkerShare,
};

/// Builds a two-column `(id: Number, tag: Number)` shape.
fn pair_shape() -> Shape {
    test_shape(&[("id", CellKind::Number), ("tag", CellKind::Number)])
}

/// Opens a worker store on a fresh `Stores` factory.
fn open_store() -> BuiltStore<ColumnPoolService<Off>, Off> {
    let stores =
        crate::tables::types_test::worker_builder::stores(ColumnPoolService::new(Off), Off);
    stores.worker(WorkerShare(Count::from(1)))
}

#[test]
fn appended_rows_are_read_back() {
    let mut store = open_store();
    let prepared = store.prepare(&pair_shape());
    let mut filler = store.write_filled(&prepared);
    filler.column(vec![CellWord::from(10_u64), CellWord::from(20_u64)]);
    filler.column(vec![CellWord::from(100_u64), CellWord::from(200_u64)]);
    let validated = match store.filled(filler) {
        Ok(slot) => slot,
        Err(error) => panic!("unexpected fill error: {error:?}"),
    };
    let table = store.bound(&validated);
    let reader = store.read(&table);
    assert_eq!(reader.rows(), RowCount::from(2));
    assert_eq!(
        reader.cell(RowNumber::from(0), ColumnNumber::from(0)),
        CellWord::from(10_u64)
    );
    assert_eq!(
        reader.cell(RowNumber::from(1), ColumnNumber::from(1)),
        CellWord::from(200_u64)
    );
}

#[test]
fn the_next_file_replaces_the_rows_of_the_one_before() {
    let mut store = open_store();
    let prepared = store.prepare(&pair_shape());

    let mut first = store.write(&prepared, RowCount::from(1));
    first.row(&[CellWord::from(1_u64), CellWord::from(2_u64)]);
    let first_table = first.finish();
    store.release(first_table);

    let mut second = store.write(&prepared, RowCount::from(1));
    second.row(&[CellWord::from(9_u64), CellWord::from(10_u64)]);
    let second_table = second.finish();
    let reader = store.read(&second_table);
    assert_eq!(reader.rows(), RowCount::from(1));
    assert_eq!(
        reader.cell(RowNumber::from(0), ColumnNumber::from(0)),
        CellWord::from(9_u64)
    );
    assert_eq!(
        reader.cell(RowNumber::from(0), ColumnNumber::from(1)),
        CellWord::from(10_u64)
    );
}

#[test]
fn releasing_before_appending_keeps_nothing() {
    let mut store = open_store();
    let prepared = store.prepare(&pair_shape());
    let mut writer = store.write(&prepared, RowCount::from(2));
    writer.row(&[CellWord::from(3_u64), CellWord::from(4_u64)]);
    let table = writer.finish();
    store.release(table);

    let empty = store.write(&prepared, RowCount::from(0)).finish();
    assert_eq!(store.read(&empty).rows(), RowCount::from(0));
}

#[test]
fn words_wait_in_a_bucket_until_the_finish() {
    let shape = pair_shape();
    let packed = {
        let mut worker = open_store();
        let prepared = worker.prepare(&shape);
        let mut writer = worker.write(&prepared, RowCount::from(2));
        writer.row(&[CellWord::from(5_u64), CellWord::from(50_u64)]);
        writer.row(&[CellWord::from(6_u64), CellWord::from(60_u64)]);
        let table = writer.finish();
        let cols = worker.columns(&table);
        assert_eq!(cols.rows(), RowCount::from(2));
        match worker.pack(
            &table,
            CellWord::from(1_u64),
            [PackedColumn::Original, PackedColumn::Original],
        ) {
            Ok(block) => block,
            Err(error) => panic!("pack failed: {error:?}"),
        }
    };
    // Original worker store is dropped; packed block still reads back on another store.
    assert_eq!(packed.rows(), RowCount::from(2));
    assert_eq!(
        packed.cell(RowNumber::from(1), ColumnNumber::from(1)),
        CellWord::from(60_u64)
    );
    let mut coordinator = open_store();
    let prepared = coordinator.prepare(&shape);
    let pop = match coordinator.population(&prepared, &[&packed]) {
        Ok(table) => table,
        Err(error) => panic!("population failed: {error:?}"),
    };
    assert_eq!(
        coordinator
            .read(&pop)
            .cell(RowNumber::from(0), ColumnNumber::from(0)),
        CellWord::from(5_u64)
    );
}

#[test]
fn a_worker_finished_on_its_own_holds_what_it_kept() {
    let mut store = open_store();
    let prepared = store.prepare(&pair_shape());
    let mut writer = store.write(&prepared, RowCount::from(3));
    writer.row(&[CellWord::from(100_u64), CellWord::from(7_u64)]);
    writer.row(&[CellWord::from(101_u64), CellWord::from(7_u64)]);
    writer.row(&[CellWord::from(102_u64), CellWord::from(7_u64)]);
    let table = writer.finish();
    let packed = match store.pack(
        &table,
        CellWord::from(2_u64),
        [
            PackedColumn::Original,
            PackedColumn::Constant(CellWord::from(7_u64)),
        ],
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack failed: {error:?}"),
    };
    assert_eq!(packed.width(), Count::from(2));
    assert_eq!(packed.rows(), RowCount::from(3));
    assert_eq!(packed.kind(ColumnNumber::from(0)), CellKind::Number);
}

#[test]
fn packed_words_come_back_as_the_words_kept() {
    let mut store = open_store();
    let prepared = store.prepare(&pair_shape());
    let mut writer = store.write(&prepared, RowCount::from(3));
    writer.row(&[CellWord::from(100_u64), CellWord::from(7_u64)]);
    writer.row(&[CellWord::from(101_u64), CellWord::from(7_u64)]);
    writer.row(&[CellWord::from(102_u64), CellWord::from(7_u64)]);
    let table = writer.finish();
    let packed = match store.pack(
        &table,
        CellWord::from(2_u64),
        [
            PackedColumn::Original,
            PackedColumn::Constant(CellWord::from(7_u64)),
        ],
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack failed: {error:?}"),
    };
    for row in 0_u32..3 {
        assert_eq!(
            packed.cell(RowNumber::from(row), ColumnNumber::from(0)),
            CellWord::from(100_u64 + u64::from(row))
        );
        assert_eq!(
            packed.cell(RowNumber::from(row), ColumnNumber::from(1)),
            CellWord::from(7_u64)
        );
    }
}

#[test]
fn succeeds_empty_worker_release_and_borrow_finish() {
    let pool = ColumnPoolService::new(Off);
    let stores = crate::tables::types_test::worker_builder::stores(pool.clone(), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let prepared = store.prepare(&pair_shape());

    // a_worker_that_wrote_nothing_has_no_rows_to_read
    let empty = store.write(&prepared, RowCount::from(0)).finish();
    assert_eq!(store.read(&empty).rows(), RowCount::from(0));
    store.release(empty);

    // release_bounds_all_column_capacities_then_reads_next_file
    let mut writer = store.write(&prepared, RowCount::from(16));
    writer.row(&[CellWord::from(1_u64), CellWord::from(2_u64)]);
    let t1 = writer.finish();
    store.release(t1);
    assert!(pool.current_pooled_cells().0 > 0);

    let mut next_writer = store.write(&prepared, RowCount::from(16));
    next_writer.row(&[CellWord::from(42_u64), CellWord::from(43_u64)]);
    let t2 = next_writer.finish();

    // the_finish_hands_out_a_stored_population_as_a_borrow_not_a_copy
    let packed = match store.pack(
        &t2,
        CellWord::from(3_u64),
        [PackedColumn::Original, PackedColumn::Original],
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack failed: {error:?}"),
    };
    let pop = match store.population(&prepared, &[&packed]) {
        Ok(table) => table,
        Err(error) => panic!("population failed: {error:?}"),
    };
    // Reading pieces directly lends the packed block without materializing full storage.
    let mut pieces = store.pieces(&pop, ColumnNumber::from(0), CellWord::from(42_u64));
    let piece = pieces.next().expect("one piece");
    assert_eq!(
        piece.cell(RowNumber::from(0), ColumnNumber::from(1)),
        CellWord::from(43_u64)
    );
}

#[test]
fn missing_pack_descriptor_reports_both_widths_without_consuming_the_source() {
    let mut store = open_store();
    let shape = store.prepare(&pair_shape());
    let mut writer = store.write(&shape, RowCount::from(1));
    let key = CellWord::from(17_u64);
    writer.row(&[CellWord::from(1_u64), key]);
    let table = writer.finish();
    let result = store.pack(&table, CellWord::from(1_u64), [PackedColumn::Original]);
    assert_eq!(
        result.err(),
        Some(ryo_table::TableError::WrongColumnCount {
            filled: Count::from(1),
            shape: Count::from(2)
        })
    );
    let packed = store
        .pack(
            &table,
            CellWord::from(1_u64),
            [
                PackedColumn::Constant(CellWord::from(3_u64)),
                PackedColumn::Original,
            ],
        )
        .expect("retry with both descriptors");
    assert_eq!(
        packed.cell(RowNumber::from(0), ColumnNumber::from(0)),
        CellWord::from(3_u64)
    );
    assert_eq!(packed.cell(RowNumber::from(0), ColumnNumber::from(1)), key);
}

#[test]
fn packing_a_bound_symbol_column_translates_it_once_in_source_order() {
    use instrumentation::recording::Recorder;
    use ryo_table::{
        Half, WordRenumbering,
        table::service::{reserved_words, word_map},
    };
    let recorder = Recorder::default();
    let factory = crate::tables::types_test::worker_builder::stores(
        ColumnPoolService::new(recorder.clone()),
        recorder.clone(),
    );
    let mut store = factory.worker(WorkerShare(Count::from(1)));
    let step = store.prepare(&test_shape(&[("word", CellKind::Symbol)]));
    let mut fill = store.write_filled(&step);
    fill.column([1_u64, 0, 1, 99].map(CellWord::from).to_vec());
    let slot = store.filled(fill).expect("valid symbol column");
    store.bind_words(&slot, || {
        word_map(
            WordRenumbering(&[Half::from(27), Half::from(42)]),
            reserved_words(91.into()),
        )
    });
    let table = store.bound(&slot);
    let packed = store
        .pack(&table, 1.into(), [PackedColumn::Original])
        .expect("bound table");
    for (row, expected) in (0_u32..).zip([42_u64, 27, 42, 91]) {
        assert_eq!(packed.cell(row.into(), 0.into()), expected.into());
    }
    let snapshot = recorder.snapshot().expect("closed spans");
    assert_eq!(
        snapshot.threads[&std::thread::current().id()].points["table.word_map.translate"].calls,
        1
    );
}

/// Factory for the selected test pool and recorder.
type TestFactory<P, I> =
    crate::Stores<P, I, crate::tables::types_test::worker_builder::TableWorker<I>>;
/// Concrete worker opened by the fixture.
type BuiltStore<P, I> = <TestFactory<P, I> as ryo_table::StoreFactory>::Store;
