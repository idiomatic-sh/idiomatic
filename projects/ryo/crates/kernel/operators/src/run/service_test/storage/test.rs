//! Verify first-row identity and hosted table ownership through actual consumers.
#![cfg(test)]
use crate::file_run::interface::FileSessionServicePort as _;
use crate::frame_owner::interface::FrameOwnerServicePort as _;
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use crate::run::concepts::row_groups::schema::{DistinctRows, DistinctSlot, GroupHash};
use crate::run::concepts::row_groups::service_test as grouping;
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;
use ryo_table::column_read::interface::ColumnReadServicePort as _;

use crate::run::constants::{
    SOFT_CAP_GRAPH, SOFT_CAP_LINES, SOFT_CAP_NUMBERS, SOFT_CAP_SPELLING_BYTES,
};
use crate::run::interface::RunServicePort as _;
use crate::test_dispatch::Proceed;
use crate::test_tables::{PORTS, PortCall, Store, TestTable};
use crate::test_worker::Inputs;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    cases, compare::types::Comparator, compare::types::PlanExpression,
    compare::types::RowComparison, operator_catalog::errors::OperatorFault,
    operator_catalog::types::OperatorCall, operator_catalog::types::UnionArguments,
    prepare::types::PlanInput, prepare::types::TreeForm, prepare::types::TreeInput,
    run::types::NativeExtent, run::types::NodeTable, test_dispatch, test_streams,
    test_worker as run_factory, test_worker,
};
use instrumentation::Off;
use rustc_hash::FxHasher;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::types::RowBuffer;
use ryo_table::table::types::{CellKind, Count, RowHit, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use std::hash::Hasher as _;
use std::sync::Arc;

const SET: &str =
    "crates/ryo/crates/operators/src/domain/physical_plan/types/row_set/value_test.rs";
const BUFFERS: &str =
    "crates/ryo/crates/operators/src/domain/physical_plan/types/file_buffers/value_test.rs";

#[test]
fn distinct_projection() {
    let distinct = test_streams::project(&["0"]);
    let evaluate = |words: &[u64]| {
        let stored = words.iter().map(std::slice::from_ref).collect::<Vec<_>>();
        test_dispatch::hosted_rowset(&distinct, &[(1, &stored)]).unwrap()
    };
    cases::check(
        SET,
        "a_repeated_row_is_not_kept_twice",
        &vec![vec![4]],
        &evaluate(&[4, 4, 4]),
    );
    cases::check(
        SET,
        "first_rows_keep_their_order",
        &vec![vec![3], vec![1], vec![2]],
        &evaluate(&[3, 1, 3, 2, 1]),
    );
    let input = (0..1_000).map(|n| n % 600).collect::<Vec<u64>>();
    let expected = (0..600).map(|n| vec![n]).collect();
    cases::check(
        SET,
        "a_distinct_keeps_each_first_row_and_no_link",
        &expected,
        &evaluate(&input),
    );
}

#[test]
fn collision_keeps_both_rows() {
    // Cancel the actual FxHasher prefix contribution in the second cell, on either word size.
    #[cfg(target_pointer_width = "64")]
    let correction = 0_u64.wrapping_sub(0xf135_7aea_2e62_a9c5);
    #[cfg(target_pointer_width = "32")]
    let correction = u64::from(0_u32.wrapping_sub(0x93d7_65dd_u32.wrapping_pow(2)));
    let different = [1, correction];
    let hash = |row: [u64; 2]| {
        let mut hasher = FxHasher::default();
        for cell in row {
            hasher.write_u64(cell);
        }
        hasher.finish()
    };
    assert_eq!(
        hash([0, 0]),
        hash(different),
        "fixture must collide on the actual table hash"
    );
    let input: &[&[u64]] = &[&[0, 0], &different, &different, &[0, 0]];
    cases::check(
        SET,
        "equal_hash_unequal_rows_are_both_kept",
        &vec![vec![0, 0], different.to_vec()],
        &test_dispatch::hosted_rowset(&test_streams::project(&["0", "1"]), &[(2, input)]).unwrap(),
    );
}

#[test]
fn stored_side() {
    let shape = test_dispatch::numeric_shape(1);
    let stored = TestTable::from_rows(&shape, &[&[5], &[6], &[5], &[7]]);
    let asked = TestTable::from_rows(&shape, &[&[5], &[6], &[7], &[8]]);
    let stored_read = stored.reader();
    let left = [stored_read.column(0.into())];
    let asked_read = asked.reader();
    let right = [asked_read.column(0.into())];
    let mut keys = DistinctRows::default();
    let mut retained = RowBuffer::default();
    let groups = crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default());
    let projected = grouping::project_keys(&groups, &left);
    let selected = projected.first_rows(&mut keys, (0..4_u32).map(Into::into), &mut retained);
    assert_eq!(selected.len(), 3);
    let answers = [0_u32, 1, 2, 3]
        .map(|n| projected.membership(&keys, right.iter().map(|column| column.at(n.into()))));
    cases::check(
        SET,
        "a_built_side_holds_each_of_its_rows",
        &(
            vec![0, 1, 3],
            [RowHit::Hit, RowHit::Hit, RowHit::Hit, RowHit::Miss],
        ),
        &(retained.0.into_iter().map(u32::from).collect(), answers),
    );
}

