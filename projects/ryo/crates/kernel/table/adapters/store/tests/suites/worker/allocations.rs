//! DHAT heap allocation suites for steady worker loops, clones, prepare, and isolation (`tests.tsv:27, 28, 35`).

use crate::shape_builder::make_shape;
use crate::subject::ColumnPoolService;
use crate::{blocks, bytes, isolated, live_bytes};
use instrumentation::Off;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead as _, Count, PackTables as _, PackedColumn,
    RowCount, RowNumber, Shape, ShapeColumn, StoreFactory as _, StoredRead as _, TableColumns as _,
    TableFill as _, TableRead as _, TableWrite as _, Tables as _, WorkerShare,
};

#[test]
fn allocations_do_not_grow_with_rows_or_the_graph() {
    if !isolated(concat!(
        module_path!(),
        "::allocations_do_not_grow_with_rows_or_the_graph"
    )) {
        return;
    }
    let _profiler = dhat::Profiler::builder().testing().build();

    let stores = crate::worker_builder::stores(ColumnPoolService::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = make_shape(&[("a", CellKind::Number), ("b", CellKind::Number)]);
    let prepared = store.prepare(&shape);
    let row_indices: Vec<RowNumber> = (0_u32..32).map(RowNumber::from).collect();
    let col_indices = [ColumnNumber::from(0), ColumnNumber::from(1)];

    let mut run_cycle = |iterations: usize| -> u64 {
        let start = blocks();
        for _ in 0..iterations {
            let mut src_w = store.write(&prepared, RowCount::from(32));
            for idx in 0_u64..32 {
                src_w.row(&[CellWord::from(idx), CellWord::from(idx * 2)]);
            }
            let src = src_w.finish();
            let mut dst_w = store.write(&prepared, RowCount::from(32));
            let reader = store.read(&src);
            dst_w.gather(&reader, &row_indices, &col_indices);
            let dst = dst_w.finish();
            store.release(src);
            store.release(dst);
        }
        blocks() - start
    };

    let _warm = run_cycle(2);
    let live_before = live_bytes();
    let n_blocks = run_cycle(8);
    let four_n_blocks = run_cycle(32);
    assert_eq!(four_n_blocks, n_blocks * 4);
    assert_eq!(
        live_bytes(),
        live_before,
        "released worker tables must not retain extra heap bytes across cycles"
    );
}

/// Measures constant metadata cost of population assembly and `prepare()` independent of rows/columns.
fn assert_metadata_only_assembly_and_prepare(store: &mut BuiltStore<ColumnPoolService<Off>, Off>) {
    let pop_shape = make_shape(&[("file", CellKind::File), ("n", CellKind::Number)]);
    let pop_prep = store.prepare(&pop_shape);
    let build_pair = |worker: &mut BuiltStore<ColumnPoolService<Off>, Off>, count: usize| {
        let mut pieces = Vec::new();
        for home in [1_u64, 2_u64] {
            let mut writer = worker.write(&pop_prep, RowCount::from(count));
            for row in 0..count {
                writer.row(&[
                    CellWord::from(home),
                    CellWord::from(u64::try_from(row).expect("row fits u64")),
                ]);
            }
            let built = writer.finish();
            let packed = match worker.pack(
                &built,
                CellWord::from(home),
                [PackedColumn::Original, PackedColumn::Original],
            ) {
                Ok(block) => block,
                Err(error) => panic!("pack failed: {error:?}"),
            };
            worker.release(built);
            pieces.push(packed);
        }
        pieces
    };
    let small_pieces = build_pair(store, 64);
    let large_pieces = build_pair(store, 2048);

    let warm_pop = match store.population(&pop_prep, &[&small_pieces[0], &small_pieces[1]]) {
        Ok(pop) => pop,
        Err(error) => panic!("warm pop failed: {error:?}"),
    };
    store.release(warm_pop);

    let small_blocks_start = blocks();
    let small_bytes_start = bytes();
    let small_pop = match store.population(&pop_prep, &[&small_pieces[0], &small_pieces[1]]) {
        Ok(pop) => pop,
        Err(error) => panic!("small pop failed: {error:?}"),
    };
    let small_delta = (blocks() - small_blocks_start, bytes() - small_bytes_start);
    store.release(small_pop);

    let warm_large = match store.population(&pop_prep, &[&large_pieces[0], &large_pieces[1]]) {
        Ok(pop) => pop,
        Err(error) => panic!("warm large pop failed: {error:?}"),
    };
    store.release(warm_large);

    let large_blocks_start = blocks();
    let large_bytes_start = bytes();
    let large_pop = match store.population(&pop_prep, &[&large_pieces[0], &large_pieces[1]]) {
        Ok(pop) => pop,
        Err(error) => panic!("large pop failed: {error:?}"),
    };
    let large_delta = (blocks() - large_blocks_start, bytes() - large_bytes_start);
    store.release(large_pop);
    assert_eq!(small_delta, large_delta);

    let shape_2 = Shape::from(
        (0_usize..2_usize)
            .map(|idx| ShapeColumn {
                name: format!("col_{idx}").into(),
                kind: CellKind::Number,
            })
            .collect::<Vec<_>>(),
    );
    let shape_200 = Shape::from(
        (0_usize..200_usize)
            .map(|idx| ShapeColumn {
                name: format!("col_{idx}").into(),
                kind: CellKind::Number,
            })
            .collect::<Vec<_>>(),
    );
    let narrow_blocks = blocks();
    let narrow_bytes = bytes();
    let p2 = store.prepare(&shape_2);
    let narrow_delta = (blocks() - narrow_blocks, bytes() - narrow_bytes);

    let wide_blocks = blocks();
    let wide_bytes = bytes();
    let p200 = store.prepare(&shape_200);
    let wide_delta = (blocks() - wide_blocks, bytes() - wide_bytes);
    assert_eq!(narrow_delta, wide_delta);
    drop((p2, p200));
}

#[test]
fn worker_reads_and_clones_reuse_storage() {
    if !isolated(concat!(
        module_path!(),
        "::worker_reads_and_clones_reuse_storage"
    )) {
        return;
    }
    let _profiler = dhat::Profiler::builder().testing().build();

    let stores = crate::worker_builder::stores(ColumnPoolService::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = make_shape(&[
        ("c0", CellKind::Number),
        ("c1", CellKind::Number),
        ("c2", CellKind::Number),
        ("c3", CellKind::Number),
        ("c4", CellKind::Number),
    ]);
    let prepared = store.prepare(&shape);

    let mut writer = store.write(&prepared, RowCount::from(8));
    for row in 0_u64..8 {
        let key = row % 2;
        writer.row(&[
            CellWord::from(key),
            CellWord::from(key),
            CellWord::from(key),
            CellWord::from(key),
            CellWord::from(key),
        ]);
    }
    let table = writer.finish();
    let _warm = store
        .read(&table)
        .rows_of(ColumnNumber::from(0), CellWord::from(1_u64));

    let before_reads = blocks();
    let cloned = table.clone();
    let reader = store.read(&cloned);
    let reader_copy = reader;
    let cursor = reader_copy.column(ColumnNumber::from(0));
    let cursor_copy = cursor;
    let mut sum = 0_u64;
    for row in 0_u32..8 {
        sum += u64::from(reader.cell(RowNumber::from(row), ColumnNumber::from(1)));
        sum += u64::from(cursor_copy.at(RowNumber::from(row)));
    }
    let hit = reader.rows_of(ColumnNumber::from(0), CellWord::from(1_u64));
    assert_eq!(hit.0.len(), 4);
    assert!(sum > 0);
    assert_eq!(blocks() - before_reads, 0);
    store.release(cloned);
    store.release(table);

    assert_metadata_only_assembly_and_prepare(&mut store);
}

#[test]
fn workers_keep_separate_tables() {
    if !isolated(concat!(module_path!(), "::workers_keep_separate_tables")) {
        return;
    }
    let _profiler = dhat::Profiler::builder().testing().build();

    let stores = crate::worker_builder::stores(ColumnPoolService::new(Off), Off);
    let shape = make_shape(&[("id", CellKind::Number)]);

    let mut worker_a = stores.worker(WorkerShare(Count::from(1)));
    let mut worker_b = stores.worker(WorkerShare(Count::from(4)));
    let prep_a = worker_a.prepare(&shape);
    let prep_b = worker_b.prepare(&shape);

    let mut fill_a = worker_a.write_filled(&prep_a);
    fill_a.column(vec![CellWord::from(101_u64), CellWord::from(102_u64)]);
    let slot_a = match worker_a.filled(fill_a) {
        Ok(valid) => valid,
        Err(error) => panic!("fill_a failed: {error:?}"),
    };
    let table_a = worker_a.bound(&slot_a);

    let mut fill_b = worker_b.write_filled(&prep_b);
    fill_b.column(vec![CellWord::from(201_u64), CellWord::from(202_u64)]);
    let slot_b = match worker_b.filled(fill_b) {
        Ok(valid) => valid,
        Err(error) => panic!("fill_b failed: {error:?}"),
    };
    let table_b = worker_b.bound(&slot_b);

    worker_a.release(table_a);
    drop(slot_a);
    let reader_b = worker_b.read(&table_b);
    assert_eq!(reader_b.rows(), RowCount::from(2));
    assert_eq!(
        reader_b.cell(RowNumber::from(0), ColumnNumber::from(0)),
        CellWord::from(201_u64)
    );
    assert_eq!(
        reader_b.cell(RowNumber::from(1), ColumnNumber::from(0)),
        CellWord::from(202_u64)
    );
    worker_b.release(table_b);
}

/// Factory for the selected test pool and recorder.
type TestFactory<P, I> = ryo_store::Stores<P, I, crate::worker_builder::TableWorker<I>>;
/// Concrete worker opened by the fixture.
type BuiltStore<P, I> = <TestFactory<P, I> as ryo_table::StoreFactory>::Store;
