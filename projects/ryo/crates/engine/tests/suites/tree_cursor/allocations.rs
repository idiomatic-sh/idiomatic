//! Width does not affect the stack allocation.
use crate::cursor_fixture;
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    assert_eq!(cursor_fixture::run(&[1; 1024], Off), Ok(1024));
    let after = HeapStats::get();
    assert!(after.total_blocks - before.total_blocks <= 1);
    assert!(after.curr_bytes <= before.curr_bytes);
}
