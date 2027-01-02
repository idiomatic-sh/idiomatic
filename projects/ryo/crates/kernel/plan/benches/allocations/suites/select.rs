//! Heap allocation benchmark for `ryo_plan::select::factory::new`.

use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_plan::query_builder::schema::MatchQueryStage;
use ryo_plan::select::concepts::lower;
use ryo_plan::select::factory;
use ryo_plan::select::interface::SelectServicePort as _;
use ryo_plan::select::types::{Query, Selector};
use std::error::Error;
use std::hint;

/// Measure `SelectServicePort::lower` with a fresh heap profiler.
fn measure_select_lowering() -> Result<(), Box<dyn Error>> {
    let svc = factory::new(lower::factory::new(Off), Off);
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let multi = hint::black_box(svc.lower(Query::of(Selector::ast("item")))?);
        assert!(
            matches!(multi.match_query, MatchQueryStage::Present(_)),
            "expected Present match query"
        );
    }
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(
        after.curr_bytes, before.curr_bytes,
        "select lowering must retain zero live bytes"
    );
    ryo_replay::emit_allocation_sample(
        "select/lower",
        after.max_bytes.saturating_sub(before.curr_bytes),
        after.total_blocks.saturating_sub(before.total_blocks),
        after.total_bytes.saturating_sub(before.total_bytes),
    );
    Ok(())
}

ryo_replay::allocation_cases! {
    fn select_retains_zero_bytes_after_lowering() {
        measure_select_lowering();
    }
}
