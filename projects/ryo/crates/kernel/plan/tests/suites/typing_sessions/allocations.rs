//! Binding borrowed statement sessions has no heap cost.
use crate::graph as setup;
use dhat::Profiler;
use instrumentation::Off;
use ryo_plan::typing_sessions::interface::TypingSessionsServicePort as _;

#[test]
fn bind_repeated_statements_without_allocating() {
    if !crate::isolated(concat!(
        module_path!(),
        "::bind_repeated_statements_without_allocating"
    )) {
        return;
    }
    let _prof = Profiler::builder().testing().build();
    let initial = crate::blocks();
    let calibration = std::hint::black_box(Box::new(42_u64));
    assert!(crate::blocks() > initial);
    drop(calibration);
    let before = crate::blocks();
    let retained = crate::live_bytes();
    let sessions = setup::sessions(Off);
    assert_eq!(crate::blocks(), before);
    for n in [256_u32, 1024] {
        for _ in 0..n {
            let _statement = std::hint::black_box(std::hint::black_box(&sessions).session());
        }
        assert_eq!(crate::blocks(), before);
        assert_eq!(crate::live_bytes(), retained);
    }
}
