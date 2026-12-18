//! Verify ordered-pair and set-algebra kernels execute against worker buffers.
use super::interface::{
    OrderedAlignedSetsServicePort as _, OrderedAntiOwnedServicePort as _,
    OrderedPairSetsServicePort as _, OrderedSetsBindingServicePort, OrderedUnionServicePort as _,
};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::execution_policies::service_test::{Loans, TracePolicy};
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort;
use crate::kernels::concepts::ordered_sets::types::RightAccess;
use crate::kernels::types::Evaluation;
use crate::observation::interface::ObservationServicePort;
use crate::operands::types::{OutputColumn, Side};
use crate::operator_catalog::collections::operators::base::types::BaseWriter;
use crate::operator_catalog::collections::operators::rows::types::RowsWriter;
use crate::operator_catalog::collections::operators::union::types::UnionSource;
use crate::operator_catalog::collections::operators::union::types::UnionWriter;
use crate::operator_catalog::concepts::operator_bindings;
use crate::operator_catalog::concepts::output_binding::interface::OutputBindingServicePort;
use crate::operator_catalog::interface::OperatorCatalogServicePort as _;
use crate::operator_catalog::types::{AntijoinArguments, AsOfArguments, OrderedMatchArguments};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::PlanInput;
use crate::prepare::types::{BoundNode, PreparedProgram};
use crate::run::concepts::recipe_session::interface::RecipeSessionServicePort as _;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort;
use crate::run::interface::RunServicePort;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::run::types::TestFrame;
use crate::run::types::{FileBuffers, TableHandle, WriterSlot};
use crate::run_driver::interface::RunDriverServicePort;
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;
use crate::steps::types::PlanNodeId;
use crate::test_tables::TestTable;
use crate::test_tables::{PORTS, PortCall, Store};
use crate::test_worker::{Context, Inputs, Work};
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName, run::types::NodeTable, test_operations, test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowHit;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::cell::OnceCell;
use std::fmt::Debug;
use std::ops::Index;
use std::sync::Arc;
use std::sync::atomic::Ordering;
mod binding;
mod dispatch;
mod paired;
mod publication;
mod sets;

#[test]
fn runs_ordered_and_set_kernels_end_to_end() {
    for name in [
        OperatorName::Union,
        OperatorName::Antijoin,
        OperatorName::AsOf,
        OperatorName::OrderedMatch,
    ] {
        let mut work = test_operations::workload(name, 4, Off).expect("workload builds");
        let output = test_worker::execute(&mut work).expect("kernel executes");
        assert!(matches!(
            output,
            NodeTable::Materialized(_) | NodeTable::Empty
        ));
    }
}

/// Both set operators align the right input and publish distinct left rows in encounter order.
#[test]
fn membership_partitions_the_left_rows() {
    for (name, expected) in [
        (OperatorName::Intersection, [0, 1]),
        (OperatorName::Difference, [2, 3]),
    ] {
        let mut work = test_operations::workload(name, 4, Off).expect("left input binds");
        let right = test_operations::workload(name, 2, Off).expect("right input binds");
        work.input.tables[1] = right.input.tables[1].clone();
        let NodeTable::Materialized(table) =
            test_worker::execute(&mut work).expect("membership executes")
        else {
            panic!("missing {name:?} output");
        };
        let left = work.input.tables[0].rows_as_words();
        assert_eq!(
            table.rows_as_words(),
            expected.map(|index: usize| left[index].clone())
        );
    }
}

/// Literal rows and two pairing strategies publish distinct field lists and values.
#[test]
fn rows_and_ordered_pairs_publish_their_written_columns() {
    for (name, columns, expected) in [
        (
            OperatorName::AsOf,
            vec!["origin", "peer"],
            vec![vec![0, 0], vec![2, 2], vec![1, 1], vec![3, 3]],
        ),
        (
            OperatorName::OrderedMatch,
            vec!["origin", "peer"],
            vec![vec![0, 1], vec![2, 3]],
        ),
        (
            OperatorName::Rows,
            vec!["text"],
            vec![vec![1], vec![2], vec![3], vec![4]],
        ),
    ] {
        let kit = Recorder::default();
        let mut work = test_operations::workload(name, 4, kit.clone()).expect("workload binds");
        let NodeTable::Materialized(table) =
            test_worker::execute(&mut work).expect("worker succeeds")
        else {
            panic!("missing {name:?} rows")
        };
        assert!(table.names().eq(columns));
        assert_eq!(table.rows_as_words(), expected, "{name:?}");
        let snapshot = kit.snapshot().expect("closed kernel spans");
        let points = &snapshot.threads[&std::thread::current().id()].points;
        let point = "ryo_operators::kernels::concepts::ordered_sets_binding::service::as_of";
        if name == OperatorName::AsOf {
            assert_eq!(points[point].calls, 1);
            assert_eq!(points[point].outcomes["Succeeded"], 1);
        } else {
            assert!(!points.contains_key(point));
        }
    }
}

