//! Unit tests for worker logical graph merging and node deduplication.

use crate::cases::{
    ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves, recording_lower_service,
    sample_kinds, single_pack, worker_rule,
};
use crate::lower::concepts::merge::service::{finish_logical_builder, new_logical_builder};
use crate::lower::interface::Lower as _;
use crate::lower::service::node;
use crate::lower::types::{BindingNumber, BindingSlice, LowerRequest};
use ryo_operators::{OperatorCall, RelationInput, StepNumber, StepScope};
use ryo_table::Count;

#[test]
fn build_logical_plan_merges_equal_steps_across_bindings() {
    use crate::lower::concepts::merge::interface::MergeSessionsServicePort as _;
    let sessions = crate::lower::concepts::merge::service::MergeSessions::new(
        ryo_relations::CatalogService,
        ryo_operators::OperatorCatalogService::new(
            ryo_operators::OperatorItems::all(),
            instrumentation::Off,
        ),
        instrumentation::Off,
    );
    let merge = sessions.session();
    let mut builder = new_logical_builder();
    let base_call = OperatorCall::Base(RelationInput::from(0_u32));
    let first_id =
        merge.intern_merged_node(&mut builder, &base_call, Vec::new(), StepScope::CrossFile);
    let second_id =
        merge.intern_merged_node(&mut builder, &base_call, Vec::new(), StepScope::PerFile);
    assert_eq!(first_id, second_id);
    let prepared = finish_logical_builder(builder);
    assert_eq!(prepared.nodes.len(), 1);
    assert_eq!(prepared.nodes[0].scope, StepScope::PerFile);

    let log = TestEventLog::default();
    let service = recording_lower_service(log.clone());
    let point = "ryo_plan::lower::concepts::merge::service::build_logical_plan";
    let pack = single_pack("r0", ALPHA_ROOT_QUERY);
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &sample_kinds(),
    });
    let rules = [
        worker_rule(0, 0, None, BindingSlice::Ordinary),
        worker_rule(1, 0, None, BindingSlice::Ordinary),
    ];
    let step_count = plan.rules[0].steps.len();
    assert_eq!(count_enters(&log.events(), point), 0);
    service.logical(&plan, &rules, |_program, step_map| {
        for step in 0..step_count {
            assert_eq!(
                node(
                    &step_map,
                    BindingNumber(Count::from(0_usize)),
                    StepNumber::from(step)
                ),
                node(
                    &step_map,
                    BindingNumber(Count::from(1_usize)),
                    StepNumber::from(step)
                ),
                "equal steps across bindings must share one merged logical node"
            );
        }
    });
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}