#[test]
fn retained_order() {
    let input: &[&[u64]] = &[&[1], &[2], &[3], &[2]];
    cases::check(
        BUFFERS,
        "retaining_every_row_keeps_every_row_in_order",
        &vec![vec![1], vec![2], vec![3], vec![2]],
        &test_dispatch::hosted_rowset(&test_streams::all_selected(), &[(1, input)]).unwrap(),
    );
    let predicate = PlanExpression::Compare(RowComparison {
        comparator: Comparator::NotEqual,
        left: Box::new(test_streams::column("0")),
        right: Box::new(PlanExpression::Literal(test_streams::number(2))),
    });
    cases::check(
        BUFFERS,
        "retaining_drops_the_rows_it_does_not_keep_and_keeps_the_others_in_order",
        &vec![vec![1], vec![3]],
        &test_dispatch::hosted_rowset(&test_streams::select(predicate), &[(1, input)]).unwrap(),
    );
}

/// Reading a native input of a project uses two worker-local prepared shapes;
/// the intermediate table returns to the pool as soon as its kernel returns.
#[test]
fn native_projection_prepares_once_and_recycles_its_temporary() -> Result<(), OperatorFault> {
    let keys = [0.into(), 1.into()];
    let source = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxChild,
        slot: 0.into(),
        form: TreeForm::Edges,
        columns: &keys,
    });
    let shape = test_dispatch::numeric_shape(2);
    let mut work = run_factory::restore_graph(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(&test_streams::project(&["1"]), &[source])],
        &[shape],
        vec![],
        Off,
    )?;
    let _ids = crate::test_probes::hierarchy(&mut work.input.tree);
    let mut inputs = Inputs::<_, true>::from(work.input);
    let mut worker = test_dispatch::traced(&work.worker, Off);
    for (extent, prepares) in [(NativeExtent::Own, 2), (NativeExtent::Whole, 0)] {
        inputs.extent = extent;
        let _previous = PORTS.replace(Some(vec![]));
        let result = worker.file()(&mut inputs, &mut work.context).run(&work.plan, work.node);
        let trace = PORTS.take().expect("started physical port trace");
        result?;
        let NodeTable::Materialized(output) = worker.table(work.node) else {
            panic!("missing projected children")
        };
        assert_eq!(output.rows_as_words(), [[1], [2], [3]]);
        let released: Vec<_> = trace.iter().filter_map(released_address).collect();
        assert_eq!(released.len(), 1, "{trace:?}");
        assert!(
            trace.contains(&PortCall::Read(released[0])),
            "temporary was never read"
        );
        assert_ne!(released[0], Arc::as_ptr(output.as_ref()).addr());
        assert_eq!(
            trace
                .iter()
                .filter(|call| **call == PortCall::Prepare)
                .count(),
            prepares
        );
        assert_eq!(worker.as_ref().pooled_tables(), 1);
        drop(output);
        worker.ended();
    }
    Ok(())
}

