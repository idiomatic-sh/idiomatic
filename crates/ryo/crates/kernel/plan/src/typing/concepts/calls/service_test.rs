//! Unit tests for call operator dispatch and set/antijoin/join typing.

use crate::cases::check_query;
use crate::typing::concepts::calls::service::type_call;
use crate::typing::concepts::resolve::service::new_typing_state;
use crate::typing::concepts::select::service::type_select;
use crate::typing::types::TypingAccess;
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_ryoql::Expression;

#[test]
fn type_call_validates_union_and_antijoin_calls() {
    let checked = check_query(
        "let a = select id, file, span from \"syntax-tree\";\n\
         let b = select id, file, span from \"syntax-tree\";\n\
         let u = union(left=a, right=b);\n\
         let d = antijoin(left=u, right=b, left-on=[\"id\"], right-on=[\"id\"]);\n\
         emit d subject \"file\" key(\"span\");",
    );
    let mut state = new_typing_state(
        &checked,
        &TypingAccess {
            catalog: &CatalogService,
            description: &DescriptionService,
            terms: &TermsService,
        },
    );
    for step in &checked.linked.steps {
        let typed = match &step.expression {
            Expression::Select(select) => type_select(&state, &step.name, select),
            Expression::Call(call) => type_call(&state, &step.name, call),
        }
        .expect("typed step");
        state.steps.push(typed);
    }
    assert_eq!(state.steps.last().expect("final step").fields.len(), 3);
}
