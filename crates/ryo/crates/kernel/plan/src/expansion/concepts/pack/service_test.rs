//! Unit tests for two-pass pack expansion and deferred observer lowering.

use crate::cases::{ALPHA_ROOT_QUERY, single_pack};
use crate::expansion::concepts::pack::service::expand_pack_inner;
use crate::expansion::interface::ExpandRequest;
use crate::expansion::service::calls;
use crate::expansion::types::ExpansionAccess;
use instrumentation::Off;
use ryo_operators::OperatorCatalogService;
use ryo_relations::CatalogService;

#[test]
fn expand_pack_inner_expands_rule_and_records_emitted_step() {
    let pack = single_pack("r0", ALPHA_ROOT_QUERY);
    let ops = OperatorCatalogService::new(Off);
    let expanded = expand_pack_inner(&ExpandRequest {
        pack: &pack,
        context: &ExpansionAccess {
            catalog: &CatalogService,
            operators: &ops,
        },
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    assert!(expanded.unplanned.is_empty());
    assert_eq!(expanded.rules.len(), 1);
    assert_ne!(calls(&expanded.steps), []);
}
