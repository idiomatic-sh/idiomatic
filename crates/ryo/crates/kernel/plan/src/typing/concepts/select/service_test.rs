//! Unit tests for `select`, `join`, and fragment relation contract typing.

use crate::cases::{ALPHA_ROOT_QUERY, check_query};
use crate::typing::concepts::resolve::service::new_typing_state;
use crate::typing::concepts::select::service::type_select;
use crate::typing::types::TypingAccess;
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_ryoql::Expression;

#[test]
fn type_select_produces_projected_columns_in_order() {
    let checked = check_query(ALPHA_ROOT_QUERY);
    let state = new_typing_state(
        &checked,
        &TypingAccess {
            catalog: &CatalogService,
            description: &DescriptionService,
            terms: &TermsService,
        },
    );
    let let_step = &checked.linked.steps[0];
    let Expression::Select(select) = &let_step.expression else {
        panic!("expected select expression");
    };
    let typed = type_select(&state, &let_step.name, select).expect("typed select");
    let names: Vec<&str> = typed.fields.iter().map(|col| col.name.as_ref()).collect();
    assert_eq!(names, vec!["id", "file", "span"]);
}
