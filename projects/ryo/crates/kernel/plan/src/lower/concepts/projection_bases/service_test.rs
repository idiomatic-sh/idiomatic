//! Unit tests for worker base resolution and logical program assembly.
use super::interface::ProjectionBasesServicePort;

use crate::cases::ALPHA_ROOT_QUERY;
use crate::cases::TestEventLog;
use crate::cases::count_enters;
use crate::cases::count_leaves;
use crate::cases_test::graph as setup;
use instrumentation::Off;

use crate::cases;
use crate::cases_test::lower_fixture;
use crate::lower::concepts::projection_bases::types::OwnedInput;
use crate::lower::interface::LowerServicePort as _;
use crate::lower::types::BindingSlice;
use crate::lower::types::LowerRequest;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::steps::types::RelationInput;

#[test]
fn resolve_worker_base_projects_native_tree_and_supplied_aliases() {
    let log = TestEventLog::default();
    check(
        &super::factory::new(setup::relations(Off), log.clone()),
        &log,
    );
}
fn check(owner: &impl ProjectionBasesServicePort, log: &TestEventLog) {
    let pack = lower_fixture::single_pack("r0", ALPHA_ROOT_QUERY);
    let plan = lower_fixture::lower_service().lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });

    let point = "ryo_plan::lower::concepts::projection_bases::service::collect_unique_keys";
    assert_eq!(count_enters(&log.events(), point), 0);
    assert_eq!(
        owner.collect_unique_keys(&plan.relations).0,
        [Some(ryo_table::table::types::NameText::from("id"))]
    );
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    let rel = RelationInput::from(0_u32);
    let native = owner.resolve_worker_base(
        &plan,
        &cases::worker_rule(0, 0, None, BindingSlice::Ordinary),
        rel,
    );
    assert!(matches!(native.owned, OwnedInput::Tree { .. }));
    assert!(matches!(PlanInput::from(&native.owned), PlanInput::Tree(_)));
    let supplied = owner.resolve_worker_base(
        &plan,
        &cases::worker_rule(0, 0, Some((rel, 7)), BindingSlice::Ordinary),
        rel,
    );
    assert!(matches!(supplied.owned, OwnedInput::Supplied(_)));
}
