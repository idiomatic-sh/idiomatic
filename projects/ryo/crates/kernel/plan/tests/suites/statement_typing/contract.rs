//! Check the statement session against a complete projected query.
use crate::graph;
use instrumentation::Off;
use ryo_plan::typing::interface::TypingServicePort as _;
use ryo_plan::typing_sessions::interface::TypingSessionsServicePort as _;
#[test]
fn selected_statements() {
    let query = crate::inputs::sample_query();
    let service = graph::typing(
        graph::relations(Off),
        ryo_plan::typing_sessions::factory::new(Off, || graph::statement_typing(Off)),
    );
    let result = service.check(&query).expect("valid projected query");
    assert_eq!(u64::from(result.steps), 1);
    assert_eq!(result.headings.len(), 2);
}
