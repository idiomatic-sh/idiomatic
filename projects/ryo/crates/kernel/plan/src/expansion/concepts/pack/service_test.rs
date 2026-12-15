//! Unit tests for two-pass pack expansion and deferred observer lowering.
use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::expansion::concepts::pack::service as pack;
use crate::expansion::concepts::state::types::{RelationLen, RollbackMark, StepLen};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::calls;
use crate::expansion::types::ExpandedFailure;
use crate::lower::types::{PlanLoweringError, RuleEmit};
use crate::lower_fixture;
use instrumentation::Off;
use ryo_operators::{OperatorCatalogService, OperatorItems};
use ryo_relations::CatalogService;

#[test]
fn expand_pack_inner_expands_rule_and_records_emitted_step() {
    let pack = lower_fixture::single_pack("r0", ALPHA_ROOT_QUERY);
    let request = ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    };
    let mut empty = pack::new_expander(&request, None);
    pack::rollback(
        &mut empty,
        &RollbackMark {
            step_count: StepLen(0),
            relation_count: RelationLen(0),
        },
    );
    assert_eq!(calls(&empty.steps), []);

    let ops = OperatorCatalogService::new(OperatorItems::all(), Off);
    let log = TestEventLog::default();
    let owner = lower_fixture::expansion(CatalogService, ops, log.clone());
    let point = "ryo_plan::expansion::concepts::pack::service::finish_written_program";
    assert_eq!(count_enters(&log.events(), point), 0);
    let expanded = owner.expand(request);
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    let RuleEmit::Written(emit) = &expanded.rules[0].emit else {
        panic!("missing written output")
    };
    assert_eq!(u32::from(emit.subject_column), 1);
    assert!(expanded.unplanned.is_empty());
    assert_eq!(expanded.rules.len(), 1);
    assert_ne!(calls(&expanded.steps), []);
}

#[test]
fn finish_written_program_reports_the_unresolved_emit_and_closes_the_measurement() {
    let pack = lower_fixture::single_pack(
        "r0",
        "let n = select id, file, span from \"syntax-tree\";\nemit missing subject file key(span);",
    );
    let log = TestEventLog::default();
    let owner = lower_fixture::expansion(
        CatalogService,
        OperatorCatalogService::new(OperatorItems::all(), Off),
        log.clone(),
    );
    let expanded = owner.expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    assert_eq!(expanded.unplanned.len(), 1);
    assert!(
        matches!(&expanded.unplanned[0].failure,ExpandedFailure::Lowering(PlanLoweringError::UnknownStep(name)) if name.as_ref()=="missing")
    );
    let point = "ryo_plan::expansion::concepts::pack::service::finish_written_program";
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}
