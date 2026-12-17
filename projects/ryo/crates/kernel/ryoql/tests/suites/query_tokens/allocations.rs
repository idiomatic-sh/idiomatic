//! Exercise query tokens on a checked query fixture.
use crate::support::syntax::builder;
use dhat::HeapStats;
use dhat::Profiler;
use instrumentation::Off;
use ryo_ryoql::query_tokens::interface::QueryTokensServicePort;
use winnow::stream::LocatingSlice;

#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let service = ryo_ryoql::query_tokens::factory::new(Off);
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let _answer = std::hint::black_box({
            let mut input = LocatingSlice::new("rows() tail");
            let _parsed = service.call(&mut input).expect("read prefix");
            *input
        });
    }
    let after = HeapStats::get();
    let allocated = after.total_blocks - before.total_blocks;
    assert!(allocated <= 2, "allocated {allocated} blocks");
    assert!(after.curr_bytes <= before.curr_bytes);
}
