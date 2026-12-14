//! Unit tests for grouping, ordering, semantic rendering, and span projection typing.

use super::interface::GroupingServicePort as _;
use crate::cases::{check_query, typing_state};
use crate::typing::concepts::select::interface::SelectServicePort as _;
use crate::typing::types::OpName;
use ryo_ryoql::Expression;

#[test]
fn typing_operators_validates_group_count_and_span_bounds() {
    let log = crate::cases::TestEventLog::default();
    let owner = super::factory::new(&log);
    let point = "ryo_plan::typing::concepts::grouping::service::type_span_bounds";
    let checked = check_query(
        "let n = select id, file, span from \"syntax-tree\";\n\
         let b = span-bounds(from=n, span=\"span\", start-output=\"s\", end-output=\"e\");\n\
         let g = group-count(from=b, keys=[\"file\"], count=\"cnt\");\n\
         emit g subject \"file\" key(\"file\");",
    );
    let mut state = typing_state(&checked);
    let Expression::Select(select) = &checked.linked.steps[0].expression else {
        panic!("expected select");
    };
    let first = crate::factory::select(&instrumentation::Off)
        .type_select(&state, &checked.linked.steps[0].name, select)
        .expect("select");
    state.steps.push(first);
    let Expression::Call(bounds_call) = &checked.linked.steps[1].expression else {
        panic!("expected span-bounds");
    };
    let second = owner
        .type_span_bounds(&state, &checked.linked.steps[1].name, bounds_call)
        .expect("span-bounds");
    assert_eq!(
        second.fields[3..]
            .iter()
            .map(|field| (field.name.as_ref(), field.kind))
            .collect::<Vec<_>>(),
        [
            ("s", ryo_table::CellKind::Number),
            ("e", ryo_table::CellKind::Number)
        ]
    );
    state.steps.push(second);
    let Expression::Call(group_call) = &checked.linked.steps[2].expression else {
        panic!("expected group-count");
    };
    let third = owner
        .type_group_or_order(
            &state,
            &checked.linked.steps[2].name,
            OpName("group-count"),
            group_call,
        )
        .expect("group-count");
    let names: Vec<&str> = third.fields.iter().map(|col| col.name.as_ref()).collect();
    assert_eq!(names, vec!["file", "cnt"]);
    assert_eq!(crate::cases::count_enters(&log.events(), point), 1);
    assert_eq!(crate::cases::count_leaves(&log.events(), point), 1);
}
