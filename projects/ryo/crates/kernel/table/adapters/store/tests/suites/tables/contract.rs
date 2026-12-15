//! Store contract checks.
use crate::subject::tables::types::StorePoint;
use crate::support::instruments::recorder::{Event, LocalInstruments};
use crate::support::pool::fake::CountingPool;
use crate::support::shape::builder::make_shape;
use instrumentation::Instruments;
use instrumentation::PointName;
use instrumentation::outcome_literal;
use instrumentation::{Off, point_literal};
use ryo_table::answer_write::interface::AnswerWriteServicePort as _;
use ryo_table::column_pool::interface::ColumnPoolServicePort;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::AnswerLocation;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::FileRenumbering;
use ryo_table::table::types::Half;
use ryo_table::table::types::PackedColumn;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table::types::WordRenumbering;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_fill::interface::TableFillServicePort;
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

#[test]
fn store_reads_filled_cells_in_place() {
    let kit = LocalInstruments::default();
    let stores = stores(crate::pool::new(kit.clone()), kit.clone());
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = make_shape(&[("a", CellKind::Number), ("b", CellKind::Number)]);
    let prepared = store.prepare(&shape);

    // Check exact expected set-call event sequence on fill + validate + bind.
    kit.clear();
    let mut filler = store.write_filled(&prepared);
    let mut col_a = filler.take();
    col_a.push(CellWord::from(10_u64));
    filler.column(col_a);
    let mut col_b = filler.take();
    col_b.push(CellWord::from(20_u64));
    filler.column(col_b);
    let validated = match filler.filled() {
        Ok(slot) => slot,
        Err(error) => panic!("filled failed: {error:?}"),
    };
    let table = store.bound(&validated);

    let events = kit.events();
    let p_write_filled: PointName = StorePoint::TablesWriteFilled.into();
    let p_pool_list: PointName = StorePoint::PoolList.into();
    let p_pool_take: PointName = StorePoint::PoolTake.into();
    let p_take: PointName = StorePoint::FillTake.into();
    let p_col: PointName = StorePoint::FillColumn.into();
    let p_filled: PointName = StorePoint::TablesFilled.into();
    assert_eq!(
        events,
        vec![
            Event::Enter(p_write_filled),
            Event::Enter(p_pool_list),
            Event::Leave(p_pool_list),
            Event::Enter(p_pool_take),
            Event::Leave(p_pool_take),
            Event::Leave(p_write_filled),
            Event::Enter(p_take),
            Event::Leave(p_take),
            Event::Enter(p_col),
            Event::Leave(p_col),
            Event::Enter(p_take),
            Event::Leave(p_take),
            Event::Enter(p_col),
            Event::Leave(p_col),
            Event::Enter(p_filled),
            Event::Outcome(p_filled, outcome_literal(b"ok")),
            Event::Leave(p_filled),
        ]
    );

    // Reading Number-only fills at N and 4N through cell() and column().at() triggers ZERO translations.
    kit.clear();
    for count in [16_u32, 64_u32] {
        let mut fill = store.write_filled(&prepared);
        let col0: Vec<CellWord> = (0..count)
            .map(|row| CellWord::from(u64::from(row)))
            .collect();
        let col1: Vec<CellWord> = (0..count)
            .map(|row| CellWord::from(u64::from(row) * 3))
            .collect();
        fill.column(col0);
        fill.column(col1);
        let slot = match fill.filled() {
            Ok(valid) => valid,
            Err(error) => panic!("filled failed: {error:?}"),
        };
        let bound = store.bound(&slot);
        let reader = store.read(&bound);
        let cursor = reader.column(ColumnNumber::from(1));
        for row in 0..count {
            let ord = RowNumber::from(row);
            assert_eq!(
                reader.cell(ord, ColumnNumber::from(0)),
                CellWord::from(u64::from(row))
            );
            assert_eq!(cursor.at(ord), CellWord::from(u64::from(row) * 3));
        }
    }
    assert_eq!(kit.pair(StorePoint::ReaderTranslate), (0, 0));

    // Planted owned write enters pool.list / pool.take / writer.finish and reads identically.
    let mut writer = store.write(&prepared, RowCount::from(2));
    writer.row(&[CellWord::from(1_u64), CellWord::from(2_u64)]);
    let owned = writer.finish();
    assert_eq!(
        store
            .read(&owned)
            .cell(RowNumber::from(0), ColumnNumber::from(1)),
        CellWord::from(2_u64)
    );
    assert_eq!(kit.pair(StorePoint::PoolTake), (3, 3));
    store.release(table);
    store.release(owned);
}

