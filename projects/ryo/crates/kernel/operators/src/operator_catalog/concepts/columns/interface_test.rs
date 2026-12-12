//! Contract proof for [`super::interface::RowWrite`] blanket forwarding over `TableWrite`.
use super::interface::RowWrite;
use ryo_table::{CellKind, CellWord, ColumnNumber, RowNumber, Shape, ShapeColumn, TableWrite as _};

#[test]
fn blanket_row_write_forwards_row_gather_and_append() {
    let shape = Shape::from(vec![ShapeColumn {
        name: "k".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let mut store = crate::tables::Store::<false>::default();
    let prepared = ryo_table::Tables::prepare(&mut store, &shape);
    let mut src_writer = ryo_table::Tables::write(&mut store, &prepared, 2_usize.into());
    RowWrite::row(&mut src_writer, &[CellWord::from(10_u64)]);
    RowWrite::row(&mut src_writer, &[CellWord::from(20_u64)]);
    let src = src_writer.finish();

    let mut dst_writer = ryo_table::Tables::write(&mut store, &prepared, 0_usize.into());
    let reader = ryo_table::Tables::read(&store, &src);
    RowWrite::gather(
        &mut dst_writer,
        &reader,
        &[RowNumber::from(1)],
        &[ColumnNumber::from(0)],
    );
    RowWrite::append(&mut dst_writer, &reader);
    RowWrite::row(&mut dst_writer, &[CellWord::from(30_u64)]);
    let dst = dst_writer.finish();
    let words: Vec<u64> = dst.rows_as_words().into_iter().flatten().collect();
    assert_eq!(words, vec![20_u64, 10, 20, 30]);
}
