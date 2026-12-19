//! Unit tests for typing state initialization and step/relation resolution.
use super::interface::ResolveServicePort;
use crate::cases;
use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use ryo_ryoql::query_tokens::types::StepIdentity;

use crate::typing::service_test;
use crate::typing::types::RelationLookupKey;
use instrumentation::Off;
use ryo_ryoql::query_syntax::types::Expression;
use ryo_table::table::types::CellKind;

#[test]
fn typing_resolve_initializes_state_and_resolves_catalog_relation() {
    let checked = cases::check_query(ALPHA_ROOT_QUERY);
    let state = lower_fixture::typing_state(&checked);
    assert_eq!(state.steps.len(), 0);
    let step = setup::resolve(Off)
        .resolve_relation_step(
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
    assert!(
        Option::<StepIdentity>::from(
            setup::resolve(Off).step_identity(&checked.linked.steps[0].name)
        )
        .is_some()
    );
}

#[test]
fn source_resolves_catalog_columns_and_reports_a_missing_prior_step() {
    let checked = cases::check_query(
        "let n = select * from \"syntax-tree\";\nlet m = select * from n;\nemit m subject file key(span);",
    );
    let state = lower_fixture::typing_state(&checked);
    let log = TestEventLog::default();
    let owner = super::factory::new(setup::checks(log.clone()), log.clone());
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
    assert_eq!(cases::count_enters(&log.events(), point), 2);
    assert_eq!(cases::count_leaves(&log.events(), point), 2);
}

#[test]
fn resolve_contract() {
    check(&super::factory::new(setup::checks(Off), Off));
}

fn check(service: &impl ResolveServicePort) {
    let query = cases::check_query(
        r#"let n = select id, file from "syntax-tree";
let m = select * from n;
emit m subject file key(id);"#,
    );
    let mut state = lower_fixture::typing_state(&query);
    state.span = query.linked.steps[1].span;
    let Expression::Select(select) = &query.linked.steps[1].expression else {
        panic!("expected select")
    };
    let step = service_test::local_step(
        &query.linked.steps[0].name,
        &[("id", CellKind::Node), ("file", CellKind::File)],
    );
    assert_eq!(
        service.resolve_source(&state, &select.from),
        Err(crate::typing::errors::TypingError::UnknownStep {
            name: crate::lower::errors::WrittenText::from("n".to_owned()),
            span: query.linked.steps[1].span
        })
    );
    state.steps.push(step.clone());
    assert_eq!(service.resolve_source(&state, &select.from), Ok(step));
}
