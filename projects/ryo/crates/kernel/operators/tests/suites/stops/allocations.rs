//! Measure repeated decisions on a prepared file predicate.
use super::probe::file_equals;
use dhat::{HeapStats, Profiler};
use ryo_operators::stops::types::StopAnswer;

#[test]
fn cached_file_decisions_reuse_worker_storage() {
    if !crate::isolated(concat!(
        module_path!(),
        "::cached_file_decisions_reuse_worker_storage"
    )) {
        return;
    }
    let _profiler = Profiler::builder().testing().build();
    let mut mismatch = file_equals("other.py");
    let mut matching = file_equals("django/input.py");
    assert_eq!(mismatch(false), StopAnswer::Empty);
    assert_eq!(matching(false), StopAnswer::Proceed);
    let before = HeapStats::get();
    for _ in 0_u32..64 {
        assert_eq!(std::hint::black_box(mismatch(false)), StopAnswer::Empty);
        assert_eq!(std::hint::black_box(matching(false)), StopAnswer::Proceed);
    }
    let after = HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}