/// All 29 `StorePoint` variants that must record balanced positive enters and leaves.
const ALL_STORE_POINTS: [StorePoint; 29] = [
    StorePoint::TableOwned,
    StorePoint::PackSlice,
    StorePoint::ReaderMatching,
    StorePoint::FactoryWorker,
    StorePoint::TablesPrepare,
    StorePoint::TablesWrite,
    StorePoint::TablesWriteRetained,
    StorePoint::TablesWriteFilled,
    StorePoint::TablesDistinct,
    StorePoint::TablesRelease,
    StorePoint::TablesPack,
    StorePoint::TablesRenumber,
    StorePoint::TablesPopulation,
    StorePoint::TablesAnswers,
    StorePoint::ReaderTranslate,
    StorePoint::ReaderIndex,
    StorePoint::PopulationPostings,
    StorePoint::PopulationFull,
    StorePoint::WriterColumn,
    StorePoint::WriterGather,
    StorePoint::WriterAppend,
    StorePoint::WriterFinish,
    StorePoint::FillTake,
    StorePoint::FillColumn,
    StorePoint::PoolTake,
    StorePoint::PoolShare,
    StorePoint::PoolList,
    StorePoint::PoolGive,
    StorePoint::TablesFilled,
];

/// Exercises pack, renumber, population, postings, full materialization, and answers on `store`.
fn exercise_pack_population_and_answers<S>(
    store: &mut S,
    prepared: &S::Prepared,
    prepared_wrong: &S::Prepared,
) where
    S: WorkerTablesServicePort,
{
    let mut unsorted_w = store.write(prepared, RowCount::from(3));
    unsorted_w.row(&[
        CellWord::from((1_u64 << 32_u32) + 9),
        CellWord::from(30_u64),
    ]);
    unsorted_w.row(&[
        CellWord::from((1_u64 << 32_u32) + 2),
        CellWord::from(10_u64),
    ]);
    unsorted_w.row(&[
        CellWord::from((1_u64 << 32_u32) + 5),
        CellWord::from(20_u64),
    ]);
    let unsorted_t = unsorted_w.finish();

    let packed_ok = match store.pack(
        &unsorted_t,
        CellWord::from(1_u64),
        [PackedColumn::Original, PackedColumn::Original],
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack ok failed: {error:?}"),
    };
    let packed_bad = store.pack(&unsorted_t, CellWord::from(1_u64), [PackedColumn::Original]);
    assert_eq!(
        packed_bad.err(),
        Some(TableError::WrongColumnCount {
            filled: Count::from(1),
            shape: Count::from(2),
        })
    );

    let files = [Half::from(0), Half::from(2)];
    let renumbered = store.renumber(packed_ok, FileRenumbering(&files), WordRenumbering(&[]));
    let pop_ok = match store.population(prepared, &[&renumbered]) {
        Ok(pop) => pop,
        Err(error) => panic!("population ok failed: {error:?}"),
    };
    assert_eq!(
        store.population(prepared_wrong, &[&renumbered]).err(),
        Some(TableError::ShapesDiffer)
    );
    let piece = store
        .pieces(&pop_ok, ColumnNumber::from(1), CellWord::from(10_u64))
        .next()
        .expect("piece");
    let _hit = piece
        .find(ColumnNumber::from(1), CellWord::from(10_u64))
        .next();
    let mut found = vec![RowNumber::from(99)];
    piece.matching(ColumnNumber::from(1), CellWord::from(10_u64), &mut found);
    assert_eq!(found, [RowNumber::from(1)]);
    let _full_col = store.read(&pop_ok).column(ColumnNumber::from(0));
    let _full_rows = store
        .read(&pop_ok)
        .rows_of(ColumnNumber::from(1), CellWord::from(10_u64));

    let mut ans = store.write_answers(prepared, RowCount::from(1));
    ans.answer(
        Box::from([CellWord::from(1_u64), CellWord::from(2_u64)]),
        AnswerLocation {
            line: Half::from(1),
            column: Half::from(1),
        },
    );
    let _answers = ans.finish();
    store.release(unsorted_t);
    store.release(pop_ok);
}

