//! Bounded heap allocation proof for steady-state `lexical_scope` queries.

use crate::composition;
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_language::Flag;
use ryo_operators::lexical_scope;
use std::hint;

/// Prove steady-state `ScopeSessionServicePort::query` allocates zero heap blocks.
fn measure_lexical_scope_query() {
    let service = lexical_scope::factory::new(Off);
    let query = composition::prepare_lexical_scope_query(&service);

    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let ok = hint::black_box(query());
        assert_eq!(ok, Flag::Raised);
    }
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert_eq!(
        after.total_blocks,
        before.total_blocks,
        "steady-state lexical scope query allocated {} blocks",
        after.total_blocks - before.total_blocks
    );
}

ryo_replay::allocation_cases! {
    fn steady_state_lexical_scope_query_allocates_zero_blocks() {
        measure_lexical_scope_query();
    }
}
