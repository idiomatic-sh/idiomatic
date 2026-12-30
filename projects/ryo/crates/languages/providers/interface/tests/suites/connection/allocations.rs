//! Verify zero heap allocations for valid UTF-8 source validation.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::interface::ConnectionServicePort as _;
use std::hint;
use std::io::{self, Write as _};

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
    let total_blocks = after.total_blocks.saturating_sub(before.total_blocks);
    let max_bytes = after.max_bytes.saturating_sub(before.curr_bytes);
    assert_eq!(total_blocks, 0);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    drop(writeln!(
        io::stdout(),
        "RYO_DHAT_BMF\tconnection\tmax-bytes={max_bytes}\ttotal-blocks={total_blocks}"
    ));
}

ryo_replay::allocation_cases! {
    fn valid_utf8_source_validation_allocates_zero_blocks() {
        measure_connection();
    }
}
