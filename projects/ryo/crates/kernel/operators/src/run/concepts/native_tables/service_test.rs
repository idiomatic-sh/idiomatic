//! Verify native tree relation materialization for base tree scans.
use super::schema::Projection;
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn materializes_base_relation_tables() {
    let shape = ryo_table::table::schema::Shape::from(Vec::new());
    let projection = Projection {
        writer: crate::run::types::WriterSlot::Output(0.into()),
        shape: &shape,
        form: crate::prepare::types::TreeForm::Elements,
        columns: &[],
    };
    assert_eq!(projection.columns, []);
    let mut work = workload(OperatorName::Base, 3, Off).expect("base workload");
    let output = execute(&mut work).expect("base executes");
    assert!(matches!(output, NodeTable::Materialized(_)));
}

#[test]
fn materialize_preserves_native_input_faults_without_retaining_partial_tables() {
    use super::interface::NativeTablesServicePort as _;
    use crate::run::types::{PreparedShapeId, WriterSlot};
    use crate::{NativeExtent, OperatorFault, TreeForm};
    use ryo_tree::tree_events::interface::TreeEventsServicePort as _;

    let kit = instrumentation::recording::Recorder::default();
    let kernels = crate::test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone());
    let mut work = workload(OperatorName::Base, 1, Off).unwrap();
    work.context.bytes.clear();
    work.input.grammar_kinds = crate::test_tables::TestTable::vocabulary([]);
    {
        let writer = work.input.tree.writer(1.into());
        writer.enter_node(0.into(), 0.into(), 0.into());
        writer.leave_node(1.into());
        let _root = writer.finished();
    }
    let shape = crate::test_dispatch::numeric_shape(1);
    let _previous = work
        .worker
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
        let actual = kernels.materialize(
            &mut work.worker,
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
        assert!(work.worker.scratch.temporaries.is_empty());
    }
    let snapshot = kit.snapshot().expect("native readers closed on all faults");
    let measured = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::native_tables::service::materialize"];
    assert_eq!(measured.calls, 6);
    assert_eq!(measured.outcomes["Failed"], 6);
}

#[test]
fn places_skip_unlocated_nodes_and_properties_before_projection() {
    use super::interface::NativeTablesServicePort as _;
    use crate::run::types::WriterSlot;
    use crate::{NativeExtent, TreeForm};
    use ryo_tree::{
        tree_events::interface::TreeEventsServicePort as _,
        tree_read::types::{EmbeddedMapping, EmbeddedText},
    };

    let kernels = crate::test_worker::kernels(ryo_symbols::factory::new(Off), Off);
    let mut work = workload(OperatorName::Base, 1, Off).unwrap();
    work.context.bytes = "a\nβ".as_bytes().to_vec();
    let writer = work.input.tree.writer(4.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.enter_unlocated_node(0.into(), 0.into());
    writer.decoded_token(
        0.into(),
        0.into(),
        ryo_table::table::types::ByteSpan::NO_SPAN.start,
        ryo_table::table::types::ByteSpan::NO_SPAN.end,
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
        let table = kernels
            .materialize(
                &mut work.worker,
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

use ryo_tree::tree_read::interface::TreeReadServicePort as _;
