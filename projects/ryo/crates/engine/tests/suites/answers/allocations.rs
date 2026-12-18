//! Reusing a recorded spelling must not allocate another owned string.
use crate::subject::answers::interface::AnswersServicePort as _;
use crate::subject::answers::types::AnswerWords;
use dhat::HeapStats;
use instrumentation::Off;
use ryo_symbols::lookup::types::TextBytes;
use std::hint;

#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let publisher = crate::subject::answers::factory::new(Off);
    let mut words = AnswerWords::default();
    let spelling = TextBytes::from(&b"known"[..]);
    let expected = publisher
        .intern_symbol(&mut words, spelling)
        .expect("initial entry");
    let _profiler = crate::profile("answers/repeated_symbol");
    let before = HeapStats::get();
    for _ in 0_u32..1024 {
        let got = publisher
            .intern_symbol(&mut words, hint::black_box(spelling))
            .expect("existing entry");
        assert_eq!(expected, got);
    }
    let after = HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}
