//! Verify axis traversal helpers execute over native and materialized hierarchies.
use super::{interface::AxisServicePort, service};
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::service as prepare;
use crate::test_tables::{Store, TestReader, TestWriter};
use crate::{
    AxisArguments, Direction, ExistsMark, NativeExtent, NodeTable, OperatorCall, OperatorName,
    test_operations, test_worker,
};
use instrumentation::{Off, recording::Recorder};
use ryo_table::{table::schema::Shape, table_write::interface::TableWriteServicePort as _};
use std::thread;

#[test]
fn resolves_axis_extent_and_executes_axis_workload() {
    let mut work =
        test_operations::workload(OperatorName::Axis, 4, Off).expect("axis workload builds");
    let bound = prepare::bound_node(&work.plan, work.node);
    let extent =
        service::axis_extent(&work.plan, bound, &work.input).expect("axis extent resolves");
    let _links = service::tree_links::<Store, _, TestReader<'_>>(&work.input, NativeExtent::Own);
    assert!(matches!(
        extent,
        NativeExtent::Filled | NativeExtent::Own | NativeExtent::Whole
    ));
    let output = test_worker::execute(&mut work).expect("axis executes");
    assert!(matches!(
        output,
        NodeTable::Materialized(_) | NodeTable::Empty
    ));
}

#[test]
fn run_filled_reports_malformed_inputs_and_tree_only_directions() {
    let work = test_operations::workload(OperatorName::Axis, 4, Off).unwrap();
    let bound = prepare::bound_node(&work.plan, work.node);
    let OperatorCall::Axis(args) = &bound.call else {
        panic!("axis fixture");
    };
    let tables = &work.input.tables;
    let kit = Recorder::default();
    let kernels = test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone());
    let run = |direction, shapes: &[Shape]| {
        let mut call = *args;
        call.direction = direction;
        let mut out = TestWriter::new(&bound.shape);
        let result = kernels
            .axis::<Store, _, _>(
                &tables[0].reader(),
                Some(&tables[2].reader()),
                Some(tables[1].reader()),
                &work.input,
                &mut out,
            )
            .run_filled(&call, shapes);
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
        malformed[index] = Shape::from(Vec::new());
        assert!(matches!(
            run(Direction::Child, &malformed),
            Err(OperatorFault::NoColumnNamed(_))
        ));
    }
    let snapshot = kit.snapshot().expect("all axis failures closed");
    let point = &snapshot.threads[&thread::current().id()].points["ryo_operators::kernels::concepts::axis::service::run_filled"];
    assert_eq!(point.calls, 6);
    assert_eq!(point.outcomes["Failed"], 6);
}

/// Compare successful and refused dispatches on independently opened worker loans.
fn check<'scan>(
    walk: impl AxisServicePort<'scan>,
    missing_edges: impl AxisServicePort<'scan>,
    filled: impl AxisServicePort<'scan>,
    malformed: impl AxisServicePort<'scan>,
) {
    let fixture = test_operations::workload(OperatorName::Axis, 4, Off).unwrap();
    let program = &fixture.plan;
    let node = prepare::bound_node(program, fixture.node);
    let args = AxisArguments {
        from: 0.into(),
        relation: 1.into(),
        direction: Direction::Child,
        domain: 2.into(),
        exists: ExistsMark::Unmarked,
    };
    assert_eq!(walk.walk(program, node, &args), Ok(()));
    assert_eq!(
        missing_edges.walk(program, node, &args),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(filled.run_filled(&args, &node.source_shapes), Ok(()));
    assert_eq!(
        malformed.run_filled(&args, &[]),
        Err(OperatorFault::MissingInput)
    );
}

#[test]
fn direct_and_dispatched_walks_agree_on_materialized_edges() {
    let work = test_operations::workload(OperatorName::Axis, 4, Off).unwrap();
    let node = prepare::bound_node(&work.plan, work.node);
    let tables = &work.input.tables;
    let input = tables[0].reader();
    let domain = tables[2].reader();
    let kit = Recorder::default();
    let mut walk = TestWriter::new(&node.shape);
    let mut missing = TestWriter::new(&node.shape);
    let mut filled = TestWriter::new(&node.shape);
    let mut malformed = TestWriter::new(&node.shape);
    check(
        super::factory::new(
            &kit,
            &input,
            Some(&domain),
            Some(tables[1].reader()),
            &work.input,
            &mut walk,
        ),
        super::factory::new(&kit, &input, Some(&domain), None, &work.input, &mut missing),
        super::factory::new(
            &kit,
            &input,
            Some(&domain),
            Some(tables[1].reader()),
            &work.input,
            &mut filled,
        ),
        super::factory::new(
            &kit,
            &input,
            Some(&domain),
            Some(tables[1].reader()),
            &work.input,
            &mut malformed,
        ),
    );
    let expected = [0_usize, 2].map(|index| {
        let mut row = tables[0].rows_as_words()[index].clone();
        row.push(u64::try_from(index + 1).unwrap());
        row
    });
    assert_eq!(walk.finish().rows_as_words(), expected);
    assert_eq!(filled.finish().rows_as_words(), expected);
    assert_eq!(missing.finish().rows_as_words(), Vec::<Vec<u64>>::new());
    assert_eq!(malformed.finish().rows_as_words(), Vec::<Vec<u64>>::new());
    let snapshot = kit.snapshot().expect("all admitted traversals closed");
    let point = &snapshot.threads[&thread::current().id()].points["ryo_operators::kernels::concepts::axis::service::run_filled"];
    assert_eq!(point.calls, 3);
    assert_eq!(point.outcomes["Succeeded"], 2);
    assert_eq!(point.outcomes["Failed"], 1);
}
