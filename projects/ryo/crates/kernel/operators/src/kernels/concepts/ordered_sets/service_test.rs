//! Verify ordered-pair and set-algebra kernels execute against worker buffers.
use super::interface::OrderedSetsServicePort as _;
use crate::FunctionItems;
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort as _;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort as _;
use crate::kernels::concepts::recipe::types::StepRecipe;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::collections::operators::union::types::UnionSource;
use crate::prepare::service as prepare;
use crate::prepare::types::BoundNode;
use crate::run::concepts::evaluate::interface::WorkerRecipeServicePort as _;
use crate::run::concepts::run_driver::interface::RunDriverServicePort;
use crate::run::concepts::writers::interface::WriterStoreServicePort as _;
use crate::run::interface::FrameAccess as _;
use crate::run::interface::RunServicePort;
use crate::run::types::{TableHandle, WriterSlot};
use crate::stops::service::StopsService;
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
use ryo_table::table::types::RowHit;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::cell::OnceCell;
use std::sync::Arc;
mod paired;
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
        let point = "ryo_operators::kernels::concepts::ordered_sets::service::as_of";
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
        let mut paired = crate::run::factory::new(
            crate::run::concepts::run_driver::factory::new(
                crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off),
                StopsService::new(
                    FunctionItems::all(),
                    crate::builder::prefix(Off, &work.input.tree),
                    Off,
                ),
                crate::run::concepts::evaluate::factory::new(Off),
                Off,
            ),
            Store::<true>::default(),
            Off,
        );
        let mut inputs = Inputs::<_, true>::from(work.input);
        let (driver, buffers) = paired.split_frame();
        let source = buffers.store.read(&left);
        let node = prepare::bound_node(&work.plan, work.node);
        let OperatorCall::Antijoin(args) = &node.call else {
            panic!("expected a bound antijoin")
        };
        if prepared {
            let _slot = buffers.store.ensure_output_slot(
                &mut buffers.scratch,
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
        let worker = crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off);
        let mark = frame.buffers.scratch.temporaries.len();
        let _prior = PORTS.replace(Some(Vec::new()));
        let result = worker
            .execution(&mut frame)
            .ordered_sets()
            .finish_anti_owned(node, args, &source, right);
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
    let node = prepare::bound_node(&work.plan, work.node);
    let step = node.binding.as_deref().unwrap();
    let tables = work.input.tables.clone();
    let sources = [0_usize, 1].map(|index| UnionSource {
        input: index.into(),
        reader: tables[index].reader(),
    });
    let (driver, buffers) = work.worker.split_frame();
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
    let worker = crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off);
    let mark = frame.buffers.scratch.temporaries.len();
    assert_eq!(
        worker
            .execution(&mut frame)
            .ordered_sets()
            .union_many(node, step.as_ref(), &sources),
        Err(OperatorFault::NotRun)
    );
    assert!(matches!(frame.output, NodeTable::Absent));
    assert_eq!(frame.buffers.scratch.temporaries.len(), mark);
    let _slot = frame.buffers.store.ensure_output_slot(
        &mut frame.buffers.scratch,
        WriterSlot::Output(frame.node),
        &node.shape,
    );
    assert_eq!(
        worker
            .execution(&mut frame)
            .ordered_sets()
            .union_many(node, step.as_ref(), &sources),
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
    frame
        .buffers
        .store
        .release_temporaries(&mut frame.buffers.scratch, mark.into());
    assert_eq!(frame.buffers.scratch.temporaries.len(), mark);
}

