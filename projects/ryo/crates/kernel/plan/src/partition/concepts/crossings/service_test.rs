//! Unit tests for rule cut construction and file-subject scope propagation.
use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::partition::concepts::anchors::types::AnchorMode;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::crossings::interface::CrossingsServicePort;
use crate::partition::concepts::locality::interface::LocalityServicePort as _;
use crate::partition::types::RuleCut;
use instrumentation::Off;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;

#[test]
fn compute_rule_cut_handles_file_local_rule() {
    let log = TestEventLog::default();
    let point = "ryo_plan::partition::concepts::crossings::service::compute_rule_cut";
    assert_eq!(count_enters(&log.events(), point), 0);
    check(&super::factory::new(
        setup::anchors(log.clone()),
        log.clone(),
        setup::partition_demand(log.clone()),
        setup::columns(log.clone()),
        setup::filters(log.clone()),
    ));
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

fn check(service: &impl CrossingsServicePort) {
    let pack = lower_fixture::single_pack("r0", ALPHA_ROOT_QUERY);
    let ops = setup::operators(Off);
    let expanded = setup::expansion(setup::relations(Off), ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let rule = RuleOrdinal::from(0_u32);
    let local =
        setup::locality(Off).compute_local_steps(&expanded.steps, rule, AnchorMode::Ordinary, &[]);
    let scopes: Vec<StepScope> = local
        .0
        .iter()
        .map(|&loc| match loc {
            Locality::Local => StepScope::PerFile,
            Locality::Wide => StepScope::CrossFile,
        })
        .collect();
    assert_eq!(
        service.compute_rule_cut(&expanded.steps, rule, &local.0, &scopes),
        RuleCut::FileLocal
    );
}
