//! Count sparse nodes once and retire only the temporary subgraph.
use super::interface::FrameAccountingServicePort;
use crate::run::concepts::frame_storage::interface::FrameStorageServicePort;
use crate::run::schema::SlotReplacement;
use crate::run::types::{FileBuffers, FrameSlot, KnownStop, NodeTable, StopEpoch, TableHandle};
use crate::stops::types::StopAnswer;
use crate::test_dispatch;
use crate::test_tables::{PORTS, PortCall, Store, TestTable};
use std::borrow::BorrowMut;
use std::sync::Arc;

#[test]
fn clearing_a_restricted_result_keeps_its_sibling_and_execution_history() {
    let mut frame = FileBuffers::from(Store::<true>::default());
    check(&mut frame);
}

fn check(
    service: &mut (
             impl FrameAccountingServicePort
             + FrameStorageServicePort<Table = TestTable>
             + BorrowMut<FileBuffers<Store<true>>>
         ),
) {
    let sibling = 0.into();
    let target = 2.into();
    service.count_run(target);
    assert_eq!(service.borrow().scratch.counts.nodes_made, 1_u64.into());
    assert_eq!(service.borrow().scratch.counts.step_runs, 1_u64.into());
    service.count_run(sibling);
    service.count_run(target);
    assert_eq!(service.borrow().scratch.counts.nodes_made, 2_u64.into());
    assert_eq!(service.borrow().scratch.counts.step_runs, 3_u64.into());

    let scratch = &mut service.borrow_mut().scratch;
    scratch.known_epoch = StopEpoch(3);
    let known = KnownStop {
        epoch: scratch.known_epoch,
        seen_empty_mask: scratch.empty_fills_mask,
        seen_overflow: scratch.empty_fills_overflow,
        answer: StopAnswer::Empty,
    };
    scratch.known.resize(3, known);
    let shape = test_dispatch::numeric_shape(1);
    let output = TestTable::from_rows(&shape, &[&[73]]);
    let released = PortCall::Release(Arc::as_ptr(output.as_ref()).addr());
    assert!(matches!(
        service.replace_frame(FrameSlot(0), sibling, NodeTable::Empty),
        SlotReplacement::FirstWrite
    ));
    assert!(matches!(
        service.replace_frame(
            FrameSlot(2),
            target,
            NodeTable::Materialized(TableHandle::Owned(output))
        ),
        SlotReplacement::FirstWrite
    ));

    let _prior = PORTS.replace(Some(Vec::new()));
    assert_eq!(service.borrow().scratch.known[2].epoch, StopEpoch(3));
    service.clear_temporary_subgraph(&[target]);
    assert_eq!(service.borrow().scratch.known[2].epoch, StopEpoch(0));
    service.clear_temporary_subgraph(&[target]);
    assert_eq!(PORTS.take().unwrap(), [released]);
    assert!(matches!(
        service.borrow().scratch.frame[2].value,
        NodeTable::Absent
    ));
    assert!(matches!(
        service.borrow().scratch.frame[0].value,
        NodeTable::Empty
    ));
    assert_eq!(service.borrow().scratch.known[2].epoch, StopEpoch(0));
    assert_eq!(service.borrow().scratch.known[0].epoch, StopEpoch(3));
    assert_eq!(service.borrow().scratch.known_epoch, StopEpoch(3));
    service.count_run(target);
    assert_eq!(service.borrow().scratch.counts.nodes_made, 2_u64.into());
    assert_eq!(service.borrow().scratch.counts.step_runs, 4_u64.into());
}