#[test]
fn owned_probe_releases_the_right_table_on_refusal_and_success() {
    for prepared in [false, true] {
        let mut work = test_operations::workload(OperatorName::Antijoin, 4, Off).unwrap();
        let mut smaller = test_operations::workload(OperatorName::Antijoin, 2, Off).unwrap();
        let right = smaller.input.tables.pop().unwrap();
        let address = Arc::as_ptr(right.as_ref()).addr();
        let left = work.input.tables[0].clone();
        let expected = left.rows_as_words();
        let kernels = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
        let functions = kernels.selected_functions().clone();
        let mut paired = crate::run::factory::new(
            crate::run_driver::factory::new(
                kernels,
                crate::stops::factory::new(
                    crate::stops::concepts::decision::factory::new(
                        crate::run_factory::evaluation(functions, &Off),
                        crate::stops::concepts::sets::factory::new(Off),
                        Off,
                    ),
                    crate::run_factory::prefix(Off, &work.input.tree),
                    &Off,
                ),
                crate::run_factory::evaluator(Off),
                crate::fact_selection::factory::new(Off, crate::write_policy::factory::new),
                Off,
            ),
            crate::frame_owner::factory::new(
                Store::<true>::default(),
                Off,
                crate::write_policy::factory::new,
            ),
            crate::file_run::factory::new,
        );
        let mut inputs = Inputs::<_, true>::from(work.input);
        let TestFrame { driver, buffers } = paired.split_frame();
        let source = buffers.store.read(&left);
        let node = Index::index(work.plan.as_ref(), work.node);
        let OperatorCall::Antijoin(args) = &node.call else {
            panic!("expected a bound antijoin")
        };
        if prepared {
            let _slot = crate::run::concepts::writers::service_test::prepare(
                buffers,
                WriterSlot::Output(work.node),
                &node.shape,
            );
        }
        let mut frame = Evaluation {
            driver,
            program: &work.plan,
            node: work.node,
            buffers,
            inputs: &mut inputs,
            resources: &mut work.context,
            excluded: None,
            frame_slots: &[const { OnceCell::new() }; 2],
            primary_reader: None,
            rows_in: 0_u64.into(),
            output: NodeTable::Absent,
        };
        let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
        let mark = frame.buffers.scratch.temporaries.len();
        let _prior = PORTS.replace(Some(Vec::new()));
        let result = finish_anti_owned(&worker, &mut frame, node, args, &source, right);
        let trace = PORTS.take().unwrap();
        assert_eq!(trace.first(), Some(&PortCall::Read(address)));
        assert_eq!(trace.last(), Some(&PortCall::Release(address)));
        assert_eq!(
            trace
                .iter()
                .filter(|call| **call == PortCall::Release(address))
                .count(),
            1
        );
        if prepared {
            assert_eq!(result, Ok(()));
            let NodeTable::Materialized(TableHandle::Owned(output)) = &frame.output else {
                panic!("unmatched rows missing")
            };
            assert_eq!(output.rows_as_words(), expected[2..]);
            release_output(&mut frame, mark);
        } else {
            assert_eq!(result, Err(OperatorFault::NotRun));
            assert!(matches!(frame.output, NodeTable::Absent));
            assert_eq!(frame.buffers.scratch.temporaries.len(), mark);
        }
    }
}

