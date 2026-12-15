//! Unit tests for table reshaping operator typing (`project`, `extend`, `rows`, `capture`).
use super::interface::ReshapeServicePort;
use crate::cases::TestEventLog;
use crate::typing::concepts::select::interface::SelectServicePort as _;
use crate::typing::service_test;
use crate::typing::service_test::missing_input;
use crate::typing::types::OpName;
use crate::{cases, lower_fixture};
use instrumentation::Off;
use ryo_ryoql::Expression;
use ryo_table::table::types::CellKind::{File, Node, Span};

#[test]
fn type_reshape_validates_extend_and_project_columns() {
    let log = TestEventLog::default();
    let owner = super::factory::new(&log);
    let point = "ryo_plan::typing::concepts::reshape::service::type_reshape";
    let checked = cases::check_query(
        "let n = select id, file, span from \"syntax-tree\";\n\
         let e = extend(from=n, values={\"tag\": \"ok\"});\n\
         let p = project(from=e, columns=[\"file\", \"span\", \"tag\"]);\n\
         emit p subject \"file\" key(\"span\");",
    );
    let mut state = lower_fixture::typing_state(&checked);
    let Expression::Select(select) = &checked.linked.steps[0].expression else {
        panic!("expected select");
    };
    let first = crate::factory::select(&Off)
        .type_select(&state, &checked.linked.steps[0].name, select)
        .expect("select");
    state.steps.push(first);
    let Expression::Call(extend_call) = &checked.linked.steps[1].expression else {
        panic!("expected extend");
    };
    let second = owner
        .type_reshape(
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
    let third = owner
        .type_reshape(
            &state,
            &checked.linked.steps[2].name,
            OpName("project"),
            project_call,
        )
        .expect("project");
    let names: Vec<&str> = third.fields.iter().map(|col| col.name.as_ref()).collect();
    assert_eq!(names, vec!["file", "span", "tag"]);
    assert_eq!(cases::count_enters(&log.events(), point), 2);
    assert_eq!(cases::count_leaves(&log.events(), point), 2);
}

#[test]
fn reshape_contract() {
    check(&super::factory::new(&Off));
}

fn check(service: &impl ReshapeServicePort) {
    let query = service_test::operator_query(r#"project(from=n, columns=["span","file"])"#);
    let (state, name, call) =
        service_test::operator_input(&query, &[("id", Node), ("file", File), ("span", Span)]);
    let expected = service_test::local_step(name, &[("span", Span), ("file", File)]);
    let unbound = lower_fixture::typing_state(&query);
    assert_eq!(
        service.type_reshape(&state, name, OpName("project"), call),
        Ok(expected)
    );
    assert_eq!(
        service.type_reshape(&unbound, name, OpName("project"), call),
        Err(missing_input(&unbound))
    );
}
