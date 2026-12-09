//! Unit tests for two-pass pack expansion and deferred observer lowering.

use crate::cases::{ALPHA_ROOT_QUERY, single_pack};
use crate::expansion::concepts::pack::service::{new_expander, rollback};
use crate::expansion::concepts::state::types::{RelationLen, RollbackMark, StepLen};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::{ExpansionService, calls};
use instrumentation::Off;
use ryo_operators::OperatorCatalogService;
use ryo_relations::CatalogService;

#[test]
fn expand_pack_inner_expands_rule_and_records_emitted_step() {
    let pack = single_pack("r0", ALPHA_ROOT_QUERY);
    let request = ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    };
    let mut empty = new_expander(&request, None);
    rollback(
        &mut empty,
        &RollbackMark {
            step_count: StepLen(0),
            relation_count: RelationLen(0),
        },
    );
    assert_eq!(calls(&empty.steps), []);

    let ops = OperatorCatalogService::new(Off);
    let expanded = ExpansionService::new(&CatalogService, &ops, Off).expand(request);
    assert!(expanded.unplanned.is_empty());
    assert_eq!(expanded.rules.len(), 1);
    assert_ne!(calls(&expanded.steps), []);
}
