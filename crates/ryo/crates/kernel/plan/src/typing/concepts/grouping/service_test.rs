//! Unit tests for grouping, ordering, semantic rendering, and span projection typing.

use crate::cases::check_query;
use crate::typing::concepts::grouping::service::{type_group_or_order, type_span_bounds};
use crate::typing::concepts::resolve::service::new_typing_state;
use crate::typing::concepts::select::service::type_select;
use crate::typing::types::{OpName, TypingAccess};
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_ryoql::Expression;

#[test]
fn typing_operators_validates_group_count_and_span_bounds() {
    let checked = check_query(
        "let n = select id, file, span from \"syntax-tree\";\n\
         let b = span-bounds(from=n, span=\"span\", start-output=\"s\", end-output=\"e\");\n\
         let g = group-count(from=b, keys=[\"file\"], count=\"cnt\");\n\
         emit g subject \"file\" key(\"file\");",
    );
    let mut state = new_typing_state(
        &checked,
        &TypingAccess {
            catalog: &CatalogService,
            description: &DescriptionService,
            terms: &TermsService,
        },
    );
    let Expression::Select(select) = &checked.linked.steps[0].expression else {
        panic!("expected select");
    };
    let first = type_select(&state, &checked.linked.steps[0].name, select).expect("select");
    state.steps.push(first);
    let Expression::Call(bounds_call) = &checked.linked.steps[1].expression else {
        panic!("expected span-bounds");
    };
    let second =
        type_span_bounds(&state, &checked.linked.steps[1].name, bounds_call).expect("span-bounds");
    state.steps.push(second);
    let Expression::Call(group_call) = &checked.linked.steps[2].expression else {
        panic!("expected group-count");
    };
    let third = type_group_or_order(
        &state,
        &checked.linked.steps[2].name,
        OpName("group-count"),
        group_call,
    )
    .expect("group-count");
    let names: Vec<&str> = third.fields.iter().map(|col| col.name.as_ref()).collect();
    assert_eq!(names, vec!["file", "cnt"]);
}
