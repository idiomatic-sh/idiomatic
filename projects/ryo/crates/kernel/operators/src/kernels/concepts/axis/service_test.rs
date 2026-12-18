//! Verify axis traversal helpers execute over native and materialized hierarchies.
use super::{interface::AxisServicePort as _, schema::TreeDomainCoverage};
use crate::kernels::concepts::axis::schema::AxisPlan;
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::axis_binding::schema::AxisRows;
use crate::kernels::concepts::axis_plan::interface::AxisPlanServicePort as _;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort as _;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort as _;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort as _;
use crate::operands::types::{SelectItem, SelectedColumns};
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{BoundNode, BoundSource, PreparedProgram};
use crate::prepare::types::{PlanInput, TreeForm, TreeInput};
use crate::prepare::types_test as prepared;
use crate::run::interface::RunServicePort;
use crate::run::service_test::ScanRecorder;
use crate::steps::schema::NodeAddress;
use crate::test_streams;
use crate::test_tables::TestTable;
use crate::test_tables::{Store, TestReader, TestWriter};
use crate::test_worker::Inputs;
use crate::test_worker::Work;
use crate::{
    operands::types::Direction, operands::types::ExistsMark,
    operator_catalog::types::AxisArguments, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName, run::types::NativeExtent, run::types::NodeTable,
    test_operations, test_worker,
};
use instrumentation::{Off, recording::Recorder};
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_table::{table::schema::Shape, table_write::interface::TableWriteServicePort as _};
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::{EmbeddedMapping, EmbeddedText};
use std::ops::Index;
use std::thread;

fn open<'a, 'src, 'extra, B, P, const COUNTED: bool, const DIRECT: bool>(
    binding: &'a B,
    input: &'a TestReader<'src, COUNTED, DIRECT>,
    domain: AxisRows<&'a TestReader<'extra, COUNTED, DIRECT>>,
    edges: AxisRows<TestReader<'extra, COUNTED, DIRECT>>,
    inputs: &'a P,
    out: &'a mut TestWriter,
) -> B::Walk<'a, 'src, 'extra, Store<COUNTED, DIRECT>, P, TestWriter>
where
    'src: 'a,
    'extra: 'a,
    B: AxisBindingServicePort,
    P: PlanInputsServicePort<Store<COUNTED, DIRECT>>,
{
    let axis = B::Walk::<'_, '_, '_, Store<COUNTED, DIRECT>, _, _>::from((
        binding, input, domain, edges, inputs, out,
    ));
    assert!(std::ptr::eq(axis.observer(), binding.observer()));
    axis
}

#[test]
fn resolves_axis_extent_and_executes_axis_workload() {
    let mut work =
        test_operations::workload(OperatorName::Axis, 4, Off).expect("axis workload builds");
    let output = test_worker::execute(&mut work).expect("axis executes");
    assert!(matches!(output, NodeTable::Materialized(_)));
}

