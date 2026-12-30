//! Verify zero heap allocations for lexical token scanning.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_ryoql::query_tokens::interface::QueryTokensServicePort as _;
use ryo_ryoql::query_tokens::schema::QueryCursor;
use std::hint;

/// Measure zero-copy word scanning with a fresh heap profiler.
fn measure_query_tokens() {
    let service = ryo_ryoql::query_tokens::factory::new(Off);
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let mut input = QueryCursor::from(hint::black_box("match tail"));
        let word = hint::black_box(service.word(&mut input).expect("read prefix"));
        assert_eq!(word.0, "match");
    }
    let after = HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}

ryo_replay::allocation_cases! {
    fn scanning_tokens_allocates_zero_blocks() {
        measure_query_tokens();
    }
}