#[test]
fn store_enters_every_point() {
    let kit = LocalInstruments::default();
    let stores = stores(crate::pool::new(kit.clone()), kit.clone());
    let mut store = stores.worker(WorkerShare(Count::from(1)));

    let shape = make_shape(&[("node", CellKind::Node), ("num", CellKind::Number)]);
    let wrong_shape = make_shape(&[("other", CellKind::Number)]);
    let prepared = store.prepare(&shape);
    let prepared_wrong = store.prepare(&wrong_shape);

    kit.clear();
    let mut writer = store.write(&prepared, RowCount::from(2));
    assert_eq!(kit.pair(StorePoint::PoolTake), (1, 1));
    writer.row(&[CellWord::from(10_u64), CellWord::from(1_u64)]);
    writer.row(&[CellWord::from(10_u64), CellWord::from(1_u64)]);
    let table_a = writer.finish();

    let mut writer_b = store.write(&prepared, RowCount::from(2));
    let mut taken_col = TableFillServicePort::take(&mut writer_b);
    taken_col.push(CellWord::from(20_u64));
    TableFillServicePort::column(&mut writer_b, taken_col);
    TableWriteServicePort::column(&mut writer_b, vec![CellWord::from(2_u64)]);
    let table_b = writer_b.finish();

    let mut writer_c = store.write_retained(&prepared, RowCount::from(4));
    let reader_a = store.read(&table_a);
    writer_c.gather(
        columns(&reader_a).map(|column| column.take(1)),
        RowCount::from(1),
    );
    let reader_b = store.read(&table_b);
    writer_c.append(columns(&reader_b), reader_b.rows());
    let table_c = writer_c.finish();
    let _rows = store
        .read(&table_c)
        .rows_of(ColumnNumber::from(0), CellWord::from(10_u64));

    let deduped = store.distinct(table_a);
    store.release(deduped);

    let mut fill_ok = store.write_filled(&prepared);
    let mut f0 = fill_ok.take();
    f0.extend([
        CellWord::from((1_u64 << 32_u32) + 5),
        CellWord::from((1_u64 << 32_u32) + 6),
    ]);
    fill_ok.column(f0);
    let mut f1 = fill_ok.take();
    f1.extend([CellWord::from(100_u64), CellWord::from(200_u64)]);
    fill_ok.column(f1);
    let slot = match fill_ok.filled() {
        Ok(valid) => valid,
        Err(error) => panic!("filled ok failed: {error:?}"),
    };
    let bound = store.bound(&slot);
    let _translated_col = store.read(&bound).column(ColumnNumber::from(0));

    let mut fill_bad = store.write_filled(&prepared);
    fill_bad.column(vec![CellWord::from(1_u64)]);
    assert_eq!(
        fill_bad.filled().err(),
        Some(TableError::WrongColumnCount {
            filled: Count::from(1),
            shape: Count::from(2),
        })
    );

    exercise_pack_population_and_answers(&mut store, &prepared, &prepared_wrong);

    let _second = stores.worker(WorkerShare(Count::from(1)));
    store.release(table_b);
    store.release(table_c);
    store.release(bound);
    drop(store.prepare(&shape));

    for point in ALL_STORE_POINTS {
        let (enters, leaves) = kit.pair(point);
        assert!(enters > 0, "point {point:?} was never entered");
        assert_eq!(enters, leaves, "point {point:?} had unbalanced leaves");
    }

    let ok = outcome_literal(b"ok");
    let refused = outcome_literal(b"refused");
    for fallible in [
        StorePoint::TablesFilled,
        StorePoint::TablesPack,
        StorePoint::TablesPopulation,
    ] {
        assert_eq!(kit.outcomes(fallible), vec![ok, refused]);
    }
}