#[test]
fn bound_union_keeps_the_first_occurrence_from_two_sources() {
    let mut work = test_operations::workload(OperatorName::Union, 4, Off).unwrap();
    let node = Index::index(work.plan.as_ref(), work.node);
    let step = node.binding.as_deref().unwrap();
    let tables = work.input.tables.clone();
    let sources = [0_usize, 1].map(|index| UnionSource {
        input: index.into(),
        reader: tables[index].reader(),
    });
    let TestFrame { driver, buffers } = work.worker.split_frame();
    let mut frame = Evaluation {
        driver,
        program: &work.plan,
        node: work.node,
        buffers,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: &[const { OnceCell::new() }; 2],
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let mark = frame.buffers.scratch.temporaries.len();
    assert_eq!(
        union(
            &mut crate::kernels::concepts::kernel_execution::interface_test::open(
                &worker, &mut frame
            ),
            node,
            step,
            &sources
        ),
        Err(OperatorFault::NotRun)
    );
    assert!(matches!(frame.output, NodeTable::Absent));
    assert_eq!(frame.buffers.scratch.temporaries.len(), mark);
    let _slot = crate::run::concepts::writers::service_test::prepare(
        frame.buffers,
        WriterSlot::Output(frame.node),
        &node.shape,
    );
    assert_eq!(
        union(
            &mut crate::kernels::concepts::kernel_execution::interface_test::open(
                &worker, &mut frame
            ),
            node,
            step,
            &sources
        ),
        Ok(())
    );
    let NodeTable::Materialized(TableHandle::Owned(output)) = &frame.output else {
        panic!("union missing")
    };
    assert_eq!(output.rows_as_words(), tables[0].rows_as_words());
    release_output(&mut frame, mark);
}

/// Return owned publications to the store before another dispatch can replace them.
fn release_output<D, P, R, const COUNTED: bool>(
    frame: &mut Evaluation<'_, D, Store<COUNTED>, P, R>,
    mark: usize,
) {
    let output = std::mem::replace(&mut frame.output, NodeTable::Absent);
    if let NodeTable::Materialized(TableHandle::Owned(table)) = output {
        frame.buffers.store.release(table);
    }
    release_temporaries(
        &crate::run::concepts::worker_recipe::factory::new(
            Off,
            crate::run::concepts::writers::factory::new(Off),
        ),
        frame.buffers,
        mark,
    );
    assert_eq!(frame.buffers.scratch.temporaries.len(), mark);
}

fn release_temporaries<W, const COUNTED: bool>(
    worker: &W,
    buffers: &mut FileBuffers<Store<COUNTED>>,
    mark: usize,
) where
    W: WorkerRecipeServicePort,
{
    W::Session::from((worker, FrameLoan(&mut *buffers))).release_temporaries(mark.into());
}

fn verify_output<D, P, R>(
    frame: &mut Evaluation<'_, D, Store, P, R>,
    mark: usize,
    expected: &Result<(), OperatorFault>,
) {
    match expected {
        Ok(()) => {
            assert!(matches!(
                frame.output,
                NodeTable::Empty | NodeTable::Materialized(TableHandle::Owned(_))
            ));
            release_output(frame, mark);
        }
        Err(
            OperatorFault::NotRun
            | OperatorFault::Unbound
            | OperatorFault::MissingInput
            | OperatorFault::ShapeMismatch
            | OperatorFault::WrongOperation,
        ) => {
            assert!(matches!(frame.output, NodeTable::Absent));
            assert_eq!(frame.buffers.scratch.temporaries.len(), mark);
        }
        Err(unexpected) => panic!("unhandled ordered-set refusal: {unexpected:?}"),
    }
}

/// Each operation must refuse an absent output slot and succeed on the same prepared frame.
#[test]
fn ordered_operations_require_their_output_slot() {
    for name in [
        OperatorName::Rows,
        OperatorName::Union,
        OperatorName::Intersection,
        OperatorName::Antijoin,
        OperatorName::AsOf,
        OperatorName::OrderedMatch,
    ] {
        let mut work = test_operations::workload(name, 4, Off).expect("ordered operation");
        let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
        let node = Index::index(work.plan.as_ref(), work.node);
        let tables = work.input.tables.clone();
        let shapes = node.source_shapes.iter().collect::<Vec<_>>();
        let step = worker
            .prepare(
                &work.plan,
                work.node,
                &shapes,
                &[],
                &mut work.context.dictionary,
            )
            .expect("bound step");
        let TestFrame { driver, buffers } = work.worker.split_frame();
        let mut frame = Evaluation {
            driver,
            program: &work.plan,
            node: work.node,
            buffers,
            inputs: &mut work.input,
            resources: &mut work.context,
            excluded: None,
            frame_slots: &[const { OnceCell::new() }; 2],
            primary_reader: None,
            rows_in: 0_u64.into(),
            output: NodeTable::Absent,
        };
        check_output_slot(
            &mut crate::kernels::concepts::kernel_execution::interface_test::open(
                &worker, &mut frame,
            ),
            node,
            &step,
            &tables,
            &Err(OperatorFault::NotRun),
        );
        assert!(matches!(frame.output, NodeTable::Absent));
        let _slot = crate::run::concepts::writers::service_test::prepare(
            frame.buffers,
            WriterSlot::Output(frame.node),
            &node.shape,
        );
        check_output_slot(
            &mut crate::kernels::concepts::kernel_execution::interface_test::open(
                &worker, &mut frame,
            ),
            node,
            &step,
            &tables,
            &Ok(()),
        );
        // Each successful publication was checked and returned to the store.
        assert!(matches!(frame.output, NodeTable::Absent));
    }
}

fn check_output_slot<'scope, 'frame, E>(
    execution: &mut E,
    node: &BoundNode,
    step: &PreparedStep,
    tables: &[TestTable],
    expected: &Result<(), OperatorFault>,
) where
    E: KernelExecutionServicePort<'scope, 'frame, Store = Store>,
{
    let mark = execution.frame().buffers.scratch.temporaries.len();
    if let OperatorCall::Rows(_) = node.call {
        assert_eq!(
            <E::Worker as OrderedSetsBindingServicePort>::Session::from((
                execution.worker().set_policy(),
                execution.frame(),
            ))
            .rows(step),
            *expected
        );
        verify_output(execution.frame(), mark, expected);
        return;
    }
    let [left_table, right_table, ..] = tables else {
        panic!("two source tables required")
    };
    let left = left_table.reader();
    let right = right_table.reader();
    if let OperatorCall::Union(_) = &node.call {
        let sources = [
            UnionSource {
                input: 0.into(),
                reader: left,
            },
            UnionSource {
                input: 1.into(),
                reader: right,
            },
        ];
        assert_eq!(union(execution, node, step, &sources), *expected);
        verify_output(execution.frame(), mark, expected);
    } else if let OperatorCall::Intersection(_) = &node.call {
        assert_eq!(
            <E::Worker as OrderedSetsBindingServicePort>::PairSession::from((
                execution.worker().set_policy(),
                (execution.frame(), &left, &right),
            ))
            .membership(step, RowHit::Hit),
            *expected
        );
        verify_output(execution.frame(), mark, expected);
    } else if let OperatorCall::Antijoin(args) = &node.call {
        assert_eq!(
            <E::Worker as OrderedSetsBindingServicePort>::PairSession::from((
                execution.worker().set_policy(),
                (execution.frame(), &left, &right),
            ))
            .finish_antijoin(node, args, RightAccess::Table(right_table)),
            *expected
        );
        verify_output(execution.frame(), mark, expected);
        assert_eq!(
            <E::Worker as OrderedSetsBindingServicePort>::AntiOwnedSession::from((
                execution.worker().set_policy(),
                (execution.frame(), &left),
            ))
            .finish_anti_owned(node, args, right_table.clone()),
            *expected
        );
        verify_output(execution.frame(), mark, expected);
    } else if let OperatorCall::AsOf(args) = &node.call {
        assert_eq!(
            <E::Worker as OrderedSetsBindingServicePort>::AlignedSession::from((
                execution.worker().set_policy(),
                (execution.frame(), &left, &right),
            ))
            .as_of(node, args),
            *expected
        );
        verify_output(execution.frame(), mark, expected);
        assert_eq!(
            <E::Worker as OrderedSetsBindingServicePort>::AlignedSession::from((
                execution.worker().set_policy(),
                (execution.frame(), &left, &right),
            ))
            .run_paired(node),
            *expected
        );
        verify_output(execution.frame(), mark, expected);
    } else if let OperatorCall::OrderedMatch(args) = &node.call {
        assert_eq!(
            <E::Worker as OrderedSetsBindingServicePort>::AlignedSession::from((
                execution.worker().set_policy(),
                (execution.frame(), &left, &right),
            ))
            .ordered_match(node, args),
            *expected
        );
        verify_output(execution.frame(), mark, expected);
    } else {
        panic!("unexpected set workload")
    }
}

/// Prepare one output and keep all reads on the workspace's selected driver.
fn prepared_frame<'a, T, W>(
    work: &'a mut Work<T, W, impl RunServicePort<Store>>,
    slots: &'a [OnceCell<TestTable>; 2],
) -> Evaluation<'a, impl RunDriverServicePort<Store> + 'a, Store, Inputs<T>, Context<W>>
where
    T: TreeReadServicePort,
    W: InternServicePort,
{
    let node = Index::index(work.plan.as_ref(), work.node);
    let TestFrame { driver, buffers } = work.worker.split_frame();
    let _slot = crate::run::concepts::writers::service_test::prepare(
        buffers,
        WriterSlot::Output(work.node),
        &node.shape,
    );
    Evaluation {
        driver,
        program: &work.plan,
        node: work.node,
        buffers,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: slots,
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    }
}

