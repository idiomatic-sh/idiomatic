//! Binary layout of the single-node filter.
use super::super::pack_wire::types::WireWriter;
use super::service::NodeFilterEncoder;
use ryo_operators::{PrefixConditionSnapshot, SnapshotWord};

#[test]
fn writes_all_kinds_before_the_condition_tag() {
    let encoder = NodeFilterEncoder::new(instrumentation::Off);
    let mut writer = WireWriter::default();
    encoder.enc_node_filter(
        &mut writer,
        &[SnapshotWord(58), SnapshotWord(129)],
        &PrefixConditionSnapshot::Always,
    );
    assert_eq!(writer.bytes.0, [2, 58, 129, 1, 0]);
}
