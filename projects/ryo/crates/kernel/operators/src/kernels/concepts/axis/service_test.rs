//! Verify axis traversal helpers execute over native and materialized hierarchies.
use super::service::{axis_extent, tree_links};
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NativeExtent, NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn resolves_axis_extent_and_executes_axis_workload() {
    let mut work = workload(OperatorName::Axis, 4, Off).expect("axis workload builds");
    let bound = crate::prepare::service::bound_node(&work.plan, work.node);
    let extent = axis_extent(&work.plan, bound, &work.input).expect("axis extent resolves");
    let _links = tree_links::<crate::test_tables::Store, _, crate::test_tables::TestReader<'_>>(
        &work.input,
        NativeExtent::Own,
    );
    assert!(matches!(
        extent,
        NativeExtent::Filled | NativeExtent::Own | NativeExtent::Whole
    ));
    let output = execute(&mut work).expect("axis executes");
    assert!(matches!(
        output,
        NodeTable::Materialized(_) | NodeTable::Empty
    ));
}

#[test]
fn run_filled_reports_malformed_inputs_and_tree_only_directions() {
    check_directions(crate::builder::empty_tree());
}
fn check_directions<Tree>(_: Tree)
where
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
{
    use super::interface::MaterializedAxis as _;
    use crate::{Direction, OperatorCall, OperatorFault, test_tables, test_worker};
    use ryo_table::table_write::interface::TableWriteServicePort as _;
    let work = workload(OperatorName::Axis, 4, Off).unwrap();
    let bound = crate::prepare::service::bound_node(&work.plan, work.node);
    let OperatorCall::Axis(args) = &bound.call else {
        panic!("axis fixture");
    };
    let tables = &work.input.tables;
    let kit = instrumentation::recording::Recorder::default();
    let kernels = test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone());
    let run = |direction, shapes: &[ryo_table::table::schema::Shape]| {
        let mut call = *args;
        call.direction = direction;
        let mut out = test_tables::TestWriter::new(&bound.shape);
        let result = kernels.run_filled::<test_tables::Store, test_worker::Inputs<Tree>>(
            &call,
            shapes,
            &tables[0].reader(),
            &tables[2].reader(),
            tables[1].reader(),
            &mut out,
        );
        assert_eq!(out.finish().rows_as_words(), Vec::<Vec<u64>>::new());
        result
    };
    assert_eq!(run(Direction::Child, &[]), Err(OperatorFault::MissingInput));
    assert_eq!(
        run(Direction::Deep, &bound.source_shapes),
        Err(OperatorFault::WrongOperation)
    );
    assert_eq!(
        run(Direction::NextSibling, &bound.source_shapes),
        Err(OperatorFault::WrongBinding)
    );
    for index in 0..3 {
        let mut malformed = bound.source_shapes.clone();
        malformed[index] = ryo_table::table::schema::Shape::from(Vec::new());
        assert!(matches!(
            run(Direction::Child, &malformed),
            Err(OperatorFault::NoColumnNamed(_))
        ));
    }
    let snapshot = kit.snapshot().expect("all axis failures closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::axis::service::run_filled"];
    assert_eq!(point.calls, 6);
    assert_eq!(point.outcomes["Failed"], 6);
}
