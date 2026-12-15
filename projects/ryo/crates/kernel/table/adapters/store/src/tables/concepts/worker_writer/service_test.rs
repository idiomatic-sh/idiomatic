//! Unit tests for `FillWriter` spare reclamation across failed and successful fills.

use super::super::worker_reader::interface::WorkerReaderServicePort as _;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::rc::Rc;

#[test]
fn reset_reclaims_a_local_population_even_if_the_visit_failed_before_index() {
    let pool = crate::tables::types_test::pool::new(Off);
    let stores = crate::tables::types_test::stores(pool.clone(), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[("a", CellKind::Number), ("b", CellKind::Number)]);
    let prepared = store.prepare(&shape);

    // 1. First successful file fill produces columns whose backing returns to `prepared.spare` on drop.
    let mut first_fill = store.write_filled(&prepared);
    let mut c0 = Vec::with_capacity(64);
    c0.push(CellWord::from(1_u64));
    let mut c1 = Vec::with_capacity(64);
    c1.push(CellWord::from(2_u64));
    let saved_ptr_0 = c0.as_ptr();
    let saved_ptr_1 = c1.as_ptr();
    first_fill.column(c0);
    first_fill.column(c1);
    let first_slot = match first_fill.filled() {
        Ok(slot) => slot,
        Err(error) => panic!("first fill failed: {error:?}"),
    };
    let first_table = store.bound(&first_slot);
    drop(first_slot);
    store.release(first_table);

    // 2. A malformed fill refused by `filled` drops its own submitted columns and automatically
    //    returns its unused available spares back to the bounded column pool.
    let room = Rc::new(WorkerRoom::default());
    let writers = super::factory::new(crate::tables::types_test::context(pool.clone(), room), Off);
    let mut bad_fill = writers.open_filler(&prepared);
    bad_fill.column(vec![CellWord::from(99_u64)]);
    let refused = bad_fill.filled();
    assert_eq!(
        refused.err(),
        Some(TableError::WrongColumnCount {
            filled: Count::from(1),
            shape: Count::from(2),
        })
    );

    // 3. Second file's fill takes the reclaimed buffers from the bounded pool without allocating.
    let mut second_fill = store.write_filled(&prepared);
    let mut reused_0 = second_fill.take();
    let mut reused_1 = second_fill.take();
    assert!(reused_0.as_ptr() == saved_ptr_0 || reused_0.as_ptr() == saved_ptr_1);
    assert!(reused_1.as_ptr() == saved_ptr_0 || reused_1.as_ptr() == saved_ptr_1);
    assert_ne!(reused_0.as_ptr(), reused_1.as_ptr());
    reused_0.push(CellWord::from(7_u64));
    reused_1.push(CellWord::from(8_u64));
    second_fill.column(reused_0);
    second_fill.column(reused_1);
    let second_slot = match second_fill.filled() {
        Ok(slot) => slot,
        Err(error) => panic!("second fill failed: {error:?}"),
    };
    let second_table = store.bound(&second_slot);
    assert_eq!(
        store
            .read(&second_table)
            .cell(RowNumber::from(0), ColumnNumber::from(1)),
        CellWord::from(8_u64)
    );
}

#[test]
fn write_take_column_reuses_pre_acquired_buffer_and_returns_displaced() {
    let pool = crate::tables::types_test::pool::new(Off);
    let stores = crate::tables::types_test::stores(pool.clone(), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[("a", CellKind::Number), ("b", CellKind::Number)]);
    let prepared = store.prepare(&shape);

    // Prewarm pool with two 64-word buffers and verify write -> take -> column keeps them intact.
    let mut first = store.write(&prepared, RowCount::from(64));
    let mut c0 = TableFillServicePort::take(&mut first);
    let mut c1 = TableFillServicePort::take(&mut first);
    assert!(c0.capacity() >= 64);
    assert!(c1.capacity() >= 64);
    let ptr0 = c0.as_ptr();
    let ptr1 = c1.as_ptr();
    c0.push(CellWord::from(10_u64));
    c1.push(CellWord::from(20_u64));
    TableFillServicePort::column(&mut first, c0);
    TableFillServicePort::column(&mut first, c1);
    let table1 = first.finish();
    store.release(table1);

    // Second write -> take -> column reuses the exact pooled buffers without allocating.
    let mut second = store.write(&prepared, RowCount::from(64));
    let mut r0 = TableFillServicePort::take(&mut second);
    let mut r1 = TableFillServicePort::take(&mut second);
    assert!(r0.as_ptr() == ptr0 || r0.as_ptr() == ptr1);
    assert!(r1.as_ptr() == ptr0 || r1.as_ptr() == ptr1);
    assert_ne!(r0.as_ptr(), r1.as_ptr());
    r0.push(CellWord::from(30_u64));
    r1.push(CellWord::from(40_u64));
    TableFillServicePort::column(&mut second, r0);
    TableFillServicePort::column(&mut second, r1);
    let table2 = second.finish();
    assert_eq!(
        store
            .read(&table2)
            .cell(RowNumber::from(0), ColumnNumber::from(1)),
        CellWord::from(40_u64)
    );
    store.release(table2);

    // Displacing a pre-acquired slot with a fresh Vec returns the displaced buffer to the pool.
    let mut third = store.write(&prepared, RowCount::from(64));
    TableWriteServicePort::column(&mut third, vec![CellWord::from(1_u64)]);
    drop(third);
}

