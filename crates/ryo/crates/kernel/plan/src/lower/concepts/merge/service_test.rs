//! Unit tests for worker logical graph merging and node deduplication.

use crate::cases::{ALPHA_ROOT_QUERY, lower_service, sample_kinds, single_pack, worker_rule};
use crate::lower::concepts::merge::service::{
    finish_logical_builder, intern_merged_node, new_logical_builder,
};
use crate::lower::interface::Lower as _;
use crate::lower::service::node;
use crate::lower::types::{BindingNumber, BindingSlice, LowerRequest};
use ryo_operators::{OperatorCall, RelationInput, StepNumber, StepScope};
use ryo_table::Count;

#[test]
fn build_logical_plan_merges_equal_steps_across_bindings() {
    let mut builder = new_logical_builder();
    let base_call = OperatorCall::Base(RelationInput::from(0_u32));
    let first_id = intern_merged_node(&mut builder, &base_call, Vec::new(), StepScope::CrossFile);
    let second_id = intern_merged_node(&mut builder, &base_call, Vec::new(), StepScope::PerFile);
    assert_eq!(first_id, second_id);
    let prepared = finish_logical_builder(builder);
    assert_eq!(prepared.nodes.len(), 1);
    assert_eq!(prepared.nodes[0].scope, StepScope::PerFile);

    let service = lower_service();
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
}