/// A bound operation with the wrong payload must not leave a partial output.
#[test]
fn rows_recover_after_an_unrelated_recipe_is_rejected() {
    let mut work = test_operations::workload(OperatorName::Rows, 4, Off).unwrap();
    let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let step = worker
        .prepare(
            &work.plan,
            work.node,
            &[],
            &[],
            &mut work.context.dictionary,
        )
        .unwrap();
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = prepared_frame(&mut work, &slots);
    let mark = frame.buffers.scratch.temporaries.len();
    check_publication(
        &mut crate::kernels::concepts::kernel_execution::interface_test::open(&worker, &mut frame),
        &step,
    );
    let NodeTable::Materialized(TableHandle::Owned(output)) = &frame.output else {
        panic!("missing recovered rows")
    };
    assert_eq!(output.rows_as_words(), [[1], [2], [3], [4]]);
    release_output(&mut frame, mark);
}

fn check_publication<'scope, 'frame, E>(execution: &mut E, step: &PreparedStep)
where
    E: KernelExecutionServicePort<'scope, 'frame, Store = Store>,
{
    let unrelated = test_operations::workload(OperatorName::Union, 4, Off).unwrap();
    let node = Index::index(unrelated.plan.as_ref(), unrelated.node);
    let foreign = node.binding.as_deref().unwrap();
    let mark = execution.frame().buffers.scratch.temporaries.len();
    assert_eq!(
        <E::Worker as OrderedSetsBindingServicePort>::Session::from((
            execution.worker().set_policy(),
            execution.frame(),
        ))
        .rows(foreign),
        Err(OperatorFault::Unbound)
    );
    verify_output(execution.frame(), mark, &Err(OperatorFault::Unbound));
    assert_eq!(
        <E::Worker as OrderedSetsBindingServicePort>::Session::from((
            execution.worker().set_policy(),
            execution.frame(),
        ))
        .rows(step),
        Ok(())
    );
}

