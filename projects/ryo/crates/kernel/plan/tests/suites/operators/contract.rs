//! A projection keeps authored column order.
use crate::{fixtures, inputs};
use instrumentation::Off;
use ryo_plan::operators::interface::OperatorsServicePort;

#[test]
fn project_preserves_column_order() {
    let arguments = ryo_plan::factory::new(Off).arguments();
    let parsers = ryo_plan::factory::new((arguments.clone(), Off)).parsers();
    let text = ryo_plan::factory::new((arguments.clone(), parsers.clone(), Off)).text_ops();
    let service = ryo_plan::factory::new((arguments, parsers, text, Off)).operator_calls();
    check(&service);
    let query = include_str!("../../fixtures/lower/django/controls/project.ryoql");
    let pack = fixtures::mixed_pack(query, "let refused = ;");
    let steps = fixtures::unmarked_steps(&pack);
    assert_eq!(fixtures::projected(&steps), ["span", "file"]);
}

fn check(service: &impl OperatorsServicePort) {
    let (given, lookup, expected) = inputs::projection_of(&["span", "file"]);
    assert_eq!(
        service.build_operator_call(
            lookup,
            given.operator,
            given.arguments,
            given.written_inputs
        ),
        Ok(expected)
    );
}
