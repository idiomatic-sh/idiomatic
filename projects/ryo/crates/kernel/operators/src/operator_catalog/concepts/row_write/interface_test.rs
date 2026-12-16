//! Contract proof for [`super::interface::RowWriteServicePort`] blanket forwarding over `TableWrite`.
use super::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::column_access::factory as column_access;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::tables::Store;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, RowNumber, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

#[test]
fn blanket_row_write_forwards_row_gather_and_append() {
    let shape = Shape::from(vec![ShapeColumn {
        name: "k".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let mut store = Store::<false>::default();
    let prepared = WorkerTablesServicePort::prepare(&mut store, &shape);
    let mut src_writer = WorkerTablesServicePort::write(&mut store, &prepared, 2_usize.into());
    RowWriteServicePort::row(&mut src_writer, &[CellWord::from(10_u64)]);
    RowWriteServicePort::row(&mut src_writer, &[CellWord::from(20_u64)]);
    let src = src_writer.finish();

    let mut dst_writer = WorkerTablesServicePort::write(&mut store, &prepared, 0_usize.into());
    let reader = WorkerTablesServicePort::read(&store, &src);
    RowWriteServicePort::gather(
        &mut dst_writer,
        column_access::new(&reader).gathered(&[RowNumber::from(1)], &[ColumnNumber::from(0)]),
        1_usize.into(),
    );
    RowWriteServicePort::append(
        &mut dst_writer,
        column_access::new(&reader).batches(),
        reader.rows(),
    );
    RowWriteServicePort::row(&mut dst_writer, &[CellWord::from(30_u64)]);
    let dst = dst_writer.finish();
    let words: Vec<u64> = dst.rows_as_words().into_iter().flatten().collect();
    assert_eq!(words, vec![20_u64, 10, 20, 30]);
}
