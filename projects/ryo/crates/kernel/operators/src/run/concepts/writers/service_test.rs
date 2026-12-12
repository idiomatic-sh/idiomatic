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

#[test]
fn deduplicates_prepared_shapes_across_many_plan_nodes_and_sources() {
    let mut buffers = crate::run::service::worker(Store::<false>::default());
    let shape_a = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);
    let shape_b = Shape::from(vec![
        ShapeColumn {
            name: String::from("id").into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: String::from("name").into(),
            kind: CellKind::Symbol,
        },
    ]);
    for idx in 0_u32..32_u32 {
        let shape = if idx % 2 == 0 { &shape_a } else { &shape_b };
        let _w = temporary_writer(
            &mut buffers,
            WriterSlot::Output(idx.into()),
            shape,
            0.into(),
        )
        .expect("output writer");
        let _s = temporary_writer(&mut buffers, WriterSlot::Source, shape, 0.into())
            .expect("source writer");
    }
    assert_eq!(
        buffers.as_ref().prepared_shapes.len(),
        2,
        "identical canonical shapes across 32 nodes and sources must prepare only once each"
    );
}