#[test]
fn stores_take_and_give_columns_through_the_injected_pool() {
    // Public PointName conversion check.
    let take_point: PointName = StorePoint::PoolTake.into();
    assert_eq!(take_point, point_literal(b"store.pool.take"));

    let pool = CountingPool::default();
    let stores = stores(pool.clone(), Off);
    let shape_one = make_shape(&[("a", CellKind::Number)]);
    let shape_three = make_shape(&[
        ("a", CellKind::Number),
        ("b", CellKind::Number),
        ("c", CellKind::Number),
    ]);

    {
        let mut store = stores.worker(WorkerShare(Count::from(1)));
        assert_eq!(pool.calls().shares, 1);

        // 1. write opens all 3 columns in ONE list + ONE take; unfinished drop returns via ONE give.
        let prep_three = store.prepare(&shape_three);
        {
            let _unfinished = store.write(&prep_three, RowCount::from(8));
            assert_eq!(pool.calls().lists, 1);
            assert_eq!(pool.calls().takes, 1);
            assert_eq!(pool.calls().taken_columns, 3);
        }
        assert_eq!(pool.calls().gives, 1);

        // 2. Build a 1-column source (even empty) and call write_prefix for a 3-column shape:
        //    acquires ONLY source.width() == 1 column in ONE take; externally built tails add NO take!
        let prep_one = store.prepare(&shape_one);
        let mut src_writer = store.write(&prep_one, RowCount::from(2));
        src_writer.row(&[CellWord::from(11_u64)]);
        src_writer.row(&[CellWord::from(22_u64)]);
        let source = src_writer.finish();
        let takes_before_prefix = pool.calls().takes;
        let columns_before_prefix = pool.calls().taken_columns;

        let src_reader = store.read(&source);
        let mut prefix_writer =
            store.write_prefix(&prep_three, src_reader.width(), src_reader.rows());
        assert_eq!(pool.calls().takes, takes_before_prefix + 1);
        assert_eq!(pool.calls().taken_columns, columns_before_prefix + 1);
        prefix_writer.append(columns(&src_reader), src_reader.rows());
        // Adopt two computed tail buffers without taking from pool.
        TableWriteServicePort::column(
            &mut prefix_writer,
            vec![CellWord::from(100_u64), CellWord::from(200_u64)],
        );
        TableWriteServicePort::column(
            &mut prefix_writer,
            vec![CellWord::from(300_u64), CellWord::from(400_u64)],
        );
        assert_eq!(pool.calls().takes, takes_before_prefix + 1);
        let extended = prefix_writer.finish();
        assert_eq!(store.read(&extended).width(), Count::from(3));
        assert_eq!(
            store
                .read(&extended)
                .cell(RowNumber::from(1), ColumnNumber::from(2)),
            CellWord::from(400_u64)
        );

        // 3. Explicit TableFillServicePort::take on a write_prefix tail column acquires its own column from the pool,
        //    while write -> TableFillServicePort::take -> TableFillServicePort::column reuses the pre-acquired slot without extra take.
        let mut tail_writer =
            store.write_prefix(&prep_three, src_reader.width(), src_reader.rows());
        tail_writer.append(columns(&src_reader), src_reader.rows());
        let takes_before_tail = pool.calls().takes;
        let mut tail_col = TableFillServicePort::take(&mut tail_writer);
        assert_eq!(pool.calls().takes, takes_before_tail + 1);
        tail_col.extend_from_slice(&[CellWord::from(5_u64), CellWord::from(6_u64)]);
        TableFillServicePort::column(&mut tail_writer, tail_col);
        TableWriteServicePort::column(
            &mut tail_writer,
            vec![CellWord::from(7_u64), CellWord::from(8_u64)],
        );
        let tail_table = tail_writer.finish();

        let mut reuse_writer = store.write(&prep_one, RowCount::from(4));
        let takes_before_reuse = pool.calls().takes;
        let mut reused_col = TableFillServicePort::take(&mut reuse_writer);
        assert_eq!(pool.calls().takes, takes_before_reuse);
        reused_col.push(CellWord::from(5_u64));
        TableFillServicePort::column(&mut reuse_writer, reused_col);
        let explicit_table = reuse_writer.finish();
        store.release(tail_table);

        // 4. Empty 1-column source still opens source.width() == 1 column on write_prefix.
        let empty_src = store.write(&prep_one, RowCount::from(0)).finish();
        let empty_reader = store.read(&empty_src);
        let taken_before_empty_prefix = pool.calls().taken_columns;
        let mut empty_prefix =
            store.write_prefix(&prep_three, empty_reader.width(), empty_reader.rows());
        assert_eq!(pool.calls().taken_columns, taken_before_empty_prefix + 1);
        empty_prefix.append(columns(&empty_reader), empty_reader.rows());
        store.release(empty_prefix.finish());

        // Dropping clones returns columns only on last drop.
        let gives_before_clone = pool.calls().gives;
        let ext_clone = extended.clone();
        store.release(ext_clone);
        assert_eq!(pool.calls().gives, gives_before_clone);
        store.release(extended);
        assert_eq!(pool.calls().gives, gives_before_clone + 1);

        store.release(source);
        store.release(explicit_table);
        store.release(empty_src);
    }
    assert_eq!(pool.calls().restores, 1);
}

