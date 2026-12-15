//! Unit tests for rule cut construction and file-subject scope propagation.

use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::lower_fixture::single_pack;
use crate::partition::concepts::anchors::types::AnchorMode;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::crossings::interface::CrossingsServicePort;
use crate::partition::concepts::locality::interface::LocalityServicePort as _;
use crate::partition::types::RuleCut;
use instrumentation::Off;
use ryo_operators::{OperatorCatalogService, RuleOrdinal, StepScope};
use ryo_relations::CatalogService;

#[test]
fn compute_rule_cut_handles_file_local_rule() {
    let log = TestEventLog::default();
    let point = "ryo_plan::partition::concepts::crossings::service::compute_rule_cut";
    assert_eq!(count_enters(&log.events(), point), 0);
    check(&super::factory::new(
        log.clone(),
        crate::factory::demand(log.clone()),
        crate::partition::concepts::columns::factory::new(log.clone()),
        crate::partition::concepts::filters::factory::new(log.clone()),
    ));
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

fn check(service: &impl CrossingsServicePort) {
    let pack = single_pack("r0", ALPHA_ROOT_QUERY);
    let ops = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let expanded =
        crate::lower_fixture::expansion(CatalogService, ops, Off).expand(ExpandRequest {
            pack: &pack,
            hosted: &[],
            declared: &[],
            bound_observations: &[],
        });
    let rule = RuleOrdinal::from(0_u32);
    let local = crate::factory::locality(Off).compute_local_steps(
        &expanded.steps,
        rule,
        AnchorMode::Ordinary,
        &[],
    );
    let scopes: Vec<StepScope> = local
        .iter()
        .map(|&loc| match loc {
            Locality::Local => StepScope::PerFile,
            Locality::Wide => StepScope::CrossFile,
        })
        .collect();
    assert_eq!(
        service.compute_rule_cut(&expanded.steps, rule, &local, &scopes),
        RuleCut::FileLocal
    );
}
