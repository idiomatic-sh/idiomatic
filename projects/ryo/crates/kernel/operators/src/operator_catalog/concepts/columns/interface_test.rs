//! Contract proof for [`super::interface::RowWriteServicePort`] blanket forwarding over `TableWrite`.
use super::interface::RowWriteServicePort;
use ryo_table::{
    table::{
        schema::{ColumnNumber, Shape},
        types::{CellKind, CellWord, RowNumber, ShapeColumn},
    },
    table_write::interface::TableWriteServicePort as _,
};

#[test]
fn blanket_row_write_forwards_row_gather_and_append() {
    let shape = Shape::from(vec![ShapeColumn {
        name: "k".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let mut store = crate::tables::Store::<false>::default();
    let prepared =
        ryo_table::worker_tables::interface::WorkerTablesServicePort::prepare(&mut store, &shape);
    let mut src_writer = ryo_table::worker_tables::interface::WorkerTablesServicePort::write(
        &mut store,
        &prepared,
        2_usize.into(),
    );
    RowWriteServicePort::row(&mut src_writer, &[CellWord::from(10_u64)]);
    RowWriteServicePort::row(&mut src_writer, &[CellWord::from(20_u64)]);
    let src = src_writer.finish();

    let mut dst_writer = ryo_table::worker_tables::interface::WorkerTablesServicePort::write(
        &mut store,
        &prepared,
        0_usize.into(),
    );
    let reader = ryo_table::worker_tables::interface::WorkerTablesServicePort::read(&store, &src);
    RowWriteServicePort::gather(
        &mut dst_writer,
        &reader,
        &[RowNumber::from(1)],
        &[ColumnNumber::from(0)],
    );
    RowWriteServicePort::append(&mut dst_writer, &reader);
    RowWriteServicePort::row(&mut dst_writer, &[CellWord::from(30_u64)]);
    let dst = dst_writer.finish();
    let words: Vec<u64> = dst.rows_as_words().into_iter().flatten().collect();
    assert_eq!(words, vec![20_u64, 10, 20, 30]);
}
