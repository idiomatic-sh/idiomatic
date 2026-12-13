//! DHAT heap allocation suites for multi-piece populations and prefix-append handoff (`tests.tsv:3, 32`).

use crate::shape_builder::make_shape;
use crate::subject::ColumnPoolService;
use crate::{blocks, bytes, isolated, live_bytes};
use instrumentation::Off;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead as _, Count, PackTables as _, PackedColumn,
    RowCount, RowHit, RowNumber, StoreFactory as _, StoredRead as _, TableColumns as _,
    TableRead as _, TableWrite, Tables as _, WorkerShare,
};

/// Checks cold 1-to-3 `write_prefix` + `append` adopts external tails without copying them.
fn assert_prefix_append_adopts_tails(store: &mut BuiltStore<ColumnPoolService<Off>, Off>) {
    let one_shape = make_shape(&[("a", CellKind::Number)]);
    let three_shape = make_shape(&[
        ("a", CellKind::Number),
        ("b", CellKind::Number),
        ("c", CellKind::Number),
    ]);
    let prep_one = store.prepare(&one_shape);
    let prep_three = store.prepare(&three_shape);
    let rows = 512_usize;
    let mut src_w = store.write_retained(&prep_one, RowCount::from(rows));
    for idx in 0..rows {
        src_w.row(&[CellWord::from(u64::try_from(idx).expect("idx fits u64"))]);
    }
    let src = src_w.finish();

    let first_tail: Vec<CellWord> = (0..rows)
        .map(|idx| CellWord::from(u64::try_from(idx).expect("idx fits u64") + 1000))
        .collect();
    let second_tail: Vec<CellWord> = (0..rows)
        .map(|idx| CellWord::from(u64::try_from(idx).expect("idx fits u64") + 2000))
        .collect();
    let first_tail_bytes =
        u64::try_from(first_tail.capacity() * size_of::<CellWord>()).expect("bytes");
    let second_tail_bytes =
        u64::try_from(second_tail.capacity() * size_of::<CellWord>()).expect("bytes");

    let reader = store.read(&src);
    let bytes_before = bytes();
    let mut wide_w = store.write_prefix(&prep_three, &reader);
    wide_w.append(&reader);
    TableWrite::column(&mut wide_w, first_tail);
    TableWrite::column(&mut wide_w, second_tail);
    let wide = wide_w.finish();
    let allocated_bytes = bytes() - bytes_before;

    assert!(
        allocated_bytes < first_tail_bytes + second_tail_bytes,
        "prefix append allocated {allocated_bytes} bytes, expected less than two tails ({first_tail_bytes} + {second_tail_bytes})"
    );
    let wide_r = store.read(&wide);
    assert_eq!(wide_r.width(), Count::from(3));
    assert_eq!(wide_r.rows(), RowCount::from(rows));
    assert_eq!(
        wide_r.cell(RowNumber::from(511), ColumnNumber::from(0)),
        CellWord::from(511_u64)
    );
    assert_eq!(
        wide_r.cell(RowNumber::from(511), ColumnNumber::from(1)),
        CellWord::from(1511_u64)
    );
    assert_eq!(
        wide_r.cell(RowNumber::from(511), ColumnNumber::from(2)),
        CellWord::from(2511_u64)
    );
    store.release(wide);
    store.release(src);
}

