//! Unit tests for worker base resolution and logical program assembly.

use crate::cases::{
    ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves, sample_kinds, worker_rule,
};
use crate::lower::concepts::bases::service::{
    BaseInputs, borrow_input, catalog_owned_input, resolve_non_catalog_base,
};
use crate::lower::concepts::bases::types::{CatalogBaseInfo, OwnedInput, WorkerBaseLookup};
use crate::lower::interface::LowerServicePort as _;
use crate::lower::service_test::lower_fixture::{lower_service, single_pack};
use crate::lower::types::{BindingSlice, LowerRequest};
use ryo_operators::{PlanInput, RelationInput};
use ryo_relations::{
    CatalogService, catalog::interface::Catalog as _, catalog::types::TreeReading,
};

#[test]
fn resolve_worker_base_projects_native_tree_and_supplied_aliases() {
    let pack = single_pack("r0", ALPHA_ROOT_QUERY);
    let plan = lower_service().lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &sample_kinds(),
    });
    let log = TestEventLog::default();
    let owner = BaseInputs::new(&CatalogService, &log);
    let point = "ryo_plan::lower::concepts::bases::service::collect_unique_keys";
    assert_eq!(count_enters(&log.events(), point), 0);
    assert_eq!(
        owner.collect_unique_keys(&plan.relations),
        [Some(ryo_table::table::types::NameText::from("id"))]
    );
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    let rel = RelationInput::from(0_u32);
    let WorkerBaseLookup::Catalog { relation, shape } =
        resolve_non_catalog_base(&plan, &worker_rule(0, 0, None, BindingSlice::Ordinary), rel)
    else {
        panic!("expected catalog base lookup");
    };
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
    let info = CatalogBaseInfo {
        slot: CatalogService.number_of(relation),
        reading,
        node_columns,
    };
    let native_owned = catalog_owned_input(rel, relation, &shape, &info);
    assert!(matches!(native_owned, OwnedInput::Tree { .. }));
    assert!(matches!(borrow_input(&native_owned), PlanInput::Tree(_)));

    let WorkerBaseLookup::Resolved(supplied) = resolve_non_catalog_base(
        &plan,
        &worker_rule(0, 0, Some((rel, 7)), BindingSlice::Ordinary),
        rel,
    ) else {
        panic!("expected supplied base");
    };
    assert!(matches!(supplied.owned, OwnedInput::Supplied(_)));
}
