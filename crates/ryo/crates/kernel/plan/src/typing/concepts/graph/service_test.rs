//! Unit tests for graph and tree axis operator typing.

use crate::cases::check_query;
use crate::typing::concepts::graph::service::type_axis;
use crate::typing::concepts::resolve::service::new_typing_state;
use crate::typing::concepts::select::service::type_select;
use crate::typing::types::TypingAccess;
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_ryoql::Expression;

#[test]
fn type_axis_produces_related_column_for_ancestor_axis() {
    let checked = check_query(
        "let nodes = select id, file, span from \"syntax-tree\";\n\
         let dom = select id from \"syntax-tree\";\n\
         let rel = axis(from=nodes, relation=\"syntax-child\", direction=ancestor, domain=dom);\n\
         emit rel subject \"file\" key(\"span\");",
    );
    let mut state = new_typing_state(
        &checked,
        &TypingAccess {
            catalog: &CatalogService,
            description: &DescriptionService,
            terms: &TermsService,
        },
    );
    for step in &checked.linked.steps[..2] {
        let Expression::Select(select) = &step.expression else {
            panic!("expected select");
        };
        let typed = type_select(&state, &step.name, select).expect("select");
        state.steps.push(typed);
    }
    let axis_step = &checked.linked.steps[2];
    let Expression::Call(call) = &axis_step.expression else {
        panic!("expected axis call");
    };
    let typed = type_axis(&state, &axis_step.name, call).expect("typed axis");
    assert!(
        typed
            .fields
            .iter()
            .any(|col| col.name.as_ref() == "related")
    );
}
