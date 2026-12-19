//! Exercise evaluator bookkeeping against the worker's table store.
use crate::frame_owner::interface::FrameOwnerServicePort;
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort;
use crate::run::concepts::frame_storage::interface::FrameStorageServicePort;
use crate::run::schema::SlotReplacement;
use crate::run::types::{FrameSlot, KnownStop, NodeTable, SlotDirty, StopEpoch, TableHandle};
use crate::stops::types::StopAnswer;
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use std::mem::ManuallyDrop;

#[test]
fn retirement_returns_owned_tables_and_preserves_other_nodes() {
    let mut buffers = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    check_storage(&mut buffers);
    assert_eq!(buffers.view().0.store.pooled_tables(), 3);
}

fn check_storage<F>(store: &mut F)
where
    F: FrameOwnerServicePort<Store = Store<false>>,
    for<'a> &'a mut F: FrameStorageServicePort<Table = TestTable>,
{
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
        store.replace_frame(slot, node, owned(11)),
        SlotReplacement::FirstWrite
    ));
    assert!(matches!(
        store.replace_frame(slot, node, owned(13)),
        SlotReplacement::Overwritten
    ));
    assert_eq!(store.view().0.scratch.frame_dirty, [slot]);
    assert_eq!(
        super::super::Published::from(&store.view().0.scratch.frame[0].value),
        super::super::Published::Owned(vec![vec![13]])
    );
    store.release_frame_slot(node);
    assert!(matches!(
        store.view().0.scratch.frame[0].value,
        NodeTable::Absent
    ));
    assert!(matches!(
        store.replace_frame(slot, other, NodeTable::Empty),
        SlotReplacement::FirstWrite
    ));
    store.release_frame_slot(node);
    assert_eq!(store.view().0.scratch.frame[0].owner, other);
    assert!(matches!(
        store.view().0.scratch.frame[0].value,
        NodeTable::Empty
    ));
    assert!(matches!(
        store.replace_constant(node, owned(17)),
        SlotReplacement::FirstWrite
    ));
    assert!(matches!(
        store.replace_constant(other, NodeTable::Empty),
        SlotReplacement::FirstWrite
    ));
    check_retirement(store);
}

fn check_retirement<F>(store: &mut F)
where
    F: FrameOwnerServicePort<Store = Store<false>>,
    for<'a> &'a mut F: FrameStorageServicePort<Table = TestTable>,
{
    let node = 0.into();
    let other = 1.into();
    let slot = FrameSlot(0);
    assert_eq!(store.view().0.scratch.known_epoch, StopEpoch(1));
    store.clear_known();
    assert_eq!(store.view().0.scratch.known_epoch, StopEpoch(2));
    assert_eq!(store.view().0.scratch.frame_dirty, [slot]);
    store.clear_dirty();
    assert_eq!(store.view().0.scratch.frame_dirty, Vec::<FrameSlot>::new());
    assert_eq!(store.view().0.scratch.frame[0].dirty, SlotDirty::Clean);
    assert!(matches!(
        store.view().0.scratch.frame[0].value,
        NodeTable::Absent
    ));
    assert_eq!(
        super::super::Published::from(&store.view().0.scratch.constants[&node]),
        super::super::Published::Owned(vec![vec![17]])
    );
    assert!(matches!(
        store.view().0.scratch.constants[&other],
        NodeTable::Empty
    ));
    store.clear_constants();
    assert!(store.view().0.scratch.constants.is_empty());
}

#[test]
fn repeated_runs_count_once_and_only_restricted_nodes_are_invalidated() {
    let mut buffers = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    for id in [0, 1] {
        let _first = buffers.replace_frame(FrameSlot(id), id.into(), NodeTable::Empty);
        let scratch = &mut buffers.lend().0.scratch;
        scratch.known.push(KnownStop {
            epoch: StopEpoch(1),
            seen_empty_mask: scratch.empty_fills_mask,
            seen_overflow: scratch.empty_fills_overflow,
            answer: StopAnswer::Empty,
        });
    }
    check_accounting(&mut buffers);
}

