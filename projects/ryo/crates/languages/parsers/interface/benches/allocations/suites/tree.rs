//! Heap allocation benchmark for `TreeService::validate_monotonic_spans`.

use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_parser::tree::interface::TreeServicePort as _;
use ryo_parser::tree::schema::SourceOffset;
use ryo_parser::tree::types::{ParserSource, SourceSpan};
use std::hint;

/// Verify monotonic auxiliary-span validation allocates zero heap blocks.
fn measure_monotonic_spans_validation() {
    let service = ryo_parser::tree::factory::new(Off);
    let source = ParserSource::from("# a\n# b\n");
    let spans = [
        SourceSpan::range(SourceOffset::ZERO, SourceOffset::from(3_u32)),
        SourceSpan::range(SourceOffset::from(4_u32), SourceOffset::from(7_u32)),
    ];
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    let outcome = hint::black_box(service.validate_monotonic_spans(spans, source));
    let live = HeapStats::get();
    assert_eq!(outcome, Ok(()));
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(
        live.total_blocks.saturating_sub(before.total_blocks),
        0_u64,
        "monotonic span validation must allocate zero heap blocks"
    );
    assert_eq!(
        after.curr_bytes, before.curr_bytes,
        "monotonic span validation must retain zero live heap bytes"
    );
    ryo_replay::emit_allocation_sample(
        "tree/monotonic_spans",
        after.max_bytes.saturating_sub(before.curr_bytes),
        live.total_blocks.saturating_sub(before.total_blocks),
        live.total_bytes.saturating_sub(before.total_bytes),
    );
}

ryo_replay::allocation_cases! {
    fn monotonic_span_validation_allocates_zero_blocks() {
        measure_monotonic_spans_validation();
    }
}