/// Bind a real binary operation that returns the same text column as the row recipe.
fn text_binding(name: OperatorName, output: &Shape) -> PreparedProgram {
    let catalog = crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let mut call = test_operations::calls()
        .into_iter()
        .find(|call| catalog.name(call) == name)
        .expect("catalog operation");
    let selected = OutputColumn {
        name: "text".to_owned().into(),
        column: "text".to_owned().into(),
        side: Side::Left,
    };
    let input = if let OperatorCall::AsOf(args) = &mut call {
        args.output = vec![selected];
        test_operations::schema()
    } else if let OperatorCall::OrderedMatch(args) = &mut call {
        args.output = vec![selected];
        test_operations::schema()
    } else {
        if let OperatorCall::Antijoin(args) = &mut call {
            args.left_on = vec!["text".to_owned().into()];
            args.right_on = args.left_on.clone();
        }
        output.clone()
    };
    let inputs = [PlanInput::Relation(0.into()), PlanInput::Relation(1.into())];
    let table = TestTable::from_rows(&input, &[]);
    let words = crate::kernel_fixture::symbols(Off);
    let dictionary = words.layer(&FrozenDictionary::default());
    let work = test_worker::using_dictionary(
        test_worker::empty_tree(),
        words,
        &[(&call, &inputs)],
        &[input.clone(), input],
        vec![table.clone(), table],
        Off,
        dictionary,
    )
    .expect("binary operation with text output");
    assert_eq!(&work.plan.as_ref()[work.node].shape, output);
    work.plan
}

