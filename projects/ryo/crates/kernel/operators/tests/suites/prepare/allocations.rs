//! Reject malformed graph references before allocating any binding state.
use instrumentation::Off;
use ryo_operators::{self as ops, Prepare as _, prepare::service as plan};
use ryo_symbols::{intern::interface::InternServicePort as _, lookup::types::FrozenDictionary};

#[test]
fn forward_reference_fails_before_graph_allocation() {
    if !crate::isolated(concat!(
        module_path!(),
        "::forward_reference_fails_before_graph_allocation"
    )) {
        return;
    }
    let words = ryo_symbols::factory::new(Off);
    let mut dictionary = words.layer(&FrozenDictionary::default());
    let prepare = ops::PrepareService::new(crate::builder::kernels(words.clone(), Off), words, Off);
    let mut logical = plan::logical_program();
    let call = ops::OperatorCall::Base(0.into());
    let forward = [ops::PlanInput::Node(1.into())];
    let first = plan::node(
        &mut logical,
        ops::LogicalNode {
            call: &call,
            inputs: ops::PlanInputList(&forward),
            scope: ops::StepScope::PerFile,
        },
    );
    plan::emit(&mut logical, 0.into(), first, 0.into());
    let _profiler = dhat::Profiler::builder().testing().build();
    let before = dhat::HeapStats::get();
    let result = std::hint::black_box(prepare.prepare(&logical, &[], &mut dictionary));
    let after = dhat::HeapStats::get();
    assert!(matches!(result, Err(ops::OperatorFault::WrongOperation)));
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}
