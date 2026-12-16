//! The worker and its borrowed frame must expose identical table lifetimes.
use super::super::test_worker;
use crate::prepare::types::StepScope;
use crate::run::concepts::node_publication::factory;
use crate::run::concepts::publication_session::interface::PublicationSessionServicePort as _;
use crate::run::interface::RunServicePort;
use crate::run::service_test as worker_tests;
use crate::run::types::WordBindingSlot;
use crate::run::types::{
    ColoringFingerprint, FileBuffers, FrameColoring, FrameSlot, NodeRows, NodeTable, Publication,
    SlotColoring,
};
use crate::test_tables::Store;
use crate::worker_frame::interface::WorkerFrameServicePort;
use crate::worker_write::interface::WorkerWriteServicePort as _;
use instrumentation::Off;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::types::{CellKind, CellWord, WordRenumbering};
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::sync::Arc;

#[test]
fn projected_rows_and_word_bindings_obey_the_same_frame_contract() {
    let inputs: &[&[u64]] = &[&[19], &[15], &[19]];
    let mut outer = super::super::projections(inputs);
    let mut inner = super::super::projections(inputs);
    assert!(matches!(
        test_worker::execute(&mut outer),
        Ok(NodeTable::Materialized(_))
    ));
    assert!(matches!(
        test_worker::execute(&mut inner),
        Ok(NodeTable::Materialized(_))
    ));
    check(&mut outer.worker, RunServicePort::frame_mut);
    check(inner.worker.frame_mut(), |frame| frame);
}

fn check<W>(service: &mut W, frame: impl FnOnce(&mut W) -> &mut FileBuffers<Store>)
where
    W: WorkerFrameServicePort<Store> + AsRef<Store>,
{
    check_retention(service);
    let source = 0.into();
    let projected = 1.into();
    let shape = super::super::worker_shape(&[("name", CellKind::Symbol)]);
    let prepared = service.writes().prepare(&shape);
    let mut fill = service.writes().write_filled(&prepared);
    TableFillServicePort::column(&mut fill, vec![1.into(), 0.into()]);
    let slot = FillWriterServicePort::filled(fill).unwrap();
    let tables = ryo_table::factory::new(Off, IndexSpare::default());
    let WordBindingSlot::Vacant(bind) = service.word_slot(&slot) else {
        panic!("new slot must be unbound");
    };
    bind(tables.word_map(
        WordRenumbering(&[23.into(), 41.into()]),
        tables.reserved_words(CellWord::from(99)),
    ));
    assert!(
        matches!(service.word_slot(&slot), WordBindingSlot::Bound),
        "the existing word map must be reused"
    );
    // Request seeds live outside the two per-file node ordinals.
    let request = 2.into();
    let bound = service.as_ref().bound(&slot);
    service.seed(request, bound);
    worker_tests::publisher(
        &factory::new(Off, crate::run::concepts::worker_recipe::factory::new(Off)),
        frame(service),
    )
    .install(source, Publication(NodeTable::Empty), StepScope::PerFile);
    assert!(matches!(service.rows(source), NodeRows::Empty));
    assert!(matches!(service.rows(projected), NodeRows::Absent));
    service.clear_file_memo();
    assert!(matches!(service.rows(source), NodeRows::Absent));
    assert_eq!(service.counts().step_runs, 2_u64.into());
    assert!(matches!(service.rows(request), NodeRows::Materialized(_)));
    service.ended();
    assert_eq!(service.counts().step_runs, 0_u64.into());
    assert_eq!(service.counts().nodes_made, 0_u64.into());
    let NodeTable::Materialized(mapped) = service.table(request) else {
        panic!("file cleanup discarded a request seed")
    };
    assert_eq!(mapped.rows_as_words(), [[41], [23]]);
    service.request_ended();
    assert!(matches!(service.rows(request), NodeRows::Absent));
    assert_eq!(mapped.rows_as_words(), [[41], [23]]);
}

fn check_retention(service: &mut impl WorkerFrameServicePort<Store>) {
    let source = 0.into();
    let projected = 1.into();
    assert_eq!(service.counts().step_runs, 2_u64.into());
    assert_eq!(service.counts().nodes_made, 2_u64.into());
    let NodeRows::Materialized(rows) = service.rows(source) else {
        panic!("the first projection must be live")
    };
    assert_eq!(rows.rows(), 2.into());
    assert_eq!(rows.cell(0.into(), 0.into()), 19.into());
    assert_eq!(rows.cell(1.into(), 0.into()), 15.into());
    let NodeTable::Materialized(retained) = service.table(projected) else {
        panic!("the second projection must be live")
    };

    service.protect(&[projected]);
    service.release_frame_nodes(&[source, projected]);
    assert!(matches!(service.rows(source), NodeRows::Absent));
    assert!(matches!(service.rows(projected), NodeRows::Materialized(_)));
    let observed = {
        let nested = &mut *service.restricted_frame();
        assert!(matches!(nested.table(projected), NodeTable::Absent));
        nested.counts().step_runs
    };
    assert_eq!(observed, 2_u64.into());
    assert!(matches!(
        service.table(projected),
        NodeTable::Materialized(_)
    ));
    service.set_coloring(FrameColoring::Colored(Arc::new(SlotColoring {
        fingerprint: ColoringFingerprint(9),
        node_to_slot: Box::from([FrameSlot(0), FrameSlot(0)]),
        slot_count: 1_usize.into(),
    })));
    assert!(matches!(service.table(projected), NodeTable::Absent));
    assert_eq!(retained.rows_as_words(), [[19], [15]]);
}
