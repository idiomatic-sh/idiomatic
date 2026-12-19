//! Verify typed projection through the selected production graph.
use crate::graph as setup;
use instrumentation::Off;
use ryo_plan::typing::interface::TypingServicePort as _;
#[test]
fn typed_projection() {
    let service = setup::typing(setup::relations(Off), setup::sessions(Off));
    let query = crate::inputs::sample_query();
    let typed = service.check(&query).expect("well-typed projection");
    assert_eq!(typed.headings[0].as_ref(), "file");
    assert_eq!(typed.headings[1].as_ref(), "span");
}
