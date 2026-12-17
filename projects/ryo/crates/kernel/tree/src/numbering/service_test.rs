//! Sequential ordinals include deferred token children.
use super::interface::NumberingServicePort;
use super::types::{ActiveNode, StagedToken};
use crate::tree_events::interface::TreeEventsServicePort as _;
use crate::tree_read::interface::TreeReadServicePort as _;
use crate::tree_read::types::*;
use crate::tree_write::service_test;
use crate::trees::interface::TreesServicePort as _;
use instrumentation::Off;
#[test]
fn ordinals_include_deferred_tokens() {
    let mut tree = service_test::trees(Off).empty();
    let writer_state = service_test::small(&mut tree);
    let read = writer_state.finished();
    assert_eq!(
        [2, 1, 4].map(|i| u32::from(read.ordinal_of(i.into()))),
        [0, 1, 2]
    );
}

#[test]
fn a_new_grammar_bucket_keeps_writes_in_encounter_order() {
    let mut tree = service_test::trees(Off).empty();
    let sink = tree.writer(4.into());
    sink.enter_node(1.into(), 3.into(), 0.into());
    sink.token(2.into(), 3.into(), 0.into(), 1.into());
    let read = sink.finished();
    assert_eq!(read.as_ref().topology.by_field.len(), 4);
    assert_eq!(read.ids_of_field(2.into()), []);
    assert_eq!(read.ids_of_field(3.into()), [0.into(), 1.into()]);
}

fn check(service: &mut impl NumberingServicePort) {
    let mut columns = FileColumns::default();
    let node = vec![KindBits::from(1)];
    assert_ne!(columns.kind, node);
    service.enable_structure();
    service.attach(&mut columns, 1.into(), 2.into(), 0.into());
    assert_eq!(columns.kind, node);
    assert_eq!(columns.sets.len(), 1);
    assert_eq!(service.open_node(), ActiveNode::Open(0.into()));
    assert_eq!(service.cursor(), 0.into());
    assert_eq!(service.embedded(), Presence::Absent);
    assert_eq!(
        service.stage(&mut columns, 3.into(), 4.into(), 0.into(), 1.into()),
        StagedToken::Pending(0.into())
    );
    assert_eq!(service.cursor(), 1.into());
    let closed = vec![KindBits::from(1), KindBits::from(3)];
    assert_ne!(columns.kind, closed);
    service.close(&mut columns, 1.into());
    assert_eq!(columns.kind, closed);
    assert_eq!(service.open_node(), ActiveNode::Closed);
    service.begin_embedded(0.into(), EmbeddedMapping::WholeHost, 2.into());
    assert_eq!(service.embedded(), Presence::Present);
    service.attach(&mut columns, 5.into(), 0.into(), 0.into());
    service.close(&mut columns, 1.into());
    assert_eq!(service.embedded(), Presence::Absent);
    assert_eq!(service.publish(&mut columns), 3.into());
    let seen: KindsPresent = [1, 3, 5].map(KindBits::from).into_iter().collect();
    let missing: KindsPresent = [2, 4].map(KindBits::from).into_iter().collect();
    assert_eq!(
        service.kinds(&seen).collect::<Vec<_>>(),
        [1, 3, 5].map(KindBits::from)
    );
    assert_eq!(service.presence_of(&seen, 3.into()), Presence::Present);
    assert_eq!(service.intersects(&seen, &missing), Presence::Absent);
    assert_eq!(columns.kind.len(), 3);
    let empty = Vec::<KindBits>::new();
    assert_ne!(columns.kind, empty);
    service.reset(&mut columns);
    assert_eq!(columns.kind, empty);
    assert_eq!(service.cursor(), 0.into());
    service.attach(&mut columns, 1.into(), 0.into(), 5.into());
    assert_ne!(service.open_node(), ActiveNode::Closed);
    service.trim(&mut columns);
    assert_eq!(service.open_node(), ActiveNode::Closed);
    assert_eq!(service.cursor(), 0.into());
}
#[test]
fn pending_positions_and_distinct_kinds_are_retained_until_reset() {
    check(&mut super::factory::new(Off));
}
