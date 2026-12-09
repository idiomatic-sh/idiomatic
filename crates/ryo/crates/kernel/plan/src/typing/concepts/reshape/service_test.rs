//! Unit tests for table reshaping operator typing (`project`, `extend`, `rows`, `capture`).

use crate::cases::check_query;
use crate::typing::concepts::reshape::service::type_reshape;
use crate::typing::concepts::resolve::service::new_typing_state;
use crate::typing::concepts::select::service::type_select;
use crate::typing::types::{OpName, TypingAccess};
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_ryoql::Expression;

#[test]
fn type_reshape_validates_extend_and_project_columns() {
    let checked = check_query(
        "let n = select id, file, span from \"syntax-tree\";\n\
         let e = extend(from=n, values={\"tag\": \"ok\"});\n\
         let p = project(from=e, columns=[\"file\", \"span\", \"tag\"]);\n\
         emit p subject \"file\" key(\"span\");",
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
    let Expression::Call(extend_call) = &checked.linked.steps[1].expression else {
        panic!("expected extend");
    };
    let second = type_reshape(
        &state,
        &checked.linked.steps[1].name,
        OpName("extend"),
        extend_call,
    )
    .expect("extend");
    state.steps.push(second);
    let Expression::Call(project_call) = &checked.linked.steps[2].expression else {
        panic!("expected project");
    };
    let third = type_reshape(
        &state,
        &checked.linked.steps[2].name,
        OpName("project"),
        project_call,
    )
    .expect("project");
    let names: Vec<&str> = third.fields.iter().map(|col| col.name.as_ref()).collect();
    assert_eq!(names, vec!["file", "span", "tag"]);
}