fn check_accounting<F>(store: &mut F)
where
    F: FrameOwnerServicePort<Store = Store<false>>,
    for<'a> &'a mut F: FrameAccountingServicePort,
{
    store.count_run(1.into());
    store.count_run(0.into());
    store.count_run(1.into());
    assert_eq!(u64::from(store.view().0.scratch.counts.nodes_made), 2);
    assert_eq!(u64::from(store.view().0.scratch.counts.step_runs), 3);
    assert_eq!(store.view().0.scratch.known[1].epoch, StopEpoch(1));
    assert!(matches!(
        store.view().0.scratch.frame[1].value,
        NodeTable::Empty
    ));
    store.clear_temporary_subgraph(&[1.into()]);
    assert_eq!(store.view().0.scratch.known[1].epoch, StopEpoch(0));
    assert!(matches!(
        store.view().0.scratch.frame[1].value,
        NodeTable::Absent
    ));
    assert_eq!(store.view().0.scratch.known[0].epoch, StopEpoch(1));
    assert!(matches!(
        store.view().0.scratch.frame[0].value,
        NodeTable::Empty
    ));
}

#[test]
fn identical_node_ids_in_different_workers_keep_separate_frames_and_pools() {
    let mut left = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    let mut right = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    let shape = test_dispatch::numeric_shape(1);
    let node = 0.into();
    for (frame, value) in [(&mut left, 11), (&mut right, 19)] {
        let table = TestTable::from_rows(&shape, &[&[value]]);
        assert!(matches!(
            frame.replace_frame(
                FrameSlot(0),
                node,
                NodeTable::Materialized(TableHandle::Owned(table))
            ),
            SlotReplacement::FirstWrite
        ));
        frame.count_run(node);
    }
    left.count_run(node);
    left.clear_temporary_subgraph(&[node]);
    left.clear_dirty();
    assert_eq!(left.view().0.store.pooled_tables(), 1);
    assert_eq!(right.view().0.store.pooled_tables(), 0);
    assert_eq!(u64::from(left.view().0.scratch.counts.step_runs), 2);
    assert_eq!(u64::from(right.view().0.scratch.counts.step_runs), 1);
    assert_eq!(left.view().0.scratch.frame_dirty, Vec::<FrameSlot>::new());
    assert_eq!(right.view().0.scratch.frame_dirty, [FrameSlot(0)]);
    assert_eq!(
        super::super::Published::from(&right.view().0.scratch.frame[0].value),
        super::super::Published::Owned(vec![vec![19]])
    );
    right.clear_dirty();
    assert_eq!(right.view().0.store.pooled_tables(), 1);
    assert_eq!(left.view().0.store.pooled_tables(), 1);
}

#[test]
fn abandoned_root_restrictions_release_saved_tables_at_each_boundary() {
    let mut worker = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    let shape = test_dispatch::numeric_shape(1);
    for boundary in 0..4 {
        let saved = TestTable::from_rows(&shape, &[&[17]]);
        assert!(matches!(
            worker.replace_frame(
                FrameSlot(0),
                0.into(),
                NodeTable::Materialized(TableHandle::Owned(saved)),
            ),
            SlotReplacement::FirstWrite
        ));
        {
            let _abandoned = ManuallyDrop::new(worker.restricted_frame());
        }
        match boundary {
            0 => worker.ended(),
            1 => worker.request_ended(),
            2 => worker.clear_file_memo(),
            _ => drop(worker.restricted_frame()),
        }
        assert!(worker.view().0.suspended.is_empty());
        assert_eq!(worker.view().0.store.pooled_tables(), boundary + 1);
    }
}

#[test]
fn clearing_a_live_restriction_preserves_its_callers_owned_table() {
    let mut worker = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    let shape = test_dispatch::numeric_shape(1);
    let saved = TestTable::from_rows(&shape, &[&[23]]);
    assert!(matches!(
        worker.replace_frame(
            FrameSlot(0),
            0.into(),
            NodeTable::Materialized(TableHandle::Owned(saved)),
        ),
        SlotReplacement::FirstWrite
    ));
    {
        let mut live = worker.restricted_frame();
        live.ended();
        live.request_ended();
        live.clear_file_memo();
        assert_eq!(live.table(0.into()), NodeTable::Absent);
    }
    assert_eq!(worker.view().0.store.pooled_tables(), 0);
    assert_eq!(
        worker.table(0.into()),
        NodeTable::Materialized(TestTable::from_rows(&shape, &[&[23]]))
    );
    worker.ended();
    assert_eq!(worker.view().0.store.pooled_tables(), 1);
}
