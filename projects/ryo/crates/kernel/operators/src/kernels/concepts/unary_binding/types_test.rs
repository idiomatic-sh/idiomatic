//! The scratch loan must reference all three retained worker buffers.
use super::types::UnaryScratch;
use crate::run::types::FileBuffers;
use crate::test_tables::Store;
use ryo_table::table::types::RowNumber;

#[test]
fn a_completed_scan_leaves_its_buffers_on_the_same_worker() {
    let mut worker = FileBuffers::from(Store::<false>::default());
    let scratch = UnaryScratch::from(&mut worker.scratch);
    scratch.numbers.0.push(7.into());
    scratch.graph.reached_rows.push(3.into());
    scratch.projected.epoch = 9;
    assert_eq!(worker.scratch.numbers.0, [RowNumber::from(7)]);
    assert_eq!(worker.scratch.graph.reached_rows, [RowNumber::from(3)]);
    assert_eq!(worker.scratch.projected.epoch, 9);
}
