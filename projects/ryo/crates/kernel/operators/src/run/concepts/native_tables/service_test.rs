//! Verify native tree relation materialization for base tree scans.
use super::interface::NativeTablesServicePort as _;
use super::schema::Projection;
use crate::prepare::types::TreeForm as PrepareTreeForm;
use crate::run::interface::RunServicePort as _;
use crate::run::types::{PreparedShapeId, WriterSlot};
use crate::test_tables::TestTable;
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorName,
    prepare::types::TreeForm, run::types::NativeExtent, run::types::NodeTable, test_operations,
    test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ByteSpan;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::{EmbeddedMapping, EmbeddedText};

#[test]
fn materializes_base_relation_tables() {
    let shape = Shape::from(Vec::new());
    let projection = Projection {
        writer: WriterSlot::Output(0.into()),
        shape: &shape,
        form: PrepareTreeForm::Elements,
        columns: &[],
    };
    assert_eq!(projection.columns, []);
    let mut work = test_operations::workload(OperatorName::Base, 3, Off).expect("base workload");
    let output = test_worker::execute(&mut work).expect("base executes");
    assert!(matches!(output, NodeTable::Materialized(_)));
}

#[test]
fn materialize_preserves_native_input_faults_without_retaining_partial_tables() {
    let kit = Recorder::default();
    let native_tables = crate::run::concepts::native_tables::factory::new(kit.clone());
    let mut work = test_operations::workload(OperatorName::Base, 1, Off).unwrap();
    work.context.bytes.clear();
    work.input.grammar_kinds = TestTable::vocabulary([]);
    {
        let writer = work.input.tree.writer(1.into());
        writer.enter_node(0.into(), 0.into(), 0.into());
        writer.leave_node(1.into());
        let _root = writer.finished();
    }
    let shape = crate::test_dispatch::numeric_shape(1);
    let _previous = work
        .worker
        .frame_mut()
        .scratch
        .prepared
        .insert(work.node, PreparedShapeId(usize::MAX));
    for (form, column, extent, writer, fault) in [
        (
            TreeForm::Places,
            0,
            NativeExtent::Filled,
            WriterSlot::Source,
            OperatorFault::WrongOperation,
        ),
        (
            TreeForm::TokenLinks,
            0,
            NativeExtent::Whole,
            WriterSlot::Source,
            OperatorFault::WrongOperation,
        ),
        (
            TreeForm::Places,
            9,
            NativeExtent::Whole,
            WriterSlot::Source,
            OperatorFault::ShapeMismatch,
        ),
        (
            TreeForm::Places,
            4,
            NativeExtent::Whole,
            WriterSlot::Source,
            OperatorFault::InvalidSpan,
        ),
        (
            TreeForm::Elements,
            1,
            NativeExtent::Whole,
            WriterSlot::Source,
            OperatorFault::Unbound,
        ),
        (
            TreeForm::Places,
            0,
            NativeExtent::Whole,
            WriterSlot::Output(work.node),
            OperatorFault::NotRun,
        ),
    ] {
        let actual = native_tables.materialize(
            work.worker.frame_mut(),
            &work.input,
            &mut work.context,
            Projection {
                writer,
                shape: &shape,
                form,
                columns: &[column.into()],
            },
            extent,
            0.into(),
        );
        assert_eq!(actual.err(), Some(fault));
        assert!(work.worker.frame().scratch.temporaries.is_empty());
    }
    let snapshot = kit.snapshot().expect("native readers closed on all faults");
    let measured = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::native_tables::service::materialize"];
    assert_eq!(measured.calls, 6);
    assert_eq!(measured.outcomes["Failed"], 6);
}

#[test]
fn places_skip_unlocated_nodes_and_properties_before_projection() {
    let native_tables = super::factory::new(Off);
    let mut work = test_operations::workload(OperatorName::Base, 1, Off).unwrap();
    work.context.bytes = "a\nβ".as_bytes().to_vec();
    let writer = work.input.tree.writer(4.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.enter_unlocated_node(0.into(), 0.into());
    writer.decoded_token(
        0.into(),
        0.into(),
        ByteSpan::NO_SPAN.start,
        ByteSpan::NO_SPAN.end,
        "body".into(),
    );
    writer.token(0.into(), 0.into(), 2.into(), 4.into());
    writer.leave_node(0.into());
    writer.leave_node(4.into());
    let _embedded = writer.embed(
        3.into(),
        EmbeddedText {
            text: "β".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.leave_node(2.into());
    let _root = writer.finished();

    for (extent, columns, expected) in [
        (NativeExtent::Own, vec![], vec![vec![], vec![]]),
        (NativeExtent::Whole, vec![], vec![vec![], vec![], vec![]]),
        (NativeExtent::Own, vec![0.into()], vec![vec![0], vec![3]]),
        (
            NativeExtent::Whole,
            vec![0.into()],
            vec![vec![0], vec![3], vec![4]],
        ),
        (
            NativeExtent::Whole,
            // Element ID followed by start/end lines, byte offsets and byte columns.
            vec![
                0.into(),
                3.into(),
                4.into(),
                5.into(),
                6.into(),
                7.into(),
                8.into(),
            ],
            vec![
                vec![0, 1, 2, 0, 4, 0, 2],
                vec![3, 2, 2, 2, 4, 0, 2],
                vec![4, 2, 2, 2, 4, 0, 2],
            ],
        ),
    ] {
        let table = native_tables
            .materialize(
                work.worker.frame_mut(),
                &work.input,
                &mut work.context,
                Projection {
                    writer: WriterSlot::Source,
                    shape: &crate::test_dispatch::numeric_shape(columns.len()),
                    form: TreeForm::Places,
                    columns: &columns,
                },
                extent,
                0.into(),
            )
            .expect("located rows");
        assert_eq!(table.rows_as_words(), expected);
    }
}
