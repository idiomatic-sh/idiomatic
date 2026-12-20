//! A projection keeps authored column order.

use crate::fixtures;
use crate::inputs;
use instrumentation::Off;
use ryo_plan::operators::interface::OperatorsServicePort;

#[test]
fn project_preserves_column_order() {
    let arguments = ryo_plan::arguments::factory::new(Off);
    let parsers = ryo_plan::parsers::factory::new(arguments.clone(), Off);
    let text = ryo_plan::text_ops::factory::new(arguments.clone(), parsers.clone(), Off);
    let service = ryo_plan::operators::factory::new(arguments, parsers, text, Off);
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
            ryo_plan::arguments::types::LoweredArgs(given.arguments),
            ryo_operators::operands::types::StepInputs(given.written_inputs)
        ),
        Ok(expected)
    );
}
