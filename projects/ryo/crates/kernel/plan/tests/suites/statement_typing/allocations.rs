//! Check the statement session against a complete projected query.
use crate::graph;
use instrumentation::Off;
use ryo_plan::typing::interface::TypingServicePort as _;
use ryo_plan::typing_sessions::interface::TypingSessionsServicePort as _;
#[test]
fn selected_statements() {
    if !crate::isolated(concat!(module_path!(), "::selected_statements")) {
        return;
    }
    let service = graph::sessions(Off);
    let _prof = dhat::Profiler::builder().testing().build();
    let before = crate::blocks();
    for _ in 0..256 {
        let _checker = std::hint::black_box(service.session());
    }
    assert_eq!(crate::blocks(), before);
}
