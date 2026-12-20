//! Unit tests for fixed-point step locality classification.

use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::locality::interface::LocalityServicePort;
use instrumentation::Off;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;

#[test]
fn compute_local_steps_marks_file_local_rule_steps_local() {
    let log = TestEventLog::default();
    let point = "ryo_plan::partition::concepts::locality::service::classify_scopes";
    assert_eq!(count_enters(&log.events(), point), 0);
    check(&super::factory::new(
        setup::anchors(log.clone()),
        setup::columns(log.clone()),
        log.clone(),
        setup::subtree(log.clone()),
        setup::classify(log.clone()),
    ));
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

fn check(service: &impl LocalityServicePort) {
    let pack = lower_fixture::single_pack("r0", ALPHA_ROOT_QUERY);
    let ops = setup::operators(Off);
    let expanded = setup::expansion(setup::relations(Off), ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    assert_eq!(
        service
            .classify_scopes(&expanded.steps, RuleOrdinal::from(0_u32))
            .scopes,
        vec![StepScope::PerFile; expanded.steps[..].len()]
    );
    assert_eq!(
        service
            .compute_local_steps(
                &expanded.steps,
                RuleOrdinal::from(0_u32),
                crate::partition::concepts::anchors::types::AnchorMode::Ordinary,
                &[]
            )
            .0,
        vec![Locality::Local; expanded.steps[..].len()]
    );
}
