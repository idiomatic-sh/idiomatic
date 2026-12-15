//! Classifying incomplete inputs reuses the worker's catalog without allocating.
use crate::subject::selection::interface::SelectionServicePort as _;
use dhat::HeapStats;
use instrumentation::Off;
use ryo_operators::completeness::interface::CompletenessServicePort as _;
use ryo_operators::completeness::types::AbsenceSensitivity;
use ryo_table::table::types::Count;

#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let (inputs, negative) = crate::completeness_builder::negative(Off);
    let policy = crate::subject::factory::new(inputs).completeness();
    let _profiler = crate::profile("completeness/sensitivity_of");
    let before = HeapStats::get();
    for _ in 0_u32..1024 {
        let answer = policy.sensitivity_of(std::hint::black_box(&negative));
        assert_eq!(
            std::hint::black_box(answer),
            AbsenceSensitivity::WithholdInput(Count::from(1_usize))
        );
    }
    let after = HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}
