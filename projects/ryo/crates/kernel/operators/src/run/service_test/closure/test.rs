//! Partitioned walks and delivery of a real result larger than the former cell chunk.
#![cfg(test)]
use crate::kernels::concepts::graph_index::interface::GraphIndexServicePort as _;
use crate::run::service_test::graphs::test::{chains, complete, joined};
use crate::{NodeTable, OperatorFault, test_worker};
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
        let mut rows = complete(&edges, true)?;
        rows.sort();
        crate::cases::check(ORIGINAL, label, &expected, &rows);
    }
    let edges = chains(20, 40);
    let mut work = joined(&edges, &edges, false, false)?;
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
    use crate::kernels::concepts::binding::interface::KernelPrepare as _;
    use crate::kernels::concepts::recipe::types::BoundOperation;
    use crate::kernels::concepts::select::service::seeded_closure;
    use crate::kernels::concepts::traversal::service::graph_fault;
    use crate::kernels::schema::{Endpoints, GraphScratch};
    use crate::kernels::service::KernelsService;
    use crate::operator_catalog::concepts::select_execution::service as seed;
    use crate::test_tables::{PORTS, PortCall, Store};
    use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
    let mut work = joined(&[[3, 7, 1]], &[[3, 0, 0]], false, false)?;
    let node = &work.plan.as_ref().nodes[1];
    let crate::OperatorCall::Select(args) = &node.call else {
        panic!("expected select");
    };
    let shapes = node.source_shapes.iter().collect::<Vec<_>>();
    let kernels = KernelsService::new(
        &crate::OperatorCatalogService::new(crate::OperatorItems::all(), instrumentation::Off),
        crate::CompareService::new(crate::FunctionItems::all(), instrumentation::Off),
        ryo_symbols::factory::new(instrumentation::Off),
        instrumentation::Off,
    );
    let prepared = kernels.prepare(
        &work.plan,
        1.into(),
        &shapes,
        &[],
        &mut work.context.dictionary,
    )?;
    let BoundOperation::Select(selection) = &prepared.as_ref().data else {
        panic!("expected select binding");
    };
    let plan = seed::seed_projection(selection, args).expect("an unpartitioned seeded join");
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
        let target = edge
            .index_graph(
                &mut graph,
                Endpoints {
                    start: &source,
                    end: &destination,
                },
                keys,
                edge_shape,
                crate::kernels::schema::Destinations::Reachable,
            )
            .map_err(graph_fault)?;
        let writer = store.write(&node.shape, 1.into());
        let _old = PORTS.replace(Some(vec![]));
        let result = seeded_closure(&plan, &driver, &target, &mut graph, &mut store, writer);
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