fn verify_output<D, P, R>(
    frame: &mut Evaluation<'_, D, Store, P, R>,
    mark: usize,
    expected: &Result<(), OperatorFault>,
) {
    if expected.is_ok() {
        assert!(!matches!(frame.output, NodeTable::Absent));
        release_output(frame, mark);
    } else {
        assert!(matches!(frame.output, NodeTable::Absent));
        assert_eq!(frame.buffers.scratch.temporaries.len(), mark);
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
        let worker = crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off);
        let node = prepare::bound_node(&work.plan, work.node);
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
        let (driver, buffers) = work.worker.split_frame();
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
            &mut worker.execution(&mut frame),
            node,
            step.as_ref(),
            &tables,
            &Err(OperatorFault::NotRun),
        );
        assert!(matches!(frame.output, NodeTable::Absent));
        let _slot = frame.buffers.store.ensure_output_slot(
            &mut frame.buffers.scratch,
            WriterSlot::Output(frame.node),
            &node.shape,
        );
        check_output_slot(
            &mut worker.execution(&mut frame),
            node,
            step.as_ref(),
            &tables,
            &Ok(()),
        );
        // Each successful publication was checked and returned to the store.
        assert!(matches!(frame.output, NodeTable::Absent));
    }
}

fn check_output_slot<'scope, 'frame>(
    execution: &mut impl KernelExecutionServicePort<'scope, 'frame, Store = Store>,
    node: &BoundNode,
    step: &StepRecipe,
    tables: &[TestTable],
    expected: &Result<(), OperatorFault>,
) {
    let mark = execution.frame().buffers.scratch.temporaries.len();
    if let OperatorCall::Rows(_) = node.call {
        assert_eq!(execution.ordered_sets().rows(step), *expected);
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
        assert_eq!(
            execution.ordered_sets().union_many(node, step, &sources),
            *expected
        );
        verify_output(execution.frame(), mark, expected);
    } else if let OperatorCall::Intersection(_) = &node.call {
        assert_eq!(
            execution
                .ordered_sets()
                .membership(step, &left, &right, RowHit::Hit),
            *expected
        );
        verify_output(execution.frame(), mark, expected);
    } else if let OperatorCall::Antijoin(args) = &node.call {
        assert_eq!(
            execution
                .ordered_sets()
                .finish_antijoin(node, args, &left, &right, Some(right_table)),
            *expected
        );
        verify_output(execution.frame(), mark, expected);
        assert_eq!(
            execution
                .ordered_sets()
                .finish_anti_owned(node, args, &left, right_table.clone()),
            *expected
        );
        verify_output(execution.frame(), mark, expected);
    } else if let OperatorCall::AsOf(args) = &node.call {
        assert_eq!(
            execution.ordered_sets().as_of(node, args, &left, &right),
            *expected
        );
        verify_output(execution.frame(), mark, expected);
        assert_eq!(
            execution.ordered_sets().run_paired(node, &left, &right),
            *expected
        );
        verify_output(execution.frame(), mark, expected);
    } else if let OperatorCall::OrderedMatch(args) = &node.call {
        assert_eq!(
            execution
                .ordered_sets()
                .ordered_match(node, args, &left, &right),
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
    let node = prepare::bound_node(&work.plan, work.node);
    let (driver, buffers) = work.worker.split_frame();
    let _slot = buffers.store.ensure_output_slot(
        &mut buffers.scratch,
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
    let worker = crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off);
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
    check(&mut worker.execution(&mut frame), step.as_ref());
    let NodeTable::Materialized(TableHandle::Owned(output)) = &frame.output else {
        panic!("missing recovered rows")
    };
    assert_eq!(output.rows_as_words(), [[1], [2], [3], [4]]);
    release_output(&mut frame, mark);
}

fn check<'scope, 'frame>(
    execution: &mut impl KernelExecutionServicePort<'scope, 'frame, Store = Store>,
    step: &StepRecipe,
) {
    let unrelated = test_operations::workload(OperatorName::Union, 4, Off).unwrap();
    let node = prepare::bound_node(&unrelated.plan, unrelated.node);
    let foreign = node.binding.as_deref().unwrap().as_ref();
    let mark = execution.frame().buffers.scratch.temporaries.len();
    assert_eq!(
        execution.ordered_sets().rows(foreign),
        Err(OperatorFault::Unbound)
    );
    verify_output(execution.frame(), mark, &Err(OperatorFault::Unbound));
    assert_eq!(execution.ordered_sets().rows(step), Ok(()));
}
