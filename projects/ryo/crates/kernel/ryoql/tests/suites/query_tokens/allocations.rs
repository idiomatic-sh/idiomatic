//! Verify zero heap allocations for lexical token scanning.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_ryoql::query_tokens::interface::QueryTokensServicePort as _;
use ryo_ryoql::query_tokens::schema::QueryCursor;
use std::hint;
use std::io::{self, Write as _};

/// Measure zero-copy word scanning with a fresh heap profiler.
fn measure_query_tokens() {
    let service = ryo_ryoql::query_tokens::factory::new(Off);
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let mut input = QueryCursor::from(hint::black_box("match tail"));
        let word = hint::black_box(service.word(&mut input).expect("read prefix"));
        assert_eq!(word.0, "match");
    }
    let after = HeapStats::get();
    drop(profiler);
    let total_blocks = after.total_blocks.saturating_sub(before.total_blocks);
    let max_bytes = after.max_bytes.saturating_sub(before.curr_bytes);
    assert_eq!(total_blocks, 0);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    drop(writeln!(
        io::stdout(),
        "RYO_DHAT_BMF\tquery_tokens\tmax-bytes={max_bytes}\ttotal-blocks={total_blocks}"
    ));
}

ryo_replay::allocation_cases! {
    fn scanning_tokens_allocates_zero_blocks() {
        measure_query_tokens();
    }
}
