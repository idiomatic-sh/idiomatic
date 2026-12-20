//! table contract checks.
use crate::support::tables::factory::*;
use crate::support::tables::fake::CountingStore;
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _, table::types::CellKind,
    table_fill::interface::TableFillServicePort, table_write::interface::TableWriteServicePort,
    worker_tables::interface::WorkerTablesServicePort as _,
};

/// A prefix writer takes complete computed columns by ownership.
#[test]
fn a_writer_carries_columns_then_takes_whole_columns() {
    for count in [0_usize, 1] {
        let mut store = CountingStore::default();
        let schema = shape(&[CellKind::Number; 3]);
        let table = written(&mut store, &shape(&[CellKind::Number]), count);
        let source = store.read(&table);
        let mut writer = store.write_prefix(&schema, source.width(), source.rows());
        writer.append(
            projection(
                &source,
                (0..ord(usize::from(source.width()))).map(Into::into),
                (0..ord(usize::from(source.rows()))).map(Into::into),
            ),
            source.rows(),
        );
        for word in [17, 23] {
            let mut value = TableFillServicePort::take(&mut writer);
            assert_eq!(value.0.capacity(), 0, "no cold tail room");
            value.0.resize(count, word.into());
            TableWriteServicePort::column(&mut writer, value);
        }
        let result = writer.finish();
        assert_eq!(
            usize::from(store.read(&result).width()),
            3,
            "preserved width"
        );
        if count == 1 {
            assert_rows(&store.read(&result), &[&[0, 17, 23]]);
        }
    }
}

/// Append reads only cursor cells.
#[test]
fn append_adds_every_row_of_a_reader() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number]);
    let table = written(&mut store, &schema, 3);
    let mut writer = store.write(&schema, 4.into());
    writer.row(&[9.into()]);
    let read = store.read(&table);
    writer.append(
        projection(
            &read,
            (0..ord(usize::from(read.width()))).map(Into::into),
            (0..ord(usize::from(read.rows()))).map(Into::into),
        ),
        read.rows(),
    );
    assert_eq!(store.snapshot(), [0, 0, 0, 3, 1, 3], "append crossings");
    assert_rows(&store.read(&writer.finish()), &[&[9], &[0], &[1], &[2]]);
}
