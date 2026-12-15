//! Unit tests for fixed-point step locality classification.

use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::calls;
use crate::lower_fixture::single_pack;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::locality::interface::LocalityServicePort;
use instrumentation::Off;
use ryo_operators::{OperatorCatalogService, RuleOrdinal, StepScope};
use ryo_relations::CatalogService;

#[test]
fn compute_local_steps_marks_file_local_rule_steps_local() {
    let log = TestEventLog::default();
    let point = "ryo_plan::partition::concepts::locality::service::classify_scopes";
    assert_eq!(count_enters(&log.events(), point), 0);
    check(&super::factory::new(
        log.clone(),
        crate::partition::concepts::subtree::factory::new(log.clone()),
        crate::partition::concepts::classify::factory::new(log.clone()),
    ));
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

fn check(service: &impl LocalityServicePort) {
    let pack = single_pack("r0", ALPHA_ROOT_QUERY);
    let ops = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let expanded =
        crate::lower_fixture::expansion(CatalogService, ops, Off).expand(ExpandRequest {
            pack: &pack,
            hosted: &[],
            declared: &[],
            bound_observations: &[],
        });
    assert_eq!(
        service
            .classify_scopes(&expanded.steps, RuleOrdinal::from(0_u32))
            .scopes,
        vec![StepScope::PerFile; calls(&expanded.steps).len()]
    );
    assert_eq!(
        service.compute_local_steps(
            &expanded.steps,
            RuleOrdinal::from(0_u32),
            crate::partition::concepts::anchors::types::AnchorMode::Ordinary,
            &[]
        ),
        vec![Locality::Local; calls(&expanded.steps).len()]
    );
}
