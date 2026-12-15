//! Unit tests for per-operator step locality classification.

use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::calls;
use crate::lower::service_test::lower_fixture::single_pack;
use crate::partition::concepts::anchors::types::AnchorMode;
use crate::partition::concepts::classify::service::{StepClassifier, classify_step};
use crate::partition::concepts::classify::types::{
    ClassifyContext, LiteralMix, LocalClassCandidate,
};
use crate::partition::concepts::columns::types::Locality;
use instrumentation::Off;
use ryo_operators::{OperatorCatalogService, StepNumber};
use ryo_relations::CatalogService;
use std::collections::BTreeSet;

#[test]
fn classify_step_marks_file_scoped_base_as_local() {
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
    let owner = StepClassifier::new(log.clone());
    let point = "ryo_plan::partition::concepts::classify::service::classify";
    assert_eq!(count_enters(&log.events(), point), 0);
    let excluded = BTreeSet::new();
    let scopes = owner.classify(
        &expanded.steps,
        AnchorMode::Ordinary,
        &[],
        &excluded,
        LocalClassCandidate::Absent,
    );
    assert_eq!(scopes, vec![Locality::Local; calls(&expanded.steps).len()]);
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    let local = Vec::new();
    let ctx = ClassifyContext {
        steps: &expanded.steps,
        mode: AnchorMode::Ordinary,
        sliced_held: &[],
        excluded: &excluded,
        local_class: LocalClassCandidate::Absent,
        local: &local,
    };
    let first = &calls(&expanded.steps)[0];
    assert_eq!(
        classify_step(&ctx, StepNumber::from(0_usize), first, LiteralMix::Other),
        Locality::Local
    );
}