/// All empty-input operations keep one worker available for the final nonempty publication.
#[test]
fn compatible_text_operations_recover_on_one_prepared_slot() {
    let mut work = test_operations::workload(OperatorName::Rows, 4, Off).unwrap();
    let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let step = worker
        .prepare(
            &work.plan,
            work.node,
            &[],
            &[],
            &mut work.context.dictionary,
        )
        .unwrap();
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = prepared_frame(&mut work, &slots);
    let mark = frame.buffers.scratch.temporaries.len();
    let literal = &frame.program.as_ref()[frame.node];
    {
        let shape = &literal.shape;
        let binding = text_binding(OperatorName::Union, shape);
        let combined = &binding.as_ref()[PlanNodeId::from(0)];
        let merged = combined.binding.as_deref().unwrap();
        let text = TestTable::from_rows(shape, &[]);
        let sources = [0_usize, 1].map(|input| UnionSource {
            input: input.into(),
            reader: text.reader(),
        });
        let mut execution =
            crate::kernels::concepts::kernel_execution::interface_test::open(&worker, &mut frame);
        assert_eq!(
            union(&mut execution, combined, &step, &sources),
            Err(OperatorFault::Unbound)
        );
        assert_eq!(union(&mut execution, combined, merged, &sources), Ok(()));
    }
    check_session(&worker, &mut frame, literal, &step);
    let NodeTable::Materialized(TableHandle::Owned(output)) = &frame.output else {
        panic!("missing literal output")
    };
    assert_eq!(output.rows_as_words(), [[1], [2], [3], [4]]);
    release_output(&mut frame, mark);
}

fn finish_anti_owned<W, D, S, P, R>(
    worker: &W,
    frame: &mut Evaluation<'_, D, S, P, R>,
    node: &BoundNode,
    args: &AntijoinArguments,
    left: &S::Reader<'_>,
    right: S::Table,
) -> Result<(), OperatorFault>
where
    W: OrderedSetsBindingServicePort,
    S: WorkerTablesServicePort,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    W::AntiOwnedSession::from((worker.set_policy(), (frame, left)))
        .finish_anti_owned(node, args, right)
}

fn check_session<W, D, P, R>(
    worker: &W,
    frame: &mut Evaluation<'_, D, Store, P, R>,
    literal: &BoundNode,
    rows: &PreparedStep,
) where
    W: OrderedSetsBindingServicePort,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    let shape = &literal.shape;
    let union = text_binding(OperatorName::Union, shape);
    let intersection = text_binding(OperatorName::Intersection, shape);
    let anti = text_binding(OperatorName::Antijoin, shape);
    let nearest = text_binding(OperatorName::AsOf, shape);
    let matched = text_binding(OperatorName::OrderedMatch, shape);
    let first = PlanNodeId::from(0);
    let combined = &union.as_ref()[first];
    let common = &intersection.as_ref()[first];
    let excluded = &anti.as_ref()[first];
    let near = &nearest.as_ref()[first];
    let pair = &matched.as_ref()[first];
    let args = antijoin_args(excluded);
    let (as_of, ordered) = pair_arguments(near, pair);
    let merged = combined.binding.as_deref().unwrap();
    let membership = common.binding.as_deref().unwrap();
    let text = TestTable::from_rows(shape, &[]);
    let fields = TestTable::from_rows(&test_operations::schema(), &[]);
    let reader = text.reader();
    let source = fields.reader();
    {
        let mut pairs =
            W::PairSession::from((worker.set_policy(), (&mut *frame, &reader, &reader)));
        assert_eq!(
            pairs.membership(rows, RowHit::Hit),
            Err(OperatorFault::Unbound)
        );
        assert_eq!(pairs.membership(membership, RowHit::Hit), Ok(()));
        assert_eq!(
            pairs.finish_antijoin(literal, args, RightAccess::ReaderOnly),
            Err(OperatorFault::MissingInput)
        );
        assert_eq!(
            pairs.finish_antijoin(excluded, args, RightAccess::ReaderOnly),
            Ok(())
        );
    }
    {
        let mut owned = W::AntiOwnedSession::from((worker.set_policy(), (&mut *frame, &reader)));
        assert_eq!(
            owned.finish_anti_owned(literal, args, text.clone()),
            Err(OperatorFault::MissingInput)
        );
        assert_eq!(
            owned.finish_anti_owned(excluded, args, text.clone()),
            Ok(())
        );
    }
    {
        let mut aligned =
            W::AlignedSession::from((worker.set_policy(), (&mut *frame, &source, &source)));
        assert_eq!(
            aligned.as_of(literal, as_of),
            Err(OperatorFault::ShapeMismatch)
        );
        assert_eq!(aligned.as_of(near, as_of), Ok(()));
        assert_eq!(
            aligned.ordered_match(literal, ordered),
            Err(OperatorFault::ShapeMismatch)
        );
        assert_eq!(aligned.ordered_match(pair, ordered), Ok(()));
        assert_eq!(
            aligned.run_paired(literal),
            Err(OperatorFault::WrongOperation)
        );
        assert_eq!(aligned.run_paired(pair), Ok(()));
    }
    let mut service = W::Session::from((worker.set_policy(), frame));
    assert_eq!(service.rows(merged), Err(OperatorFault::Unbound));
    assert_eq!(service.rows(rows), Ok(()));
}

