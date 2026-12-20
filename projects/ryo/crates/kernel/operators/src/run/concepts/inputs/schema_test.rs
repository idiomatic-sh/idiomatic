//! Proof of the sub-concept's schema role.
use super::schema::InputCount;
use crate::run::concepts::inputs::schema::StorageTable;
use crate::run::types::{
    FileBuffers, FrameColoring, FrameSlot, FrameSlotEntry, NodeTable, SlotColoring, SlotDirty,
    TableHandle,
};
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use std::sync::Arc;

#[test]
fn live_owner_shadows_memo_until_the_slot_is_reused_or_protected() {
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let state = &mut buffers.scratch;
    let first = 0.into();
    let second = 1.into();
    let constant = TestTable::from_rows(&test_dispatch::numeric_shape(1), &[&[37]]);
    let _old = state
        .constants
        .insert(first, NodeTable::Materialized(TableHandle::Lent(constant)));
    state.coloring = FrameColoring::Colored(Arc::new(SlotColoring {
        node_to_slot: Box::new([FrameSlot(0), FrameSlot(0), FrameSlot(u32::MAX)]),
        slot_count: 1_usize.into(),
        ..SlotColoring::default()
    }));
    state.frame.push(FrameSlotEntry {
        owner: first,
        value: NodeTable::Empty,
        dirty: SlotDirty::Queued,
    });
    assert!(matches!(
        StorageTable::from((&*state, first)).0,
        NodeTable::Empty
    ));
    state.frame[0].owner = second;
    let NodeTable::Materialized(table) = StorageTable::from((&*state, first)).0 else {
        panic!("another slot owner hid the constant")
    };
    assert_eq!(table.as_ref().rows_as_words(), [[37]]);
    assert_eq!(
        FrameSlot::from((&state.coloring, &state.protected, second)),
        FrameSlot(0)
    );
    assert!(state.protected.insert(second));
    assert_eq!(
        FrameSlot::from((&state.coloring, &state.protected, second)),
        FrameSlot(2)
    );
    assert_eq!(
        FrameSlot::from((&state.coloring, &state.protected, 2.into())),
        FrameSlot(3)
    );
    assert_eq!(
        FrameSlot::from((&state.coloring, &state.protected, 4.into())),
        FrameSlot(5)
    );
    assert!(matches!(
        StorageTable::from((&*state, second)).0,
        NodeTable::Absent
    ));
}

#[test]
fn row_accounting_saturates_instead_of_wrapping() {
    assert_eq!(
        u64::from(InputCount::from((7_u64.into(), 4_usize.into())).0),
        11
    );
    assert_eq!(
        u64::from(InputCount::from(((u64::MAX - 1).into(), 2_usize.into())).0),
        u64::MAX
    );
}

#[test]
fn oversized_coloring_does_not_wrap_a_protected_slot() {
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let state = &mut buffers.scratch;
    let node = 2.into();
    assert!(state.protected.insert(node));
    for count in [usize::try_from(u32::MAX).unwrap(), usize::MAX] {
        let coloring = FrameColoring::Colored(Arc::new(SlotColoring {
            node_to_slot: Box::new([FrameSlot(0); 3]),
            slot_count: count.into(),
            ..SlotColoring::default()
        }));
        assert_eq!(
            FrameSlot::from((&coloring, &state.protected, node)),
            FrameSlot(2)
        );
    }
}
