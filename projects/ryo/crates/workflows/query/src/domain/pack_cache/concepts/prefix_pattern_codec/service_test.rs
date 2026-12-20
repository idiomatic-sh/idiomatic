//! Binary layout of the single-node filter.

use super::super::operator_codec::factory as operator_codec_factory;
use super::super::pack_wire::factory as pack_wire_factory;
use super::super::pack_wire::interface::PackWireServicePort;
use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use super::factory;
use super::interface::PrefixPatternCodecServicePort;
use crate::cases_test::pack_cache as fixtures;
use instrumentation::Off;
use ryo_operators::snapshot::schema::{PrefixConditionSnapshot, SnapshotWord};

/// Verify the [`PrefixPatternCodecServicePort`] contract against any conforming implementation.
fn check(codec: &impl PrefixPatternCodecServicePort, wire: &impl PackWireServicePort) {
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
        Ok(crate::domain::pack_cache::types::DecodedSnapshotWords(
            vec![SnapshotWord(58), SnapshotWord(129)]
        ))
    );
    assert_eq!(
        codec.dec_cond(&mut unread),
        Ok(PrefixConditionSnapshot::Always)
    );
    assert_eq!(wire.check_exhausted(unread), Ok(()));
}

#[test]
fn writes_all_kinds_before_the_condition_tag() {
    let kit = Off;
    let wire = pack_wire_factory::new(kit);
    let operators = operator_codec_factory::new(wire.clone(), fixtures::shared_catalog(kit), kit);
    let codec = factory::new(wire.clone(), operators, kit);
    check(&codec, &wire);
}