/// The first output column can already contain a word when a later column faults.
/// A rejected native projection returns one clean, still-reusable table per attempt.
#[test]
fn failed_native_projection_returns_its_partial_writer() -> Result<(), OperatorFault> {
    let projection = [0.into(), 1.into()];
    let input = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        slot: 0.into(),
        form: TreeForm::Elements,
        catalog: Relation::SyntaxTree,
        columns: &projection,
    });
    let mut work = test_worker::restore_graph(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(&OperatorCall::Base(0.into()), &[input])],
        &[test_dispatch::numeric_shape(2)],
        vec![],
        Off,
    )?;
    let _ids = crate::test_probes::hierarchy(&mut work.input.tree);
    work.input.extent = NativeExtent::Whole;
    work.input.grammar_kinds = TestTable::vocabulary([]);
    let mut inputs = Inputs::<_, true>::from(work.input);
    let mut worker = test_dispatch::traced(&work.worker, Off);
    for prepares in [1, 0] {
        let _old = PORTS.replace(Some(vec![]));
        let outcome = worker.file()(&mut inputs, &mut work.context).run(&work.plan, work.node);
        let trace = PORTS.take().expect("started table trace");
        assert_eq!(outcome, Err(OperatorFault::Unbound));
        assert!(matches!(worker.table(work.node), NodeTable::Absent));
        assert_eq!(worker.as_ref().pooled_tables(), 1);
        assert_eq!(
            trace
                .iter()
                .filter(|call| matches!(call, PortCall::Release(_)))
                .count(),
            1
        );
        assert_eq!(
            trace
                .iter()
                .filter(|call| **call == PortCall::Prepare)
                .count(),
            prepares
        );
    }
    Ok(())
}
/// A frame-gated Project reads the same opened Base relation for both its
/// emptiness decision and its projected rows. Empty input never invokes Project.
#[test]
fn frame_gate_and_project_share_the_actual_input_reader() -> Result<(), OperatorFault> {
    let shape = test_dispatch::numeric_shape(1);
    for probe_before_frame in [false, true] {
        for rows in [vec![], vec![&[3_u64][..], &[7][..], &[3][..]]] {
            let source = TestTable::from_rows(&shape, &rows);
            let address = Arc::as_ptr(source.as_ref()).addr();
            let mut work = test_worker::restore_graph(
                run_factory::empty_tree(),
                crate::kernel_fixture::symbols(Off),
                &[
                    (
                        &OperatorCall::Base(0.into()),
                        &[PlanInput::Relation(0.into())],
                    ),
                    (&test_streams::project(&["0"]), &[PlanInput::Node(0.into())]),
                ],
                std::slice::from_ref(&shape),
                vec![source],
                Off,
            )?;
            let mut inputs = Inputs::<_, true>::from(work.input);
            let mut worker = test_dispatch::traced(&work.worker, Off);
            let _previous = PORTS.replace(Some(Vec::new()));
            let kernels = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
            let stops = Proceed(
                run_factory::prefix(Off, &run_factory::empty_tree()),
                kernels.selected_functions().clone(),
            );
            let mut alternate = crate::run::factory::new(
                crate::run_driver::factory::new(
                    kernels,
                    stops,
                    run_factory::evaluator(Off),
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
            let (result, table, producer) = if probe_before_frame {
                let result =
                    worker.file()(&mut inputs, &mut work.context).run(&work.plan, work.node);
                (result, worker.table(work.node), worker.table(0.into()))
            } else {
                let result =
                    alternate.file()(&mut inputs, &mut work.context).run(&work.plan, work.node);
                (
                    result,
                    alternate.table(work.node),
                    alternate.table(0.into()),
                )
            };
            let trace = PORTS.take().expect("started gated worker trace");
            result?;
            match table {
                NodeTable::Empty => assert_eq!(rows.len(), 0),
                NodeTable::Materialized(output) => assert_eq!(output.rows_as_words(), [[3], [7]]),
                NodeTable::Absent => panic!("no gated result"),
            }
            assert!(matches!(producer, NodeTable::Absent));
            assert_eq!(
                trace
                    .iter()
                    .filter(|call| **call == PortCall::Read(address))
                    .count(),
                1,
                "{trace:?}"
            );
            assert!(!trace.contains(&PortCall::Cell(address)));
        }
    }
    Ok(())
}

/// The right input runs a nested kernel after Union has opened its native left
/// input. Its temporary returns first while the outer reader remains live.
#[test]
fn nested_native_inputs_return_to_their_own_frames() -> Result<(), OperatorFault> {
    let columns = [0.into(), 1.into()];
    let source = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxChild,
        slot: 0.into(),
        form: TreeForm::Edges,
        columns: &columns,
    });
    let combination = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let mut work = test_worker::restore_graph(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (&test_streams::project(&["0", "1"]), &[source]),
            (&combination, &[source, PlanInput::Node(0.into())]),
        ],
        &[test_dispatch::numeric_shape(2)],
        vec![],
        Off,
    )?;
    let _ids = crate::test_probes::hierarchy(&mut work.input.tree);
    work.input.extent = NativeExtent::Whole;
    let mut inputs = Inputs::<_, true>::from(work.input);
    let mut worker = test_dispatch::traced(&work.worker, Off);
    let _old = PORTS.replace(Some(vec![]));
    let result = worker.file()(&mut inputs, &mut work.context).run(&work.plan, work.node);
    let calls = PORTS.take().expect("opened nested physical trace");
    result?;
    let NodeTable::Materialized(output) = worker.table(work.node) else {
        panic!("missing combined edges")
    };
    assert_eq!(output.rows_as_words(), [[0, 1], [0, 2], [1, 3]]);
    let releases = calls
        .iter()
        .filter_map(released_address)
        .collect::<Vec<_>>();
    let [inner, outer] = releases.as_slice() else {
        panic!("expected two temporary releases: {calls:?}")
    };
    assert_ne!(inner, outer);
    let outer_read = calls
        .iter()
        .position(|call| *call == PortCall::Read(*outer))
        .expect("outer read");
    let inner_read = calls
        .iter()
        .position(|call| *call == PortCall::Read(*inner))
        .expect("inner read");
    assert!(outer_read < inner_read, "{calls:?}");
    assert_eq!(worker.frame().scratch.temporaries.len(), 0);
    assert_eq!(worker.as_ref().pooled_tables(), 1);
    Ok(())
}