#[test]
fn run_filled_reports_malformed_inputs_and_tree_only_directions() {
    let work = test_operations::workload(OperatorName::Axis, 4, Off).unwrap();
    let bound = Index::index(work.plan.as_ref(), work.node);
    let OperatorCall::Axis(args) = &bound.call else {
        panic!("axis fixture");
    };
    let tables = &work.input.tables;
    let kit = Recorder::default();
    let kernels = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), kit.clone());
    let run = |direction, shapes: &[Shape]| {
        let mut call = *args;
        call.direction = direction;
        let mut out = TestWriter::new(&bound.shape);
        let result = open(
            kernels.policies().scans().hierarchy(),
            &tables[0].reader(),
            Some(&tables[2].reader()).into(),
            Some(tables[1].reader()).into(),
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

fn child_arguments() -> AxisArguments {
    AxisArguments {
        from: 0.into(),
        relation: 1.into(),
        domain: 2.into(),
        direction: Direction::Child,
        exists: ExistsMark::Unmarked,
    }
}
/// A prepared child traversal can run on any materialized input with these schemas.
fn materialized_arguments(node: &BoundNode) -> &AxisArguments {
    let OperatorCall::Axis(args) = &node.call else {
        panic!("axis fixture");
    };
    assert_eq!(*args, child_arguments());
    assert_eq!(node.source_shapes, vec![test_operations::schema(); 3]);
    args
}

/// A selected binding must plan and execute against the supplied readers.
fn check(
    binding: &impl AxisBindingServicePort<Kit = ScanRecorder>,
    invalid: &impl AxisBindingServicePort<Kit = ScanRecorder>,
) {
    assert_eq!(binding.observer().scope, "selected");
    assert_eq!(invalid.observer().scope, "missing edges");
    check_walks(binding, invalid);
}

fn check_walks<B, Rejected>(binding: &B, invalid: &Rejected)
where
    B: AxisBindingServicePort<Kit = ScanRecorder>,
    Rejected: AxisBindingServicePort<Kit = ScanRecorder>,
{
    let work = test_operations::workload(OperatorName::Axis, 4, Off).unwrap();
    let tables = &work.input.tables;
    let input = tables[0].reader();
    let targets = tables[2].reader();
    let domain = || AxisRows::Materialized(&targets);
    let edges = || AxisRows::Materialized(tables[1].reader());

    // Prepare against empty tables so the only possible rows come from the bound readers.
    let mut fixture = test_operations::workload(OperatorName::Axis, 0, Off).unwrap();
    let program = &fixture.plan;
    let node = Index::index(program.as_ref(), fixture.node);
    let args = materialized_arguments(node);
    let plan = B::Plan::<'_, Store, _>::from((binding, &work.input));
    assert!(matches!(
        plan.extent(program, node),
        Ok(NativeExtent::Filled)
    ));
    assert_eq!(
        plan.coverage(program, node, args, NativeExtent::Filled),
        TreeDomainCoverage::Filtered
    );
    let native = native_fixture();
    let root = Index::index(native.plan.as_ref(), native.node);
    let tree = B::Plan::<'_, Store, _>::from((binding, &native.input));
    assert_eq!(
        tree.coverage(&native.plan, root, &child_arguments(), NativeExtent::Whole),
        TreeDomainCoverage::Universal
    );

    let mut walked = TestWriter::new(&node.shape);
    let mut missing = TestWriter::new(&node.shape);
    let mut direct = TestWriter::new(&node.shape);
    let mut refused = TestWriter::new(&node.shape);
    let walk = B::Walk::<'_, '_, '_, Store, _, _>::from((
        binding,
        &input,
        domain(),
        edges(),
        &work.input,
        &mut walked,
    ));
    assert!(std::ptr::eq(walk.observer(), binding.observer()));
    let missing_edges = Rejected::Walk::<'_, '_, '_, Store, _, _>::from((
        invalid,
        &input,
        domain(),
        AxisRows::Native,
        &work.input,
        &mut missing,
    ));
    assert!(std::ptr::eq(missing_edges.observer(), invalid.observer()));
    let filled = B::Walk::<'_, '_, '_, Store, _, _>::from((
        binding,
        &input,
        domain(),
        edges(),
        &work.input,
        &mut direct,
    ));
    assert!(std::ptr::eq(filled.observer(), binding.observer()));
    let malformed = B::Walk::<'_, '_, '_, Store, _, _>::from((
        binding,
        &input,
        domain(),
        edges(),
        &work.input,
        &mut refused,
    ));
    assert!(std::ptr::eq(malformed.observer(), binding.observer()));
    assert_eq!(walk.observer().scope, "selected");
    assert_eq!(missing_edges.observer().scope, "missing edges");
    assert!(std::ptr::eq(walk.observer(), filled.observer()));
    assert!(!std::ptr::eq(walk.observer(), missing_edges.observer()));
    assert_eq!(walk.walk(AxisPlan::Filled, node, args), Ok(()));
    assert_eq!(
        missing_edges.walk(AxisPlan::Filled, node, args),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(filled.run_filled(args, &node.source_shapes), Ok(()));
    assert_eq!(
        malformed.run_filled(args, &[]),
        Err(OperatorFault::MissingInput)
    );
    let expected = expected_children(&tables[0]);
    assert_eq!(walked.finish().rows_as_words(), expected);
    assert_eq!(direct.finish().rows_as_words(), expected);
    assert_eq!(missing.finish().rows_as_words(), Vec::<Vec<u64>>::new());
    assert_eq!(refused.finish().rows_as_words(), Vec::<Vec<u64>>::new());

    let unresolved =
        &mut prepared::edit_graph(&mut fixture.plan).nodes[NodeAddress::from(fixture.node).0];
    unresolved.sources[1] = BoundSource::Node(u32::MAX.into());
    let broken = Index::index(fixture.plan.as_ref(), fixture.node);
    assert!(matches!(
        plan.extent(&fixture.plan, broken),
        Err(OperatorFault::NotRun)
    ));
}

