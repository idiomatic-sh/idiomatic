//! Only the active owner can evict a slot, and only owned tables are recycled.
use super::interface::FrameStorageServicePort as _;
use crate::frame_owner::interface::FrameOwnerServicePort as _;
use crate::run::schema::SlotReplacement;
use crate::run::types::{
    FrameColoring, FrameSlot, NodeTable, SlotColoring, SlotDirty, TableHandle,
};
use crate::test_dispatch;
use crate::test_tables::{PORTS, PortCall, Store, TestTable};
use instrumentation::Off;
use std::sync::Arc;

#[test]
fn slot_reuse_rejects_stale_eviction_and_releases_only_owned_results() {
    let mut frame = crate::frame_owner::factory::new(
        Store::<true>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    let shape = test_dispatch::numeric_shape(1);
    let owned = TestTable::from_rows(&shape, &[&[7]]);
    let released = PortCall::Release(Arc::as_ptr(owned.as_ref()).addr());
    let lent = TestTable::from_rows(&shape, &[&[9]]);
    let slot = FrameSlot(0);
    frame.lend().0.scratch.coloring = FrameColoring::Colored(Arc::new(SlotColoring {
        node_to_slot: Box::new([slot, slot]),
        slot_count: 1_usize.into(),
        ..SlotColoring::default()
    }));
    let first = 0.into();
    let second = 1.into();
    let _previous = PORTS.replace(Some(Vec::new()));
    assert!(matches!(
        frame.replace_frame(
            slot,
            first,
            NodeTable::Materialized(TableHandle::Owned(owned))
        ),
        SlotReplacement::FirstWrite
    ));
    assert!(matches!(
        frame.replace_frame(
            slot,
            second,
            NodeTable::Materialized(TableHandle::Lent(lent))
        ),
        SlotReplacement::FirstWrite
    ));
    frame.release_frame_slot(first);
    assert_eq!(frame.view().0.scratch.frame_dirty, [slot]);
    assert_eq!(frame.view().0.scratch.frame[0].owner, second);
    let NodeTable::Materialized(TableHandle::Lent(table)) = &frame.view().0.scratch.frame[0].value
    else {
        panic!("stale owner evicted a replacement")
    };
    assert_eq!(table.rows_as_words(), [[9]]);
    frame.clear_dirty();
    assert_eq!(frame.view().0.scratch.frame_dirty, Vec::<FrameSlot>::new());
    assert!(matches!(
        frame.view().0.scratch.frame[0].value,
        NodeTable::Absent
    ));
    assert!(matches!(
        frame.view().0.scratch.frame[0].dirty,
        SlotDirty::Clean
    ));
    assert_eq!(PORTS.take().unwrap(), [released]);
}

#[test]
fn constant_replacement_and_request_end_each_release_their_own_table() {
    let mut frame = crate::frame_owner::factory::new(
        Store::<true>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    let shape = test_dispatch::numeric_shape(1);
    let first = TestTable::from_rows(&shape, &[&[7]]);
    let next = TestTable::from_rows(&shape, &[&[9]]);
    let expected =
        [&first, &next].map(|table| PortCall::Release(Arc::as_ptr(table.as_ref()).addr()));
    let node = 3.into();
    let _previous = PORTS.replace(Some(Vec::new()));
    assert!(matches!(
        frame.replace_constant(node, NodeTable::Materialized(TableHandle::Owned(first))),
        SlotReplacement::FirstWrite
    ));
    assert!(matches!(
        frame.replace_constant(node, NodeTable::Materialized(TableHandle::Owned(next))),
        SlotReplacement::Overwritten
    ));
    frame.clear_constants();
    assert!(frame.view().0.scratch.constants.is_empty());
    assert_eq!(PORTS.take().unwrap(), expected);
}