/// Storage recycled during this trace, in observed release order.
fn released_address(call: &PortCall) -> Option<usize> {
    if let PortCall::Release(id) = call {
        Some(*id)
    } else {
        None
    }
}

#[test]
fn file_end_bounds_graph_partition_buffers_and_keeps_small_allocations() {
    let mut worker = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    for size in [8, SOFT_CAP_GRAPH, SOFT_CAP_GRAPH + 1, SOFT_CAP_GRAPH * 4, 8] {
        let graph = &mut worker.lend().0.scratch.graph;
        graph.edges.partition_columns.clear();
        graph.partition_kinds.clear();
        graph.edges.partition_columns.reserve_exact(size);
        graph.partition_kinds.reserve_exact(size);
        graph.edges.partition_columns.resize(size, 0.into());
        graph.partition_kinds.resize(size, CellKind::Number);
        let positions = graph.edges.partition_columns.as_ptr();
        let kinds = graph.partition_kinds.as_ptr();
        let before = (
            graph.edges.partition_columns.capacity(),
            graph.partition_kinds.capacity(),
        );
        worker.ended();
        let retained = &worker.view().0.scratch.graph;
        let after = (
            retained.edges.partition_columns.capacity(),
            retained.partition_kinds.capacity(),
        );
        if size > SOFT_CAP_GRAPH {
            assert_eq!(retained.edges.partition_columns, []);
            assert_eq!(retained.partition_kinds, []);
            assert!(
                after.0 <= SOFT_CAP_GRAPH && after.1 <= SOFT_CAP_GRAPH,
                "retained {after:?} for {size} partition columns"
            );
        } else {
            assert_eq!(after, before);
            assert_eq!(retained.edges.partition_columns.as_ptr(), positions);
            assert_eq!(retained.partition_kinds.as_ptr(), kinds);
        }
    }
}

#[test]
fn ended_shrinks_oversized_scratch_buffers_and_preserves_subsequent_use() {
    let mut worker = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    {
        let state = &mut worker.lend().0.scratch;
        state.lines.resize(SOFT_CAP_LINES * 4, Count::from(0_usize));
        state.spelling.0.resize(SOFT_CAP_SPELLING_BYTES * 4, b'a');
        state
            .numbers
            .0
            .resize(SOFT_CAP_NUMBERS * 4, RowNumber::from(0_u32));
        state
            .graph
            .reached_rows
            .resize(SOFT_CAP_GRAPH * 4, RowNumber::from(0_u32));
        state.projected.slots.resize(
            32_768_usize,
            DistinctSlot {
                epoch: 1_u32,
                row: RowNumber::from(0_u32),
                hash: GroupHash(0_u64),
            },
        );
        state.projected.len = 1_usize;
    }
    worker.ended();
    let state = &worker.view().0.scratch;
    assert!(state.lines.capacity() <= SOFT_CAP_LINES);
    assert!(state.spelling.0.capacity() <= SOFT_CAP_SPELLING_BYTES);
    assert!(state.numbers.0.capacity() <= SOFT_CAP_NUMBERS);
    assert!(state.graph.reached_rows.capacity() <= SOFT_CAP_GRAPH);
    assert!(state.projected.slots.is_empty());
    assert_eq!(state.projected.len, 0_usize);
}

#[test]
fn retained_projection_starts_fresh_in_the_next_file() {
    let mut worker = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    let groups = crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default());
    let shape = test_dispatch::numeric_shape(1);
    let table = TestTable::from_rows(&shape, &[&[5], &[5], &[6]]);
    let reader = table.reader();
    let columns = [reader.column(0.into())];
    let projection = grouping::project_keys(&groups, &columns);
    let mut rows = RowBuffer::default();
    let [first, second, third] = [0, 1, 2].map(RowNumber::from);
    assert_eq!(
        projection.first_rows(
            &mut worker.lend().0.scratch.projected,
            [first, second, third].into_iter(),
            &mut rows
        ),
        [first, third]
    );
    let capacity = worker.view().0.scratch.projected.slots.capacity();
    worker.ended();
    assert_eq!(worker.view().0.scratch.projected.slots.capacity(), capacity);
    assert_eq!(
        projection.first_rows(
            &mut worker.lend().0.scratch.projected,
            [third, second, first].into_iter(),
            &mut rows
        ),
        [third, second]
    );
}
