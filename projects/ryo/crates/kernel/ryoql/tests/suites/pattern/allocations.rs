//! Verify bounded heap allocations for structural RyoQL parsing.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_ryoql::pattern::interface::PatternServicePort as _;
use ryo_ryoql::pattern::types::PatternLibrary;
use std::hint;
use std::io::{self, Write as _};

/// Measure structural rule parsing with a fresh heap profiler.
fn measure_pattern() {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let profiler = Profiler::builder().testing().build();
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
    drop(profiler);
    let total_blocks = after.total_blocks.saturating_sub(before.total_blocks);
    let max_bytes = after.max_bytes.saturating_sub(before.curr_bytes);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        total_blocks <= 32,
        "allocation budget exceeded: {total_blocks} blocks"
    );
    drop(writeln!(
        io::stdout(),
        "RYO_DHAT_BMF\tpattern\tmax-bytes={max_bytes}\ttotal-blocks={total_blocks}"
    ));
}

ryo_replay::allocation_cases! {
    fn parsing_structural_projection_fits_allocation_budget() {
        measure_pattern();
    }
}
