//! Ordered shape pool encoding.
use super::super::pack_wire::service::{PackWire as _, PackWireService};
use super::super::pack_wire::types::{WireBytes, WireWriter};
use super::service::{OperatorCodec as _, OperatorCodecService};
use ryo_table::{CellKind, ColumnName, Shape, ShapeColumn};

#[test]
fn retains_empty_and_populated_shapes_in_pool_order() {
    let kit = instrumentation::Off;
    let wire = PackWireService::new(kit);
    let encoder = OperatorCodecService::new(wire.clone(), ryo_relations::CatalogService, kit);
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
    let mut reader = wire.reader_new(WireBytes(&writer.bytes.0));
    let actual = wire
        .read_vec(&mut reader, |cur| encoder.dec_shape(cur))
        .expect("shape pool");
    assert_eq!(actual, shapes);
    assert_eq!(wire.finish_reader(&reader), Ok(()));
}
