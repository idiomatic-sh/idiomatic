//! Check the worker on both sides of a protection or coloring change.
use crate::prepare::types::StepScope;
use crate::run::concepts::publication_session::interface::PublicationSessionServicePort as _;
use crate::run::interface::RunServicePort;
use crate::run::service_test::{self as worker_tests, Protected};
use crate::run::types::{
    ColoringFingerprint, FrameColoring, FrameSlot, NodeTable, Publication, SlotColoring,
    TableHandle,
};
use crate::steps::types::PlanNodeId;
use crate::test_tables::{Store, TestTable};
use crate::test_worker;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::worker_write::interface::WorkerWriteServicePort as _;
use instrumentation::Off;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use std::sync::Arc;

#[test]
fn slot_coloring_preserves_protected_node_and_dedups_dirty_slots() {
    let tree = test_worker::empty_tree();
    let driver = worker_tests::prefix_driver(test_worker::prefix(Off, &tree), Off);
    let frame =
        crate::frame_owner::factory::new(Store::default(), Off, crate::write_policy::factory::new);
    check(&mut super::super::super::factory::new(
        driver,
        frame,
        crate::file_run::factory::new,
    ));
}

fn coloring(second: FrameSlot) -> FrameColoring {
    FrameColoring::Colored(Arc::new(SlotColoring {
        fingerprint: ColoringFingerprint(7),
        node_to_slot: Box::from([FrameSlot(0), second, FrameSlot(0)]),
        slot_count: 1_usize.into(),
    }))
}

fn install(service: &mut impl RunServicePort<Store>, node: PlanNodeId, shape: &Shape, word: u64) {
    let mut writer = service.writes().write(shape, 1.into());
    writer.row(&[word.into()]);
    let value = TableHandle::Owned(writer.finish());
    worker_tests::publisher(&test_worker::evaluator(Off), service.frame_mut()).install(
        node,
        Publication(NodeTable::Materialized(value)),
        StepScope::PerFile,
    );
}

fn check_oversized_layout(service: &mut impl RunServicePort<Store>) {
    service.set_coloring(FrameColoring::Colored(Arc::new(SlotColoring {
        node_to_slot: Box::from([FrameSlot(0); 2]),
        slot_count: usize::MAX.into(),
        ..SlotColoring::default()
    })));
    assert!(matches!(
        service.frame_mut().scratch.coloring,
        FrameColoring::Identity
    ));
}

fn check(service: &mut impl RunServicePort<Store>) {
    check_oversized_layout(service);
    let first = PlanNodeId::from(0);
    let second = PlanNodeId::from(1);
    let absent = NodeTable::Absent;
    let columns = worker_tests::worker_shape(&[("id", CellKind::Node)]);
    let expected = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);
    let shape = service.writes().prepare(&columns);
    assert_eq!(shape, expected);
    let rows = |word| NodeTable::Materialized(TestTable::from_rows(&expected, &[&[word]]));
    service.set_coloring(coloring(FrameSlot(0)));

    // Protect before publication. Neither release nor reuse by the other node can evict it.
    let protected = Protected(first);
    let carried = [first];
    assert_ne!(service.frame(), protected);
    service.protect(&carried);
    assert_eq!(service.frame(), protected);
    install(service, first, &shape, 11);
    service.release_frame_nodes(&carried);
    install(service, second, &shape, 22);
    assert_eq!(service.table(first), rows(11));
    assert_eq!(service.table(second), rows(22));
    assert_eq!(service.restricted_frame().table(first), absent);
    assert_eq!(service.table(first), rows(11));

    // A new owner can reuse a released slot without duplicating its dirty entry.
    service.release_frame_nodes(&[second]);
    assert_eq!(service.table(second), absent);
    let third = PlanNodeId::from(2);
    install(service, third, &shape, 23);
    assert_eq!(service.table(third), rows(23));
    let dirty = &service.frame().scratch.frame_dirty;
    assert_eq!(dirty.len(), 2);
    assert_eq!(
        dirty.iter().filter(|&&slot| slot == FrameSlot(0)).count(),
        1
    );
    service.ended();
    assert_eq!(service.frame().scratch.frame_dirty, []);
    service.request_ended();
    assert_ne!(service.frame(), Protected(first));

    // Protect after publication, moving the current value out of the shared slot.
    install(service, second, &shape, 33);
    assert_ne!(service.frame(), Protected(second));
    service.protect(&[second]);
    assert_eq!(service.frame(), Protected(second));
    install(service, first, &shape, 44);
    assert_eq!(service.table(second), rows(33));
    assert_eq!(service.table(first), rows(44));

    // The same mapping is a no-op, even when reconstructed independently.
    service.set_coloring(coloring(FrameSlot(0)));
    assert_eq!(service.table(second), rows(33));
    assert_eq!(service.table(first), rows(44));
    // A colliding fingerprint and slot count cannot mask a changed assignment.
    let changed = coloring(FrameSlot(u32::MAX));
    assert_ne!(service.table(first), absent);
    service.set_coloring(changed);
    assert_eq!(service.table(first), absent);
    assert_eq!(service.rows(first), absent);
    assert_eq!(service.table(second), absent);
}
