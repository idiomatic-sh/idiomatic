//! Isolated allocation cost of snapshot.
use crate::fixtures;
use dhat::HeapStats;
use dhat::Profiler;
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort as _;

#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let service = fixtures::codec();
    let programs = fixtures::seeded();
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let _output =
            std::hint::black_box(service.snapshot_programs(&programs).expect("valid symbols"));
    }
    let after = HeapStats::get();
    let blocks = after.total_blocks - before.total_blocks;
    assert!(
        (1..=3).contains(&blocks),
        "unexpected allocation count {blocks}"
    );
    assert!(after.curr_bytes <= before.curr_bytes);
}
