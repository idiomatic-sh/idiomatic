//! The result channel of even a single-worker libtest run can allocate concurrently
//! with DHAT. Run the contract workloads in this process without a harness thread.
#![cfg(test)]

use std::io::{self, Write as _};

/// Count heap activity throughout the dedicated test executable.
#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;
#[path = "suites/allocations.rs"]
mod suites;

/// Keep the existing test identity discoverable by nextest's terse listing protocol.
const TEST: &str = "suites::catalog::allocations::columns_answer_a_static_slice";

fn main() -> io::Result<()> {
    if std::env::args().skip(1).any(|arg| arg == "--ignored") {
        Ok(())
    } else if std::env::args().skip(1).any(|arg| arg == "--list") {
        writeln!(io::stdout().lock(), "{TEST}: test")
    } else {
        let _profiler = dhat::Profiler::builder().testing().build();
        suites::catalog::allocations::catalog_workloads(check_heap);
        check_profiler();
        Ok(())
    }
}

/// A transient block or a change in retained storage fails the observed workload.
fn check_heap(workload: fn()) {
    let before = dhat::HeapStats::get();
    workload();
    let after = dhat::HeapStats::get();
    assert_eq!(before.total_blocks, after.total_blocks);
    assert_eq!(before.total_bytes, after.total_bytes);
    assert_eq!(before.curr_blocks, after.curr_blocks);
    assert_eq!(before.curr_bytes, after.curr_bytes);
}

/// Prove a single short-lived byte is visible, after both cold catalog checks.
fn check_profiler() {
    let before = dhat::HeapStats::get();
    let control = std::hint::black_box(Box::new(1_u8));
    let live = dhat::HeapStats::get();
    drop(control);
    let released = dhat::HeapStats::get();
    assert_eq!(live.total_blocks - before.total_blocks, 1);
    assert_eq!(live.curr_bytes - before.curr_bytes, 1);
    assert_eq!(released.total_blocks, live.total_blocks);
    assert_eq!(released.curr_bytes, before.curr_bytes);
    assert_eq!(released.curr_blocks, before.curr_blocks);
}
