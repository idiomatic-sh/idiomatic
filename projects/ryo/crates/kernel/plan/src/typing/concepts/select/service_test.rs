//! Unit tests for `select`, `join`, and fragment relation contract typing.

use crate::cases::{ALPHA_ROOT_QUERY, check_query, typing_state};
use crate::typing::concepts::select::service::SelectTypes;
use ryo_ryoql::Expression;

#[test]
fn type_select_produces_projected_columns_in_order() {
    let checked = check_query(ALPHA_ROOT_QUERY);
    let state = typing_state(&checked);
    let let_step = &checked.linked.steps[0];
    let Expression::Select(select) = &let_step.expression else {
        panic!("expected select expression");
    };
    let log = crate::cases::TestEventLog::default();
    let owner = SelectTypes::new(log.clone());
    let point = "ryo_plan::typing::concepts::select::service::type_select";
    assert_eq!(crate::cases::count_enters(&log.events(), point), 0);
    let typed = owner
        .type_select(&state, &let_step.name, select)
        .expect("typed select");
    assert_eq!(crate::cases::count_enters(&log.events(), point), 1);
    assert_eq!(crate::cases::count_leaves(&log.events(), point), 1);
    let names: Vec<&str> = typed.fields.iter().map(|col| col.name.as_ref()).collect();
    assert_eq!(names, vec!["id", "file", "span"]);
}
