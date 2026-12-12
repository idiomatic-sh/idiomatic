//! Verify native tree relation materialization for base tree scans.
use super::schema::Projection;
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn materializes_base_relation_tables() {
    let shape = ryo_table::Shape::from(Vec::new());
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
    use super::interface::NativeProjection as _;
    use crate::run::types::{PreparedShapeId, WriterSlot};
    use crate::{NativeExtent, OperatorFault, TreeForm};
    use ryo_tree::TreeWrite as _;

    let kit = instrumentation::recording::Recorder::default();
    let kernels = crate::test_worker::kernels(kit.clone());
    let mut work = workload(OperatorName::Base, 1, Off).unwrap();
    work.context.bytes.clear();
    work.input.grammar_kinds = crate::test_tables::TestTable::vocabulary([]);
    {
        let mut writer = ryo_tree::tree_write::service::writer(&mut work.input.tree, 1.into());
        writer.enter_node(0.into(), 0.into(), 0.into());
        writer.leave_node(1.into());
        let _root = ryo_tree::tree_write::service::finished(&mut writer);
    }
    let shape = crate::test_dispatch::numeric_shape(1);
    let _previous = work
        .worker
        .as_mut()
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
        assert!(work.worker.as_ref().temporaries.is_empty());
    }
    let snapshot = kit.snapshot().expect("native readers closed on all faults");
    let measured = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::native_tables::service::materialize"];
    assert_eq!(measured.calls, 6);
    assert_eq!(measured.outcomes["Failed"], 6);
}
