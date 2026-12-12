//! Unit tests for typing state initialization and step/relation resolution.

use crate::cases::{ALPHA_ROOT_QUERY, check_query, typing_state};
use crate::typing::concepts::resolve::service::{resolve_relation_step, step_identity};
use crate::typing::types::RelationLookupKey;

#[test]
fn typing_resolve_initializes_state_and_resolves_catalog_relation() {
    let checked = check_query(ALPHA_ROOT_QUERY);
    let state = typing_state(&checked);
    assert_eq!(state.step_count.0, 0);
    let step = resolve_relation_step(
        &state,
        RelationLookupKey("syntax-tree"),
        checked.linked.emit.span,
    )
    .expect("syntax-tree catalog relation");
    assert!(!step.fields.is_empty());
    assert!(step_identity(&checked.linked.steps[0].name).is_some());
}

#[test]
fn source_resolves_catalog_columns_and_reports_a_missing_prior_step() {
    use crate::typing::concepts::resolve::service::SourceTypes;
    use ryo_ryoql::Expression;
    let checked = check_query(
        "let n = select * from \"syntax-tree\";\nlet m = select * from n;\nemit m subject file key(span);",
    );
    let state = typing_state(&checked);
    let log = crate::cases::TestEventLog::default();
    let owner = SourceTypes::new(log.clone());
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
        Err(crate::TypingError::UnknownStep { .. })
    ));
    assert_eq!(crate::cases::count_enters(&log.events(), point), 2);
    assert_eq!(crate::cases::count_leaves(&log.events(), point), 2);
}
