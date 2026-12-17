//! Preserve both accepted and refused rule identities on the public graph.
use crate::fixtures;
use crate::recorder::{Event, EventLog};
use ryo_plan::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use ryo_plan::expansion::types::ExpandedFailure;
use ryo_plan::lower::errors::PlanLoweringError;

#[test]
fn failure_in_one_root_does_not_contaminate_the_next_pack() {
    let query = r#"let nodes = select id, file, span from "syntax-tree"; emit nodes subject file key(span);"#;
    let other = r#"let recovered = select file, span from "syntax-tree"; emit recovered subject file key(span);"#;
    let first = fixtures::mixed_pack(query, "let broken = ;");
    let second = fixtures::mixed_pack("let broken = ;", other);
    let log = EventLog::default();
    let service = fixtures::pack_expander(log.clone());
    for (pack, planned, failed) in [(&first, 0_u32, 1_u32), (&second, 1, 0)] {
        let before = log.events().len();
        let expanded = service.expand(ExpandRequest {
            pack,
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
        assert_eq!(u32::from(accepted.ordinal), planned);
        assert_eq!(u32::from(refused.ordinal), failed);
        assert!(matches!(
            refused.failure,
            ExpandedFailure::Lowering(PlanLoweringError::Unread(_))
        ));
        let events = log.events();
        assert_eq!(
            events.get(before),
            Some(&Event::Enter(String::from("plan.expansion")))
        );
        assert_eq!(
            events.last(),
            Some(&Event::Leave {
                point: String::from("plan.expansion"),
                counts: vec![(String::from("rows_in"), 2), (String::from("rows_out"), 2)]
            })
        );
    }
}
