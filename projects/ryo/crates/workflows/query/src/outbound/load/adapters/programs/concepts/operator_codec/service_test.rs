//! Ordered shape pool encoding.
use super::super::pack_wire::types::WireWriter;
use super::service::ShapeEncoder;
use ryo_table::{CellKind, ColumnName, Shape, ShapeColumn};

#[test]
fn retains_empty_and_populated_shapes_in_pool_order() {
    let encoder = ShapeEncoder::new(instrumentation::Off);
    let mut writer = WireWriter::default();
    let shapes = [
        Shape::from(Vec::new()),
        Shape::from(vec![ShapeColumn {
            name: ColumnName::from("id".to_owned()),
            kind: CellKind::Node,
        }]),
    ];
    encoder.enc_shapes(&mut writer, &shapes);
    assert_eq!(writer.bytes.0, [2, 0, 1, 2, b'i', b'd', 0]);
}
