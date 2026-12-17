//! Isolated allocation cost of load.
use crate::fixtures;
use dhat::HeapStats;
use dhat::Profiler;
use instrumentation::Off;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::{PreparedNode, PreparedOverview};
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::lower::errors::PlanError;
use ryo_programs::load::errors::RuleRefusal;
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::load::types::ProgramPlanView;

#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let service = fixtures::loader(Off);
    let blocks = measure_load(&service);
    assert!(
        (1..=102).contains(&blocks),
        "unexpected allocation count {blocks}"
    );
}

/// Count every request allocation and the complete load, releasing the result inside the window.
fn measure_load(service: &impl LoadServicePort) -> u64 {
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let output = std::hint::black_box(fixtures::load(service));
        assert_eq!(output.refused.len(), 1);
        assert_eq!(output.refused[0].rule, 1_u32.into());
        assert!(matches!(
            output.refused[0].refusal,
            RuleRefusal::Plan(PlanError::MissingEmit)
        ));
        let plan = ProgramPlanView::from((&output.programs, 0_u32.into()))
            .0
            .expect("recorded program metadata");
        assert_eq!(usize::from(PreparedOverview::from(plan).node_count), 1);
        assert!(matches!(
            PreparedNode::from((plan, PlanNodeId::from(0_u32))).call,
            OperatorCall::Rows(_)
        ));
    }
    let after = HeapStats::get();
    let blocks = after.total_blocks - before.total_blocks;
    assert!(after.curr_bytes <= before.curr_bytes);
    blocks
}
