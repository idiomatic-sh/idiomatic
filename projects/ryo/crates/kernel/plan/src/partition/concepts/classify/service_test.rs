//! Unit tests for per-operator step locality classification.
use crate::partition::types::BaseUse;
use ryo_relations::catalog::types::RowScope;

use crate::cases::ALPHA_ROOT_QUERY;
use crate::cases::TestEventLog;
use crate::cases::count_enters;
use crate::cases::count_leaves;
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::expansion::interface::ExpandRequest;
use crate::expansion::interface::ExpansionServicePort as _;
use crate::partition::concepts::anchors::types::AnchorMode;
use crate::partition::concepts::classify::interface::ClassifyServicePort;
use crate::partition::concepts::classify::types::LocalClassCandidate;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::columns::types::StepSet;
use instrumentation::Off;
use ryo_operators::steps::types::StepNumber;
use std::collections::BTreeSet;

#[test]
fn classify_step_marks_file_scoped_base_as_local() {
    let log = TestEventLog::default();
    let point = "ryo_plan::partition::concepts::classify::service::classify";
    assert_eq!(count_enters(&log.events(), point), 0);
    check(&super::factory::new(
        setup::anchors(log.clone()),
        setup::columns(log.clone()),
        setup::subtree(log.clone()),
        log.clone(),
    ));
    assert_eq!(count_enters(&log.events(), point), 2);
    assert_eq!(count_leaves(&log.events(), point), 2);
}

fn check(service: &impl ClassifyServicePort) {
    let pack = lower_fixture::single_pack("r0", ALPHA_ROOT_QUERY);
    let ops = setup::operators(Off);
    let mut expanded = setup::expansion(setup::relations(Off), ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let excluded = StepSet::default();
    assert_eq!(
        service
            .classify(
                &expanded.steps,
                AnchorMode::Ordinary,
                &[],
                &excluded,
                LocalClassCandidate::Absent,
            )
            .0,
        [Locality::Local; 2]
    );
    let BaseUse::Catalog { scope, .. } = &mut expanded.steps.0.bases[0][0] else {
        panic!("expected native base")
    };
    *scope = RowScope::Project;
    assert_eq!(
        service
            .classify(
                &expanded.steps,
                AnchorMode::Ordinary,
                &[],
                &StepSet(BTreeSet::from([StepNumber::from(0_usize),])),
                LocalClassCandidate::Absent
            )
            .0[0],
        Locality::Wide
    );
}
