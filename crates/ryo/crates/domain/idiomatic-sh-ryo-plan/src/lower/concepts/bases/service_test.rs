//! Unit tests for worker base resolution and logical program assembly.

use crate::cases::{ALPHA_ROOT_QUERY, lower_service, sample_kinds, single_pack, worker_rule};
use crate::lower::concepts::bases::service::{borrow_input, resolve_worker_base};
use crate::lower::concepts::bases::types::OwnedInput;
use crate::lower::interface::Lower as _;
use crate::lower::types::{BindingSlice, LowerRequest};
use ryo_operators::{PlanInput, RelationInput};
use ryo_relations::CatalogService;

#[test]
fn resolve_worker_base_projects_native_tree_and_supplied_aliases() {
    let pack = single_pack("r0", ALPHA_ROOT_QUERY);
    let plan = lower_service().lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &sample_kinds(),
    });
    let rel = RelationInput::from(0_u32);
    let native_base = resolve_worker_base(
        &CatalogService,
        &plan,
        &worker_rule(0, 0, None, BindingSlice::Ordinary),
        rel,
    );
    assert!(matches!(native_base.owned, OwnedInput::Tree { .. }));
    assert!(matches!(
        borrow_input(&native_base.owned),
        PlanInput::Tree(_)
    ));

    let supplied = resolve_worker_base(
        &CatalogService,
        &plan,
        &worker_rule(0, 0, Some((rel, 7)), BindingSlice::Ordinary),
        rel,
    );
    assert!(matches!(supplied.owned, OwnedInput::Supplied(_)));
}
