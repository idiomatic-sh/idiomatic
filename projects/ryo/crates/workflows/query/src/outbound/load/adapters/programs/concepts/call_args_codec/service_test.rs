//! Both logical and prepared pools retain the selection flags.
use super::super::super::types::CallPool;
use super::super::super::types::CodecPrimitives;
use super::super::operator_codec::service::OperatorCodecService;
use super::super::pack_wire::service::{PackWire as _, PackWireService};
use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use super::service::{CallArgsCodec as _, CallArgsCodecService};
use ryo_operators::{CountMark, ProbeMark, RowCondition, SelectArguments, SelectedColumns};

#[test]
fn writes_probe_ordinal_and_counted_mode_in_both_pools() {
    let kit = instrumentation::Off;
    let wire = PackWireService::new(kit);
    let operators = OperatorCodecService::new(wire.clone(), ryo_relations::CatalogService, kit);
    let codec = CallArgsCodecService::new(
        CodecPrimitives {
            wire: wire.clone(),
            operators,
        },
        kit,
    );
    let args = SelectArguments {
        sources: Vec::new(),
        columns: SelectedColumns::All,
        condition: RowCondition::Every,
        probe: ProbeMark::Probed(2_usize.into()),
        count: CountMark::Counted,
    };
    for pool in [CallPool::Prepared, CallPool::Catalog] {
        let mut encoded = WireOwnedBytes::default();
        codec.enc_select(&mut encoded, pool, &args);
        assert_eq!(encoded.0, [0, 0, 0, 1, 2, 1]);
        let mut unread = WireBytes(&encoded.0);
        assert_eq!(codec.dec_select(&mut unread).expect("selection"), args);
        assert_eq!(wire.check_exhausted(unread), Ok(()));
    }
}
