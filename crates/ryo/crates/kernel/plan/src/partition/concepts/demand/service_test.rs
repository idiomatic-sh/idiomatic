//! Unit tests for crossing demand proofs (join, walk, ancestor, and reach domains).

use crate::cases::{ALPHA_ROOT_QUERY, single_pack};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::{ExpansionService, calls};
use crate::expansion::types::ExpansionAccess;
use crate::partition::concepts::anchors::types::AnchorMode;
use crate::partition::concepts::columns::types::StepReach;
use crate::partition::concepts::demand::service::{
    collect_ancestor_domains, collect_join_domains, collect_reach_domains, collect_walk_domains,
};
use crate::partition::concepts::locality::service::compute_local_steps;
use instrumentation::Off;
use ryo_operators::{OperatorCatalogService, RuleOrdinal};
use ryo_relations::CatalogService;
use std::collections::BTreeSet;

#[test]
fn demand_collectors_return_empty_when_no_crossing_inputs_exist() {
    let pack = single_pack("r0", ALPHA_ROOT_QUERY);
    let expanded = ExpansionService::new(Off).expand(ExpandRequest {
        pack: &pack,
        context: &ExpansionAccess {
            catalog: &CatalogService,
            operators: &OperatorCatalogService::new(Off),
        },
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let rule = RuleOrdinal::from(0_u32);
    let local = compute_local_steps(&expanded.steps, rule, AnchorMode::Ordinary, &[]);
    let reached = vec![StepReach::Reached; calls(&expanded.steps).len()];
    let empty_cut = BTreeSet::new();
    assert!(collect_join_domains(&expanded.steps, rule, &local, &empty_cut).is_empty());
    assert!(collect_walk_domains(&expanded.steps, rule, &local, &reached, &empty_cut).is_empty());
    assert!(
        collect_ancestor_domains(&expanded.steps, rule, &local, &reached, &empty_cut).is_empty()
    );
    assert!(collect_reach_domains(&expanded.steps, rule, &local, &reached, &empty_cut).is_empty());
}