#[test]
fn store_reads_empty_and_multi_piece_populations() {
    if !isolated(concat!(
        module_path!(),
        "::store_reads_empty_and_multi_piece_populations"
    )) {
        return;
    }
    let _profiler = dhat::Profiler::builder().testing().build();

    let stores = crate::worker_builder::stores(ColumnPoolService::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = make_shape(&[("file", CellKind::File), ("val", CellKind::Number)]);
    let prepared = store.prepare(&shape);

    let empty_pop = match store.population(&prepared, &[]) {
        Ok(table) => table,
        Err(error) => panic!("empty population failed: {error:?}"),
    };
    assert_eq!(store.read(&empty_pop).rows(), RowCount::from(0));
    assert_eq!(store.each_key(&empty_pop, ColumnNumber::from(1)).len(), 0);

    let mut w1 = store.write(&prepared, RowCount::from(2));
    w1.row(&[CellWord::from(1_u64), CellWord::from(30_u64)]);
    w1.row(&[CellWord::from(1_u64), CellWord::from(10_u64)]);
    let t1 = w1.finish();
    let p1 = match store.pack(
        &t1,
        CellWord::from(1_u64),
        [PackedColumn::Original, PackedColumn::Original],
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack p1 failed: {error:?}"),
    };
    let mut w2 = store.write(&prepared, RowCount::from(2));
    w2.row(&[CellWord::from(2_u64), CellWord::from(20_u64)]);
    w2.row(&[CellWord::from(2_u64), CellWord::from(10_u64)]);
    let t2 = w2.finish();
    let p2 = match store.pack(
        &t2,
        CellWord::from(2_u64),
        [PackedColumn::Original, PackedColumn::Original],
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack p2 failed: {error:?}"),
    };
    let multi = match store.population(&prepared, &[&p1, &p2]) {
        Ok(table) => table,
        Err(error) => panic!("multi population failed: {error:?}"),
    };
    assert_eq!(store.read(&multi).rows(), RowCount::from(4));
    assert_eq!(
        store
            .read(&multi)
            .rows_of(ColumnNumber::from(1), CellWord::from(999_u64))
            .0,
        &[]
    );
    let keys: Vec<CellWord> = store.each_key(&multi, ColumnNumber::from(1)).collect();
    assert_eq!(
        keys,
        vec![
            CellWord::from(10_u64),
            CellWord::from(20_u64),
            CellWord::from(30_u64),
        ]
    );

    assert_prefix_append_adopts_tails(&mut store);
    store.release(multi);
    store.release(t1);
    store.release(t2);
    store.release(empty_pop);
}

#[test]
fn the_facts_finish_reads_a_stored_population_without_copying_its_words() {
    if !isolated(concat!(
        module_path!(),
        "::the_facts_finish_reads_a_stored_population_without_copying_its_words"
    )) {
        return;
    }
    let _profiler = dhat::Profiler::builder().testing().build();

    let stores = crate::worker_builder::stores(ColumnPoolService::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = make_shape(&[("file", CellKind::File), ("word", CellKind::Number)]);
    let prepared = store.prepare(&shape);

    let row_count = 256_usize;
    let word_bytes = u64::try_from(row_count * size_of::<CellWord>()).expect("word bytes");
    let mut writer = store.write(&prepared, RowCount::from(row_count));
    for idx in 0..row_count {
        writer.row(&[
            CellWord::from(1_u64),
            CellWord::from(u64::try_from(idx).expect("idx fits u64") * 17),
        ]);
    }
    let table = writer.finish();
    let packed = match store.pack(
        &table,
        CellWord::from(1_u64),
        [PackedColumn::Original, PackedColumn::Original],
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack failed: {error:?}"),
    };
    store.release(table);

    let pop = match store.population(&prepared, &[&packed]) {
        Ok(population) => population,
        Err(error) => panic!("population failed: {error:?}"),
    };

    // Reading the stored population through pieces lends its packed words without copying them.
    let b0 = blocks();
    let by0 = bytes();
    let live_before = live_bytes();
    let mut checksum = 0_u64;
    for piece in store.pieces(&pop, ColumnNumber::from(0), CellWord::from(1_u64)) {
        let cursor = piece.column(ColumnNumber::from(1));
        for row in 0..u32::try_from(row_count).expect("rows fit u32") {
            checksum += u64::from(cursor.at(RowNumber::from(row)));
        }
        let hit = piece.find(ColumnNumber::from(0), CellWord::from(1_u64), |_| {
            RowHit::Hit
        });
        assert_eq!(hit, RowHit::Hit);
    }
    let delta_blocks = blocks() - b0;
    let delta_bytes = bytes() - by0;
    let live_after = live_bytes();
    assert!(checksum > 0);
    assert!(
        delta_blocks <= 2,
        "expected <= 2 blocks while reading stored population, got {delta_blocks}"
    );
    assert!(
        delta_bytes < word_bytes,
        "expected fewer bytes ({delta_bytes}) than word payload ({word_bytes})"
    );
    assert!(
        live_after.saturating_sub(live_before) < row_count * size_of::<CellWord>(),
        "retained bytes ({}) must stay below word payload ({word_bytes})",
        live_after.saturating_sub(live_before),
    );
    for piece in store.pieces(&pop, ColumnNumber::from(0), CellWord::from(1_u64)) {
        let hit = piece.find(ColumnNumber::from(0), CellWord::from(1_u64), |_| {
            RowHit::Hit
        });
        assert_eq!(hit, RowHit::Hit);
    }
    let live_after_repeat = live_bytes();
    assert_eq!(
        live_after_repeat, live_after,
        "repeat population piece reads must retain zero additional heap bytes: first={live_after} repeat={live_after_repeat}"
    );
    store.release(pop);
    let live_after_release = live_bytes();
    assert!(
        live_after_release < live_after_repeat,
        "releasing population must free retained heap bytes: before_release={live_after_repeat} after_release={live_after_release}"
    );
}

/// Factory for the selected test pool and recorder.
type TestFactory<P, I> = ryo_store::Stores<P, I, crate::worker_builder::TableWorker<I>>;
/// Concrete worker opened by the fixture.
type BuiltStore<P, I> = <TestFactory<P, I> as ryo_table::StoreFactory>::Store;
