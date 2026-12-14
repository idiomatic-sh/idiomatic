//! Unit tests for graph and tree axis operator typing.

use super::interface::GraphServicePort as _;
use crate::cases::{check_query, typing_state};
use crate::typing::concepts::select::interface::SelectServicePort as _;
use ryo_ryoql::Expression;

#[test]
fn type_axis_produces_related_column_for_ancestor_axis() {
    let log = crate::cases::TestEventLog::default();
    let owner = super::factory::new(&log);
    let point = "ryo_plan::typing::concepts::graph::service::type_axis";
    let checked = check_query(
        "let nodes = select id, file, span from \"syntax-tree\";\n\
         let dom = select id from \"syntax-tree\";\n\
         let rel = axis(from=nodes, relation=\"syntax-child\", direction=ancestor, domain=dom);\n\
         emit rel subject \"file\" key(\"span\");",
    );
    let mut state = typing_state(&checked);
    for step in &checked.linked.steps[..2] {
        let Expression::Select(select) = &step.expression else {
            panic!("expected select");
        };
        let typed = crate::factory::select(&instrumentation::Off)
            .type_select(&state, &step.name, select)
            .expect("select");
        state.steps.push(typed);
    }
    let axis_step = &checked.linked.steps[2];
    let Expression::Call(call) = &axis_step.expression else {
        panic!("expected axis call");
    };
    let typed = owner
        .type_axis(&state, &axis_step.name, call)
        .expect("typed axis");
    assert!(
        typed
            .fields
            .iter()
            .any(|col| col.name.as_ref() == "related")
    );
    assert_eq!(crate::cases::count_enters(&log.events(), point), 1);
    assert_eq!(crate::cases::count_leaves(&log.events(), point), 1);
}
