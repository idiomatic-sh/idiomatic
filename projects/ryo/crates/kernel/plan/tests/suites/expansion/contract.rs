//! Preserve both accepted and refused rule identities on the public graph.
use crate::fixtures;
use crate::recorder::EventLog;
use ryo_plan::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use ryo_plan::expansion::types::ExpandedFailure;
use ryo_plan::lower::types::PlanLoweringError;

#[test]
fn failure_in_one_root_does_not_contaminate_the_next_pack() {
    let query = r#"let nodes = select id, file, span from "syntax-tree"; emit nodes subject file key(span);"#;
    let pack = fixtures::mixed_pack(query, "let broken = ;");
    let service = fixtures::pack_expander(EventLog::default());
    for _ in 0_usize..2 {
        let expanded = service.expand(ExpandRequest {
            pack: &pack,
            hosted: &[],
            declared: &[],
            bound_observations: &[],
        });
        let [accepted] = expanded.rules.as_slice() else {
            panic!("one readable root")
        };
        let [refused] = expanded.unplanned.as_slice() else {
            panic!("one refused root")
        };
        assert_eq!(u32::from(accepted.ordinal), 0);
        assert_eq!(u32::from(refused.ordinal), 1);
        assert!(matches!(
            refused.failure,
            ExpandedFailure::Lowering(PlanLoweringError::Unread(_))
        ));
    }
}
