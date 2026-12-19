//! Verify empty load through the selected production graph.
use crate::graph as setup;
use instrumentation::Off;
use ryo_plan::lower::{interface::LowerServicePort as _, types::LowerRequest};
use ryo_relations::description::types::KindVocabularies;
#[test]
fn empty_load() {
    let service = setup::lower_with(
        Off,
        ryo_plan::lower::concepts::canonical::factory::new(Off),
        setup::passes(Off),
        setup::partition(Off),
    );
    let kinds = KindVocabularies(Vec::new());
    let plan = service.lower(LowerRequest {
        packs: &[],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert!(plan.rules.is_empty());
    assert_eq!(plan.relations.len(), 0);
}
