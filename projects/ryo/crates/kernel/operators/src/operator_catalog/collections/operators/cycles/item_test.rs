//! Original graph behavior through borrowed table columns and a real table writer.
use crate::kernels::concepts::graph_index::interface::GraphIndexServicePort as _;
use crate::kernels::concepts::graph_output::interface::GraphOutputServicePort as _;
use crate::kernels::schema::GraphScratch;
use crate::operator_catalog::collections::operators::interface::OperatorsItem as _;
use crate::test_tables::{TestTable, TestWriter};
use ryo_table::{
    table::{
        schema::Shape,
        types::{CellKind, ShapeColumn},
    },
    table_write::interface::TableWriteServicePort as _,
};

/// Build the input schema in the order used by the source control.
fn shape() -> Shape {
    ["from", "to"]
        .map(|name| ShapeColumn {
            name: name.to_owned().into(),
            kind: CellKind::Number,
        })
        .to_vec()
        .into()
}

/// The original source and destination columns.
fn arguments() -> crate::CyclesArguments {
    crate::CyclesArguments {
        edges: 0.into(),
        source: "from".to_owned().into(),
        destination: "to".to_owned().into(),
    }
}

#[test]
fn a_ring_and_a_self_loop_are_cycles_and_a_node_only_reached_is_not() {
    let input = shape();
    let edges = TestTable::from_rows(
        &input,
        &[
            &[1, 2],
            &[2, 1],
            &[2, 7],
            &[3, 4],
            &[4, 5],
            &[5, 3],
            &[6, 6],
            &[2, 1],
        ],
    );
    let mut output = TestWriter::new(&input);
    let mut scratch = GraphScratch::default();
    let args = arguments();
    assert_eq!(
        edges
            .reader()
            .component_edges(
                crate::kernels::schema::Endpoints {
                    start: &args.source,
                    end: &args.destination,
                },
                &input
            )
            .and_then(|endpoints| output.emit_components(&mut scratch.components, endpoints))
            .map_err(crate::kernels::concepts::traversal::service::graph_fault),
        Ok(())
    );
    assert_eq!(
        output.finish().rows_as_words(),
        [[1, 1], [2, 2], [3, 3], [4, 4], [5, 5], [6, 6]]
    );
    let empty = TestTable::from_rows(&input, &[]);
    let mut reused = TestWriter::new(&input);
    assert_eq!(
        empty
            .reader()
            .component_edges(
                crate::kernels::schema::Endpoints {
                    start: &args.source,
                    end: &args.destination,
                },
                &input
            )
            .and_then(|endpoints| reused.emit_components(&mut scratch.components, endpoints))
            .map_err(crate::kernels::concepts::traversal::service::graph_fault),
        Ok(())
    );
    assert_eq!(reused.finish().rows_as_words(), Vec::<Vec<u64>>::new());
}

#[test]
fn mismatched_endpoints_refuse_before_output() {
    let input: Shape = vec![
        ShapeColumn {
            name: "from".to_owned().into(),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: "to".to_owned().into(),
            kind: CellKind::File,
        },
    ]
    .into();
    let edges = TestTable::from_rows(&input, &[&[1, 1]]);
    let mut output = TestWriter::new(&input);
    let args = arguments();
    assert_eq!(
        edges
            .reader()
            .component_edges(
                crate::kernels::schema::Endpoints {
                    start: &args.source,
                    end: &args.destination,
                },
                &input
            )
            .and_then(|endpoints| output
                .emit_components(&mut GraphScratch::default().components, endpoints))
            .map_err(crate::kernels::concepts::traversal::service::graph_fault),
        Err(crate::OperatorFault::ShapeMismatch)
    );
    assert_eq!(output.finish().rows_as_words(), Vec::<Vec<u64>>::new());
}

const EXECUTION: &str =
    "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/cycles/test.rs";

#[test]
fn cycles_succeeds() {
    use crate::test_worker::{execute, restore};
    type Example = (&'static str, &'static [&'static [u64]], &'static [[u64; 2]]);
    let examples: &[Example] = &[
        (
            "a_row_for_each_node_that_is_on_a_cycle",
            &[&[1, 2], &[2, 1], &[2, 3]],
            &[[1, 1], [2, 2]],
        ),
        (
            "a_ring_and_a_self_loop_are_cycles_and_a_node_only_reached_is_not",
            &[
                &[1, 2],
                &[2, 1],
                &[2, 7],
                &[3, 4],
                &[4, 5],
                &[5, 3],
                &[6, 6],
            ],
            &[[1, 1], [2, 2], [3, 3], [4, 4], [5, 5], [6, 6]],
        ),
        (
            "a_path_that_does_not_return_is_no_cycle",
            &[&[1, 2], &[2, 3], &[1, 3]],
            &[],
        ),
    ];
    for &(name, edges, expected) in examples {
        let shape = shape();
        let mut work = restore(
            crate::builder::empty_tree(),
            ryo_symbols::factory::new(instrumentation::Off),
            &crate::OperatorCall::Cycles(arguments()),
            [crate::PlanInput::Hosted(0.into())],
            std::slice::from_ref(&shape),
            vec![],
            instrumentation::Off,
        )
        .expect("valid hosted graph");
        work.input.hosted.push(TestTable::from_rows(&shape, edges));
        let rows = match execute(&mut work).expect("hosted cycles") {
            crate::NodeTable::Materialized(table) => table.rows_as_words(),
            crate::NodeTable::Empty => vec![],
            crate::NodeTable::Absent => panic!("missing cycle answer"),
        };
        crate::cases::check(
            EXECUTION,
            name,
            &expected.iter().map(|row| row.to_vec()).collect(),
            &rows,
        );
    }
}

#[test]
fn cycles_refuses() {
    use crate::test_worker::{execute, restore};
    let mut work = restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
        &crate::OperatorCall::Cycles(arguments()),
        [crate::PlanInput::Relation(0.into())],
        &[shape()],
        vec![],
        instrumentation::Off,
    )
    .expect("declared relation");
    let error = execute(&mut work).expect_err("relation cannot be read");
    crate::cases::check(
        EXECUTION,
        "cycles_require_their_real_provider",
        &crate::OperatorFault::NotRun,
        &error,
    );
}

#[test]
fn domain_cycles_service_test_succeeds() {
    let mut args = arguments();
    std::mem::swap(&mut args.source, &mut args.destination);
    let input = shape();
    let result = super::factory::new(&args)
        .shape(&[&input])
        .expect("named endpoints");
    let names = result
        .as_ref()
        .iter()
        .map(|column| column.name.as_ref())
        .collect::<Vec<_>>();
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/cycles/service_test.rs",
        "a_cycle_search_runs_over_its_edge_columns",
        &vec!["to", "from"],
        &names,
    );
}

#[test]
fn domain_physical_plan_collections_kernels_components_item_test_succeeds() {
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/components/item_test.rs",
        "a_union_does_not_run_it",
        &Ok(false),
        &crate::test_dispatch::union_entered("operators.kernel.cycles"),
    );
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        crate::cases::sample!(Cycles, super::factory::new),
        crate::OperatorName::Cycles,
        &[0],
        crate::cases::projected(&[("parent", CellKind::Node), ("child", CellKind::Node)]),
        crate::cases::Recipe::Read,
    );
}
