//! Unit tests for fixed-point step locality classification.

use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::calls;
use crate::lower::service_test::lower_fixture::single_pack;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::locality::service::RuleLocality;
use instrumentation::Off;
use ryo_operators::{OperatorCatalogService, RuleOrdinal, StepScope};
use ryo_relations::CatalogService;

#[test]
fn compute_local_steps_marks_file_local_rule_steps_local() {
    let pack = single_pack("r0", ALPHA_ROOT_QUERY);
    let ops = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let expanded = crate::lower::service_test::lower_fixture::expansion(CatalogService, ops, Off)
        .expand(ExpandRequest {
            pack: &pack,
            hosted: &[],
            declared: &[],
            bound_observations: &[],
        });
    let log = TestEventLog::default();
    let owner = RuleLocality::new(log.clone());
    let point = "ryo_plan::partition::concepts::locality::service::classify_scopes";
    assert_eq!(count_enters(&log.events(), point), 0);
    let result = owner.classify_scopes(&expanded.steps, RuleOrdinal::from(0_u32));
    assert_eq!(
        result.scopes,
        vec![StepScope::PerFile; calls(&expanded.steps).len()]
    );
    let local = result.local;
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    assert_eq!(local.len(), calls(&expanded.steps).len());
    assert!(local.iter().all(|&loc| loc == Locality::Local));
}
