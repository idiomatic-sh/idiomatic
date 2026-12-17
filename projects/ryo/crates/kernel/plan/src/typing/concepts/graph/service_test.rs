//! Unit tests for graph and tree axis operator typing.
use super::interface::GraphServicePort;
use crate::cases;
use crate::cases::TestEventLog;
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::typing::concepts::select::interface::SelectServicePort as _;
use crate::typing::service_test;
use crate::typing::service_test::missing_input;
use crate::typing::types::OpName;
use instrumentation::Off;
use ryo_ryoql::query_syntax::types::Expression;
use ryo_table::table::types::CellKind::File;
use ryo_table::table::types::CellKind::Node;
use ryo_table::table::types::CellKind::Number;
use ryo_table::table::types::CellKind::Symbol;

#[test]
fn type_axis_produces_related_column_for_ancestor_axis() {
    let log = TestEventLog::default();
    let owner = super::factory::new(
        setup::checks(log.clone()),
        setup::resolve(log.clone()),
        log.clone(),
    );
    let point = "ryo_plan::typing::concepts::graph::service::type_axis";
    let checked = cases::check_query(
        "let nodes = select id, file, span from \"syntax-tree\";\n\
         let dom = select id from \"syntax-tree\";\n\
         let rel = axis(from=nodes, relation=\"syntax-child\", direction=ancestor, domain=dom);\n\
         emit rel subject \"file\" key(\"span\");",
    );
    let mut state = lower_fixture::typing_state(&checked);
    for step in &checked.linked.steps[..2] {
        let Expression::Select(select) = &step.expression else {
            panic!("expected select");
        };
        let typed = setup::select(Off.clone())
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
    assert_eq!(cases::count_enters(&log.events(), point), 1);
    assert_eq!(cases::count_leaves(&log.events(), point), 1);
}

#[test]
fn graph_contract() {
    check(&super::factory::new(
        setup::checks(Off),
        setup::resolve(Off),
        Off,
    ));
}

fn check(service: &impl GraphServicePort) {
    let axis_query = service_test::operator_query(
        r#"axis(from=n, relation="syntax-child", direction=ancestor, domain=n)"#,
    );
    let (axis_state, axis_name, axis_call) =
        service_test::operator_input(&axis_query, &[("id", Node), ("file", File)]);
    let axis_expected = service_test::local_step(
        axis_name,
        &[("id", Node), ("file", File), ("related", Node)],
    );
    let axis_unbound = lower_fixture::typing_state(&axis_query);
    assert_eq!(
        service.type_axis(&axis_state, axis_name, axis_call),
        Ok(axis_expected)
    );
    assert_eq!(
        service.type_axis(&axis_unbound, axis_name, axis_call),
        Err(missing_input(&axis_unbound))
    );

    let walk_query =
        service_test::operator_query(r#"closure(edges=n, source="parent", destination="child")"#);
    let (walk_state, walk_name, walk_call) = service_test::operator_input(
        &walk_query,
        &[("parent", Node), ("child", Node), ("ordinal", Number)],
    );
    let walk_expected = service_test::local_step(walk_name, &[("parent", Node), ("child", Node)]);
    let walk_unbound = lower_fixture::typing_state(&walk_query);
    assert_eq!(
        service.type_edge_walk(&walk_state, walk_name, OpName("closure"), walk_call),
        Ok(walk_expected)
    );
    assert_eq!(
        service.type_edge_walk(&walk_unbound, walk_name, OpName("closure"), walk_call),
        Err(missing_input(&walk_unbound))
    );

    let dfs_query = service_test::operator_query(
        r#"ordered-dfs(from=n, edges=n, root="id", source="parent", destination="child", order="ordinal", edge="child", output="pos")"#,
    );
    let (dfs_state, dfs_name, dfs_call) = service_test::operator_input(
        &dfs_query,
        &[
            ("id", Node),
            ("parent", Node),
            ("child", Node),
            ("ordinal", Number),
        ],
    );
    let dfs_expected = service_test::local_step(
        dfs_name,
        &[
            ("id", Node),
            ("parent", Node),
            ("child", Node),
            ("child", Node),
            ("pos", Number),
        ],
    );
    let dfs_unbound = lower_fixture::typing_state(&dfs_query);
    assert_eq!(
        service.type_ordered_dfs(&dfs_state, dfs_name, dfs_call),
        Ok(dfs_expected)
    );
    assert_eq!(
        service.type_ordered_dfs(&dfs_unbound, dfs_name, dfs_call),
        Err(missing_input(&dfs_unbound))
    );

    let work_query = service_test::operator_query(
        r#"worklist(from=n, edges=n, lattice=n, root="id", state="text", source="parent", destination="child", order="ordinal", before="text", after="text", lower="text", upper="text", output="next")"#,
    );
    let (work_state, work_name, work_call) = service_test::operator_input(
        &work_query,
        &[
            ("id", Node),
            ("parent", Node),
            ("child", Node),
            ("ordinal", Number),
            ("text", Symbol),
        ],
    );
    let work_expected = service_test::local_step(
        work_name,
        &[
            ("id", Node),
            ("parent", Node),
            ("child", Node),
            ("ordinal", Number),
            ("text", Symbol),
            ("next", Symbol),
        ],
    );
    let work_unbound = lower_fixture::typing_state(&work_query);
    assert_eq!(
        service.type_worklist(&work_state, work_name, work_call),
        Ok(work_expected)
    );
    assert_eq!(
        service.type_worklist(&work_unbound, work_name, work_call),
        Err(missing_input(&work_unbound))
    );
}
