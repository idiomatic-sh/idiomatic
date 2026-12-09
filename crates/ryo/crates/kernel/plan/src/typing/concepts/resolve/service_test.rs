//! Unit tests for typing state initialization and step/relation resolution.

use crate::cases::{ALPHA_ROOT_QUERY, check_query};
use crate::typing::concepts::resolve::service::{
    new_typing_state, resolve_relation_step, step_identity,
};
use crate::typing::types::{RelationLookupKey, TypingAccess};
use ryo_relations::{CatalogService, DescriptionService, TermsService};

#[test]
fn typing_resolve_initializes_state_and_resolves_catalog_relation() {
    let checked = check_query(ALPHA_ROOT_QUERY);
    let state = new_typing_state(
        &checked,
        &TypingAccess {
            catalog: &CatalogService,
            description: &DescriptionService,
            terms: &TermsService,
        },
    );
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
