//! Unit tests for worker logical graph merging and node deduplication.

use crate::cases::{ALPHA_ROOT_QUERY, lower_service, sample_kinds, single_pack, worker_rule};
use crate::lower::concepts::bases::types::CatalogBaseInfo;
use crate::lower::concepts::merge::service::build_logical_plan;
use crate::lower::interface::Lower as _;
use crate::lower::types::{BindingSlice, LowerRequest};
use instrumentation::Off;
use ryo_operators::{OperatorCatalog as _, OperatorCatalogService};
use ryo_relations::{Catalog as _, CatalogService, TreeReading};

#[test]
fn build_logical_plan_merges_equal_steps_across_bindings() {
    let pack = single_pack("r0", ALPHA_ROOT_QUERY);
    let plan = lower_service().lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &sample_kinds(),
    });
    let rules = [
        worker_rule(0, 0, None, BindingSlice::Ordinary),
        worker_rule(1, 0, None, BindingSlice::Ordinary),
    ];
    let ops = OperatorCatalogService::new(Off);
    let merged = build_logical_plan(
        &plan,
        &rules,
        &|relation| {
            let reading = CatalogService.tree_reading(relation);
            let node_columns = if reading == TreeReading::Nodes {
                CatalogService
                    .columns(relation)
                    .iter()
                    .map(|&col| CatalogService.column_name(col))
                    .collect()
            } else {
                Vec::new()
            };
            CatalogBaseInfo {
                slot: CatalogService.number_of(relation),
                reading,
                node_columns,
            }
        },
        &|call| ops.inputs(call),
    );
    assert_eq!(merged.nodes.len(), plan.rules[0].steps.len());
    assert_eq!(merged.bindings.len(), 2);
    assert_eq!(merged.emits.len(), 2);
}
