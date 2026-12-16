//! Exercise evaluator bookkeeping against the worker's table store.
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::operator_catalog::types::OperatorName;
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort;
use crate::run::concepts::frame_storage::interface::FrameStorageServicePort;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort;
use crate::run::schema::SlotReplacement;
use crate::run::types::{
    FileBuffers, FrameSlot, KnownStop, NodeTable, SlotDirty, StopEpoch, TableHandle, WorkerStorage,
};
use crate::steps::types::NodeAddress;
use crate::stops::types::StopAnswer;
use crate::test_tables::{Store, TestTable};
use crate::{test_dispatch, test_operations, test_worker};
use instrumentation::Off;
use ryo_table::table::schema::Shape;
use std::sync::Arc;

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

#[test]
fn worker_caches_prepared_steps_and_releases_only_new_temporaries() {
    let mut buffers = FileBuffers::from(Store::<false>::default());
    check_recipe(&mut buffers.store, &mut buffers.scratch);
    assert_eq!(buffers.store.pooled_tables(), 1);
}

fn check_recipe(
    store: &mut impl WorkerRecipeServicePort<Table = TestTable, Prepared = Shape>,
    state: &mut WorkerStorage<TestTable, Shape>,
) {
    let mut work = test_operations::workload(OperatorName::Project, 3, Off).unwrap();
    let id = work.node;
    work.plan.0.nodes[NodeAddress::from(id).0].binding = None;
    let node = &work.plan.as_ref()[id];
    let shapes = node.source_shapes.iter().collect::<Vec<_>>();
    let kernels = test_worker::kernels(ryo_symbols::factory::new(Off), Off);
    let step = kernels
        .prepare(&work.plan, id, &shapes, &[], &mut work.context.dictionary)
        .unwrap();
    assert!(store.cached_recipe(state, id, node).is_none());
    let saved = store.store_recipe(state, id, node, step).unwrap();
    assert_eq!(saved.0.name, OperatorName::Project);
    assert!(state.prepared.contains_key(&id));
    let cached = store.cached_recipe(state, id, node).unwrap();
    assert!(Arc::ptr_eq(&saved, &cached));
    let shape = test_dispatch::numeric_shape(1);
    let rows = TestTable::from_rows(&shape, &[&[5], &[9]]);
    assert_eq!(usize::from(store.output_rows(&NodeTable::Empty)), 0);
    assert_eq!(
        usize::from(store.output_rows(&NodeTable::Materialized(TableHandle::Lent(rows.clone())))),
        2
    );
    state.temporaries.push(rows);
    state
        .temporaries
        .push(TestTable::from_rows(&shape, &[&[7]]));
    store.release_temporaries(state, 1.into());
    assert_eq!(state.temporaries.len(), 1);
    assert_eq!(state.temporaries[0].rows_as_words(), [[5], [9]]);
}
