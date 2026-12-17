//! Borrowing the worker does not require a heap allocation.
use crate::tables::Store;
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_operators::write_policy::{factory, interface::WritePolicyServicePort};

#[test]
fn scoped_worker_writes_are_allocation_free() {
    if !crate::isolated(concat!(
        module_path!(),
        "::scoped_worker_writes_are_allocation_free"
    )) {
        return;
    }
    let _session = Profiler::builder().testing().build();
    check_write_loans(&factory::new(Off));
}
fn check_write_loans<W>(policy: &W)
where
    W: WritePolicyServicePort,
{
    let mut store = Store::<false>::default();
    let before = HeapStats::get();
    for _ in 0_usize..64 {
        let mut writer = W::Writer::from((policy, &mut store));
        let _loan = std::hint::black_box(writer.reborrow());
    }
    let after = HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}