fn expected_children(source: &TestTable) -> [Vec<u64>; 2] {
    [0_usize, 2].map(|index| {
        let mut row = source.rows_as_words()[index].clone();
        row.push(u64::try_from(index + 1).unwrap());
        row
    })
}

#[test]
fn direct_and_dispatched_walks_agree_on_materialized_edges() {
    let kit = Recorder::default();
    let rejected = Recorder::default();
    check(
        &super::factory::new(ScanRecorder {
            scope: "selected",
            events: kit.clone(),
        }),
        &super::factory::new(ScanRecorder {
            scope: "missing edges",
            events: rejected.clone(),
        }),
    );
    assert!(
        rejected
            .snapshot()
            .unwrap()
            .threads
            .values()
            .all(|thread| thread.points.is_empty())
    );
    let snapshot = kit.snapshot().expect("all admitted traversals closed");
    let point = &snapshot.threads[&thread::current().id()].points["ryo_operators::kernels::concepts::axis::service::run_filled"];
    assert_eq!(point.calls, 3);
    assert_eq!(point.outcomes["Succeeded"], 2);
    assert_eq!(point.outcomes["Failed"], 1);

    let work = test_operations::workload(OperatorName::Axis, 4, Off).unwrap();
    let node = Index::index(work.plan.as_ref(), work.node);
    let tables = &work.input.tables;
    let input = tables[0].reader();
    let domain = tables[2].reader();
    let expected = expected_children(&tables[0]);
    let args = materialized_arguments(node);
    let kernels = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), kit.clone());
    let mut dispatched = TestWriter::new(&node.shape);
    open(
        kernels.policies().scans().hierarchy(),
        &input,
        Some(&domain).into(),
        Some(tables[1].reader()).into(),
        &work.input,
        &mut dispatched,
    )
    .walk(AxisPlan::Filled, node, args)
    .unwrap();
    assert_eq!(dispatched.finish().rows_as_words(), expected);
    let after = kit.snapshot().expect("worker dispatch closed");
    let dispatched_point = &after.threads[&thread::current().id()].points["ryo_operators::kernels::concepts::axis::service::run_filled"];
    assert_eq!(dispatched_point.calls, 4);
    assert_eq!(dispatched_point.outcomes["Succeeded"], 3);
    assert_eq!(dispatched_point.outcomes["Failed"], 1);
}

fn native_fixture()
-> Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>> {
    let roots = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let edges = Shape::from(
        ["parent", "child"]
            .map(|name| ShapeColumn {
                name: name.to_owned().into(),
                kind: CellKind::Node,
            })
            .to_vec(),
    );
    let OperatorCall::Select(mut select) = test_streams::all_selected() else {
        panic!("select fixture")
    };
    select.columns = SelectedColumns::Items(
        vec![SelectItem {
            name: "id".to_owned().into(),
            value: test_streams::column("child"),
        }]
        .into(),
    );
    let columns = [0.into(), 1.into()];
    let source = PlanInput::Tree(TreeInput {
        relation: 1.into(),
        catalog: Relation::SyntaxChild,
        slot: 1.into(),
        form: TreeForm::Edges,
        columns: &columns,
    });
    let args = child_arguments();
    let mut work = test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (&OperatorCall::Select(select), &[source]),
            (
                &OperatorCall::Axis(args),
                &[
                    PlanInput::Relation(0.into()),
                    source,
                    PlanInput::Node(0.into()),
                ],
            ),
        ],
        &[roots.clone(), edges],
        vec![TestTable::from_rows(&roots, &[&[0], &[1]])],
        Off,
    )
    .unwrap();
    embedded_child(&mut work.input.tree);
    work
}

