//! Partitioned walks and delivery of a real result larger than the former cell chunk.
#![cfg(test)]
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexServicePort as _;
use crate::kernels::concepts::graph_read_binding::interface_test as graph_reads;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::seeded_projection::interface::SeededProjectionServicePort as _;
use crate::kernels::concepts::selection_access::schema::{SeedCandidate, SeededTarget};
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch};
use crate::kernels::types::SelectionPolicies;
use crate::operator_catalog::concepts::operator_bindings;
use crate::operator_catalog::concepts::select_execution::schema::{SeedJoin, SeedProjection};
use crate::run::service_test::graphs::test;
use crate::test_tables::{PORTS, PortCall, Store};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    run::types::NodeTable, test_worker,
};
use instrumentation::Off;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

const ORIGINAL: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/closure/test.rs";
#[test]
fn succeeds() -> Result<(), OperatorFault> {
    for (label, edges, expected) in [
        (
            "each_reached_vertex_is_one_row_after_its_key_and_source",
            vec![[1, 3, 10], [1, 4, 10]],
            vec![vec![10, 1, 3], vec![10, 1, 4]],
        ),
        (
            "each_partition_answers_under_its_own_key",
            vec![[1, 3, 10], [2, 5, 11]],
            vec![vec![10, 1, 3], vec![11, 2, 5]],
        ),
        ("no_partition_answers_no_row", vec![], vec![]),
    ] {
        let mut rows = test::complete(&edges, true)?;
        rows.sort();
        crate::cases::check(ORIGINAL, label, &expected, &rows);
    }
    let edges = test::chains(20, 40);
    let mut work = test::joined(&edges, &edges, false, false)?;
    let NodeTable::Materialized(result) = test_worker::execute(&mut work)? else {
        return Err(OperatorFault::NotRun);
    };
    let expected: Vec<_> = edges
        .iter()
        .flat_map(|&[from, _, _]| {
            ((from + 1)..=(from / 41 * 41 + 40)).map(move |to| vec![from, to])
        })
        .collect();
    let actual = result.rows_as_words();
    // The single consumer must not also run the full closure.
    assert_eq!(u64::from(work.worker.counts().step_runs), 1);
    assert_eq!(expected, actual);
    crate::cases::check(
        ORIGINAL,
        "a_seeded_closure_answers_every_row_past_a_chunk",
        &16_400,
        &actual.len(),
    );
    Ok(())
}

/// A seeded walk must return its physical writer on a refusal after opening it.
#[test]
fn a_refused_seed_walk_recycles_its_writer() -> Result<(), OperatorFault> {
    let mut work = test::joined(&[[3, 7, 1]], &[[3, 0, 0]], false, false)?;
    let node = &work.plan.as_ref().nodes[1];
    let OperatorCall::Select(args) = &node.call else {
        panic!("expected select");
    };
    let shapes = node.source_shapes.iter().collect::<Vec<_>>();
    let kernel_words = crate::kernel_fixture::symbols(Off);
    let kernels = crate::kernels::factory::new::<Store, _, _, _>(
        Off,
        crate::kernels::concepts::recipe_binding::factory::new(
            &crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off),
            crate::compare::factory::new(crate::run_factory::native_evaluation(&Off), Off),
            crate::compare::concepts::binding::factory::new(Off, kernel_words.clone()),
            Off,
            SelectionPolicies {
                planner: crate::operator_catalog::concepts::select_execution::factory::new(Off),
                access: crate::kernels::concepts::selection_access::factory::new(Off),
            },
            crate::kernels::concepts::select_uniqueness::factory::new(Off),
        ),
        crate::run_factory::execution(Off, kernel_words),
    );
    let prepared = kernels.prepare(
        &work.plan,
        1.into(),
        &shapes,
        &[],
        &mut work.context.dictionary,
    )?;
    let BoundOperation::Select(_) = &prepared.as_ref().data else {
        panic!("expected select binding");
    };
    let plan = Option::<SeedProjection<'_>>::from(SeedJoin(&prepared, args))
        .expect("an unpartitioned seeded join");
    let target = Option::<SeededTarget<'_>>::from(SeedCandidate(
        &work.plan,
        node,
        SeedJoin(&prepared, args),
    ))
    .expect("eligible single-consumer closure");
    assert_eq!(target.closure_id, 0.into());
    assert_eq!(target.projection.key, plan.key);
    assert_eq!(target.projection.residual, plan.residual);
    let mut graph = GraphScratch::default();
    let mut store = Store::<true>::default();
    let driver = work.input.tables[0].reader();
    let edge = work.input.tables[1].reader();
    let edge_shape = &work.plan.as_ref().nodes[0].source_shapes[0];
    let source = "parent".to_owned().into();
    let destination = "child".to_owned().into();
    let partition = ["ordinal".to_owned().into()];
    let mut reused = None;
    for keys in [partition.as_slice(), &[]] {
        let columns = graph_reads::index(&graph_reads::worker(), &edge, &mut graph).index_graph(
            Endpoints {
                start: &source,
                end: &destination,
            },
            keys,
            edge_shape,
            Destinations::Reachable,
        )?;
        let writer = store.write(&node.shape, 1.into());
        let _old = PORTS.replace(Some(vec![]));
        let result = crate::kernels::concepts::seeded_projection::service_test::open(
            &crate::kernels::concepts::seeded_projection::factory::new(Off),
            &driver,
            &graph_reads::worker(),
            &columns,
            &mut graph,
            &mut store,
            writer,
        )
        .project_seed(&target.projection);
        let trace = PORTS.take().expect("observed store calls");
        if keys.is_empty() {
            let output = result?;
            assert_eq!(output.rows_as_words(), [[3, 7]]);
            assert_eq!(Some(std::sync::Arc::as_ptr(output.as_ref()).addr()), reused);
            assert_eq!(store.pooled_tables(), 0);
            assert_eq!(trace, vec![]);
        } else {
            assert!(matches!(result, Err(OperatorFault::ShapeMismatch)));
            let [PortCall::Release(id)] = trace.as_slice() else {
                panic!("expected release: {trace:?}");
            };
            reused = Some(*id);
            assert_eq!(store.pooled_tables(), 1);
        }
    }
    Ok(())
}
