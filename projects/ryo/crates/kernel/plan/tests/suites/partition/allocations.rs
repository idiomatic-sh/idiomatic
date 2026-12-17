//! Verify empty steps through the selected production graph.
use crate::graph as setup;
use dhat::Profiler;
use instrumentation::Off;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_plan::lower::types::PackPrograms;
use ryo_plan::{
    expansion::interface::{ExpandRequest, ExpansionServicePort as _},
    partition::interface::PartitionServicePort as _,
};
use ryo_ryoql::parse::types::ParsedModules;
#[test]
fn empty_steps_retains_no_results() {
    if !crate::isolated(concat!(module_path!(), "::empty_steps_retains_no_results")) {
        return;
    }
    let service = setup::partition(Off);
    let pack = PackPrograms {
        rules: Vec::new(),
        fragments: ParsedModules::default(),
    };
    let steps = setup::expansion(setup::relations(Off), setup::operators(Off), Off)
        .expand(ExpandRequest {
            pack: &pack,
            hosted: &[],
            declared: &[],
            bound_observations: &[],
        })
        .steps;
    let _prof = Profiler::builder().testing().build();
    let before = crate::blocks();
    let retained = crate::live_bytes();
    for _ in 0_usize..64 {
        let partition = service.cut(&steps, RuleOrdinal::from(0_u32));
        assert_eq!(<&[StepScope]>::from(&partition).len(), 0);
    }
    assert_eq!(crate::live_bytes(), retained);
    assert!(crate::blocks() <= before + 64 * 4);
}
