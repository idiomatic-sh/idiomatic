//! A warmed pool should recycle both the outer list and its buffers.
use ryo_table::column_pool::interface::ColumnPoolServicePort as _;
use ryo_table::tables::types::WorkerShare;
#[test]
fn warmed_batches_reuse_all_buffers() -> std::io::Result<()> {
    if !crate::isolated(concat!(
        module_path!(),
        "::warmed_batches_reuse_all_buffers"
    ))? {
        return Ok(());
    }
    let pool = ryo_column_pool::factory::new(instrumentation::Off);
    let share = pool.share(WorkerShare(1.into()));
    let worker = pool.for_share(&share);
    let cycle = || {
        let mut batch = worker.list(4.into());
        worker.take(64.into(), 4.into(), &mut batch);
        assert_eq!(batch.0.len(), 4);
        worker.give(batch);
    };
    cycle();
    let _profiler = dhat::Profiler::builder().testing().build();
    let before = dhat::HeapStats::get();
    for _ in 0_usize..32 {
        cycle();
    }
    let after = dhat::HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    Ok(())
}