/// Asserts that numeric columns stay lent across > `rows` cell and cursor asks without translating.
fn assert_numeric_stays_lent<S>(store: &S, view: &S::Table, kit: &LocalInstruments, rows: u32)
where
    S: WorkerTablesServicePort,
{
    let reader = store.read(view);
    let cursor = reader.column(ColumnNumber::from(2));
    for row in 0_u32..rows {
        let ord = RowNumber::from(row);
        let expected = CellWord::from(u64::from(row) + 1000);
        assert_eq!(reader.cell(ord, ColumnNumber::from(2)), expected);
        assert_eq!(cursor.at(ord), expected);
    }
    assert_eq!(kit.pair(StorePoint::ReaderTranslate), (2, 2));
}

#[test]
fn a_lent_column_is_translated_once_inside_the_store() {
    let kit = LocalInstruments::default();
    let stores = stores(crate::pool::new(kit.clone()), kit.clone());
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = make_shape(&[
        ("node", CellKind::Node),
        ("sym", CellKind::Symbol),
        ("num", CellKind::Number),
    ]);
    let prepared = store.prepare(&shape);

    // 128-row fill:
    // - cell threshold: asked * 8 >= 128 => 16th cell ask installs cache.
    // - column threshold: asked * 4 >= 128 => 32nd column ask installs cache.
    // - numeric column never translates.
    let rows = 128_u32;
    let mut filler = store.write_filled(&prepared);
    filler.column(
        (0..rows)
            .map(|row| CellWord::from((5_u64 << 32_u32) + u64::from(row)))
            .collect(),
    );
    filler.column(
        (0..rows)
            .map(|row| CellWord::from(u64::from(row)))
            .collect(),
    );
    filler.column(
        (0..rows)
            .map(|row| CellWord::from(u64::from(row) + 1000))
            .collect(),
    );
    let slot = match filler.filled() {
        Ok(valid) => valid,
        Err(error) => panic!("filled failed: {error:?}"),
    };
    let dict: Vec<Half> = (0..rows).map(|row| Half::from(row + 500)).collect();
    let dictionary = ryo_table::factory::new(kit.clone(), IndexSpare::default());
    store.bind_words(&slot, {
        dictionary.word_map(
            WordRenumbering(&dict),
            dictionary.reserved_words(CellWord::from(0_u64)),
        )
    });

    // Two distinct views of the same validated slot share one ask counter and translation cache.
    let view_a = store.bound(&slot);
    let view_b = store.bound(&slot);

    // 1. Cell threshold on column 0 (Node): 15 sparse cell asks stay untranslated; 16th installs once.
    for ask in 0_u32..15 {
        let reader = if ask % 2 == 0 {
            store.read(&view_a)
        } else {
            store.read(&view_b)
        };
        assert_eq!(
            reader.cell(RowNumber::from(ask), ColumnNumber::from(0)),
            CellWord::from(u64::from(ask))
        );
    }
    assert_eq!(kit.pair(StorePoint::ReaderTranslate), (0, 0));
    assert_eq!(
        store
            .read(&view_b)
            .cell(RowNumber::from(15), ColumnNumber::from(0)),
        CellWord::from(15_u64)
    );
    assert_eq!(kit.pair(StorePoint::ReaderTranslate), (1, 1));

    // Warm reads on both views do not translate again.
    for row in 0_u32..rows {
        assert_eq!(
            store
                .read(&view_a)
                .cell(RowNumber::from(row), ColumnNumber::from(0)),
            CellWord::from(u64::from(row))
        );
    }
    assert_eq!(kit.pair(StorePoint::ReaderTranslate), (1, 1));

    // 2. Column threshold on column 1 (Symbol): 31 column asks stay untranslated; 32nd installs once.
    for ask in 0_u32..31 {
        let reader = if ask % 2 == 0 {
            store.read(&view_a)
        } else {
            store.read(&view_b)
        };
        let cursor = reader.column(ColumnNumber::from(1));
        assert_eq!(
            cursor.at(RowNumber::from(ask)),
            CellWord::from(u64::from(ask) + 500)
        );
    }
    assert_eq!(kit.pair(StorePoint::ReaderTranslate), (1, 1));
    let reader_install = store.read(&view_a);
    let installed_cursor = reader_install.column(ColumnNumber::from(1));
    assert_eq!(
        installed_cursor.at(RowNumber::from(127)),
        CellWord::from(627_u64)
    );
    assert_eq!(kit.pair(StorePoint::ReaderTranslate), (2, 2));

    // Repeated warm column asks do not translate again.
    let reader_warm = store.read(&view_b);
    let warm_cursor = reader_warm.column(ColumnNumber::from(1));
    assert_eq!(warm_cursor.at(RowNumber::from(42)), CellWord::from(542_u64));
    assert_eq!(kit.pair(StorePoint::ReaderTranslate), (2, 2));

    assert_numeric_stays_lent(&store, &view_a, &kit, rows);
}

