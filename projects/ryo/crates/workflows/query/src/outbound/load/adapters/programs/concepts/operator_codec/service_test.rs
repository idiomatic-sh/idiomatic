//! Ordered shape pool encoding.
use super::super::super::types::PackDecodeFault;
use super::super::pack_wire::service::{PackWire as _, PackWireService};
use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use super::service::{OperatorCodec as _, OperatorCodecService, PackRelations};
use ryo_relations::{CatalogService, catalog::types::Relation};
use ryo_table::table::types::Count;
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ColumnName, ShapeColumn},
};

#[test]
fn retains_empty_and_populated_shapes_in_pool_order() {
    let kit = instrumentation::Off;
    let wire = PackWireService::new(kit);
    let codec = OperatorCodecService::new(wire.clone(), CatalogService, kit);
    let mut encoded = WireOwnedBytes::default();
    let shapes = [
        Shape::from(Vec::new()),
        Shape::from(vec![ShapeColumn {
            name: ColumnName::from("id".to_owned()),
            kind: CellKind::Node,
        }]),
    ];
    codec.enc_shapes(&mut encoded, &shapes);
    assert_eq!(encoded.0, [2, 0, 1, 2, b'i', b'd', 0]);
    let mut unread = WireBytes(&encoded.0);
    let actual = wire
        .read_vec(&mut unread, |cur| codec.dec_shape(cur))
        .expect("shape pool");
    assert_eq!(actual, shapes);
    assert_eq!(wire.check_exhausted(unread), Ok(()));
}

/// Keep all canonical assignments and admit one extra decode-only alias.
struct ExtraAlias;
impl PackRelations for ExtraAlias {
    fn ordinal(&self, relation: Relation) -> Count {
        CatalogService.ordinal(relation)
    }
    fn relation_at(&self, ordinal: Count) -> Option<Relation> {
        if ordinal == Count::from(usize::from(u16::MAX)) {
            Some(Relation::SyntaxTree)
        } else {
            CatalogService.relation_at(ordinal)
        }
    }
}

#[test]
fn rejects_an_extra_ordinal_for_an_existing_relation() {
    let kit = instrumentation::Off;
    let wire = PackWireService::new(kit);
    let codec = OperatorCodecService::new(wire.clone(), ExtraAlias, kit);
    let mut unread = WireBytes(&[0xff, 0xff, 0x03]);
    assert_eq!(
        codec.dec_relation(&mut unread),
        Err(PackDecodeFault::InvalidDomain)
    );
}
