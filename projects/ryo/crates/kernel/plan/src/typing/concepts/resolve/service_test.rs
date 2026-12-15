//! Unit tests for typing state initialization and step/relation resolution.

use super::interface::ResolveServicePort;
use crate::cases::{ALPHA_ROOT_QUERY, check_query};
use crate::lower::service_test::lower_fixture::typing_state;
use crate::typing::concepts::resolve::service::{resolve_relation_step, step_identity};
use crate::typing::types::RelationLookupKey;

#[test]
fn typing_resolve_initializes_state_and_resolves_catalog_relation() {
    let checked = check_query(ALPHA_ROOT_QUERY);
    let state = typing_state(&checked);
    assert_eq!(state.steps.len(), 0);
    let step = resolve_relation_step(
        &state,
        RelationLookupKey("syntax-tree"),
        checked.linked.emit.span,
    )
    .expect("syntax-tree catalog relation");
    assert_eq!(
        step.fields
            .iter()
            .map(|field| field.name.as_ref())
            .collect::<Vec<_>>(),
        ["id", "kind", "text", "file", "span"]
    );
    assert!(step_identity(&checked.linked.steps[0].name).is_some());
}

#[test]
fn source_resolves_catalog_columns_and_reports_a_missing_prior_step() {
    use ryo_ryoql::Expression;
    let checked = check_query(
        "let n = select * from \"syntax-tree\";\nlet m = select * from n;\nemit m subject file key(span);",
    );
    let state = typing_state(&checked);
    let log = crate::cases::TestEventLog::default();
    let owner = super::factory::new(&log);
    let point = "ryo_plan::typing::concepts::resolve::service::resolve_source";
    let Expression::Select(first) = &checked.linked.steps[0].expression else {
        panic!("expected catalog select")
    };
    let Expression::Select(second) = &checked.linked.steps[1].expression else {
        panic!("expected step select")
    };
    let resolved = owner
        .resolve_source(&state, &first.from)
        .expect("known catalog relation");
    assert_eq!(
        resolved
            .fields
            .iter()
            .map(|field| field.name.as_ref())
            .collect::<Vec<_>>(),
        ["id", "kind", "text", "file", "span"]
    );
    assert!(matches!(
        owner.resolve_source(&state, &second.from),
        Err(crate::typing::errors::TypingError::UnknownStep { .. })
    ));
    assert_eq!(crate::cases::count_enters(&log.events(), point), 2);
    assert_eq!(crate::cases::count_leaves(&log.events(), point), 2);
}

#[test]
fn resolve_contract() {
    check(&super::factory::new(&instrumentation::Off));
}

fn check(service: &impl ResolveServicePort) {
    use crate::typing::service_test::local_step;
    use ryo_ryoql::Expression;
    use ryo_table::table::types::CellKind;
    let query = check_query(
        r#"let n = select id, file from "syntax-tree";
let m = select * from n;
emit m subject file key(id);"#,
    );
    let mut state = typing_state(&query);
    state.span = query.linked.steps[1].span;
    let Expression::Select(select) = &query.linked.steps[1].expression else {
        panic!("expected select")
    };
    let step = local_step(
        &query.linked.steps[0].name,
        &[("id", CellKind::Node), ("file", CellKind::File)],
    );
    assert_eq!(
        service.resolve_source(&state, &select.from),
        Err(crate::typing::errors::TypingError::UnknownStep {
            name: crate::lower::types::WrittenText::from("n".to_owned()),
            span: query.linked.steps[1].span
        })
    );
    state.steps.push(step.clone());
    assert_eq!(service.resolve_source(&state, &select.from), Ok(step));
}
