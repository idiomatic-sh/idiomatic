//! Sequential ordinals include deferred token children.
use crate::tree_write::service_test::small;
#[test]
fn ordinals_include_deferred_tokens() {
    let mut tree = crate::tree_write::service_test::trees(instrumentation::Off).empty();
    let writer_state = small(&mut tree);
    let read = writer_state.finished();
    assert_eq!(
        [2, 1, 4].map(|i| u32::from(read.ordinal_of(i.into()))),
        [0, 1, 2]
    );
}

#[test]
fn a_new_grammar_bucket_keeps_writes_in_encounter_order() {
    let mut tree = crate::tree_write::service_test::trees(instrumentation::Off).empty();
    let sink = tree.writer(4.into());
    sink.enter_node(1.into(), 3.into(), 0.into());
    sink.token(2.into(), 3.into(), 0.into(), 1.into());
    let read = sink.finished();
    assert_eq!(read.as_ref().topology.by_field.len(), 4);
    assert_eq!(read.ids_of_field(2.into()), []);
    assert_eq!(read.ids_of_field(3.into()), [0.into(), 1.into()]);
}

use crate::{
    tree_events::interface::TreeEventsServicePort as _,
    tree_read::interface::TreeReadServicePort as _, trees::interface::TreesServicePort as _,
};

fn check(service: &impl super::interface::NumberingServicePort) {
    use super::types::StagedToken;
    use crate::tree_read::types::*;
    let mut columns = FileColumns::default();
    let mut staging = Staging {
        kinds: 8.into(),
        open: Vec::new(),
        written: Vec::new(),
        pending: Vec::new(),
        segment: Segment::File,
        segment_start: 0.into(),
        cursor: 0.into(),
        state: Completion::Open,
        logical: String::new(),
        mode: Structure::Plain,
    };
    let node = vec![KindBits::from(1)];
    assert_ne!(columns.kind, node);
    service.attach(&mut staging, &mut columns, 1.into(), 2.into(), 0.into());
    assert_eq!(columns.kind, node);
    assert_eq!(
        service.stage(
            &mut staging,
            &mut columns,
            3.into(),
            4.into(),
            0.into(),
            1.into()
        ),
        StagedToken::Pending(0.into())
    );
    assert_eq!(staging.open.len(), 1);
    let closed = vec![KindBits::from(1), KindBits::from(3)];
    assert_ne!(columns.kind, closed);
    service.close(&mut staging, &mut columns, 1.into());
    assert_eq!(columns.kind, closed);
    assert!(staging.open.is_empty());
    assert_eq!(service.publish(&mut staging, &mut columns), 2.into());
    let seen: KindsPresent = [1, 3].map(KindBits::from).into_iter().collect();
    let missing: KindsPresent = [2, 4].map(KindBits::from).into_iter().collect();
    assert_eq!(
        service.kinds(&seen).collect::<Vec<_>>(),
        [1, 3].map(KindBits::from)
    );
    assert_eq!(service.presence_of(&seen, 3.into()), Presence::Present);
    assert_eq!(service.intersects(&seen, &missing), Presence::Absent);
    assert_eq!(columns.kind.len(), 2);
    let empty = Vec::<KindBits>::new();
    assert_ne!(columns.kind, empty);
    service.reset(&mut columns);
    assert_eq!(columns.kind, empty);
    staging.logical.push_str("old");
    let cleared = String::new();
    assert_ne!(staging.logical, cleared);
    service.trim(&mut staging, &mut columns);
    assert_eq!(staging.logical, cleared);
}
#[test]
fn pending_positions_and_distinct_kinds_are_retained_until_reset() {
    check(&super::factory::new(instrumentation::Off));
}
