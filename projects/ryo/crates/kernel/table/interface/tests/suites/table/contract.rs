//! table contract checks.
use crate::support::tables::factory::*;
use crate::support::tables::fake::CountingStore;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::RowBuffer;
use ryo_table::table::types::{CellKind, CellWord, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_read::interface::TableReadServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::rc::Rc;

/// Require the reader and projection to be copyable.
#[test]
fn a_reader_and_a_cursor_are_copy() {
    fn copied<T>(value: T) -> T
    where
        T: Copy,
    {
        value
    }
    fn check_port<S>(store: &S, table: &S::Table)
    where
        S: WorkerTablesServicePort,
    {
        let reader = store.read(table);
        let cursor = reader.column(0.into());
        assert_eq!(
            copied(reader).cell(0.into(), 0.into()),
            copied(cursor).at(0.into())
        );
    }
    let mut store = CountingStore::default();
    let table = written(&mut store, &shape(&[CellKind::Number]), 1);
    check_port(&store, &table);
}

/// Distinct retains the first instance and original order.
#[test]
fn a_repeated_row_is_kept_once_the_first_in_place() {
    for width in [1, 2, 6] {
        let mut store = CountingStore::default();
        let schema = shape(&vec![CellKind::Number; width]);
        let first = vec![4; width];
        let mut second = first.clone();
        second[width - 1] = 0;
        let column = vec![7; width];
        let table = rows(
            &mut store,
            &schema,
            &[&first, &second, &first, &column, &second],
        );
        let result = store.distinct(table);
        assert_rows(&store.read(&result), &[&first, &second, &column]);
    }
}

/// Fact reads never cross the owned boundary.
#[test]
fn fact_reads_stay_borrowed() {
    for count in [1000, 4000] {
        let mut store = CountingStore::default();
        let schema = shape(&[CellKind::Number]);
        let col: Vec<_> = (0..ord(count)).map(|row| u64::from(row).into()).collect();
        let table = fill(&mut store, &schema, &[col]).expect("filled rows");
        let row = store.read(&table);
        let cursor = row.column(0.into());
        for index in 0..ord(count) {
            let word = CellWord::from(u64::from(index));
            assert_eq!(row.cell(index.into(), 0.into()), word, "fact scalar");
            assert_eq!(cursor.at(index.into()), word, "fact cursor");
        }
        assert_eq!(
            store.snapshot(),
            [count, count, 0, 0, 0, 0],
            "actual fact and owned reads"
        );
        store.release(table);
    }
}

/// Find short circuits only after the secondary predicate hits.
#[test]
fn find_stops_at_the_first_hit() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number, CellKind::Flag]);
    let table = rows(&mut store, &schema, &[&[1, 0], &[1, 0], &[1, 1], &[1, 1]]);
    let read = store.read(&table);
    let mut seen = Vec::new();
    assert_eq!(
        read.find(0.into(), 2.into()).next(),
        None,
        "constant mismatch"
    );
    assert!(
        read.find(0.into(), 1.into()).any(|row| {
            seen.push(row);
            read.cell(row, 1.into()) == 1.into()
        }),
        "first secondary hit"
    );
    assert_eq!(seen, [0, 1, 2].map(RowNumber::from), "short circuit order");
}

/// Gather uses one cursor per requested column and preserves selection order.
#[test]
fn gather_appends_rows_by_cursor() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number, CellKind::Flag]);
    let table = rows(&mut store, &schema, &[&[8, 1], &[3, 0]]);
    let mut writer = store.write(&schema, 2.into());
    writer.gather(
        projection(
            &store.read(&table),
            [1.into(), 0.into()].into_iter(),
            [1.into(), 0.into()].into_iter(),
        ),
        2.into(),
    );
    assert_eq!(store.snapshot(), [0, 0, 0, 4, 1, 4], "gather crossings");
    assert_rows(&store.read(&writer.finish()), &[&[0, 3], &[1, 8]]);
}

/// Matching replaces earlier output.
#[test]
fn matching_lists_the_rows_of_one_key() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number]);
    let table = rows(&mut store, &schema, &[&[9], &[3], &[9]]);
    let mut hits = RowBuffer(vec![9.into()]);
    store.read(&table).matching(0.into(), 9.into(), &mut hits);
    assert_eq!(hits.0, [0, 2].map(RowNumber::from), "ordinals replaced");
}

/// A row can exist even when it contains no cells.
#[test]
fn a_zero_width_table_preserves_the_number_of_rows_written() {
    let mut store = CountingStore::default();
    let table = rows(&mut store, &shape(&[]), &[&[], &[], &[]]);
    let reader = store.read(&table);
    assert_eq!(usize::from(reader.width()), 0);
    assert_eq!(usize::from(reader.rows()), 3);
}

/// The all-unique fast path preserves identity.
#[test]
fn rows_without_repeats_are_kept_as_they_are() {
    let mut store = CountingStore::default();
    let table = written(&mut store, &shape(&[CellKind::Number]), 9);
    let result = store.distinct(Rc::clone(&table));
    assert!(
        Rc::ptr_eq(&table, &result),
        "all-unique input returned directly"
    );
}

/// A stored read exposes the requested ordinal.
#[test]
fn the_cell_at_a_column_is_the_value_there() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number, CellKind::Flag]);
    let table = rows(&mut store, &schema, &[&[4, 1], &[9, 0]]);
    assert_eq!(
        store.read(&table).cell(1.into(), 0.into()),
        9.into(),
        "cell at ordinal"
    );
}
