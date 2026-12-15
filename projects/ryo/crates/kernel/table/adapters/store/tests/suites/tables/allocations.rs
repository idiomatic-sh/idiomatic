//! Store allocations checks.
use crate::shape_builder::make_shape;
use crate::{blocks, bytes, isolated, live_bytes};
use instrumentation::Instruments;
use instrumentation::Off;
use ryo_table::column_pool::interface::ColumnPoolServicePort;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::ColumnNumber;
use ryo_table::table::types::Count;
use ryo_table::table::types::PackedColumn;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table::types::ShapeColumn;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_fill::interface::TableFillServicePort as _;
use ryo_table::table_read::interface::TableReadServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort;
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

fn stores(
    pool: impl ColumnPoolServicePort,
    kit: impl Instruments,
) -> impl TablesServicePort + Clone + Send {
    let table = ryo_table::factory::new(kit.clone(), IndexSpare::default());
    crate::subject::factory::new(
        pool,
        table.clone().row_key(),
        table.clone().row_lookup(),
        table,
        kit,
    )
}

fn columns(
    reader: &impl TableColumnsServicePort,
) -> impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>> {
    (0..usize::from(reader.width())).map(|i| {
        let cursor = reader.column(ColumnNumber::from(u32::try_from(i).expect("column")));
        (0..usize::from(reader.rows()))
            .map(move |j| cursor.at(RowNumber::from(u32::try_from(j).expect("row"))))
    })
}

/// Checks cold 1-to-3 `write_prefix` + `append` adopts external tails without copying them.
fn assert_prefix_append_adopts_tails<S>(store: &mut S)
where
    S: WorkerTablesServicePort,
{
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
    let mut wide_w = store.write_prefix(&prep_three, reader.width(), reader.rows());
    wide_w.append(columns(&reader), reader.rows());
    TableWriteServicePort::column(&mut wide_w, first_tail);
    TableWriteServicePort::column(&mut wide_w, second_tail);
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

    let stores = stores(crate::pool::new(Off), Off);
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

    let stores = stores(crate::pool::new(Off), Off);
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
        let hit = piece
            .find(ColumnNumber::from(0), CellWord::from(1_u64))
            .next();
        assert!(hit.is_some());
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
        let hit = piece
            .find(ColumnNumber::from(0), CellWord::from(1_u64))
            .next();
        assert!(hit.is_some());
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

#[test]
fn allocations_do_not_grow_with_rows_or_the_graph() {
    if !isolated(concat!(
        module_path!(),
        "::allocations_do_not_grow_with_rows_or_the_graph"
    )) {
        return;
    }
    let _profiler = dhat::Profiler::builder().testing().build();

    let stores = stores(crate::pool::new(Off), Off);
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
            dst_w.gather(
                col_indices.iter().map(|&column| {
                    let cursor = reader.column(column);
                    row_indices.iter().map(move |&row| cursor.at(row))
                }),
                RowCount::from(row_indices.len()),
            );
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
fn assert_metadata_only_assembly_and_prepare<S>(store: &mut S)
where
    S: WorkerTablesServicePort,
{
    let pop_shape = make_shape(&[("file", CellKind::File), ("n", CellKind::Number)]);
    let pop_prep = store.prepare(&pop_shape);
    let build_pair = |worker: &mut S, count: usize| {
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

    let stores = stores(crate::pool::new(Off), Off);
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

    let stores = stores(crate::pool::new(Off), Off);
    let shape = make_shape(&[("id", CellKind::Number)]);

    let mut worker_a = stores.worker(WorkerShare(Count::from(1)));
    let mut worker_b = stores.worker(WorkerShare(Count::from(4)));
    let prep_a = worker_a.prepare(&shape);
    let prep_b = worker_b.prepare(&shape);

    let mut fill_a = worker_a.write_filled(&prep_a);
    fill_a.column(vec![CellWord::from(101_u64), CellWord::from(102_u64)]);
    let slot_a = match fill_a.filled() {
        Ok(valid) => valid,
        Err(error) => panic!("fill_a failed: {error:?}"),
    };
    let table_a = worker_a.bound(&slot_a);

    let mut fill_b = worker_b.write_filled(&prep_b);
    fill_b.column(vec![CellWord::from(201_u64), CellWord::from(202_u64)]);
    let slot_b = match fill_b.filled() {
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
