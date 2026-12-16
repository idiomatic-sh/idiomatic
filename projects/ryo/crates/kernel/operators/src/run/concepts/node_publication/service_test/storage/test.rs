//! Exercise evaluator bookkeeping against the worker's table store.
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort;
use crate::run::concepts::frame_storage::interface::FrameStorageServicePort;
use crate::run::schema::SlotReplacement;
use crate::run::types::{
    FileBuffers, FrameSlot, KnownStop, NodeTable, SlotDirty, StopEpoch, TableHandle, WorkerStorage,
};
use crate::stops::types::StopAnswer;
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use ryo_table::table::schema::Shape;

#[test]
fn retirement_returns_owned_tables_and_preserves_other_nodes() {
    let mut buffers = FileBuffers::from(Store::<false>::default());
    check_storage(&mut buffers.store, &mut buffers.scratch);
    assert_eq!(buffers.store.pooled_tables(), 3);
}

fn check_storage(
    store: &mut impl FrameStorageServicePort<Table = TestTable, Prepared = Shape>,
    state: &mut WorkerStorage<TestTable, Shape>,
) {
    let shape = test_dispatch::numeric_shape(1);
    let owned = |value| {
        NodeTable::Materialized(TableHandle::Owned(TestTable::from_rows(
            &shape,
            &[&[value]],
        )))
    };
    let node = 0.into();
    let other = 1.into();
    let slot = FrameSlot(0);
    assert!(matches!(
        store.replace_frame(state, slot, node, owned(11)),
        SlotReplacement::FirstWrite
    ));
    assert!(matches!(
        store.replace_frame(state, slot, node, owned(13)),
        SlotReplacement::Overwritten
    ));
    assert_eq!(state.frame_dirty, [slot]);
    assert_eq!(
        super::super::Published::from(&state.frame[0].value),
        super::super::Published::Owned(vec![vec![13]])
    );
    store.release_frame_slot(state, node);
    assert!(matches!(state.frame[0].value, NodeTable::Absent));
    assert!(matches!(
        store.replace_frame(state, slot, other, NodeTable::Empty),
        SlotReplacement::FirstWrite
    ));
    store.release_frame_slot(state, node);
    assert_eq!(state.frame[0].owner, other);
    assert!(matches!(state.frame[0].value, NodeTable::Empty));
    assert!(matches!(
        store.replace_constant(state, node, owned(17)),
        SlotReplacement::FirstWrite
    ));
    assert!(matches!(
        store.replace_constant(state, other, NodeTable::Empty),
        SlotReplacement::FirstWrite
    ));
    check_retirement(store, state);
}

fn check_retirement(
    store: &mut impl FrameStorageServicePort<Table = TestTable, Prepared = Shape>,
    state: &mut WorkerStorage<TestTable, Shape>,
) {
    let node = 0.into();
    let other = 1.into();
    let slot = FrameSlot(0);
    assert_eq!(state.known_epoch, StopEpoch(1));
    store.clear_known(state);
    assert_eq!(state.known_epoch, StopEpoch(2));
    assert_eq!(state.frame_dirty, [slot]);
    store.clear_dirty(state);
    assert_eq!(state.frame_dirty, Vec::<FrameSlot>::new());
    assert_eq!(state.frame[0].dirty, SlotDirty::Clean);
    assert!(matches!(state.frame[0].value, NodeTable::Absent));
    assert_eq!(
        super::super::Published::from(&state.constants[&node]),
        super::super::Published::Owned(vec![vec![17]])
    );
    assert!(matches!(state.constants[&other], NodeTable::Empty));
    store.clear_constants(state);
    assert!(state.constants.is_empty());
}

#[test]
fn repeated_runs_count_once_and_only_restricted_nodes_are_invalidated() {
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let state = &mut buffers.scratch;
    for id in [0, 1] {
        let _first = buffers
            .store
            .replace_frame(state, FrameSlot(id), id.into(), NodeTable::Empty);
        state.known.push(KnownStop {
            epoch: StopEpoch(1),
            seen_empty_mask: state.empty_fills_mask,
            seen_overflow: state.empty_fills_overflow,
            answer: StopAnswer::Empty,
        });
    }
    check_accounting(&mut buffers.store, state);
}

fn check_accounting(
    store: &mut impl FrameAccountingServicePort<Table = TestTable, Prepared = Shape>,
    state: &mut WorkerStorage<TestTable, Shape>,
) {
    store.count_run(state, 1.into());
    store.count_run(state, 0.into());
    store.count_run(state, 1.into());
    assert_eq!(u64::from(state.counts.nodes_made), 2);
    assert_eq!(u64::from(state.counts.step_runs), 3);
    assert_eq!(state.known[1].epoch, StopEpoch(1));
    assert!(matches!(state.frame[1].value, NodeTable::Empty));
    store.clear_temporary_subgraph(state, &[1.into()]);
    assert_eq!(state.known[1].epoch, StopEpoch(0));
    assert!(matches!(state.frame[1].value, NodeTable::Absent));
    assert_eq!(state.known[0].epoch, StopEpoch(1));
    assert!(matches!(state.frame[0].value, NodeTable::Empty));
}