#[test]
fn native_children_use_the_planned_domain_and_extent() {
    let mut work = native_fixture();
    let args = child_arguments();
    let node = Index::index(work.plan.as_ref(), work.node);
    let binding = super::factory::new(Off);
    for (extent, plan, expected) in [
        (
            NativeExtent::Own,
            AxisPlan::Own(TreeDomainCoverage::Universal),
            vec![[0, 1]],
        ),
        (
            NativeExtent::Whole,
            AxisPlan::Whole(TreeDomainCoverage::Universal),
            vec![[0, 1], [1, 2]],
        ),
    ] {
        work.input.extent = extent;
        check_native(&binding, &work.input, &work.plan, node, &args, plan);
        let mut out = TestWriter::new(&node.shape);
        open(
            &binding,
            &work.input.tables[0].reader(),
            AxisRows::Native,
            AxisRows::Native,
            &work.input,
            &mut out,
        )
        .walk(plan, node, &args)
        .unwrap();
        assert_eq!(out.finish().rows_as_words(), expected);
        let mut rejected = TestWriter::new(&node.shape);
        let failure = open(
            &binding,
            &work.input.tables[0].reader(),
            AxisRows::Native,
            AxisRows::Native,
            &work.input,
            &mut rejected,
        )
        .walk(AxisPlan::Whole(TreeDomainCoverage::Filtered), node, &args);
        assert_eq!(failure, Err(OperatorFault::MissingInput));
        assert_eq!(rejected.finish().rows_as_words(), Vec::<Vec<u64>>::new());
    }
}

fn check_native<B, P>(
    binding: &B,
    inputs: &P,
    program: &PreparedProgram,
    node: &BoundNode,
    args: &AxisArguments,
    expected: AxisPlan,
) where
    B: AxisBindingServicePort,
    P: PlanInputsServicePort<Store>,
{
    let plan = B::Plan::<'_, Store, P>::from((binding, inputs));
    let extent = plan.extent(program, node).unwrap();
    assert!(matches!(
        (extent, expected),
        (NativeExtent::Own, AxisPlan::Own(_)) | (NativeExtent::Whole, AxisPlan::Whole(_))
    ));
    assert_eq!(
        plan.coverage(program, node, args, extent),
        TreeDomainCoverage::Universal
    );
}

fn embedded_child(tree: &mut impl TreeReadServicePort) {
    let writer = tree.writer(2.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.token(0.into(), 0.into(), 1.into(), 3.into());
    writer.leave_node(3.into());
    let _attached = writer.embed(
        1.into(),
        EmbeddedText {
            text: "x".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.leave_node(1.into());
    let result = writer.finished();
    assert_eq!(u32::from(result.own_end()), 2);
    assert_eq!(usize::from(result.element_count()), 3);
}

#[test]
fn empty_primary_skips_domain_and_edge_demand() {
    let mut work = test_operations::workload(OperatorName::Axis, 0, Off).unwrap();
    let result = test_worker::execute(&mut work).unwrap();
    assert!(matches!(result, NodeTable::Empty));
}

#[test]
fn small_and_indexed_domains_admit_only_selected_targets() {
    filtered_domains::<false>();
    filtered_domains::<true>();
}
fn filtered_domains<const DIRECT: bool>() {
    let store = Store::<true, DIRECT>::default();
    let work = test_operations::workload(OperatorName::Axis, 4, Off).unwrap();
    let node = Index::index(work.plan.as_ref(), work.node);
    let args = materialized_arguments(node);
    let inputs = Inputs::<_, true, DIRECT>::from(work.input);
    let tables = &inputs.tables;
    let binding = super::factory::new(Off);
    let shape = &node.source_shapes[2];
    let row = |id| {
        let mut values = tables[2].rows_as_words()[0].clone();
        let pos = shape
            .as_ref()
            .iter()
            .position(|column| column.name.as_ref() == "id")
            .unwrap();
        values[pos] = id;
        values
    };
    let tiny = || TestTable::from_rows(shape, &[&row(3)]);
    let indexed = TestTable::from_rows(shape, &[&row(3), &row(4), &row(5), &row(6), &row(7)]);
    let mut expected = tables[0].rows_as_words()[2].clone();
    expected.push(3);
    for (domain, uses_index) in [(tiny(), false), (indexed, true)] {
        let mut out = TestWriter::new(&node.shape);
        let reader = store.read(&domain);
        open(
            &binding,
            &store.read(&tables[0]),
            AxisRows::Materialized(&reader),
            AxisRows::Materialized(store.read(&tables[1])),
            &inputs,
            &mut out,
        )
        .walk(AxisPlan::Filled, node, args)
        .unwrap();
        assert_eq!(
            out.finish().rows_as_words(),
            std::slice::from_ref(&expected)
        );
        assert_eq!(
            reader.postings().iter().any(|slot| slot.get().is_some()),
            uses_index
        );
    }
}
