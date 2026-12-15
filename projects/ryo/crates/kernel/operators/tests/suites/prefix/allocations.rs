//! Reuse warmed storage while rescanning the same syntax prefix.
use dhat::{HeapStats, Profiler};
use ryo_tree::tree_read::types::Presence;

#[test]
fn warmed_pass_reuses_its_matcher_storage() {
    if !crate::isolated(concat!(
        module_path!(),
        "::warmed_pass_reuses_its_matcher_storage"
    )) {
        return;
    }
    let _profiler = Profiler::builder().testing().build();
    let mut scan = crate::syntax::scan(1);
    assert_eq!(scan(), (1_usize.into(), Presence::Absent));
    let before = HeapStats::get();
    for _ in 0_u32..64 {
        assert_eq!(
            std::hint::black_box(scan()),
            (1_usize.into(), Presence::Absent)
        );
    }
    let after = HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}
