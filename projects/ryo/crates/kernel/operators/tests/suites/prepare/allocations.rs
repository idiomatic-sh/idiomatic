//! Reject malformed graph references before allocating any binding state.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_operators as ops;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::{
    operator_catalog::types::OperatorCall, prepare::interface::PrepareServicePort as _,
    prepare::types::LogicalNode, prepare::types::PlanInput, prepare::types::PlanInputList,
    prepare::types::StepScope,
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;

#[test]
fn forward_reference_fails_before_graph_allocation() {
    if !crate::isolated(concat!(
        module_path!(),
        "::forward_reference_fails_before_graph_allocation"
    )) {
        return;
    }
    let words = crate::kernel_fixture::symbols(Off);
    let mut dictionary = words.layer(&FrozenDictionary::default());
    let prepare = crate::run_factory::planner(
        crate::run_factory::kernels(words.clone(), Off),
        words.clone(),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(words, Off),
        Off,
    );
    let builder = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let call = OperatorCall::Base(0.into());
    let forward = [PlanInput::Node(1.into())];
    let first = builder.node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&forward),
            scope: StepScope::PerFile,
        },
    );
    builder.emit(&mut logical, 0.into(), first, 0.into());
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    let result = std::hint::black_box(prepare.prepare(&logical, &[], &mut dictionary));
    let after = HeapStats::get();
    assert!(matches!(
        result,
        Err(ops::operator_catalog::errors::OperatorFault::WrongOperation)
    ));
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}
