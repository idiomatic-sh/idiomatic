//! The last value of a repeated named argument wins.

use crate::fixtures;
use crate::inputs;
use instrumentation::Off;
use ryo_plan::arguments::interface::ArgumentsServicePort;
use ryo_plan::arguments::types::ArgKeyRef;
use ryo_plan::arguments::types::GivenArgPresence;
use ryo_plan::deduplication::interface::DeduplicationServicePort;

#[test]
fn repeated_columns_are_replaced_in_place() {
    check(&ryo_plan::arguments::factory::new(Off));
    let query = include_str!("../../fixtures/lower/django/controls/repeated.ryoql");
    let pack = fixtures::mixed_pack(query, "let refused = ;");
    let steps = fixtures::unmarked_steps(&pack);
    assert_eq!(fixtures::projected(&steps), ["span", "file"]);
}

fn check(reader: &(impl ArgumentsServicePort + DeduplicationServicePort)) {
    let written = inputs::projection_arguments(include_str!(
        "../../fixtures/lower/django/controls/repeated.ryoql"
    ));
    let retained = reader.deduplicate_args(&written);
    assert_eq!(retained.0, [&written[2], &written[1]]);
    let (mut given, _, _) = inputs::projection_of(&["span", "file"]);
    assert_eq!(
        reader.take_step(&mut given, ArgKeyRef("from")),
        Ok(3_usize.into())
    );
    assert_eq!(
        reader.has_arg(&given, ArgKeyRef("from")),
        GivenArgPresence::Absent
    );
    assert_eq!(
        reader.has_arg(&given, ArgKeyRef("columns")),
        GivenArgPresence::Present
    );
}
