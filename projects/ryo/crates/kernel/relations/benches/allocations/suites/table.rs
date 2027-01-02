//! Heap allocation benchmark for `ryo_relations::table::factory::new`.

use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_relations::table::interface::TableServicePort as _;
use ryo_relations::table::types::Offset;
use std::hint;

/// Verify that `TableService` adds zero heap allocations per byte-span call.
fn measure_byte_span() {
    let service = ryo_relations::table::factory::new(Off);
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    let span = hint::black_box(service.byte_span(
        hint::black_box(Offset::from(4_u32)),
        hint::black_box(Offset::from(10_u32)),
    ));
    let live = HeapStats::get();
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(u32::from(span.start), 4_u32);
    assert_eq!(u32::from(span.end), 10_u32);
    assert_eq!(live.total_blocks - before.total_blocks, 0);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    ryo_replay::emit_allocation_sample(
        "table/byte_span",
        after.max_bytes.saturating_sub(before.curr_bytes),
        after.total_blocks.saturating_sub(before.total_blocks),
        after.total_bytes.saturating_sub(before.total_bytes),
    );
}

ryo_replay::allocation_cases! {
    fn table_service_performs_zero_heap_allocations() {
        measure_byte_span();
    }
}