use crate::tables::concepts::worker_writer::interface::WorkerWriterServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;

#[test]
fn each_open_mode_preserves_the_supplied_cells() {
    let context = crate::tables::types_test::context(
        crate::tables::types_test::pool::new(Off),
        Rc::default(),
    );
    check_isolation(context.as_ref());
    check(&super::factory::new(context, Off));
}
fn check_isolation<C>(_: &C)
where
    C: super::super::worker_table::interface::WorkerTableServicePort,
{
    use crate::tables::types_test::WorkerLocal as _;
    use std::marker::PhantomData;
    PhantomData::<super::service::WorkerWriter<C>>.require_local();
    PhantomData::<super::service::FillWriter<C>>.require_local();
}

fn check<C>(service: &impl super::interface::WorkerWriterServicePort<C>)
where
    C: super::super::worker_table::interface::WorkerTableServicePort<Kit = Off>,
{
    use super::super::prepared_shape::interface::PreparedShapeServicePort as _;
    let shape = test_shape(&[("key", CellKind::Number)]);
    let shapes = super::super::prepared_shape::factory::new(Off);
    let prepared = shapes.open(&shape);
    let reader = super::super::worker_reader::factory::new::<C, _>(Off);
    let empty = RowCount::from(0);
    let first = RowNumber::from(0);
    let column = ColumnNumber::from(0);
    let single_word = CellWord::from(13_u64);
    let gathered_words = [CellWord::from(7_u64), CellWord::from(5_u64)];
    let tail = CellWord::from(3_u64);
    let one = RowCount::from(1);
    let two = RowCount::from(2);

    // Use separate writers so each publication depends on one command only.
    let before_single = service.open_pooled(&prepared, two);
    let empty_single = before_single.finish();
    assert_eq!(RowCount::from(&empty_single), empty);
    let mut single = service.open_pooled(&prepared, two);
    single.row(&[single_word]);
    let single_table = single.finish();
    assert_eq!(RowCount::from(&single_table), one);
    assert_eq!(reader.open(&single_table).cell(first, column), single_word);

    let before_selected = service.open_pooled(&prepared, two);
    let empty_selected = before_selected.finish();
    assert_eq!(RowCount::from(&empty_selected), empty);
    let mut selected = service.open_pooled(&prepared, two);
    selected.gather([gathered_words.into_iter()].into_iter(), two);
    let gathered = selected.finish();
    assert_eq!(RowCount::from(&gathered), two);
    let view = reader.open(&gathered);
    assert_eq!(view.cell(first, column), gathered_words[0]);
    assert_eq!(view.cell(1.into(), column), gathered_words[1]);

    let before_appended = service.open_pooled(&prepared, two);
    let empty_appended = before_appended.finish();
    assert_eq!(RowCount::from(&empty_appended), empty);
    let mut appended = service.open_pooled(&prepared, two);
    appended.append([[tail].into_iter()].into_iter(), one);
    let appended_table = appended.finish();
    assert_eq!(RowCount::from(&appended_table), one);
    assert_eq!(reader.open(&appended_table).cell(first, column), tail);

    let width = Count::from(0);
    let copied_cells = vec![5_u64.into()];
    let before_prefix = service.open_prefix(&prepared, width, one);
    let empty_prefix = before_prefix.finish();
    assert_eq!(RowCount::from(&empty_prefix), empty);
    let mut prefix = service.open_prefix(&prepared, width, one);
    TableWriteServicePort::column(&mut prefix, copied_cells);
    let prefix_table = prefix.finish();
    assert_eq!(RowCount::from(&prefix_table), one);
    assert_single_column(&prefix_table, CellWord::from(5_u64), Count::from(0));
    let empty_column = Vec::<CellWord>::new();
    assert_eq!(service.open_retained(&prepared, two).take(), empty_column);
    assert_eq!(service.open_filler(&prepared).take(), empty_column);
    let mut cells = service.open_retained(&prepared, two).take();
    assert_eq!(cells, Vec::<CellWord>::new());
    assert_eq!(cells.capacity(), 2);
    cells.push(4_u64.into());
    let before_retained = service.open_retained(&prepared, two);
    let empty_retained = before_retained.finish();
    assert_eq!(RowCount::from(&empty_retained), empty);
    let mut retained = service.open_retained(&prepared, two);
    TableFillServicePort::column(&mut retained, cells);
    let retained_table = retained.finish();
    assert_eq!(RowCount::from(&retained_table), one);
    assert_single_column(&retained_table, CellWord::from(4_u64), Count::from(2));
    let submitted = vec![single_word];
    let blank = service.open_filler(&prepared);
    assert_eq!(
        blank.filled().map(|validated| validated.inner.rows),
        Ok(empty)
    );
    let mut single_fill = service.open_filler(&prepared);
    single_fill.column(submitted);
    assert_eq!(
        single_fill.filled().map(|validated| validated.inner.rows),
        Ok(one)
    );
    let pair = test_shape(&[("left", CellKind::Number), ("right", CellKind::Number)]);
    let two_columns = shapes.open(&pair);
    let mut balanced = service.open_filler(&two_columns);
    balanced.column(vec![single_word]);
    balanced.column(vec![gathered_words[0]]);
    assert_eq!(
        balanced.filled().map(|validated| validated.inner.rows),
        Ok(one)
    );
    let mut uneven = service.open_filler(&two_columns);
    uneven.column(vec![single_word]);
    uneven.column(gathered_words.to_vec());
    assert_eq!(
        uneven.filled().map(|validated| validated.inner.rows),
        Err(TableError::UnequalColumnLengths)
    );
    let mut excess = service.open_filler(&prepared);
    excess.column(vec![1_u64.into()]);
    excess.column(vec![2_u64.into()]);
    assert_eq!(
        excess.filled().map(|validated| validated.inner.rows),
        Err(TableError::WrongColumnCount {
            filled: 2.into(),
            shape: 1.into()
        })
    );
}

