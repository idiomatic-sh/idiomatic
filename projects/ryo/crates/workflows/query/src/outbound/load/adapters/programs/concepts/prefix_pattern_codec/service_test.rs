//! Binary layout of the single-node filter.
use super::super::super::types::CodecPrimitives;
use super::super::operator_codec::service::OperatorCodecService;
use super::super::pack_wire::service::{PackWire as _, PackWireService};
use super::super::pack_wire::types::{WireBytes, WireWriter};
use super::service::{PrefixPatternCodec as _, PrefixPatternCodecService};
use ryo_operators::{PrefixConditionSnapshot, SnapshotWord};

#[test]
fn writes_all_kinds_before_the_condition_tag() {
    let kit = instrumentation::Off;
    let wire = PackWireService::new(kit);
    let operators = OperatorCodecService::new(wire.clone(), ryo_relations::CatalogService, kit);
    let encoder = PrefixPatternCodecService::new(
        CodecPrimitives {
            wire: wire.clone(),
            operators,
        },
        kit,
    );
    let mut writer = WireWriter::default();
    encoder.enc_node_filter(
        &mut writer,
        &[SnapshotWord(58), SnapshotWord(129)],
        &PrefixConditionSnapshot::Always,
    );
    assert_eq!(writer.bytes.0, [2, 58, 129, 1, 0]);
    let mut reader = wire.reader_new(WireBytes(&writer.bytes.0));
    assert_eq!(
        encoder.dec_words(&mut reader),
        Ok(vec![SnapshotWord(58), SnapshotWord(129)])
    );
    assert_eq!(
        encoder.dec_cond(&mut reader),
        Ok(PrefixConditionSnapshot::Always)
    );
    assert_eq!(wire.finish_reader(&reader), Ok(()));
}
