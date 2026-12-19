//! Check the statement session against a complete projected query.
use crate::graph;
use dhat::Profiler;
use instrumentation::Off;
use ryo_plan::typing_sessions::interface::TypingSessionsServicePort as _;
#[test]
fn selected_statements() {
    if !crate::isolated(concat!(module_path!(), "::selected_statements")) {
        return;
    }
    let service = graph::sessions(Off);
    let _prof = Profiler::builder().testing().build();
    let before = crate::blocks();
    let retained = crate::live_bytes();
    for _ in 0_usize..256 {
        let _checker = std::hint::black_box(service.session());
    }
    assert_eq!(crate::blocks(), before);
    assert_eq!(crate::live_bytes(), retained);
}
