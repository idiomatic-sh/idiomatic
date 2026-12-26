//! Verify bounded heap allocations for structural RyoQL parsing.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_ryoql::pattern::interface::PatternServicePort as _;
use ryo_ryoql::pattern::types::PatternLibrary;
use std::hint;

/// Measure structural rule parsing with a fresh heap profiler.
fn measure_pattern() {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::default(), Off);
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let result = hint::black_box(
            parser
                .parse(
                    hint::black_box(
                        "match x: root where x.source = abc; emit x suppress cover(whole);",
                    )
                    .into(),
                )
                .expect("structural pattern"),
        );
        assert_eq!(result.first.emit.as_ref(), "x");
        assert_eq!(result.first.root.properties.len(), 1);
    }
    let after = HeapStats::get();
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        after.total_blocks - before.total_blocks <= 32,
        "allocation budget exceeded: {} blocks",
        after.total_blocks - before.total_blocks
    );
}

ryo_replay::allocation_cases! {
    fn parsing_structural_projection_fits_allocation_budget() {
        measure_pattern();
    }
}
