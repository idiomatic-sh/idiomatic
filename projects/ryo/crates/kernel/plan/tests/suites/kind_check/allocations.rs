//! Verify no kind predicates through the selected production graph.
use crate::graph as setup;
use dhat::Profiler;
use instrumentation::Off;
use ryo_plan::kind_check::{interface::KindCheckServicePort as _, types::KindVerdict};
use ryo_relations::description::types::KindVocabularies;
#[test]
fn no_kind_predicates_retains_no_results() {
    if !crate::isolated(concat!(
        module_path!(),
        "::no_kind_predicates_retains_no_results"
    )) {
        return;
    }
    let service =
        ryo_plan::kind_check::factory::new(setup::relations(Off), setup::compare(Off), Off);
    let kinds = KindVocabularies(Vec::new());
    let _prof = Profiler::builder().testing().build();
    let before = crate::blocks();
    let retained = crate::live_bytes();
    for _ in 0..64 {
        assert_eq!(service.check(&[], &[], &kinds), KindVerdict::Known);
    }
    assert_eq!(crate::live_bytes(), retained);
    assert!(crate::blocks() <= before + 64 * 0);
}
