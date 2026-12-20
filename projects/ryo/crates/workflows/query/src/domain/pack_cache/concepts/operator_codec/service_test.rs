//! Ordered shape pool encoding and relation ordinal checks for [`OperatorCodecServicePort`].

use super::super::super::types::PackDecodeFault;
use super::super::pack_relations::interface::PackRelationsServicePort;
use super::super::pack_wire::factory as pack_wire_factory;
use super::super::pack_wire::interface::PackWireServicePort;
use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use super::factory;
use super::interface::OperatorCodecServicePort;
use crate::cases_test::pack_cache as fixtures;
use instrumentation::Off;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, Count, ShapeColumn};

/// Verify the [`OperatorCodecServicePort`] contract against any conforming implementation.
fn check(codec: &impl OperatorCodecServicePort, wire: &impl PackWireServicePort) {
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
    let header = wire.read_vec_header(&mut unread).expect("shape pool count");
    let mut actual = Vec::with_capacity(header.prealloc.0);
    for _ in 0..header.count.0 {
        actual.push(codec.dec_shape(&mut unread).expect("shape"));
    }
    assert_eq!(actual, shapes);
    assert_eq!(wire.check_exhausted(unread), Ok(()));
}

#[test]
fn retains_empty_and_populated_shapes_in_pool_order() {
    let kit = Off;
    let wire = pack_wire_factory::new(kit);
    let codec = factory::new(wire.clone(), fixtures::shared_catalog(kit), kit);
    check(&codec, &wire);
}

/// Keep all canonical assignments and admit one extra decode-only alias.
#[derive(Clone)]
struct ExtraAlias;

impl PackRelationsServicePort for ExtraAlias {
    fn ordinal(&self, relation: Relation) -> Count {
        fixtures::catalog(Off).ordinal(relation)
    }

    fn relation_at(&self, ordinal: Count) -> crate::domain::pack_cache::types::PackRelationLookup {
        if ordinal == Count::from(usize::from(u16::MAX)) {
            crate::domain::pack_cache::types::PackRelationLookup::Found(Relation::SyntaxTree)
        } else {
            fixtures::catalog(Off).relation_at(ordinal)
        }
    }
}

#[test]
fn rejects_an_extra_ordinal_for_an_existing_relation() {
    let kit = Off;
    let wire = pack_wire_factory::new(kit);
    let codec = factory::new(wire, ExtraAlias, kit);
    let mut unread = WireBytes(&[0xff, 0xff, 0x03]);
    assert_eq!(
        codec.dec_relation(&mut unread),
        Err(PackDecodeFault::InvalidDomain)
    );
}
