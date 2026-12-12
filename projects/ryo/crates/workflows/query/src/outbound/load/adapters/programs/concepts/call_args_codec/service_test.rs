//! Both logical and prepared pools retain the selection flags.
use super::super::super::types::CallPool;
use super::super::pack_wire::types::WireWriter;
use super::service::SelectEncoder;
use ryo_operators::{CountMark, ProbeMark, RowCondition, SelectArguments, SelectedColumns};
#[test]
fn writes_probe_ordinal_and_counted_mode_in_both_pools() {
    let encoder = SelectEncoder::new(instrumentation::Off);
    let args = SelectArguments {
        sources: Vec::new(),
        columns: SelectedColumns::All,
        condition: RowCondition::Every,
        probe: ProbeMark::Probed(2_usize.into()),
        count: CountMark::Counted,
    };
    for pool in [CallPool::Prepared, CallPool::Catalog] {
        let mut writer = WireWriter::default();
        encoder.enc_select(&mut writer, pool, &args);
        assert_eq!(writer.bytes.0, [0, 0, 0, 1, 2, 1]);
    }
}