fn assert_single_column<C>(
    table: &super::super::worker_table::interface::WorkerTable<C>,
    word: CellWord,
    retained: Count,
) where
    C: super::super::worker_table::interface::WorkerTableServicePort,
{
    use super::super::worker_table::types::TableStorage;
    let inner = table.inner.as_ref().expect("published table");
    let TableStorage::Owned(data) = &inner.storage else {
        panic!("expected owned columns")
    };
    assert_eq!(data.columns, vec![vec![word]]);
    assert_eq!(data.retained_cells, retained);
}

#[test]
fn mixed_commands_append_to_the_same_batch_in_order() {
    use super::super::prepared_shape::interface::PreparedShapeServicePort as _;
    use super::super::worker_table::types::TableStorage;
    let context = crate::tables::types_test::context(
        crate::tables::types_test::pool::new(Off),
        Rc::default(),
    );
    let service = super::factory::new(context, Off);
    let shape = test_shape(&[("key", CellKind::Number)]);
    let prepared = super::super::prepared_shape::factory::new(Off).open(&shape);
    let mut pooled = service.open_pooled(&prepared, 3.into());
    pooled.row(&[1_u64.into()]);
    pooled.gather([[CellWord::from(7_u64)].into_iter()].into_iter(), 1.into());
    pooled.append([[CellWord::from(3_u64)].into_iter()].into_iter(), 1.into());
    let table = pooled.finish();
    let TableStorage::Owned(owned) = &table.inner.as_ref().expect("pooled table").storage else {
        panic!("pooled writer must keep owned columns")
    };
    assert_eq!(owned.rows, RowCount::from(3));
    assert_eq!(
        owned.columns,
        vec![vec![
            CellWord::from(1_u64),
            CellWord::from(7_u64),
            CellWord::from(3_u64)
        ]]
    );
}

#[test]
fn provider_recovers_the_abandoned_pooled_buffer() {
    use super::super::prepared_shape::interface::PreparedShapeServicePort as _;
    let context = crate::tables::types_test::context(
        crate::tables::types_test::pool::new(Off),
        Rc::default(),
    );
    let service = super::factory::new(context, Off);
    let shape = test_shape(&[("key", CellKind::Number)]);
    let prepared = super::super::prepared_shape::factory::new(Off).open(&shape);
    // A fresh provider writer must recover the buffer from an abandoned write.
    drop(service.open_pooled(&prepared, 17.into()));
    let mut input = service.open_filler(&prepared).take();
    assert_eq!(input, Vec::<CellWord>::new());
    assert!(input.capacity() >= 17);
    input.push(8_u64.into());
    let mut filler = service.open_filler(&prepared);
    filler.column(input);
    assert_eq!(
        filler
            .filled()
            .map(|validated| validated.inner.columns.clone()),
        Ok(vec![vec![CellWord::from(8_u64)]])
    );
}
