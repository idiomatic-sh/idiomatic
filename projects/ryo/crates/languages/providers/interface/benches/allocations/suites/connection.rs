//! Verify zero heap allocations for valid UTF-8 source validation.

use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::interface::ConnectionServicePort as _;
use std::hint;

/// Measure zero-allocation UTF-8 source validation on valid input.
fn measure_connection() {
    let service = ryo_language::factory::new(Off);
    let input = ByteSlice::from(b"let x = 1;".as_slice());
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let valid = hint::black_box(service.validate_source(hint::black_box(input)));
        assert_eq!(<&str>::from(&valid), "let x = 1;");
    }
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    ryo_replay::emit_allocation_sample(
        "connection/validate_source",
        after.max_bytes.saturating_sub(before.curr_bytes),
        after.total_blocks.saturating_sub(before.total_blocks),
        after.total_bytes.saturating_sub(before.total_bytes),
    );
}

ryo_replay::allocation_cases! {
    fn valid_utf8_source_validation_allocates_zero_blocks() {
        measure_connection();
    }
}
