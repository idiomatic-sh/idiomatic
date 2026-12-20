//! Both logical and prepared pools retain the selection flags.

use super::super::super::types::CallPool;
use super::super::operator_codec::factory as operator_codec_factory;
use super::super::pack_wire::factory as pack_wire_factory;
use super::super::pack_wire::interface::PackWireServicePort;
use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use super::factory;
use super::interface::CallArgsCodecServicePort;
use crate::cases_test::pack_cache as fixtures;
use instrumentation::Off;
use ryo_operators::operands::types::{CountMark, ProbeMark, RowCondition, SelectedColumns};
use ryo_operators::operator_catalog::types::SelectArguments;

/// Verify the [`CallArgsCodecServicePort`] contract against any conforming implementation.
fn check(codec: &impl CallArgsCodecServicePort, wire: &impl PackWireServicePort) {
    for (count, tag) in [
        (CountMark::Unmarked, 0),
        (CountMark::Counted, 1),
        (CountMark::Distinct, 2),
    ] {
        let args = SelectArguments {
            sources: Vec::new(),
            columns: SelectedColumns::All,
            condition: RowCondition::Every,
            probe: ProbeMark::Probed(2_usize.into()),
            count,
        };
        for pool in [CallPool::Prepared, CallPool::Catalog] {
            let mut encoded = WireOwnedBytes::default();
            codec.enc_select(&mut encoded, pool, &args);
            assert_eq!(encoded.0, [0, 0, 0, 1, 2, tag]);
            let mut unread = WireBytes(&encoded.0);
            assert_eq!(codec.dec_select(&mut unread).expect("selection"), args);
            assert_eq!(wire.check_exhausted(unread), Ok(()));
        }
    }
}

#[test]
fn writes_probe_ordinal_and_each_count_mark_in_both_pools() {
    let kit = Off;
    let wire = pack_wire_factory::new(kit);
    let operators = operator_codec_factory::new(wire.clone(), fixtures::shared_catalog(kit), kit);
    let codec = factory::new(wire.clone(), operators, kit);
    check(&codec, &wire);
}
