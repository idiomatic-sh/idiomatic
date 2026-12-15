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
