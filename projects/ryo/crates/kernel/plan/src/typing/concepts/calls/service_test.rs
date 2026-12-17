//! Unit tests for call operator dispatch and set/antijoin/join typing.
use super::interface::CallsServicePort;
use crate::cases;
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::typing::concepts::select::interface::SelectServicePort as _;
use crate::typing::concepts::{graph, grouping, pattern_typing, reshape};
use crate::typing::service_test;
use crate::typing::service_test::missing_input;
use instrumentation::Off;
use ryo_ryoql::query_syntax::types::Expression;
use ryo_table::table::types::CellKind::File;
use ryo_table::table::types::CellKind::Node;

#[test]
fn type_call_validates_union_and_antijoin_calls() {
    let checked = cases::check_query(
        "let a = select id, file, span from \"syntax-tree\";\n\
         let b = select id, file, span from \"syntax-tree\";\n\
         let u = union(left=a, right=b);\n\
         let d = antijoin(left=u, right=b, left-on=[\"id\"], right-on=[\"id\"]);\n\
         emit d subject \"file\" key(\"span\");",
    );
    let mut state = lower_fixture::typing_state(&checked);
    let log = TestEventLog::default();
    let owner = setup::calls(log.clone());
    let point = "ryo_plan::typing::concepts::calls::service::type_call";
    assert_eq!(count_enters(&log.events(), point), 0);
    for step in &checked.linked.steps {
        let typed = match &step.expression {
            Expression::Select(select) => {
                setup::select(Off.clone()).type_select(&state, &step.name, select)
            }
            Expression::Call(call) => owner.type_call(&state, &step.name, call),
        }
        .expect("typed step");
        state.steps.push(typed);
    }
    assert_eq!(count_enters(&log.events(), point), 2);
    assert_eq!(count_leaves(&log.events(), point), 2);
    assert_eq!(state.steps.last().expect("final step").fields.len(), 3);
}

#[test]
fn project_uses_the_injected_reshape_recorder() {
    let checked = cases::check_query(
        "let n = select id, file, span from \"syntax-tree\";\n\
         let p = project(from=n, columns=[\"span\",\"file\"]);\n\
         emit p subject file key(span);",
    );
    let mut state = lower_fixture::typing_state(&checked);
    let source = &checked.linked.steps[0];
    let Expression::Select(select) = &source.expression else {
        panic!("expected select");
    };
    let first = setup::select(Off.clone())
        .type_select(&state, &source.name, select)
        .expect("typed source");
    state.steps.push(first);
    let projection = &checked.linked.steps[1];
    let Expression::Call(call) = &projection.expression else {
        panic!("expected project");
    };
    let parent = TestEventLog::default();
    let child = TestEventLog::default();
    let dispatcher = super::factory::new(
        setup::checks(parent.clone()),
        setup::resolve(parent.clone()),
        parent.clone(),
        setup::graph(parent.clone()),
        setup::grouping(parent.clone()),
        setup::pattern_typing(parent.clone()),
        setup::reshape(child.clone()),
    );
    let result = dispatcher
        .type_call(&state, &projection.name, call)
        .expect("typed project");
    let names: Vec<&str> = result
        .fields
        .iter()
        .map(|field| field.name.as_ref())
        .collect();
    assert_eq!(names, ["span", "file"]);
    let point = "ryo_plan::typing::concepts::reshape::service::type_reshape";
    assert_eq!(count_enters(&child.events(), point), 1);
    assert_eq!(count_leaves(&child.events(), point), 1);
    assert_eq!(count_enters(&parent.events(), point), 0);
    assert_eq!(
        count_enters(
            &parent.events(),
            "ryo_plan::typing::concepts::calls::service::type_call"
        ),
        1
    );
}

#[test]
fn calls_contract() {
    let kit = &Off;
    check(&super::factory::new(
        setup::checks(kit.clone()),
        setup::resolve(kit.clone()),
        kit.clone(),
        setup::graph(kit.clone()),
        setup::grouping(kit.clone()),
        setup::pattern_typing(kit.clone()),
        setup::reshape(kit.clone()),
    ));
}

fn check(service: &impl CallsServicePort) {
    let query = service_test::operator_query(r#"project(from=n, columns=["file"])"#);
    let (state, name, call) = service_test::operator_input(&query, &[("id", Node), ("file", File)]);
    let expected = service_test::local_step(name, &[("file", File)]);
    let unbound = lower_fixture::typing_state(&query);
    assert_eq!(service.type_call(&state, name, call), Ok(expected));
    assert_eq!(
        service.type_call(&unbound, name, call),
        Err(missing_input(&unbound))
    );
}
