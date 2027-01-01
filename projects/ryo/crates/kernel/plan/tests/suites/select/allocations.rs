//! Allocation budget check for `ryo_plan::select::factory::new`.

use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_plan::query_builder::schema::MatchQueryStage;
use ryo_plan::select::concepts::lower;
use ryo_plan::select::factory;
use ryo_plan::select::interface::SelectServicePort as _;
use ryo_plan::select::types::{Query, Selector};
use std::hint;

/// Measure `SelectServicePort::lower` with a fresh heap profiler.
fn measure_select_lowering() {
    let svc = factory::new(lower::factory::new(Off), Off);
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let multi = hint::black_box(
            svc.lower(Query::of(Selector::ast("item")))
                .expect("lower query"),
        );
        assert!(matches!(multi.match_query, MatchQueryStage::Present(_)));
    }
    let after = HeapStats::get();
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        after.total_blocks - before.total_blocks <= 64,
        "allocation budget exceeded: {} blocks",
        after.total_blocks - before.total_blocks
    );
}

ryo_replay::allocation_cases! {
    fn select_retains_zero_bytes_after_lowering() {
        measure_select_lowering();
    }
}
