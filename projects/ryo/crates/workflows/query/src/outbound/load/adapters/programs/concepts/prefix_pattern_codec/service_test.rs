//! Binary layout of the single-node filter.
use super::super::super::types::CodecPrimitives;
use super::super::operator_codec::service::OperatorCodecService;
use super::super::pack_wire::service::{PackWire as _, PackWireService};
use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use super::service::{PrefixPatternCodec as _, PrefixPatternCodecService};
use instrumentation::Off;
use ryo_operators::{PrefixConditionSnapshot, SnapshotWord};
use ryo_relations::CatalogService;

#[test]
fn writes_all_kinds_before_the_condition_tag() {
    let kit = Off;
    let wire = PackWireService::new(kit);
    let operators = OperatorCodecService::new(wire.clone(), CatalogService, kit);
    let codec = PrefixPatternCodecService::new(
        CodecPrimitives {
            wire: wire.clone(),
            operators,
        },
        kit,
    );
    let mut encoded = WireOwnedBytes::default();
    codec.enc_node_filter(
        &mut encoded,
        &[SnapshotWord(58), SnapshotWord(129)],
        &PrefixConditionSnapshot::Always,
    );
    assert_eq!(encoded.0, [2, 58, 129, 1, 0]);
    let mut unread = WireBytes(&encoded.0);
    assert_eq!(
        codec.dec_words(&mut unread),
        Ok(vec![SnapshotWord(58), SnapshotWord(129)])
    );
    assert_eq!(
        codec.dec_cond(&mut unread),
        Ok(PrefixConditionSnapshot::Always)
    );
    assert_eq!(wire.check_exhausted(unread), Ok(()));
}