fn union<'scope, 'frame, E>(
    execution: &mut E,
    node: &BoundNode,
    step: &PreparedStep,
    sources: &[UnionSource<<Store as WorkerTablesServicePort>::Reader<'_>>],
) -> Result<(), OperatorFault>
where
    E: KernelExecutionServicePort<'scope, 'frame, Store = Store>,
{
    <E::Worker as OrderedSetsBindingServicePort>::UnionSession::from((
        execution.worker().set_policy(),
        (execution.frame(), sources),
    ))
    .union_many(node, step)
}

// Empty writes release each table before the next operation on this destination.
#[test]
fn one_loan_recovers_after_each_refusal() {
    let bindings = Recorder::default();
    let writes = Recorder::default();
    check(&super::factory::new(
        ScanRecorder {
            scope: "sets",
            events: bindings.clone(),
        },
        crate::run_factory::paired_columns(Off),
        crate::run::concepts::writers::factory::new(Off),
        TracePolicy {
            calls: Arc::default(),
            limit: 2,
            inner: crate::operator_catalog::concepts::output_binding::factory::new(
                writes.clone(),
                BaseWriter::default(),
                RowsWriter::default(),
                UnionWriter::default(),
            ),
        },
    ));
    assert_eq!(
        bindings,
        Calls(
            "ryo_operators::kernels::concepts::ordered_sets_binding::service::bind_sets",
            4
        )
    );
    assert_eq!(
        writes,
        Calls(
            "ryo_operators::operator_catalog::collections::operators::rows::item::run",
            2
        )
    );
}

fn check<W>(worker: &W)
where
    W: OrderedSetsBindingServicePort<Outputs: Debug + PartialEq<Loans>>
        + ObservationServicePort<Kit = ScanRecorder>,
{
    assert_eq!(worker.operation_observer().scope, "sets");
    assert_eq!(worker.outputs(), &Loans(0));
    let mut work = test_operations::workload(OperatorName::Rows, 0, Off).unwrap();
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = prepared_frame(&mut work, &slots);
    let literal = &frame.program.as_ref()[frame.node];
    let rows = literal.binding.as_deref().unwrap();
    let shape = &literal.shape;
    let union = text_binding(OperatorName::Union, shape);
    let intersection = text_binding(OperatorName::Intersection, shape);
    let anti = text_binding(OperatorName::Antijoin, shape);
    let nearest = text_binding(OperatorName::AsOf, shape);
    let matched = text_binding(OperatorName::OrderedMatch, shape);
    let first = PlanNodeId::from(0);
    let combined = &union.as_ref()[first];
    let common = &intersection.as_ref()[first];
    let excluded = &anti.as_ref()[first];
    let near = &nearest.as_ref()[first];
    let pair = &matched.as_ref()[first];
    let args = antijoin_args(excluded);
    let (as_of, ordered) = pair_arguments(near, pair);
    let merged = combined.binding.as_deref().unwrap();
    let membership = common.binding.as_deref().unwrap();
    let text = TestTable::from_rows(shape, &[]);
    let fields = TestTable::from_rows(&test_operations::schema(), &[]);
    let reader = text.reader();
    let source = fields.reader();
    {
        let mut pairs = W::PairSession::from((worker.set_policy(), (&mut frame, &reader, &reader)));
        assert_eq!(pairs.membership(membership, RowHit::Hit), Ok(()));
        assert_eq!(
            pairs.membership(rows, RowHit::Hit),
            Err(OperatorFault::Unbound)
        );
        assert_eq!(pairs.membership(membership, RowHit::Hit), Ok(()));
        assert_eq!(
            pairs.finish_antijoin(excluded, args, RightAccess::ReaderOnly),
            Ok(())
        );
        assert_eq!(
            pairs.finish_antijoin(literal, args, RightAccess::ReaderOnly),
            Err(OperatorFault::MissingInput)
        );
        assert_eq!(
            pairs.finish_antijoin(excluded, args, RightAccess::ReaderOnly),
            Ok(())
        );
    }
    {
        let mut owned = W::AntiOwnedSession::from((worker.set_policy(), (&mut frame, &reader)));
        assert_eq!(
            owned.finish_anti_owned(excluded, args, text.clone()),
            Ok(())
        );
        assert_eq!(
            owned.finish_anti_owned(literal, args, text.clone()),
            Err(OperatorFault::MissingInput)
        );
        assert_eq!(
            owned.finish_anti_owned(excluded, args, text.clone()),
            Ok(())
        );
    }
    {
        let mut aligned =
            W::AlignedSession::from((worker.set_policy(), (&mut frame, &source, &source)));
        assert_eq!(aligned.as_of(near, as_of), Ok(()));
        assert_eq!(
            aligned.as_of(literal, as_of),
            Err(OperatorFault::ShapeMismatch)
        );
        assert_eq!(aligned.as_of(near, as_of), Ok(()));
        assert_eq!(aligned.ordered_match(pair, ordered), Ok(()));
        assert_eq!(
            aligned.ordered_match(literal, ordered),
            Err(OperatorFault::ShapeMismatch)
        );
        assert_eq!(aligned.ordered_match(pair, ordered), Ok(()));
        assert_eq!(aligned.run_paired(pair), Ok(()));
        assert_eq!(
            aligned.run_paired(literal),
            Err(OperatorFault::WrongOperation)
        );
        assert_eq!(aligned.run_paired(pair), Ok(()));
    }
    let mut service = W::Session::from((worker.set_policy(), &mut frame));
    check_rows_recovery(&mut service, rows, merged);
    drop(service);
    assert_eq!(worker.outputs(), &Loans(2));
    assert!(matches!(frame.output, NodeTable::Empty));
}

impl<B: OutputBindingServicePort> OutputBindingServicePort for TracePolicy<B> {
    type OutputPolicy = B::OutputPolicy;
    type Base = B::Base;
    type Rows = B::Rows;
    type Union = B::Union;

    fn output_policy(&self) -> &Self::OutputPolicy {
        assert!(self.calls.fetch_add(1, Ordering::Relaxed) < self.limit);
        self.inner.output_policy()
    }
}

fn antijoin_args(node: &BoundNode) -> &AntijoinArguments {
    let OperatorCall::Antijoin(args) = &node.call else {
        panic!("antijoin arguments")
    };
    args
}

fn pair_arguments<'a>(
    near: &'a BoundNode,
    pair: &'a BoundNode,
) -> (&'a AsOfArguments, &'a OrderedMatchArguments) {
    let OperatorCall::AsOf(as_of) = &near.call else {
        panic!("nearest arguments")
    };
    let OperatorCall::OrderedMatch(ordered) = &pair.call else {
        panic!("ordered arguments")
    };
    (as_of, ordered)
}

fn check_rows_recovery<'scope, 'frame>(
    service: &mut impl OrderedSetsServicePort<'scope, 'frame, Store>,
    rows: &PreparedStep,
    merged: &PreparedStep,
) {
    assert_eq!(service.rows(rows), Ok(()));
    assert_eq!(service.rows(merged), Err(OperatorFault::Unbound));
    assert_eq!(service.rows(rows), Ok(()));
}
