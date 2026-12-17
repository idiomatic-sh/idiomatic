//! Verify no kind predicates through the selected production graph.
use crate::graph as setup;
use instrumentation::Off;
use ryo_plan::kind_check::{interface::KindCheckServicePort as _, types::KindVerdict};
use ryo_relations::description::types::KindVocabularies;
#[test]
fn no_kind_predicates() {
    let service =
        ryo_plan::kind_check::factory::new(setup::relations(Off), setup::compare(Off), Off);
    let kinds = KindVocabularies(Vec::new());
    assert_eq!(service.check(&[], &[], &kinds), KindVerdict::Known);
}
