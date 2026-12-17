//! Verify unrecorded merge through the selected production graph.
use crate::graph as setup;
use dhat::Profiler;
use instrumentation::Off;
use ryo_plan::lower::interface::LowerServicePort as _;
use ryo_plan::lower::types::{LowerRequest, StepNodes};
use ryo_relations::description::types::KindVocabularies;
#[test]
fn unrecorded_merge_retains_no_results() {
    if !crate::isolated(concat!(
        module_path!(),
        "::unrecorded_merge_retains_no_results"
    )) {
        return;
    }
    let service = setup::lower_with(
        Off,
        ryo_plan::lower::concepts::canonical::factory::new(Off),
        setup::passes(Off),
        setup::partition(Off),
    );
    let plan = service.lower(LowerRequest {
        packs: &[],
        hosted: &[],
        declared: &[],
        kinds: &KindVocabularies(Vec::new()),
    });
    let _prof = Profiler::builder().testing().build();
    let before = crate::blocks();
    let retained = crate::live_bytes();
    for _ in 0_usize..64 {
        let bindings = StepNodes::from(service.logical(&plan, &[]));
        assert!(bindings.as_ref().is_empty());
    }
    assert_eq!(crate::live_bytes(), retained);
    assert!(crate::blocks() <= before + 64 * 2);
}
