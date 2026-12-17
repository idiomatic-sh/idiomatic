//! Verify typed projection through the selected production graph.
use crate::graph as setup;
use dhat::Profiler;
use instrumentation::Off;
use ryo_plan::typing::interface::TypingServicePort as _;
#[test]
fn typed_projection_retains_no_results() {
    if !crate::isolated(concat!(
        module_path!(),
        "::typed_projection_retains_no_results"
    )) {
        return;
    }
    let service = setup::typing(setup::relations(Off), setup::sessions(Off));
    let query = crate::inputs::sample_query();
    let _prof = Profiler::builder().testing().build();
    let before = crate::blocks();
    let retained = crate::live_bytes();
    for _ in 0_usize..64 {
        let typed = service.check(&query).expect("well-typed projection");
        assert_eq!(typed.headings[0].as_ref(), "file");
        assert_eq!(typed.headings[1].as_ref(), "span");
    }
    assert_eq!(crate::live_bytes(), retained);
    assert!(crate::blocks() <= before + 64 * 128);
}
