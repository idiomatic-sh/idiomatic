//! Verify temporary table writers and empty source allocation.
use super::service::{empty_source, temporary_writer};
use crate::run::types::WriterSlot;
use crate::test_tables::Store;
use ryo_table::{CellKind, Shape, ShapeColumn, StoredRead as _, TableWrite as _};

#[test]
fn allocates_temporary_and_empty_tables() {
    let mut buffers = crate::run::service::worker(Store::<false>::default());
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);
    let mut writer = temporary_writer(&mut buffers, WriterSlot::Output(0.into()), &shape, 1.into())
        .expect("temporary writer");
    writer.row(&[42.into()]);
    let table = writer.finish();
    assert_eq!(table.rows_as_words(), vec![vec![42]]);

    let empty = empty_source(&mut buffers, 0.into(), &shape).expect("empty source");
    assert_eq!(usize::from(empty.rows()), 0);
}