#[test]
fn workers_forward_shares_and_return_the_last_retained_charge() {
    let pool = CountingPool::default();
    let stores = stores(pool.clone(), Off);
    let zero = stores.worker(WorkerShare(0.into()));
    assert_eq!(pool.calls().latest_workers, 0);
    drop(zero);
    let mut outer = stores.worker(WorkerShare(1.into()));
    assert_eq!(pool.calls().latest_workers, 1);
    let first = stores.worker(WorkerShare(2.into()));
    let second = stores.worker(WorkerShare(2.into()));
    assert_eq!(pool.calls().shares, 4);
    assert_eq!(pool.calls().latest_workers, 2);
    drop(second);
    drop(first);
    assert_eq!(pool.calls().restores, 3);
    let shape = make_shape(&[("key", CellKind::Number)]);
    let step = outer.prepare(&shape);
    let mut writer = outer.write_retained(&step, 8.into());
    assert_eq!(pool.calls().retained, 8);
    for key in 0_u64..32 {
        writer.row(&[CellWord::from(key)]);
    }
    let table = writer.finish();
    let retained = pool.calls().retained;
    assert!(retained >= 32, "retained charge tracks column growth");
    let another = table.clone();
    outer.release(table);
    assert_eq!(pool.calls().retained, retained);
    outer.release(another);
    assert_eq!(pool.calls().retained, 0);
    drop(outer);
    assert_eq!(pool.calls().restores, 4);
}
