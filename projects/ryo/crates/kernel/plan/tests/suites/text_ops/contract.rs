//! A span materializes the requested named endpoints.
use crate::inputs;
use instrumentation::Off;
use ryo_plan::text_ops::interface::TextOpsServicePort;

use crate::fixtures;

#[test]
fn span_bounds_bind_both_endpoints() {
    let arguments = ryo_plan::factory::new(Off).arguments();
    let parsers = ryo_plan::factory::new((arguments.clone(), Off)).parsers();
    let service = ryo_plan::factory::new((arguments, parsers, Off)).text_ops();
    check(&service);
    let query = include_str!("../../fixtures/lower/django/controls/bounds.ryoql");
    let pack = fixtures::mixed_pack(query, "let refused = ;");
    let steps = fixtures::unmarked_steps(&pack);
    assert_eq!(fixtures::bounds(&steps), ["span", "lo", "hi"]);
}

fn check(service: &impl TextOpsServicePort) {
    let (mut given, operator, expected) = inputs::bounds();
    assert_eq!(
        service.build_text_and_tree_call(&mut given, operator),
        Ok(expected)
    );
    assert_eq!(given.arguments.len(), 0);
}
